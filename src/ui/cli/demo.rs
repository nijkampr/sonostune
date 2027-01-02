//! `sonostune --demo`: the same commands on a made-up speaker. The speaker and the settings live in memory
//! (see `adapters::demo`), so nothing is searched, sent or saved. Only the commands listed here run in the
//! demo; any other one says so, and never falls through to the real speaker.

use super::*;
use crate::adapters::demo::{DemoNetwork, DemoSpeaker, MemoryStore};

/// What the demo is made of: one speaker and one store, shared by every command of the run.
pub(super) struct World {
    pub sp: DemoSpeaker,
    pub store: MemoryStore,
}

impl World {
    pub fn new() -> World {
        let w = World { sp: DemoSpeaker::new(), store: MemoryStore::new() };
        // one scene to try: every run of the demo starts again from this
        let evening = crate::adapters::demo::evening();
        let _ = w.store.save_scenes(&[evening]);
        w
    }
}

/// The answer was a JSON object: say in it that this is the demo.
pub(super) fn mark_json(line: &str) -> String {
    // the version stays first, as in every answer
    match line.strip_prefix("{\"version\":1") {
        Some(rest) => format!("{{\"version\":1,\"demo\":true{rest}"),
        None => line.to_string(),
    }
}

fn not_here() -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(crate::app::ports::SaidNo(msg!("demo-not-here", command = "sonostune --demo status")))
}

/// The setting a command is about, and the value it was given, for the commands that show or change one setting.
fn setting_of(cmd: &Cmd) -> Option<(Setting, Option<String>)> {
    Some(match cmd {
        Cmd::Sound(SoundCmd::Bass { value }) => (Setting::Bass, value.clone()),
        Cmd::Sound(SoundCmd::Treble { value }) => (Setting::Treble, value.clone()),
        Cmd::Sound(SoundCmd::Sub { value }) => (Setting::Sub, value.clone()),
        Cmd::Sound(SoundCmd::Surround { value }) => (Setting::Surround, value.clone()),
        Cmd::Sound(SoundCmd::Height { value }) => (Setting::Height, value.clone()),
        Cmd::Sound(SoundCmd::Surrounds { value }) => (Setting::SurroundsOn, value.clone()),
        Cmd::Sound(SoundCmd::MusicMode { value }) => (Setting::MusicMode, value.clone()),
        Cmd::Sound(SoundCmd::MusicSurround { value }) => (Setting::MusicSurround, value.clone()),
        Cmd::Sound(SoundCmd::Delay { value }) => (Setting::AudioDelay, value.clone()),
        Cmd::Sound(SoundCmd::Crossover { value }) => (Setting::Crossover, value.clone()),
        Cmd::Sound(SoundCmd::LeftRear { value }) => (Setting::LeftRearDistance, value.clone()),
        Cmd::Sound(SoundCmd::RightRear { value }) => (Setting::RightRearDistance, value.clone()),
        Cmd::Sound(SoundCmd::Loudness { value }) => (Setting::Loudness, value.clone()),
        Cmd::Sound(SoundCmd::Night { value }) => (Setting::Night, value.clone()),
        Cmd::Sound(SoundCmd::Speech { value }) => (Setting::Speech, value.clone()),
        Cmd::Sound(SoundCmd::Light { value }) => (Setting::Light, value.clone()),
        Cmd::Sound(SoundCmd::Lock { value }) => (Setting::Lock, value.clone()),
        Cmd::Sound(SoundCmd::Trueplay { value }) => (Setting::Trueplay, value.clone()),
        Cmd::Sound(SoundCmd::TvVolume { value }) => (Setting::TvVolume, Some(value.clone())),
        _ => return None,
    })
}

/// A change was made: its sentence, in the way the real command says it.
fn changed(json: bool, said: &str) {
    if json {
        say_line(&mark_json(&json::ok(said)));
    } else {
        println!("{}", msg!("cli-undo-hint", said = said, command = "sonostune undo"));
    }
}

