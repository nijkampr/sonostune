//! `group --here`, `group --all` and `ungroup --all`: the options are read here, the work is in `app::gather`.

use super::*;
use crate::app::gather::{self, Asked, Dissolved, Gathered};

/// What `group` was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum GroupPlan {
    /// The room we control joins this room: what `group` always did.
    Join(String),
    /// Rooms join the room we control (or the room that leads its group).
    Gather(Bring),
}

/// Which rooms come to us.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Bring {
    /// The rooms named, or None for every room that can be joined.
    pub rooms: Option<Vec<String>>,
    pub anyway: bool,
}

/// Read the words of `group`: a mistake is a sentence on what to type, before any speaker is looked for.
pub(super) fn group_plan(rooms: Vec<String>, here: bool, all: bool, anyway: bool) -> R<GroupPlan> {
    let usage = |text: String| -> Box<dyn std::error::Error + Send + Sync> { Coded::boxed(Code::Usage, text) };
    let (here_flag, all_flag) = ("--here", "--all");
    if here && all {
        return Err(usage(msg!("gather-here-and-all", here = here_flag, all = all_flag)));
    }
    if all && !rooms.is_empty() {
        return Err(usage(msg!("gather-all-with-rooms", all = all_flag)));
    }
    if here && rooms.is_empty() {
        return Err(usage(msg!("gather-here-no-rooms", here = here_flag, command = "sonostune group --here Kitchen Bath")));
    }
    if all {
        return Ok(GroupPlan::Gather(Bring { rooms: None, anyway }));
    }
    if here {
        return Ok(GroupPlan::Gather(Bring { rooms: Some(rooms), anyway }));
    }
    if anyway {
        return Err(usage(msg!("gather-anyway-alone", anyway = gather::ANYWAY, here = here_flag, all = all_flag)));
    }
    match rooms.len() {
        0 => Err(usage(msg!("gather-group-which", here = here_flag, all = all_flag, command = "sonostune group Kitchen"))),
        1 => Ok(GroupPlan::Join(rooms.into_iter().next().unwrap_or_default())),
        _ => Err(usage(msg!("gather-needs-here", command = format!("sonostune group {here_flag} Kitchen Bath")))),
    }
}

/// Ctrl-C, SIGTERM and SIGHUP: the rooms that changed stay as they are, the others are not tried, and the answer says which.
/// A second press says so again, a third quits at once.
fn stop_on_signal() -> R<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-gather-quitting"));
            std::process::exit(130);
        }
        _ => eprintln!("\n{}", msg!("cli-gather-stopping")),
    })
    .map_err(|e| msg!("cli-gather-no-ctrlc", why = e.to_string()))?;
    Ok(stop)
}

/// Bring rooms to the room we control.
pub(super) fn gather_rooms(room: Option<&str>, plan: &Bring) -> R<Gathered> {
    let sp = speaker(room)?;
    let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?;
    let stop = stop_on_signal()?;
    let store = FileStore::open();
    let asked = match &plan.rooms {
        Some(names) => Asked::Named(names),
        None => Asked::All,
    };
    gather::gather(&sp, &rooms, &open, &store, asked, plan.anyway, &stop)
}

/// Take the group of the room we control apart.
pub(super) fn dissolve_group(room: Option<&str>) -> R<Dissolved> {
    let sp = speaker(room)?;
    let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?;
    let stop = stop_on_signal()?;
    gather::dissolve(&sp, &rooms, &FileStore::open(), &stop)
}

/// The answer ends with an error and a failing exit code when a room did not do what was asked, so a script notices.
pub(super) fn gathered_ok(report: &Gathered) -> R<()> {
    if report.ok() { Ok(()) } else { Err(Coded::boxed(Code::PartlyDone, msg!("gather-some-failed"))) }
}

pub(super) fn dissolved_ok(report: &Dissolved) -> R<()> {
    if report.ok() { Ok(()) } else { Err(Coded::boxed(Code::PartlyDone, msg!("gather-leave-some-failed"))) }
}

/// `--json`: the fields of the report, and a failing exit code when it did not come to what was asked.
pub(super) fn json_gathered(room: Option<&str>, plan: &Bring) -> R<String> {
    let report = gather_rooms(room, plan)?;
    let line = json::gathered(&report);
    if report.ok() { Ok(line) } else { Err(Box::new(json::Structured(line))) }
}

pub(super) fn json_dissolved(room: Option<&str>) -> R<String> {
    let report = dissolve_group(room)?;
    let line = json::dissolved(&report);
    if report.ok() { Ok(line) } else { Err(Box::new(json::Structured(line))) }
}
