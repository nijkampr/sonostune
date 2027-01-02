//! `--json`: which commands have a one-line answer, and the answers.

use super::*;

/// A refused command that does its one job and ends (`tray login`), so it is not told that it keeps running.
fn prints_once(cmd: &Cmd) -> bool {
    #[cfg(feature = "tray")]
    {
        matches!(cmd, Cmd::More(MoreCmd::Tray { cmd: Some(_), .. }))
    }
    #[cfg(not(feature = "tray"))]
    {
        let _ = cmd;
        false
    }
}

/// A refused command that only needs `--yes` to have a one-line answer, so the advice is that and not "run it without --json".
pub(super) fn needs_only_yes(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Profile(ProfileCmd::Restore { yes: false, .. }) | Cmd::More(MoreCmd::Tuning { action: TuningCmd::Send { yes: false, .. } | TuningCmd::Remove { yes: false } })
    )
}

/// The commands that keep running or ask questions have no one-line answer, so --json refuses them by name.
/// A new command goes on one side here or in `json_answer` below (both name every command), and in the
/// test `every_command_is_answered_in_json_or_refused_by_name`.
pub(super) fn not_for_json(cmd: &Cmd) -> Option<&'static str> {
    match cmd {
        Cmd::Room(RoomCmd::Watch { .. }) => Some("watch"),
        // without --yes it asks a question; with it the one answer is the result
        Cmd::Profile(ProfileCmd::Restore { yes: false, .. }) => Some("restore"),
        Cmd::Room(RoomCmd::Check { watch: true, .. }) => Some("check --watch"),
        Cmd::Room(RoomCmd::Paths) => Some("paths"),
        Cmd::More(MoreCmd::Completions { .. }) => Some("completions"),
        Cmd::More(MoreCmd::Complete { .. }) => Some("complete"),
        Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Soft) }) => Some("alarm soft"),
        Cmd::Playback(PlaybackCmd::Recover { .. }) => Some("recover"),
        // a file, a folder or a playlist file is served by this program while it plays, so it keeps running. A favourite, a Sonos
        // playlist and a web link are handed to the speaker, and a wrong mix of options gives the error the plain command gives
        Cmd::More(MoreCmd::Play { favourite: None, playlist: None, file: Some(file), next: false, .. }) if !link::looks_like_link(&file.to_string_lossy()) => Some("play"),
        Cmd::More(MoreCmd::Serve { .. }) => Some("serve"),
        // send and remove ask a question without --yes; with it the one answer is the result
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::Send { yes: false, .. } }) => Some("tuning send"),
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::Remove { yes: false } }) => Some("tuning remove"),
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::Send { .. } | TuningCmd::Remove { .. } | TuningCmd::List }) => None,
        Cmd::More(MoreCmd::Tuning { .. }) => Some("tuning"),
        Cmd::More(MoreCmd::Auto { cmd: None }) => Some("auto"),
        Cmd::Playback(PlaybackCmd::Ceiling { level: Some(w) }) if w.trim().eq_ignore_ascii_case("watch") => Some("ceiling watch"),
        Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Record), .. }) => Some("history record"),
        Cmd::More(MoreCmd::Window) => Some("window"),
        #[cfg(feature = "tray")]
        Cmd::More(MoreCmd::Tray { .. }) => Some("tray"),
        Cmd::More(MoreCmd::Service { .. }) => Some("service"),
        // a profile for a while keeps running until the time is up
        Cmd::Profile(ProfileCmd::Film(Hold { for_a_while: Some(_) })) | Cmd::Profile(ProfileCmd::Music(Hold { for_a_while: Some(_) })) | Cmd::Profile(ProfileCmd::Late(Hold { for_a_while: Some(_) })) | Cmd::Profile(ProfileCmd::Party(Hold { for_a_while: Some(_) })) => Some("--for"),
        Cmd::Profile(ProfileCmd::Profile { hold: Hold { for_a_while: Some(_) }, .. }) => Some("--for"),
        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Measure { .. }) => Some("measure"),
        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::SubHelper { .. }) => Some("sub-helper"),
        #[cfg(feature = "spectrum")]
        Cmd::More(MoreCmd::Spectrum { .. }) => Some("spectrum"),
        _ => None,
    }
}

