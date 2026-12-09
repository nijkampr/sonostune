//! Play, pause, skip, grouping and moving music between rooms.

use super::*;

/// The time `seek` was given, or a sentence on what to type instead.
pub(super) fn seek_time(text: &str) -> R<Duration> {
    if text.trim_start().starts_with('-') {
        return Err(msg!("cli-seek-negative").into());
    }
    parse_clock(text).ok_or_else(|| msg!("cli-seek-unreadable", text = text).into())
}

/// How our own file server's addresses start, as this speaker sees them.
pub(super) fn ours(sp: &dyn Speaker) -> Option<String> {
    LocalServer.url_prefix(&sp.player().address)
}

/// Pause or resume every room of the house.
pub(super) fn everywhere(room: Option<&str>, which: pause_all::Which) -> R<pause_all::Report> {
    if room.is_some() {
        return Err(msg!("cli-all-and-room").into());
    }
    Ok(crate::ui::everywhere::run(found_rooms()?, which))
}

/// A run where a room could not be reached or refused ends with a message and a failing exit code, so a script notices.
pub(super) fn report_ok(report: &pause_all::Report) -> R<()> {
    match (report.any_failed(), report.resuming) {
        (false, _) => Ok(()),
        (true, false) => Err(msg!("everywhere-some-failed").into()),
        (true, true) => Err(msg!("everywhere-some-failed-resume").into()),
    }
}

/// `--json` for `pause --all` and `resume --all`: the fields of the report, and a failing exit code when a room failed.
pub(super) fn json_everywhere(room: Option<&str>, which: pause_all::Which) -> R<String> {
    let report = everywhere(room, which)?;
    let line = json::everywhere(&report);
    if report.any_failed() {
        return Err(Box::new(json::Structured(line)));
    }
    Ok(line)
}

pub(super) fn do_action(room: Option<&str>, action: Action) -> R<()> {
    println!("{}", act(room, action)?);
    Ok(())
}

pub(super) fn act(room: Option<&str>, action: Action) -> R<String> {
    let sp = speaker(room)?;
    let rooms = || UpnpNetwork.find().unwrap_or_default();
    playback::act_following(&sp, &ours, &rooms, &open, action)
}

/// Switch the room to a line-in. Rooms are only looked up when another room's line-in is asked for.
pub(super) fn select_line_in(room: Option<&str>, from: Option<&str>, anyway: bool, json: bool) -> R<String> {
    let sp = speaker(room)?;
    // a session from another app can't be put back: asked before anything changes
    let found: Vec<CantPutBack> = crate::app::session::looking(&sp).into_iter().collect();
    if !go_on(&found, anyway, json)? {
        return Ok(msg!("cli-nothing-changed"));
    }
    let rooms = match from {
        Some(_) => crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?,
        None => Vec::new(),
    };
    crate::app::line_in::select_line_in_with(&sp, &rooms, &open, from, anyway || !found.is_empty())
}

/// Move what plays in the selected room to the room called `to`.
pub(super) fn move_music_to(room: Option<&str>, to: &str, anyway: bool, json: bool) -> R<String> {
    let sp = speaker(room)?;
    // a session from another app may stop when it moves: asked before anything changes
    let found: Vec<CantPutBack> = crate::app::session::looking_move(&sp).into_iter().collect();
    if !go_on(&found, anyway, json)? {
        return Ok(msg!("cli-nothing-changed"));
    }
    let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?;
    crate::app::move_music::move_music(&sp, &rooms, &ours, &open, to, &FileStore::open(), anyway || !found.is_empty())
}

/// The speaker of another room, for what a room that plays together with it shows and does.
pub(super) fn open(p: Player) -> Box<dyn Speaker> {
    Box::new(UpnpSpeaker::new(p))
}
