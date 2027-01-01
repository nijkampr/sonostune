//! Speaker settings, volume, profiles and fades.

use super::*;

/// What `sonostune now` prints: only what the speaker said and the source allows.
pub(super) fn now_lines(n: &NowPlaying) -> Vec<(String, String)> {
    let label = |name: &str| msg!("cli-label", name = name);
    let mut out = vec![(label("source"), n.source.explained())];
    for (name, v) in [("title", &n.title), ("artist", &n.artist), ("album", &n.album)] {
        if !v.is_empty() {
            out.push((label(name), v.clone()));
        }
    }
    match (n.position, n.duration) {
        (Some(p), Some(d)) => out.push((label("time"), format!("{} / {}", clock(p), clock(d)))),
        (Some(p), None) if !p.is_zero() => out.push((label("time"), clock(p))),
        _ => {}
    }
    out.push((label("state"), msg!("cli-play-state", state = n.state.word())));
    let c = n.controls;
    let buttons: Vec<&str> =
        [(c.pause, "pause"), (c.next, "next"), (c.previous, "previous"), (c.seek, "seek")].into_iter().filter(|b| b.0).map(|b| b.1).collect();
    out.push((label("controls"), if buttons.is_empty() { msg!("cli-no-controls") } else { buttons.join(", ") }));
    if let Some(art) = &n.art {
        out.push((label("art"), crate::domain::now::art_for_show(art)));
    }
    out
}

/// What `get` prints. The fixed key and value, not the words of the language: scripts read this line.
pub(super) fn get_line(st: &crate::domain::State, s: Setting) -> String {
    if let Some(why) = st.missing(s) { return why; }
    match st.value(s) {
        Some(v) => msg!("cli-get-value", setting = s.key(), value = v.text()),
        None => msg!("cli-get-unknown", setting = s.key()),
    }
}

/// Show a setting, or change it.
pub(super) fn setting(room: Option<&str>, store: &FileStore, s: Setting, value: Option<String>) -> R<()> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        let st = sp.read()?;
        println!("{}", get_line(&st, s));
        return Ok(());
    };
    let msg = control::change(&sp, store, s, s.parse(&raw)?, true)?;
    println!("{}", msg!("cli-undo-hint", said = msg, command = "sonostune undo"));
    Ok(())
}

pub(super) fn volume_way(room_only: bool, level_all: bool) -> volume::Way {
    match (room_only, level_all) {
        (true, _) => volume::Way::RoomOnly,
        (_, true) => volume::Way::LevelAll,
        _ => volume::Way::Group,
    }
}

/// Show the volume, or change it. A room in a group moves the whole group unless it was told otherwise.
pub(super) fn volume_cmd(room: Option<&str>, store: &FileStore, value: Option<String>, way: volume::Way) -> R<()> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        println!("{}", get_line(&sp.read()?, Setting::Volume));
        if let Some(l) = volume::levels(&sp) {
            let rooms = l.rooms.iter().map(|(p, v)| format!("{} {v}", clean_text(&p.room))).collect::<Vec<_>>().join(", ");
            println!("{}", msg!("cli-volume-group", group = l.group, rooms = rooms));
        }
        return Ok(());
    };
    let said = volume::set(&sp, store, volume::parse(&raw)?, way, true)?;
    println!("{}", msg!("cli-undo-hint", said = said, command = "sonostune undo"));
    Ok(())
}

/// Turn the sound off or on. A room in a group does the whole group unless it was told otherwise. Nothing else about the speaker changes.
pub(super) fn mute_cmd(room: Option<&str>, store: &FileStore, muted: bool, room_only: bool) -> R<String> {
    crate::app::mute::set(&speaker(room)?, store, muted, if room_only { volume::Way::RoomOnly } else { volume::Way::Group })
}

/// The same as `volume_cmd`, answered as JSON. A room in a group also lists how loud the group and each room are.
pub(super) fn json_volume(room: Option<&str>, store: &FileStore, value: Option<String>, way: volume::Way) -> R<String> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        let st = sp.read()?;
        return Ok(match volume::levels(&sp) {
            Some(l) => json::volume_in_group(&st, &l),
            None => json::setting(Setting::Volume, &st),
        });
    };
    let said = volume::set(&sp, store, volume::parse(&raw)?, way, true)?;
    Ok(match volume::levels(&sp) {
        Some(l) => json::ok_in_group(&said, &l),
        None => json::ok(&said),
    })
}

