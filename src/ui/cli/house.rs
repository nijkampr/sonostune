//! Backing up a whole system and putting it back.

use super::*;

/// `backup`: save every room to a new file.
pub(super) fn back_up(room: Option<&str>, file: Option<PathBuf>, store: &dyn Store) -> R<String> {
    if room.is_some() {
        return Err(msg!("cli-backup-and-room").into());
    }
    let path = file.unwrap_or_else(|| PathBuf::from(backup::DEFAULT_FILE));
    // a name that is taken is refused before anything is read from the speakers
    if path.exists() {
        return Err(msg!("backup-file-exists", file = path.display().to_string()).into());
    }
    let said = House::new(found_rooms()?).back_up(&path)?;
    Ok(with_scenes_note(said, store))
}

/// Scenes live in their own file and are not in the backup: say so, but only to a person who has some.
pub(super) fn with_scenes_note(said: String, store: &dyn Store) -> String {
    match store.load_scenes() {
        Ok(scenes) if !scenes.is_empty() => format!("{said}\n{}", msg!("cli-backup-scenes", count = (scenes.len() as i64), command = "sonostune paths")),
        _ => said,
    }
}

/// `restore`: show what would change, ask, then write it.
/// With `json` nothing is printed on the way: the one answer is the caller's.
pub(super) fn restore(room: Option<&str>, file: Option<PathBuf>, yes: bool, json: bool) -> R<String> {
    if room.is_some() {
        return Err(msg!("cli-backup-and-room").into());
    }
    let path = file.unwrap_or_else(|| PathBuf::from(backup::DEFAULT_FILE));
    // the file is read and checked before the network is asked anything
    let saved = crate::ui::backup::read(&path)?;
    let house = House::new(found_rooms()?);
    let plan = house.plan(&saved)?;
    // every room of the backup is gone or another model: a script must see that nothing was put back
    if plan.nothing_restorable() {
        return Err(Coded::boxed(Code::NothingRestored, plan.text()));
    }
    if let Some(why) = plan.refused() {
        return Err(why.to_string().into());
    }
    // nothing to write: the preview says so, once
    if !plan.can_apply() {
        return Ok(plan.text());
    }
    if !json {
        println!("{}\n", plan.text());
    }
    if !yes && !ask(&msg!("cli-restore-ask"))? {
        return Ok(msg!("cli-restore-cancelled"));
    }
    // Ctrl-C (and SIGTERM, SIGHUP) stops the restore and puts back what was written; without the handler a Ctrl-C
    // would end the program halfway, so it doesn't start then
    // A second press while things are being put back only says so: leaving then would leave rooms half changed.
    let stop = Arc::new(backup::Stopper::default());
    let flag = stop.clone();
    if let Err(e) = ctrlc::set_handler(move || match flag.press() {
        backup::Press::Stopping => eprintln!("\n{}", msg!("cli-restore-stopping")),
        backup::Press::StillPuttingBack => eprintln!("\n{}", msg!("cli-restore-still-putting-back")),
        backup::Press::Leave => std::process::exit(130),
    }) {
        return Err(msg!("cli-restore-no-ctrlc", why = e.to_string()).into());
    }
    house.put_back(&plan, &stop)
}