/// A bug must not leave a script with a Rust backtrace, and must not skip the clean-up of a command that puts things back. The
/// hook runs before the stack unwinds, so it only keeps quiet: what has to be put back is put back while the panic unwinds, and
/// `caught` turns the panic that comes out into the one error object.
pub(super) fn json_panic_hook() {
    std::panic::set_hook(Box::new(|_| {}));
}

fn bug_line() -> String {
    json::error(Code::Bug, &msg!("cli-bug"), &msg!("cli-bug-advice", url = "https://github.com/nijkampr/sonostune/issues"))
}

/// Run the work of a `--json` command. A panic that comes out of it, after everything on the way out was put back, is the bug error
/// object. A panic that a use case caught itself and went on from never gets here: the command answers once, as it decided.
fn caught<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err(bug_line()))
}

/// The one line of a `--json` command, or the error as JSON and a non-zero exit.
fn end_with(out: Result<String, String>) {
    match out {
        Ok(line) => say_line(&line),
        Err(line) => {
            say_line(&line);
            std::process::exit(1);
        }
    }
}

/// `events --json`: a line of JSON for each change; a failure is the error object, as for every other command.
pub(super) fn events_json(room: Option<&str>, initial: bool) {
    json_panic_hook();
    if let Err(line) = caught(|| events_cmd(room, true, initial).map_err(|e| json::error_of(&*e, &e.to_string()))) {
        say_line(&line);
        std::process::exit(1);
    }
}

/// `--json`: print one line of JSON, or the error as JSON and a non-zero exit. Nothing else goes to the screen.
pub(super) fn main_json(cmd: Option<Cmd>, room: Option<&str>) {
    json_panic_hook();
    end_with(caught(|| match cmd {
        None => Err(json::error(Code::Usage, &msg!("cli-json-needs-command"), &msg!("cli-json-needs-command-advice", command = "sonostune --json status"))),
        Some(cmd) => match not_for_json(&cmd) {
            Some(name) if prints_once(&cmd) => Err(json::not_for_json_once(name)),
            Some(name) if needs_only_yes(&cmd) => Err(json::not_for_json_without_yes(name)),
            Some(name) => Err(json::not_for_json(name)),
            None => json_answer(cmd, room).map_err(|e| match e.downcast_ref::<json::Structured>() {
                // already an answer of its own, with the fields of what happened
                Some(s) => s.0.clone(),
                None => json::error_of(&*e, &with_guard(&*e, e.to_string())),
            }),
        },
    }));
}

/// A failure to reach a speaker with, when the switch for no network is on, the reason why nothing reached it.
pub(super) fn with_guard(e: &(dyn std::error::Error + Send + Sync + 'static), text: String) -> String {
    if matches!(code_of(e), Code::NoSpeaker) && crate::adapters::demo::network_off() {
        format!("{text} {}", msg!("net-guard", var = crate::adapters::demo::NO_NETWORK))
    } else {
        text
    }
}

/// One line on stdout, flushed. False when nobody reads it any more (a closed pipe).
pub(super) fn try_say_line(line: &str) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").and_then(|_| out.flush()).is_ok()
}

/// One line on stdout. A reader that went away (a closed pipe, `| head -0`) is its own business: no panic, no second message.
pub(super) fn say_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

/// Show one setting, or change it, as JSON.
pub(super) fn json_setting(room: Option<&str>, store: &FileStore, s: Setting, value: Option<String>) -> R<String> {
    let sp = speaker(room)?;
    Ok(match value {
        None => json::setting(s, &sp.read()?),
        Some(raw) => json::ok(&control::change(&sp, store, s, s.parse(&raw)?, true)?),
    })
}