/// The room to compare an imported profile with: the one asked for, or last time's, if it answers within a moment. It
/// never searches, and finding it and reading it together are given up on after two seconds, so an import with no
/// speaker around, or a slow one, is not held up. It reads only.
pub(super) fn import_room(room: Option<&str>) -> share::Room {
    let wanted = room.map(str::to_string);
    share::within(share::ROOM_WAIT, move || {
        share::room_to_compare(&UpnpNetwork, &FileStore::open(), wanted.as_deref(), share::ROOM_WAIT).room(|p| UpnpSpeaker::new(p).read().ok())
    })
    .unwrap_or(share::Room::Unchecked)
}

/// `remove`: take a saved profile away, or put the original back of one of the four. Nothing is asked of a speaker, so no room is
/// needed. What can't be removed (one that isn't saved, one a rule uses) is said first, so the question is only asked when the answer matters.
/// At a keyboard it asks; anywhere else (a script, a pipe, `--json`) it needs `--yes` and stops with `needs_yes` without it.
pub(super) fn remove_profile_cmd(store: &dyn Store, name: &str, yes: bool, json: bool) -> R<String> {
    remove_profile_from(store, name, yes, json, std::io::stdin().is_terminal(), &mut std::io::stdin().lock())
}

/// [remove_profile_cmd] with the terminal and its input given, so a test can be at a keyboard. `--json` never asks, not even at a
/// terminal: a question on the screen would break the one line of JSON a script reads.
pub(super) fn remove_profile_from(store: &dyn Store, name: &str, yes: bool, json: bool, terminal: bool, input: &mut dyn std::io::BufRead) -> R<String> {
    control::can_remove_profile(store, name)?;
    // one of the four that was never changed has nothing to remove: that is said, and nothing is asked
    let built_in = crate::domain::profile::built_in_key(name);
    if built_in.is_some_and(|key| !store.changed_built_ins().iter().any(|k| k == key)) {
        return control::remove_profile(store, name);
    }
    if !yes {
        if json {
            return Err(Coded::boxed(Code::NeedsYes, needs_yes()));
        }
        let question = match built_in {
            Some(key) => msg!("cli-remove-original-ask", name = key),
            None => msg!("cli-remove-ask", name = name),
        };
        if !ask_from(&question, terminal, input)? {
            return Ok(msg!("cli-remove-cancelled"));
        }
    }
    control::remove_profile(store, name)
}

/// A profile now, or with `--for` for a while. The length is read before anything is looked for on the network.
pub(super) fn apply_or_hold(room: Option<&str>, store: &FileStore, name: &str, hold: &Hold) -> R<()> {
    match &hold.for_a_while {
        None => apply(room, store, name),
        Some(text) => {
            let length = crate::domain::hold::parse(text)?;
            // a profile that isn't there is said before the speaker is looked for
            control::profile_sound(store, name)?;
            hold_profile(room, store, name, length)
        }
    }
}

/// `late --for 2h`: switch, wait in the foreground, put the sound back. Ctrl-C ends it early.
pub(super) fn hold_profile(room: Option<&str>, store: &FileStore, name: &str, length: Duration) -> R<()> {
    use crate::app::hold;
    let sp = speaker(room)?;
    // one run per room on this computer, the same lock the automatic profiles use: held until the sound is back
    let _lock = match crate::app::service::lock_for_job(store, &sp.player().uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(auto::busy_here().into()),
        LockOutcome::HeldElsewhere => return Err(held_elsewhere(store, &sp, auto::already_running(&clean_text(&sp.player().room))).into()),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): all of them end it the same way. Without the handler
    // a Ctrl-C would leave the profile on, so it doesn't start then.
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-hold-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-hold-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-hold-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("hold-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}\n", msg!("cli-hold-intro"));
    let env = hold::Env { sp: &sp, store, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(250), switched: None };
    hold::run(&env, name, length, &mut hold::Nap, &mut |told| match told {
        // a closed pipe must not end the run before the sound is back
        crate::app::recover::Told::News(m) => {
            let _ = writeln!(std::io::stdout(), "{m}");
        }
        crate::app::recover::Told::Stuck(m) => say_err(&m),
    })
    .map(|_| ())
}

pub(super) fn apply(room: Option<&str>, store: &FileStore, name: &str) -> R<()> {
    println!("{}", profile_line(&control::apply_profile_step(&speaker(room)?, store, name)?));
    Ok(())
}

/// What a profile says on the command line. The way to undo it only when it was applied: a profile with nothing left in it
/// changed nothing, and `undo` would put back an older change.
pub(super) fn profile_line(done: &control::ProfileDone) -> String {
    if done.applied {
        msg!("cli-undo-hint", said = done.said.as_str(), command = "sonostune undo")
    } else {
        done.said.clone()
    }
}

pub(super) fn name_of(file: &Path) -> String {
    file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| file.display().to_string())
}

