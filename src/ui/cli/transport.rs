//! Play, pause, skip, grouping and moving music between rooms.

use super::*;
use crate::app::playmode;
use crate::domain::playmode::Change as ModeChange;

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

/// Which of the three `shuffle`, `repeat` and `crossfade` is meant.
#[derive(Clone, Copy)]
pub(super) enum Mode3 {
    Shuffle,
    Repeat,
    Crossfade,
}

/// What was typed after `shuffle`, `repeat` or `crossfade`: nothing is a look, a word is a change (or our own message on what to type).
pub(super) fn playmode_change(which: Mode3, value: Option<&str>) -> R<ModeChange> {
    use crate::domain::playmode::Repeat;
    let word = value.unwrap_or_default().trim().to_ascii_lowercase();
    let switch = |command: &str| -> R<bool> {
        match word.as_str() {
            "on" | "1" | "true" | "yes" => Ok(true),
            "off" | "0" | "false" | "no" => Ok(false),
            _ => Err(msg!("playmode-bad-switch", word = clean_text(&word), command = command).into()),
        }
    };
    Ok(match which {
        Mode3::Shuffle => ModeChange::Shuffle(switch("sonostune shuffle")?),
        Mode3::Crossfade => ModeChange::Crossfade(switch("sonostune crossfade")?),
        Mode3::Repeat => ModeChange::Repeat(Repeat::from_word(&word).ok_or_else(|| msg!("playmode-bad-repeat", word = clean_text(&word), command = "sonostune repeat"))?),
    })
}

/// `shuffle`, `repeat` and `crossfade`: show the value, or change just that one. The call goes to the room that leads the group.
pub(super) fn playmode_cmd(room: Option<&str>, which: Mode3, value: Option<&str>) -> R<playmode::Done> {
    // the words are read before any speaker is looked for, so a typo needs no network
    let change = value.map(|_| playmode_change(which, value)).transpose()?;
    let sp = speaker(room)?;
    let rooms = || UpnpNetwork.find().unwrap_or_default();
    playmode_on(&sp, which, change, &rooms, &open)
}

/// The same on a speaker already found (the demo has its own).
pub(super) fn playmode_on(sp: &dyn Speaker, which: Mode3, change: Option<ModeChange>, rooms: &dyn Fn() -> Vec<Player>, open: crate::app::playback::Open) -> R<playmode::Done> {
    match change {
        Some(c) => playmode::change(sp, &ours, rooms, open, c),
        None => {
            let like = match which {
                Mode3::Shuffle => ModeChange::Shuffle(false),
                Mode3::Repeat => ModeChange::Repeat(crate::domain::playmode::Repeat::Off),
                Mode3::Crossfade => ModeChange::Crossfade(false),
            };
            playmode::show(sp, &ours, rooms, open, like)
        }
    }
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
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): the move stops between its steps and puts both rooms back, or
    // finishes when the hand-over is already sent. Without a handler they would end the program halfway. A later press quits at once.
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-move-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-move-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-move-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-move-no-ctrlc", why = e.to_string()).into());
    }
    crate::app::move_music::move_music(&sp, &rooms, &ours, &open, to, &FileStore::open(), anyway || !found.is_empty(), &stop)
}

/// The speaker of another room, for what a room that plays together with it shows and does.
pub(super) fn open(p: Player) -> Box<dyn Speaker> {
    Box::new(UpnpSpeaker::new(p))
}
