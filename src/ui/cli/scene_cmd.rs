//! `scene`: save what the house does now under a name, and run it again later.

use super::*;
use crate::app::scene;

/// Open the speaker of any room: the scene reads and sets the sound of each of its rooms.
fn open_room(p: Player) -> Box<dyn QueueSpeaker> {
    Box::new(UpnpSpeaker::new(p))
}

/// `scene remove`: asks first, like removing a profile. `--json` never asks.
pub(super) fn remove_scene_from(store: &dyn Store, name: &str, yes: bool, json: bool, terminal: bool, input: &mut dyn std::io::BufRead) -> R<String> {
    // a scene that is not there is said before anyone is asked
    scene::show(store, name)?;
    if !yes {
        if json {
            return Err(Coded::boxed(Code::NeedsYes, needs_yes()));
        }
        if !ask_from(&msg!("cli-scene-remove-ask", name = name), terminal, input)? {
            return Ok(msg!("cli-remove-cancelled"));
        }
    }
    scene::remove(store, name)
}

pub(super) fn scene_list(store: &dyn Store) -> R<String> {
    let all = scene::list(store)?;
    if all.is_empty() {
        return Ok(msg!("cli-scene-none", command = "sonostune scene save <name>"));
    }
    let mut out: Vec<String> = all.iter().map(scene::describe).collect();
    out.push(String::new());
    out.push(msg!("cli-scene-list-hint", run = "sonostune scene run <name>", save = "sonostune scene save <name>"));
    Ok(out.join("\n"))
}

pub(super) fn scene_save(room: Option<&str>, store: &dyn Store, name: &str, keep: &scene::Keep) -> R<String> {
    // the name and the list are looked at before a speaker is asked for
    crate::domain::scene::check_name(name)?;
    store.load_scenes()?;
    let sp = speaker(room)?;
    scene::save(&sp, &open_room, store, name, keep)
}

/// What `scene run` does. A dry run only says what would change.
pub(super) fn scene_run(room: Option<&str>, store: &dyn Store, name: &str, dry_run: bool, anyway: bool, yes: bool) -> R<scene::Outcome> {
    // a scene that is not there is said before a speaker is asked for
    scene::get(store, name)?;
    let sp = speaker(room)?;
    if dry_run {
        return Ok(scene::Outcome::Plan(scene::plan(&sp, &open_room, store, name, anyway)?.text()));
    }
    Ok(scene::Outcome::Ran(scene::run_named(&sp, &open_room, store, name, anyway, yes)?))
}

/// `undo`: a scene's step first when the room has no newer step of its own.
pub(super) fn undo_cmd(room: Option<&str>, store: &dyn Store) -> R<String> {
    let sp = speaker(room)?;
    if scene::can_undo(store, &sp.player().uuid) {
        return scene::undo(&sp, &open_room, store);
    }
    control::undo(&sp, store)
}