/// `auto list`: the rules, marking any this speaker can't use when it can be asked.
/// What the speaker can do, for `auto list` to say which rules it could never use. Asks only a speaker we already
/// know (`--room` with an address, or the remembered one); it never searches the network and never changes
/// which speaker is remembered. Without an answer the list is shown without that note.
pub(super) fn list_caps(room: Option<&str>, store: &FileStore) -> Option<crate::domain::Capabilities> {
    let known = match room {
        Some(w) if looks_like_address(w) => UpnpNetwork.resolve(w).ok(),
        Some(_) => None,
        None => store.remembered(),
    }?;
    UpnpSpeaker::new(known).read().ok().map(|st| st.caps)
}

/// Which way `fade` goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FadeWay {
    In,
    Out,
}

/// `fade`: change the volume slowly, in the foreground, until it is done or Ctrl-C. The volume is put back on every
/// way out. Progress goes to stdout (stderr in JSON mode, which has the answer alone on stdout).
pub(super) fn fade_cmd(room: Option<&str>, way: FadeWay, time: &str, to: Option<i64>, store: &FileStore, json: bool) -> R<String> {
    use crate::app::fade::{fade, Opts, Waiting};
    use crate::domain::fade::{self as plan, Way};
    let length = plan::parse(time)?;
    let sp = speaker(room)?;
    let stop = fade_stop_flag(&sp)?;
    let o = Opts { way: if way == FadeWay::In { Way::In } else { Way::Out }, length, to, only_if_playing: false };
    let done = fade(&sp, store, &o, &Waiting(&stop), &mut |m| if json { say_err(m) } else { println!("{m}") })?;
    if done.trouble {
        return Err(done.said.into());
    }
    Ok(done.said)
}

/// The command that puts a room right after a run that was cut short, with the room's name as a person can read it.
fn recover_command(room: &str) -> String {
    format!("sonostune recover {}", crate::app::regroup::option("--room", &crate::domain::now::clean_text(room)))
}

/// The flag that a Ctrl-C sets, for a command that changes the volume and must put it right on the way out.
pub(super) fn fade_stop_flag(sp: &UpnpSpeaker) -> R<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    let command = recover_command(&sp.player().room);
    // without this handler a Ctrl-C would end the program with the volume half way: don't start then
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => say_err(&msg!("cli-fade-stopping")),
        Signal::Waiting => say_err(&msg!("cli-fade-waiting")),
        Signal::Quit => {
            say_err(&msg!("cli-fade-quitting", command = command.as_str()));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-fade-no-ctrlc", why = e.to_string()).into());
    }
    Ok(stop)
}

/// The time of a sleep timer that has a fade: "off" and no time have nothing to fade.
pub(super) fn sleep_fade_time(time: Option<&str>) -> R<Duration> {
    match time.map(crate::domain::sleep::parse).transpose()?.flatten() {
        Some(after) => Ok(after),
        None => Err(msg!("cli-sleep-fade-needs-time", command = "sonostune sleep 30m --fade 5m").into()),
    }
}

/// `sleep <time> --fade <length>`: the timer, and a fade down over its last part. It stays open until it is done.
pub(super) fn sleep_fading(room: Option<&str>, time: Option<&str>, fade: &str, store: &FileStore, json: bool) -> R<String> {
    use crate::app::fade::Waiting;
    let after = sleep_fade_time(time)?;
    let length = crate::domain::fade::parse(fade)?;
    let sp = speaker(room)?;
    let stop = fade_stop_flag(&sp)?;
    let done = sleep::set_fading(&sp, store, after, length, &Waiting(&stop), &mut |m| if json { say_err(m) } else { println!("{m}") })?;
    if done.trouble {
        return Err(done.said.into());
    }
    Ok(done.said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_that_changed_nothing_does_not_offer_undo() {
        let (sp, store) = (crate::app::fakes::FakeSpeaker::new(), crate::app::fakes::MemStore::default());
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(80))]).unwrap();
        store.save_profile("bass", &vec![(Setting::Bass, crate::domain::Value::Level(3).plain())]).unwrap();
        let none = profile_line(&control::apply_profile_step(&sp, &store, "loud").unwrap());
        assert!(none.contains("Nothing was changed") && !none.contains("undo puts it back"), "{none}");
        let some = profile_line(&control::apply_profile_step(&sp, &store, "bass").unwrap());
        assert!(some.contains("sonostune undo puts it back"), "{some}");
    }

    #[test]
    fn the_recover_command_for_a_room_has_no_control_characters() {
        assert_eq!(recover_command("Den\u{1b}[2J\n"), format!("sonostune recover {}", crate::app::regroup::option("--room", "Den[2J")));
        assert!(!recover_command("Living\r\nroom\u{7}").chars().any(char::is_control));
    }
}