/// A profile in the demo. It can't be held for a while: nobody waits hours for a made-up speaker.
fn profile_now(json: bool, sp: &DemoSpeaker, store: &MemoryStore, name: &str, hold: &Hold) -> R<()> {
    if hold.for_a_while.is_some() {
        return Err(crate::app::ports::SaidNo(msg!("demo-no-hold")).into());
    }
    let done = control::apply_profile_step(sp, store, name)?;
    if json {
        changed(json, &done.said);
    } else {
        println!("{}", super::settings_cmd::profile_line(&done));
    }
    Ok(())
}

/// Run one command in the demo. A text run prints as the real commands do; a JSON run prints one line.
pub(super) fn run(cmd: Cmd, json: bool, w: &World) -> R<()> {
    let (sp, store) = (&w.sp, &w.store);
    let paint = Paint::stdout();
    if let Some((s, value)) = setting_of(&cmd) {
        let Some(raw) = value else {
            let st = sp.read()?;
            if json {
                say_line(&mark_json(&json::setting(s, &st)));
            } else {
                println!("{}", get_line(&st, s));
            }
            return Ok(());
        };
        let said = control::change(sp, store, s, s.parse(&raw)?, true)?;
        changed(json, &said);
        return Ok(());
    }
    match cmd {
        Cmd::Room(RoomCmd::Status { why }) => {
            let st = sp.read()?;
            if json {
                say_line(&mark_json(&json::status(sp.player(), &st)));
            } else {
                show_status(sp.player(), &st, &paint);
                if why {
                    println!();
                    for line in crate::app::atmos::lines(&st) {
                        println!("  {line}");
                    }
                }
            }
        }
        Cmd::Room(RoomCmd::Rooms) => {
            let found = DemoNetwork.find()?;
            let (listed, _) = rooms::list(store, found);
            if json {
                say_line(&mark_json(&json::rooms(&listed, Some(sp.player().uuid.as_str()), &[])));
            } else {
                let p = sp.player();
                println!("  {}  {}  ({})", p.room, paint.dim(&p.address), msg!("cli-room-in-use"));
            }
        }
        Cmd::Room(RoomCmd::Use { .. }) => {
            let p = sp.player();
            let said = msg!("cli-now-controls", room = p.room.as_str(), address = p.address.as_str());
            if json {
                say_line(&mark_json(&json::ok(&said)));
            } else {
                println!("{said}");
            }
        }
        Cmd::Sound(SoundCmd::Volume { value, room_only, level_all }) => {
            let Some(raw) = value else {
                let st = sp.read()?;
                if json {
                    say_line(&mark_json(&json::setting(Setting::Volume, &st)));
                } else {
                    println!("{}", get_line(&st, Setting::Volume));
                }
                return Ok(());
            };
            let said = volume::set(sp, store, volume::parse(&raw)?, volume_way(room_only, level_all), true)?;
            changed(json, &said);
        }
        Cmd::Sound(SoundCmd::Mute { room_only }) | Cmd::Sound(SoundCmd::Unmute { room_only }) => {
            let said = crate::app::mute::set(sp, store, matches!(cmd, Cmd::Sound(SoundCmd::Mute { .. })), if room_only { volume::Way::RoomOnly } else { volume::Way::Group })?;
            changed(json, &said);
        }
        Cmd::Sound(SoundCmd::Tv) => {
            let said = control::select_tv(sp)?;
            if json {
                say_line(&mark_json(&json::ok(&said)));
            } else {
                println!("{said}");
            }
        }
        Cmd::Profile(ProfileCmd::Film(h)) => profile_now(json, sp, store, "film", &h)?,
        Cmd::Profile(ProfileCmd::Music(h)) => profile_now(json, sp, store, "music", &h)?,
        Cmd::Profile(ProfileCmd::Late(h)) => profile_now(json, sp, store, "late", &h)?,
        Cmd::Profile(ProfileCmd::Party(h)) => profile_now(json, sp, store, "party", &h)?,
        Cmd::Profile(ProfileCmd::Profile { name, hold }) => profile_now(json, sp, store, &name, &hold)?,
        Cmd::Profile(ProfileCmd::Save { name }) => {
            let said = control::save_profile(sp, store, &name)?;
            if json {
                say_line(&mark_json(&json::ok(&said)));
            } else {
                println!("{said}");
            }
        }
        Cmd::Profile(ProfileCmd::Profiles) => {
            let list = control::profiles(store);
            if json {
                say_line(&mark_json(&json::profiles(&list, &control::changed_built_ins(store))));
            } else {
                let changed = control::changed_built_ins(store);
                for (name, saved) in list {
                    let about = if saved { msg!("cli-profile-saved") } else if changed.contains(&name) { msg!("cli-profile-changed", name = name.as_str()) } else { profile::about(&name).unwrap_or_default() };
                    println!("  {name:14} {}", paint.dim(&about));
                }
                println!("\n  {}", msg!("cli-profiles-hint", apply = "sonostune profile <name>", save = "sonostune save <name>"));
            }
        }
        Cmd::Profile(ProfileCmd::Undo) => {
            let open = |_: Player| -> Box<dyn QueueSpeaker> { Box::new(sp.clone()) };
            let said = crate::app::scene::undo_or_own(sp, &open, store)?;
            if json {
                say_line(&mark_json(&json::ok(&said)));
            } else {
                println!("{said}");
            }
        }
        Cmd::Playback(PlaybackCmd::Now) => {
            let n = playback::now(sp, None)?;
            if json {
                say_line(&mark_json(&json::now(sp.player(), &n)));
            } else {
                println!();
                println!("  {}  {}", paint.bold(&clean_text(&sp.player().room)), paint.dim(&clean_text(&sp.player().address)));
                for (name, val) in now_lines(&n) {
                    println!("  {name:9} {val}");
                }
                println!();
            }
        }
        Cmd::Playback(PlaybackCmd::Pause { all: false }) | Cmd::Playback(PlaybackCmd::Resume { all: false }) | Cmd::Playback(PlaybackCmd::Next) | Cmd::Playback(PlaybackCmd::Previous) | Cmd::Playback(PlaybackCmd::Seek { .. }) => {
            let action = match &cmd {
                Cmd::Playback(PlaybackCmd::Pause { .. }) => Action::Pause,
                Cmd::Playback(PlaybackCmd::Next) => Action::Next,
                Cmd::Playback(PlaybackCmd::Previous) => Action::Previous,
                Cmd::Playback(PlaybackCmd::Seek { time }) => Action::Seek(seek_time(time)?),
                _ => Action::Resume,
            };
            let said = playback::act(sp, None, action)?;
            if json {
                say_line(&mark_json(&json::ok(&said)));
            } else {
                println!("{said}");
            }
        }
        Cmd::Playback(PlaybackCmd::Shuffle { ref value }) | Cmd::Playback(PlaybackCmd::Repeat { ref value }) | Cmd::Playback(PlaybackCmd::Crossfade { ref value }) => {
            let which = match &cmd {
                Cmd::Playback(PlaybackCmd::Shuffle { .. }) => Mode3::Shuffle,
                Cmd::Playback(PlaybackCmd::Repeat { .. }) => Mode3::Repeat,
                _ => Mode3::Crossfade,
            };
            let change = value.as_deref().map(|v| playmode_change(which, Some(v))).transpose()?;
            let done = playmode_on(sp, which, change, &Vec::new, &|_| Box::new(DemoSpeaker::new()))?;
            if json {
                say_line(&mark_json(&json::playmode(&done)));
            } else {
                println!("{}", done.said);
            }
        }
        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Measure { setting, values, .. }) => {
            use crate::domain::Change;
            let change = match setting {
                None => Change::trueplay(),
                Some(key) => Change::parse(Setting::from_key(&key).ok_or_else(|| msg!("control-no-setting", key = key.as_str()))?, values.as_deref())?,
            };
            let curve = crate::app::demo::measure(sp, change)?;
            if json {
                return Err(not_here());
            }
            println!();
            println!("  {}", paint.bold(&msg!("demo-measure-title")));
            print_curve(&curve, &paint);
            println!();
            println!("  {}", msg!("demo-measure-note"));
            println!();
        }
        Cmd::More(MoreCmd::Library { server, path, id, search, play, add, yes }) => {
            let src = WithSpeaker::new(&UpnpServers, Some(crate::adapters::speakerlib::opener(sp.player().clone())), &clean_text(&sp.player().room));
            let put_on = |go: &mut dyn FnMut(&dyn QueueSpeaker, &Lead) -> R<Placed>| -> R<Placed> {
                let lead = crate::app::leader::lead(&DemoNetwork, sp)?;
                go(sp, &lead)
            };
            if json {
                let list = library_servers(&src)?;
                let Some(query) = server else {
                    say_line(&mark_json(&json::music_servers(&list, src.note().as_deref())));
                    return Ok(());
                };
                let server = music::pick_server(&list, &query)?;
                let ms = src.open(server);
                if play || add {
                    // the same work as outside the demo, and never a question
                    let what = library_playable(&*ms, path.as_deref(), id.as_deref())?;
                    let mut before = Vec::new();
                    let placed = library_put(server, &what, if play { Mode::Replace } else { Mode::Add }, yes, &put_on, &mut |note| before.push(note.to_string()), &never_ask)?;
                    say_line(&mark_json(&placed.json(&before)));
                    return Ok(());
                }
                let view = match &search {
                    Some(words) => music::look_for(&*ms, path.as_deref(), id.as_deref(), words)?,
                    None => music::look(&*ms, path.as_deref(), id.as_deref())?,
                };
                say_line(&mark_json(&json::music_listing(server, &view, search.as_deref())));
                return Ok(());
            }
            library_flow(&src, server, path, id, search, play, add, yes, &put_on)?;
        }
        Cmd::More(MoreCmd::Tuning { action }) if matches!(action, TuningCmd::Send { .. } | TuningCmd::Remove { .. } | TuningCmd::List) => {
            // the made-up room holds the tuning in memory; the waits are the real ones, but the made-up speaker answers at once
            let line = crate::adapters::demo::DemoLine::new();
            let done = match action {
                TuningCmd::Send { file, number, yes } => {
                    let source = match (file, number) {
                        (Some(path), None) => crate::app::own_tuning::Source::New(read_tuning(&path)?),
                        (None, Some(n)) => crate::app::own_tuning::Source::Number(n),
                        _ => return Err(not_here()),
                    };
                    send_with(&line, store, source, yes, json, &mut std::io::stdin().lock(), std::io::stdin().is_terminal(), &|| Ok(Arc::new(AtomicBool::new(false))))?
                }
                TuningCmd::Remove { yes } => remove_with(&line, store, yes, json, &mut std::io::stdin().lock(), std::io::stdin().is_terminal(), &|| Ok(Arc::new(AtomicBool::new(false))))?,
                _ => list_cmd(None, store, &[])?,
            };
            if json {
                say_line(&mark_json(&done.json));
            } else {
                println!("{}", done.text);
            }
        }
        Cmd::More(MoreCmd::Scene { cmd }) => {
            use crate::app::scene as sc;
            // the made-up room is its own speaker for every call a scene makes
            let open = |_: Player| -> Box<dyn QueueSpeaker> { Box::new(sp.clone()) };
            let say = |text: String, line: String| {
                if json {
                    say_line(&mark_json(&line));
                } else {
                    println!("{text}");
                }
            };
            match cmd.unwrap_or(SceneCmd::List) {
                SceneCmd::Save { name, profile, sound, favourite } => {
                    let text = sc::save(sp, &open, store, &name, &sc::Keep { profile, sound, favourite })?;
                    say(text.clone(), json::ok(&text));
                }
                SceneCmd::List => say(scene_list(store)?, json::scenes(&sc::list(store)?)),
                SceneCmd::Show { name } => say(sc::show(store, &name)?, json::scenes(&[sc::get(store, &name)?])),
                SceneCmd::Run { name, dry_run, anyway, yes } => {
                    if dry_run {
                        let text = sc::plan(sp, &open, store, &name, anyway)?.text();
                        say(text.clone(), json::ok(&text));
                    } else {
                        let mut report = sc::run_named(sp, &open, store, &name, anyway, yes)?;
                        // every run of the demo starts again from the made-up room: a later `undo` has nothing to take back, so none is offered
                        report.undo_command = None;
                        if json {
                            let line = json::scene_run(&report);
                            if !report.ok() {
                                return Err(Box::new(json::Structured(line)));
                            }
                            say_line(&mark_json(&line));
                        } else {
                            println!("{}", sc::finish(&report)?);
                            println!("{}", msg!("demo-scene-no-undo", command = "sonostune undo"));
                        }
                    }
                }
                SceneCmd::Remove { name, yes } => {
                    let text = remove_scene_from(store, &name, yes, json, std::io::stdin().is_terminal(), &mut std::io::stdin().lock())?;
                    say(text.clone(), json::ok(&text));
                }
            }
        }
        _ => return Err(not_here()),
    }
    Ok(())
}