/// The same commands as `run`, answered as JSON. The answer comes from the same use case; only the printing differs.
pub(super) fn json_answer(cmd: Cmd, room: Option<&str>) -> R<String> {
    let store = FileStore::open();
    Ok(match cmd {
        Cmd::Room(RoomCmd::Rooms) => {
            let found = UpnpNetwork.find()?;
            if found.is_empty() {
                return Err(not_found());
            }
            // a pin file that can't be read only costs the order, so the warning stays out of the JSON
            let (listed, _) = rooms::list(&store, found);
            let batteries = rooms::batteries(&listed, &|p| Box::new(UpnpSpeaker::new(p)));
            json::rooms(&listed, store.remembered().map(|p| p.uuid).as_deref(), &batteries)
        }
        Cmd::Room(RoomCmd::Check { nerds: true, .. }) => json::nerds(&run_nerds(room)?),
        Cmd::Room(RoomCmd::Check { backup, .. }) => json::check(&run_check(&open_backup(backup.as_deref())?)?),
        Cmd::Room(RoomCmd::Pin { room }) => json::ok(&rooms::pin(&store, &found_rooms()?, &room)?),
        Cmd::Room(RoomCmd::Unpin { room }) => json::ok(&rooms::unpin(&store, &room)?),
        Cmd::Room(RoomCmd::Use { room }) => match connect(&UpnpNetwork, &store, Some(&room))? {
            Connected::Ready(p) => json::ok(&msg!("cli-now-controls", room = p.room.as_str(), address = p.address.as_str())),
            Connected::Pick(list) => return Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
        },
        Cmd::Room(RoomCmd::Status { .. }) => {
            let sp = speaker(room)?;
            json::status(sp.player(), &sp.read()?)
        }

        Cmd::Sound(SoundCmd::Volume { value, room_only, level_all }) => json_volume(room, &store, value, volume_way(room_only, level_all))?,
        Cmd::Sound(SoundCmd::Mute { room_only }) => json::ok(&mute_cmd(room, &store, true, room_only)?),
        Cmd::Sound(SoundCmd::Unmute { room_only }) => json::ok(&mute_cmd(room, &store, false, room_only)?),
        Cmd::Sound(SoundCmd::Bass { value }) => json_setting(room, &store, Setting::Bass, value)?,
        Cmd::Sound(SoundCmd::Treble { value }) => json_setting(room, &store, Setting::Treble, value)?,
        Cmd::Sound(SoundCmd::Sub { value }) => json_setting(room, &store, Setting::Sub, value)?,
        Cmd::Sound(SoundCmd::Surround { value }) => json_setting(room, &store, Setting::Surround, value)?,
        Cmd::Sound(SoundCmd::Height { value }) => json_setting(room, &store, Setting::Height, value)?,
        Cmd::Sound(SoundCmd::Surrounds { value }) => json_setting(room, &store, Setting::SurroundsOn, value)?,
        Cmd::Sound(SoundCmd::MusicMode { value }) => json_setting(room, &store, Setting::MusicMode, value)?,
        Cmd::Sound(SoundCmd::MusicSurround { value }) => json_setting(room, &store, Setting::MusicSurround, value)?,
        Cmd::Sound(SoundCmd::Delay { value }) => json_setting(room, &store, Setting::AudioDelay, value)?,
        Cmd::Sound(SoundCmd::Crossover { value }) => json_setting(room, &store, Setting::Crossover, value)?,
        Cmd::Sound(SoundCmd::LeftRear { value }) => json_setting(room, &store, Setting::LeftRearDistance, value)?,
        Cmd::Sound(SoundCmd::RightRear { value }) => json_setting(room, &store, Setting::RightRearDistance, value)?,
        Cmd::Sound(SoundCmd::Loudness { value }) => json_setting(room, &store, Setting::Loudness, value)?,
        Cmd::Sound(SoundCmd::Night { value }) => json_setting(room, &store, Setting::Night, value)?,
        Cmd::Sound(SoundCmd::Speech { value }) => json_setting(room, &store, Setting::Speech, value)?,
        Cmd::Sound(SoundCmd::Light { value }) => json_setting(room, &store, Setting::Light, value)?,
        Cmd::Sound(SoundCmd::Lock { value }) => json_setting(room, &store, Setting::Lock, value)?,
        Cmd::Sound(SoundCmd::Trueplay { value }) => json_setting(room, &store, Setting::Trueplay, value)?,
        Cmd::Sound(SoundCmd::TvVolume { value }) => json_setting(room, &store, Setting::TvVolume, Some(value))?,
        Cmd::Sound(SoundCmd::Tv) => json::ok(&control::select_tv(&speaker(room)?)?),
        Cmd::Sound(SoundCmd::LineIn { from, anyway }) => json::ok(&select_line_in(room, from.as_deref(), anyway, true)?),

        // a profile for a while is refused by not_for_json before this runs
        Cmd::Profile(ProfileCmd::Film(_)) => json::ok(&control::apply_profile(&speaker(room)?, &store, "film")?),
        Cmd::Profile(ProfileCmd::Music(_)) => json::ok(&control::apply_profile(&speaker(room)?, &store, "music")?),
        Cmd::Profile(ProfileCmd::Late(_)) => json::ok(&control::apply_profile(&speaker(room)?, &store, "late")?),
        Cmd::Profile(ProfileCmd::Party(_)) => json::ok(&control::apply_profile(&speaker(room)?, &store, "party")?),
        Cmd::Profile(ProfileCmd::Profile { name, .. }) => json::ok(&control::apply_profile(&speaker(room)?, &store, &name)?),
        Cmd::Profile(ProfileCmd::Save { name }) => json::ok(&control::save_profile(&speaker(room)?, &store, &name)?),
        Cmd::Profile(ProfileCmd::Remove { name, yes }) => json::ok(&remove_profile_cmd(&store, &name, yes, true)?),
        Cmd::Profile(ProfileCmd::Profiles) => json::profiles(&control::profiles(&store), &control::changed_built_ins(&store)),
        Cmd::Profile(ProfileCmd::Export { name, .. }) => json::ok(&share::export(&store, &name)?),
        Cmd::Profile(ProfileCmd::Import { text, name }) => json::ok(&share::import_with(&store, &text, name.as_deref(), || import_room(room))?),
        Cmd::Profile(ProfileCmd::Undo) => json::ok(&undo_cmd(room, &store)?),
        // asks its questions on stderr and reads the answers from stdin, so the one line on stdout is the result
        Cmd::Profile(ProfileCmd::Blind { setting, values, rounds, keep }) => json::blind(&blind_cmd(room, &store, &setting, &values, rounds, keep, true)?),
        Cmd::Profile(ProfileCmd::Backup { file }) => json::ok(&back_up(room, file)?),
        Cmd::Profile(ProfileCmd::Restore { file, yes }) => json::ok(&restore(room, file, yes, true)?),

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Compare { before, after, room_only, .. }) => {
            use crate::app::compare::compare_saved;
            use crate::domain::compare::Which;
            let files = compare_files(before, after)?;
            let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
            json::compare(&compare_saved(&store, files.as_ref().map(|(a, b)| (a.as_path(), b.as_path())), which)?)
        }

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Seats { room_only }) => {
            let which = if room_only { crate::domain::compare::Which::RoomOnly } else { crate::domain::compare::Which::TrueplayOn };
            json::seats(&crate::app::seats::seats(&store, which)?)
        }
        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Suggest { try_it }) => json::suggest(&crate::app::suggest::run(&speaker(room)?, &store, try_it)?),

        Cmd::Playback(PlaybackCmd::Now) => {
            let sp = speaker(room)?;
            json::now(sp.player(), &playback::now(&sp, ours(&sp).as_deref())?)
        }
        Cmd::Playback(PlaybackCmd::Pause { all: true }) => json_everywhere(room, pause_all::Which::Pause)?,
        Cmd::Playback(PlaybackCmd::Resume { all: true }) => json_everywhere(room, pause_all::Which::Resume)?,
        Cmd::Playback(PlaybackCmd::Pause { .. }) => json::ok(&act(room, Action::Pause)?),
        Cmd::Playback(PlaybackCmd::Resume { .. }) => json::ok(&act(room, Action::Resume)?),
        Cmd::Playback(PlaybackCmd::Next) => json::ok(&act(room, Action::Next)?),
        Cmd::Playback(PlaybackCmd::Previous) => json::ok(&act(room, Action::Previous)?),
        Cmd::Playback(PlaybackCmd::Shuffle { value }) => json::playmode(&playmode_cmd(room, Mode3::Shuffle, value.as_deref())?),
        Cmd::Playback(PlaybackCmd::Repeat { value }) => json::playmode(&playmode_cmd(room, Mode3::Repeat, value.as_deref())?),
        Cmd::Playback(PlaybackCmd::Crossfade { value }) => json::playmode(&playmode_cmd(room, Mode3::Crossfade, value.as_deref())?),
        Cmd::Playback(PlaybackCmd::Seek { time }) => json::ok(&act(room, Action::Seek(seek_time(&time)?))?),

        Cmd::Playback(PlaybackCmd::Group { rooms: named, here, all, anyway }) => match gather_cmd::group_plan(named, here, all, anyway)? {
            gather_cmd::GroupPlan::Join(other_room) => {
                let sp = speaker(room)?;
                let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address)
                    .map_err(|_| msg!("cli-cant-see-rooms"))?;
                json::ok(&grouping::group(&sp, &rooms, &other_room)?)
            }
            gather_cmd::GroupPlan::Gather(plan) => gather_cmd::json_gathered(room, &plan)?,
        },
        Cmd::Playback(PlaybackCmd::Ungroup { all: true }) => gather_cmd::json_dissolved(room)?,
        Cmd::Playback(PlaybackCmd::Ungroup { all: false }) => json::ok(&grouping::ungroup(&speaker(room)?)?),
        Cmd::Playback(PlaybackCmd::Move { to_room, anyway }) => json::ok(&move_music_to(room, &to_room, anyway, true)?),
        Cmd::Playback(PlaybackCmd::Fade { way, time, to }) => json::ok(&fade_cmd(room, way, &time, to, &store, true)?),
        Cmd::Playback(PlaybackCmd::Ceiling { level }) => match level.as_deref().map(str::trim) {
            Some(w) if w.eq_ignore_ascii_case("watch") => return Err(msg!("cli-json-not-that").into()),
            Some(raw) => json::ok(&ceiling::set(&speaker(room)?, &store, crate::domain::ceiling::parse(raw)?, ceiling::Via::Terminal)?),
            None => json::ceilings(&ceiling::all(&store)?),
        },
        Cmd::Playback(PlaybackCmd::Sleep { time, fade: Some(fade) }) => json::ok(&sleep_fading(room, time.as_deref(), &fade, &store, true)?),
        Cmd::Playback(PlaybackCmd::Sleep { time, fade: None }) => {
            let sp = speaker(room)?;
            match time {
                Some(t) => json::ok(&sleep::set(&sp, crate::domain::sleep::parse(&t)?)?),
                None => json::sleep(sleep::remaining(&sp)?),
            }
        }

        Cmd::More(MoreCmd::History { cmd, words, limit }) => match cmd.unwrap_or(HistoryCmd::Show { words, limit }) {
            HistoryCmd::Show { words, limit } => json::history(&crate::app::history::find(&store, &words.join(" "), limit)?),
            HistoryCmd::On => json::ok(&crate::app::history::switch(&store, true)?),
            HistoryCmd::Off => json::ok(&crate::app::history::switch(&store, false)?),
            HistoryCmd::Clear => json::ok(&crate::app::history::clear(&store)?),
            HistoryCmd::Export { file } => json::ok(&history_export(&store, &file)?),
            // refused by not_for_json before this runs
            HistoryCmd::Record => return Err(msg!("cli-json-not-that").into()),
        },
        Cmd::More(MoreCmd::Scene { cmd }) => match cmd.unwrap_or(SceneCmd::List) {
            SceneCmd::Save { name, profile, sound, favourite } => json::ok(&scene_save(room, &store, &name, &crate::app::scene::Keep { profile, sound, favourite })?),
            SceneCmd::List => json::scenes(&crate::app::scene::list(&store)?),
            SceneCmd::Show { name } => json::scenes(&[crate::app::scene::get(&store, &name)?]),
            SceneCmd::Run { name, dry_run, anyway, yes } => match scene_run(room, &store, &name, dry_run, anyway, yes)? {
                crate::app::scene::Outcome::Plan(text) => json::ok(&text),
                crate::app::scene::Outcome::Ran(report) => {
                    let line = json::scene_run(&report);
                    if !report.ok() {
                        return Err(Box::new(json::Structured(line)));
                    }
                    line
                }
            },
            SceneCmd::Remove { name, yes } => json::ok(&remove_scene_from(&store, &name, yes, true, false, &mut std::io::empty())?),
        },
        Cmd::More(MoreCmd::Auto { cmd }) => match cmd {
            Some(AutoCmd::Add { rule }) => json::ok(&auto::add(&store, &rule.iter().map(String::as_str).collect::<Vec<_>>())?),
            Some(AutoCmd::Remove { number }) => json::ok(&auto::remove(&store, &number)?),
            Some(AutoCmd::On) => json::ok(&auto::set_switch(&store, true)?),
            Some(AutoCmd::Off) => json::ok(&auto::set_switch(&store, false)?),
            Some(AutoCmd::List) => {
                let file = store.load_auto()?;
                let caps = list_caps(room, &store);
                json::auto_rules(&file, caps.as_ref())
            }
            None => return Err(msg!("cli-json-not-auto").into()),
        },
        Cmd::More(MoreCmd::Alarm { action }) => {
            let sp = speaker(room)?;
            match action.unwrap_or(AlarmCmd::List) {
                AlarmCmd::List => json::alarms(&alarms::list_with(&sp, &store, sp.player())?, sp.player()),
                AlarmCmd::Add { time, days, volume, play, soft, with } => json::ok(&alarm_add(&sp, &time, &days, &volume, play.as_deref(), soft.as_deref(), &with)?),
                AlarmCmd::Edit { id, time, days, volume, play, chime, length, soft, no_soft, with, no_with, in_room } => json::ok(&alarm_edit(&sp, &id, time.as_deref(), days.as_deref(), volume.as_deref(), play.as_deref(), chime, length.as_deref(), soft.as_deref(), no_soft, &with, no_with, in_room.as_deref())?),
                AlarmCmd::Snooze { length } => json::ok(&alarm_snooze(&sp, length.as_deref())?),
                AlarmCmd::On { id } => json::ok(&alarms::set_enabled_under(&sp, &store, sp.player(), &id, true)?),
                AlarmCmd::Off { id } => json::ok(&alarms::set_enabled_under(&sp, &store, sp.player(), &id, false)?),
                AlarmCmd::Remove { id } => json::ok(&crate::app::soft::remove(&sp, &store, sp.player(), &id)?),
                AlarmCmd::Soft => unreachable!("handled before the speaker is asked for"),
            }
        }

        Cmd::More(MoreCmd::Queue { action }) => match queue_plan(action.unwrap_or(QueueCmd::List))? {
            QueuePlan::List => json::queue(&queue_edit::read(&queue_target(room)?.0)?),
            plan => json_queue(room, plan)?,
        },
        Cmd::More(MoreCmd::Library { server: None, .. }) => {
            let (src, _) = library_sources(room);
            let list = library_servers(&src)?;
            json::music_servers(&list, src.note().as_deref())
        }
        Cmd::More(MoreCmd::Library { server: Some(q), path, id, play, add, yes, .. }) if play || add => json_library_put(room, &q, path.as_deref(), id.as_deref(), play, yes)?,
        Cmd::More(MoreCmd::Library { server: Some(q), path, id, search, .. }) => {
            let (src, _) = library_sources(room);
            let list = library_servers(&src)?;
            let server = music::pick_server(&list, &q)?;
            let ms = src.open(server);
            let view = match &search {
                Some(words) => music::look_for(&*ms, path.as_deref(), id.as_deref(), words)?,
                None => music::look(&*ms, path.as_deref(), id.as_deref())?,
            };
            json::music_listing(server, &view, search.as_deref())
        }
        Cmd::More(MoreCmd::Play { favourite: Some(q), yes, add, next, .. }) => json_play_library(room, true, &q, yes, queue_place(add, next))?,
        Cmd::More(MoreCmd::Play { playlist: Some(q), yes, add, next, .. }) => json_play_library(room, false, &q, yes, queue_place(add, next))?,
        Cmd::More(MoreCmd::Play { file, timing, shuffle, queue, add, yes, next, .. }) => {
            if next {
                return Err(next_needs_a_favourite().into());
            }
            let file = file.ok_or_else(|| msg!("cli-say-what-to-play"))?;
            // not_for_json refused everything but a web link before this runs
            if !link::looks_like_link(&file.to_string_lossy()) {
                return Err(msg!("cli-json-not-that").into());
            }
            play_web(room, &file.to_string_lossy(), &link_flags(queue, add, shuffle, timing, yes))?.json(&[])
        }
        Cmd::More(MoreCmd::Say { text, all, volume, anyway }) => {
            let words = text.join(" ");
            if words.trim().is_empty() {
                return Err(msg!("cli-say-what", command = "sonostune say dinner is ready").into());
            }
            json_announced(room, all, volume, Heard::Words(words), anyway)?
        }
        Cmd::More(MoreCmd::Announce { file, all, volume, anyway }) => json_announced(room, all, volume, Heard::File(file), anyway)?,
        Cmd::More(MoreCmd::Version { check: false }) => json::version(env!("CARGO_PKG_VERSION"), None),
        Cmd::More(MoreCmd::Version { check: true }) => json::version(env!("CARGO_PKG_VERSION"), Some(&crate::app::version::check(&crate::adapters::releases::GithubReleases, env!("CARGO_PKG_VERSION"))?)),
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::Send { file, number, yes } }) => send_cmd(room, file, number, yes, true)?.json,
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::Remove { yes } }) => remove_cmd(room, yes, true)?.json,
        Cmd::More(MoreCmd::Tuning { action: TuningCmd::List }) => list_cmd(room, &store, &store.remembered_house())?.json,
        Cmd::More(MoreCmd::Favourites) => json::favourites(&favourites::favourites(&speaker(room)?)?),
        Cmd::More(MoreCmd::Playlists { which: None, .. }) => json::playlists(&favourites::playlists(&speaker(room)?)?),
        Cmd::More(MoreCmd::Playlists { which: Some(q), delete: true, yes }) => json_delete_playlist_on(&speaker(room)?, &q, yes)?,
        Cmd::More(MoreCmd::Playlists { which: Some(q), delete: false, .. }) => {
            let (number, inside) = look_inside(&speaker(room)?, &q)?;
            json::inside(number, &inside)
        }

        // refused by not_for_json before this runs. Named one by one, so a new command has to be put on one side or the other to compile.
        Cmd::Room(RoomCmd::Events { .. }) | Cmd::Room(RoomCmd::Watch { .. }) | Cmd::Room(RoomCmd::Paths) | Cmd::More(MoreCmd::Serve { .. }) | Cmd::More(MoreCmd::Tuning { .. }) | Cmd::Playback(PlaybackCmd::Recover { .. }) | Cmd::More(MoreCmd::Window) | Cmd::More(MoreCmd::Service { .. }) | Cmd::More(MoreCmd::Completions { .. }) | Cmd::More(MoreCmd::Complete { .. }) => return Err(msg!("cli-json-not-that").into()),
        #[cfg(feature = "tray")]
        Cmd::More(MoreCmd::Tray { .. }) => return Err(msg!("cli-json-not-that").into()),
        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Measure { .. }) | Cmd::Measure(MeasureCmd::SubHelper { .. }) => return Err(msg!("cli-json-not-that").into()),
        #[cfg(feature = "spectrum")]
        Cmd::More(MoreCmd::Spectrum { .. }) => return Err(msg!("cli-json-not-that").into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a run of `--json` does when a panic comes up halfway, in a process of its own (the panic hook is global). The test
    /// binary starts itself with `SONOSTUNE_JSON_CHILD` set to a scenario, and only then does the child test do anything.
    const CHILD: &str = "SONOSTUNE_JSON_CHILD";

    struct PutBack;
    impl Drop for PutBack {
        fn drop(&mut self) {
            eprintln!("PUT-BACK-RAN");
        }
    }

    #[test]
    fn child_of_the_panic_tests() {
        let Ok(scenario) = std::env::var(CHILD) else { return };
        json_panic_hook();
        end_with(caught(|| {
            let _back = PutBack;
            match scenario.as_str() {
                "panic" => panic!("a made-up bug"),
                // a use case that catches the panic itself and answers
                "caught" => {
                    let _ = std::panic::catch_unwind(|| panic!("a made-up bug that is handled"));
                    Ok(json::ok("done"))
                }
                // a worker that dies, and the command still answers
                "worker" => {
                    let _ = std::thread::spawn(|| panic!("a made-up bug in a worker")).join();
                    Ok(json::ok("done"))
                }
                // a worker that dies, and the answer depends on it
                "worker-needed" => {
                    std::thread::spawn(|| panic!("a made-up bug in a worker")).join().expect("the worker answered");
                    Ok(json::ok("done"))
                }
                other => panic!("no scenario {other}"),
            }
        }));
    }

    struct Ran {
        code: Option<i32>,
        json_lines: Vec<String>,
        stderr: String,
        stdout: String,
    }

    fn run_child(scenario: &str) -> Ran {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "ui::cli::json_mode::tests::child_of_the_panic_tests", "--nocapture", "--test-threads=1"])
            .env(CHILD, scenario)
            .env("SONOSTUNE_LANGUAGE", "en")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        // the test harness writes its own words in front of the line on the same row
        let json_lines = stdout.lines().filter_map(|l| l.find('{').map(|at| l[at..].to_string())).collect();
        Ran { code: out.status.code(), json_lines, stderr: String::from_utf8_lossy(&out.stderr).to_string(), stdout }
    }

    #[test]
    fn a_panic_halfway_puts_things_back_and_ends_with_one_bug_object() {
        let ran = run_child("panic");
        assert!(ran.stderr.contains("PUT-BACK-RAN"), "the clean-up did not run: {}", ran.stderr);
        assert_eq!(ran.code, Some(1), "{}", ran.stdout);
        assert_eq!(ran.json_lines.len(), 1, "{}", ran.stdout);
        let v: serde_json::Value = serde_json::from_str(&ran.json_lines[0]).unwrap();
        assert_eq!(v["error"]["code"].as_str(), Some("bug"), "{}", ran.json_lines[0]);
        // no Rust message or backtrace for a script
        assert!(!ran.stderr.contains("a made-up bug") && !ran.stderr.contains("panicked at"), "{}", ran.stderr);
    }

    #[test]
    fn a_panic_a_use_case_caught_itself_gives_one_answer_and_no_bug_object() {
        let ran = run_child("caught");
        assert!(ran.stderr.contains("PUT-BACK-RAN"));
        assert_eq!(ran.code, Some(0), "{}", ran.stdout);
        assert_eq!(ran.json_lines.len(), 1, "{}", ran.stdout);
        assert!(!ran.json_lines[0].contains("\"bug\""), "{}", ran.json_lines[0]);
        assert!(!ran.stderr.contains("panicked at"), "{}", ran.stderr);
    }

    #[test]
    fn a_panic_in_a_worker_thread_ends_the_command_and_a_needed_answer_is_an_error() {
        // the command does not depend on the worker: it answers once, and the process is not ended from the worker
        let ran = run_child("worker");
        assert_eq!((ran.code, ran.json_lines.len()), (Some(0), 1), "{}", ran.stdout);
        assert!(!ran.json_lines[0].contains("\"bug\""));
        // the answer depends on it: the bug object, after the clean-up
        let ran = run_child("worker-needed");
        assert_eq!((ran.code, ran.json_lines.len()), (Some(1), 1), "{}", ran.stdout);
        assert!(ran.json_lines[0].contains("\"bug\"") && ran.stderr.contains("PUT-BACK-RAN"), "{} {}", ran.json_lines[0], ran.stderr);
    }

    #[test]
    fn work_that_does_not_panic_is_handed_on_as_it_is() {
        assert_eq!(caught(|| Ok::<_, String>(1)), Ok(1));
        assert_eq!(caught(|| Err::<i32, _>("x".to_string())), Err("x".to_string()));
    }
}