/// `sonostune --demo ...`: the whole run, as `main` runs the real one.
pub(super) fn main(cmd: Option<Cmd>, json: bool, room_given: bool) {
    let w = World::new();
    let result = match cmd {
        // the same answer as outside the demo, with its advice
        None if json => Err(Box::<dyn std::error::Error + Send + Sync>::from(json::Structured(json::error(Code::Usage, &msg!("cli-json-needs-command"), &msg!("cli-json-needs-command-advice", command = "sonostune --demo --json status"))))),
        // in the demo too, a send or a removal only needs --yes
        Some(cmd @ Cmd::More(MoreCmd::Tuning { .. })) if json && needs_only_yes(&cmd) => Err(Box::<dyn std::error::Error + Send + Sync>::from(json::Structured(json::not_for_json_without_yes(not_for_json(&cmd).unwrap_or_default())))),
        // the same answer as outside the demo: a command with no JSON answer is refused on principle
        Some(cmd) if json && not_for_json(&cmd).is_some() => Err(Coded::boxed(Code::NotForJson, msg!("demo-not-here", command = "sonostune --demo status"))),
        None | Some(Cmd::More(MoreCmd::Window)) => return open_window_demo(),
        // the icon of a made-up speaker: nothing is searched, sent or saved
        #[cfg(feature = "tray")]
        Some(Cmd::More(MoreCmd::Tray { cmd: None, .. })) if !json => {
            println!("{}", msg!("demo-banner"));
            crate::ui::tray::run(true, false)
        }
        Some(cmd) => {
            if !json {
                println!("{}", msg!("demo-banner"));
                if room_given {
                    println!("{}", msg!("demo-room-ignored"));
                }
            }
            run(cmd, json, &w)
        }
    };
    if let Err(e) = result {
        if json {
            let line = match e.downcast_ref::<json::Structured>() {
                Some(s) => s.0.clone(),
                None => json::error_of(&*e, &e.to_string()),
            };
            say_line(&mark_json(&line));
        } else {
            eprintln!("{}", failure_lines(&*e));
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_answers_say_they_are_the_demo() {
        assert_eq!(mark_json("{\"version\":1,\"ok\":true}"), "{\"version\":1,\"demo\":true,\"ok\":true}");
        assert_eq!(mark_json("{\"version\":1}"), "{\"version\":1,\"demo\":true}");
        // not one of our answers: left as it is
        assert_eq!(mark_json("[1]"), "[1]");
    }

    #[test]
    fn a_scene_runs_and_is_taken_back_in_the_demo() {
        use crate::app::scene;
        let w = World::new();
        let open = |_: Player| -> Box<dyn QueueSpeaker> { Box::new(w.sp.clone()) };
        assert_eq!(scene::names_of(&w.store), ["Evening"]);
        let before = w.sp.read().unwrap();
        let plan = scene::plan(&w.sp, &open, &w.store, "evening", false).unwrap();
        assert!(plan.text().contains("20"), "{}", plan.text());
        let report = scene::run_named(&w.sp, &open, &w.store, "evening", false, false).unwrap();
        assert!(report.ok(), "{}", report.text());
        assert_eq!(w.sp.read().unwrap().volume, 20);
        scene::undo(&w.sp, &open, &w.store).unwrap();
        let after = w.sp.read().unwrap();
        assert_eq!((after.volume, after.sub, after.bass), (before.volume, before.sub, before.bass));
        scene::save(&w.sp, &open, &w.store, "Mine", &scene::Keep::default()).unwrap();
        scene::remove(&w.store, "Mine").unwrap();
    }
}
