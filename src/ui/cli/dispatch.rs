//! Runs a parsed command: one arm per command, each calling a use case and printing the answer.

use super::*;
use crate::domain::shell;

pub(super) fn run(cmd: Cmd, room: Option<&str>) -> R<()> {
    let store = FileStore::open();
    // a job that waits for the background service to let go of a room says so
    crate::app::service::print_when_asking();
    let paint = Paint::stdout();
    match cmd {
        Cmd::Room(RoomCmd::Rooms) => {
            let found = UpnpNetwork.find()?;
            if found.is_empty() {
                return Err(not_found());
            }
            let last = store.remembered().map(|p| p.uuid);
            let (listed, warning) = rooms::list(&store, found);
            let unreadable = warning.is_some();
            if let Some(w) = warning {
                eprintln!("{w}");
            }
            let width = listed.iter().map(|l| l.player.room.chars().count()).max().unwrap_or(4).max(4);
            let batteries = rooms::batteries(&listed, &|p| Box::new(UpnpSpeaker::new(p)));
            for (i, l) in listed.iter().enumerate() {
                let p = &l.player;
                let marks: Vec<String> = [(l.pinned, msg!("cli-room-pinned")), (last.as_deref() == Some(p.uuid.as_str()), msg!("cli-room-in-use"))].into_iter().filter(|(on, _)| *on).map(|(_, w)| w).collect();
                let mark = if marks.is_empty() { String::new() } else { format!("  ({})", list_comma(&marks)) };
                let battery = batteries.get(i).and_then(|b| b.words()).map(|w| format!("  {}", paint.dim(&msg!("cli-room-battery", words = w.as_str())))).unwrap_or_default();
                println!("  {:width$}  {}{}{}", p.room, paint.dim(&p.address), mark, battery);
            }
            if listed.len() > 1 && last.is_none() {
                println!("\n  {}", rooms_pick(&listed[0].player.room));
            }
            if listed.len() > 1 && !unreadable && !listed.iter().any(|l| l.pinned) {
                println!("  {}", rooms_pin(&listed[0].player.room));
            }
        }
        Cmd::Room(RoomCmd::Pin { room }) => println!("{}", rooms::pin(&store, &found_rooms()?, &room)?),
        Cmd::Room(RoomCmd::Unpin { room }) => println!("{}", rooms::unpin(&store, &room)?),
        Cmd::Room(RoomCmd::Use { room }) => match connect(&UpnpNetwork, &store, Some(&room))? {
            Connected::Ready(p) => println!("{}", msg!("cli-now-controls", room = p.room.as_str(), address = p.address.as_str())),
            Connected::Pick(list) => return Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
        },
        Cmd::Room(RoomCmd::Check { watch: true, interval, .. }) => check_watch(interval)?,
        Cmd::Room(RoomCmd::Check { nerds: true, .. }) => {
            // a refusal comes before the line that says the look has started
            crate::adapters::demo::refuse()?;
            eprintln!("{}", msg!("cli-nerds-working", seconds = (crate::domain::nerds::WINDOW.as_secs() as i64)));
            println!("{}", run_nerds(room)?.text());
        }
        Cmd::Room(RoomCmd::Check { backup, .. }) => {
            // a backup that cannot be used stops the check before it starts
            let opened = open_backup(backup.as_deref())?;
            // on stderr, so `sonostune check > report.txt` holds only the report
            eprintln!("{}", msg!("cli-check-working"));
            println!("{}", run_check(&opened)?.text());
        }
        Cmd::Room(RoomCmd::Paths) => {
            match (store.dir(), store.curves_dir(), store.tuning_dir()) {
                (Some(dir), Some(curves), Some(tuning)) => {
                    println!("  {}", msg!("cli-paths-settings", path = dir.display().to_string()));
                    println!("  {}", msg!("cli-paths-profiles", path = dir.join("profiles").display().to_string()));
                    println!("  {}", msg!("cli-paths-measurements", path = curves.display().to_string()));
                    println!("  {}", msg!("cli-paths-tuning", path = tuning.display().to_string()));
                    println!("\n  {}", msg!("cli-paths-footer"));
                }
                _ => println!("  {}", msg!("cli-paths-none", variable = "SONOSTUNE_CONFIG")),
            }
        }
        Cmd::Room(RoomCmd::Status { why }) => {
            let sp = speaker(room)?;
            let st = sp.read()?;
            show_status(sp.player(), &st, &paint);
            if why {
                println!();
                for line in crate::app::atmos::lines(&st) {
                    println!("  {line}");
                }
            }
        }
        Cmd::Room(RoomCmd::Watch { interval }) => {
            let sp = speaker(room)?;
            println!("{}", msg!("cli-watch-start", room = sp.player().room.as_str()));
            let t0 = Instant::now();
            control::watch(&sp, Duration::from_secs(interval.max(1)), |f| {
                let s = t0.elapsed().as_secs();
                println!("  {}", msg!("cli-watch-line", time = format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), format = f.name()));
            })?;
        }

        Cmd::Room(RoomCmd::Events { initial }) => events_cmd(room, false, initial)?,

        Cmd::Sound(SoundCmd::Volume { value, room_only, level_all }) => volume_cmd(room, &store, value, volume_way(room_only, level_all))?,
        Cmd::Sound(SoundCmd::Mute { room_only }) => println!("{}", mute_cmd(room, &store, true, room_only)?),
        Cmd::Sound(SoundCmd::Unmute { room_only }) => println!("{}", mute_cmd(room, &store, false, room_only)?),
        Cmd::Sound(SoundCmd::Bass { value }) => setting(room, &store, Setting::Bass, value)?,
        Cmd::Sound(SoundCmd::Treble { value }) => setting(room, &store, Setting::Treble, value)?,
        Cmd::Sound(SoundCmd::Sub { value }) => setting(room, &store, Setting::Sub, value)?,
        Cmd::Sound(SoundCmd::Surround { value }) => setting(room, &store, Setting::Surround, value)?,
        Cmd::Sound(SoundCmd::Height { value }) => setting(room, &store, Setting::Height, value)?,
        Cmd::Sound(SoundCmd::Surrounds { value }) => setting(room, &store, Setting::SurroundsOn, value)?,
        Cmd::Sound(SoundCmd::MusicMode { value }) => setting(room, &store, Setting::MusicMode, value)?,
        Cmd::Sound(SoundCmd::MusicSurround { value }) => setting(room, &store, Setting::MusicSurround, value)?,
        Cmd::Sound(SoundCmd::Delay { value }) => setting(room, &store, Setting::AudioDelay, value)?,
        Cmd::Sound(SoundCmd::Crossover { value }) => setting(room, &store, Setting::Crossover, value)?,
        Cmd::Sound(SoundCmd::LeftRear { value }) => setting(room, &store, Setting::LeftRearDistance, value)?,
        Cmd::Sound(SoundCmd::RightRear { value }) => setting(room, &store, Setting::RightRearDistance, value)?,
        Cmd::Sound(SoundCmd::Loudness { value }) => setting(room, &store, Setting::Loudness, value)?,
        Cmd::Sound(SoundCmd::Night { value }) => setting(room, &store, Setting::Night, value)?,
        Cmd::Sound(SoundCmd::Speech { value }) => setting(room, &store, Setting::Speech, value)?,
        Cmd::Sound(SoundCmd::Light { value }) => setting(room, &store, Setting::Light, value)?,
        Cmd::Sound(SoundCmd::Lock { value }) => setting(room, &store, Setting::Lock, value)?,
        Cmd::Sound(SoundCmd::Trueplay { value }) => setting(room, &store, Setting::Trueplay, value)?,
        Cmd::Sound(SoundCmd::TvVolume { value }) => setting(room, &store, Setting::TvVolume, Some(value))?,
        Cmd::Sound(SoundCmd::Tv) => println!("{}", control::select_tv(&speaker(room)?)?),
        Cmd::Sound(SoundCmd::LineIn { from, anyway }) => println!("{}", select_line_in(room, from.as_deref(), anyway, false)?),

        Cmd::Profile(ProfileCmd::Film(hold)) => apply_or_hold(room, &store, "film", &hold)?,
        Cmd::Profile(ProfileCmd::Music(hold)) => apply_or_hold(room, &store, "music", &hold)?,
        Cmd::Profile(ProfileCmd::Late(hold)) => apply_or_hold(room, &store, "late", &hold)?,
        Cmd::Profile(ProfileCmd::Party(hold)) => apply_or_hold(room, &store, "party", &hold)?,
        Cmd::Profile(ProfileCmd::Profile { name, hold }) => apply_or_hold(room, &store, &name, &hold)?,
        Cmd::Profile(ProfileCmd::Save { name }) => println!("{}", control::save_profile(&speaker(room)?, &store, &name)?),
        Cmd::Profile(ProfileCmd::Remove { name, yes }) => println!("{}", remove_profile_cmd(&store, &name, yes, false)?),
        Cmd::Profile(ProfileCmd::Profiles) => {
            let changed = control::changed_built_ins(&store);
            for (name, saved) in control::profiles(&store) {
                let about = if saved { msg!("cli-profile-saved") } else if changed.contains(&name) { msg!("cli-profile-changed", name = name.as_str()) } else { profile::about(&name).unwrap_or_default() };
                println!("  {name:14} {}", paint.dim(&about));
            }
            println!("\n  {}", msg!("cli-profiles-hint", apply = "sonostune profile <name>", save = "sonostune save <name>"));
        }
        Cmd::Profile(ProfileCmd::Export { name, qr: false }) => println!("{}", share::export(&store, &name)?),
        Cmd::Profile(ProfileCmd::Export { name, qr: true }) => {
            let text = share::export(&store, &name)?;
            let code = crate::domain::qr::Code::of(&share::link(&text));
            print!("{}", export_qr_text(&text, &code, &name, &paint))
        }
        Cmd::Profile(ProfileCmd::Import { text, name }) => println!("{}", share::import_with(&store, &text, name.as_deref(), || import_room(room))?),
        Cmd::Profile(ProfileCmd::Undo) => println!("{}", undo_cmd(room, &store)?),
        Cmd::Profile(ProfileCmd::Blind { setting, values, rounds, keep }) => {
            blind_cmd(room, &store, &setting, &values, rounds, keep, false)?;
        }
        Cmd::Profile(ProfileCmd::Backup { file }) => println!("{}", back_up(room, file)?),
        Cmd::Profile(ProfileCmd::Restore { file, yes }) => println!("{}", restore(room, file, yes, false)?),

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Measure { volume, secs, pairs, force, ungroup, anyway, yes, mic_test, show, picture, setting, values, seat }) => {
            measure_cmd(room, &store, &paint, volume, secs, pairs, force, ungroup, anyway, yes, mic_test, show, picture, setting, values, seat)?
        }

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::SubHelper { volume, secs, pairs, range, step, force, ungroup, anyway, yes, apply }) => {
            sub_helper_cmd(room, &store, volume, secs, pairs, range, step, force, ungroup, anyway, yes, apply)?
        }

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Seats { room_only }) => print!("{}", seats_text(&store, room_only, &paint)?),

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Compare { before, after, room_only, explain }) => {
            let files = compare_files(before, after)?;
            print!("{}", compare_text(&store, files, room_only, explain, &paint)?);
        }

        #[cfg(feature = "measure")]
        Cmd::Measure(MeasureCmd::Suggest { try_it }) => print!("{}", suggest_text(&crate::app::suggest::run(&speaker(room)?, &store, try_it)?, &paint)),

        Cmd::Playback(PlaybackCmd::Now) => {
            let sp = speaker(room)?;
            let rooms = || UpnpNetwork.find().unwrap_or_default();
            let (n, leader) = playback::now_with_leader(&sp, &ours, &rooms, &open)?;
            println!();
            println!("  {}  {}", paint.bold(&clean_text(&sp.player().room)), paint.dim(&clean_text(&sp.player().address)));
            if let Some(leader) = leader {
                println!("  {}", msg!("cli-plays-with", leader = leader.as_str()));
            }
            for (name, val) in now_lines(&n) {
                println!("  {name:9} {val}");
            }
            println!();
        }
        Cmd::Playback(PlaybackCmd::Pause { all: true }) => {
            let report = everywhere(room, pause_all::Which::Pause)?;
            println!("{}", report.text());
            report_ok(&report)?
        }
        Cmd::Playback(PlaybackCmd::Resume { all: true }) => {
            let report = everywhere(room, pause_all::Which::Resume)?;
            println!("{}", report.text());
            report_ok(&report)?
        }
        Cmd::Playback(PlaybackCmd::Pause { .. }) => do_action(room, Action::Pause)?,
        Cmd::Playback(PlaybackCmd::Resume { .. }) => do_action(room, Action::Resume)?,
        Cmd::Playback(PlaybackCmd::Next) => do_action(room, Action::Next)?,
        Cmd::Playback(PlaybackCmd::Previous) => do_action(room, Action::Previous)?,
        Cmd::Playback(PlaybackCmd::Shuffle { value }) => println!("{}", playmode_cmd(room, Mode3::Shuffle, value.as_deref())?.said),
        Cmd::Playback(PlaybackCmd::Repeat { value }) => println!("{}", playmode_cmd(room, Mode3::Repeat, value.as_deref())?.said),
        Cmd::Playback(PlaybackCmd::Crossfade { value }) => println!("{}", playmode_cmd(room, Mode3::Crossfade, value.as_deref())?.said),
        Cmd::Playback(PlaybackCmd::Seek { time }) => {
            do_action(room, Action::Seek(seek_time(&time)?))?
        }

        Cmd::Playback(PlaybackCmd::Group { rooms: named, here, all, anyway }) => match gather_cmd::group_plan(named, here, all, anyway)? {
            gather_cmd::GroupPlan::Join(other_room) => {
                let sp = speaker(room)?;
                let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address)
                    .map_err(|_| msg!("cli-cant-see-rooms"))?;
                println!("{}", grouping::group(&sp, &rooms, &other_room)?);
            }
            gather_cmd::GroupPlan::Gather(plan) => {
                let report = gather_cmd::gather_rooms(room, &plan)?;
                println!("{}", report.text());
                gather_cmd::gathered_ok(&report)?
            }
        },
        Cmd::Playback(PlaybackCmd::Ungroup { all: true }) => {
            let report = gather_cmd::dissolve_group(room)?;
            println!("{}", report.text());
            gather_cmd::dissolved_ok(&report)?
        }
        Cmd::Playback(PlaybackCmd::Ungroup { all: false }) => println!("{}", grouping::ungroup(&speaker(room)?)?),
        Cmd::Playback(PlaybackCmd::Move { to_room, anyway }) => println!("{}", move_music_to(room, &to_room, anyway, false)?),
        Cmd::Playback(PlaybackCmd::Recover { forget }) => recover_cmd(room, forget)?,
        Cmd::More(MoreCmd::Tuning { action }) => match action {
            TuningCmd::Save => {
                let sp = speaker(room)?;
                println!("{}", msg!("cli-tuning-asking", room = clean_text(&sp.player().room)));
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let saved = tuning::save(&sp, &UpnpEvents::new(&sp.player().address), &store, now, FIRST_NOTICE)?;
                for w in &saved.warnings {
                    println!("{w}");
                }
                println!("{}", msg!("cli-tuning-saved", file = saved.path.display().to_string()));
                println!("{}", saved.tuning.summary());
            }
            TuningCmd::Watch { for_a_while } => watch_cmd(room, for_a_while.as_deref())?,
            TuningCmd::Show { file } => println!("{}", tuning::show(&store, &file)?),
            TuningCmd::Send { file, number, yes } => println!("{}", send_cmd(room, file, number, yes, false)?.text),
            TuningCmd::Remove { yes } => println!("{}", remove_cmd(room, yes, false)?.text),
            TuningCmd::List => println!("{}", list_cmd(room, &store, &store.remembered_house())?.text),
        },
        Cmd::Playback(PlaybackCmd::Fade { way, time, to }) => println!("{}", fade_cmd(room, way, &time, to, &store, false)?),
        Cmd::Playback(PlaybackCmd::Ceiling { level }) => match level.as_deref().map(str::trim) {
            Some(w) if w.eq_ignore_ascii_case("watch") => ceiling_watch(room, &store)?,
            Some(raw) => println!("{}", ceiling::set(&speaker(room)?, &store, crate::domain::ceiling::parse(raw)?, ceiling::Via::Terminal)?),
            None => println!("{}", ceiling::show(&store)?),
        },
        Cmd::Playback(PlaybackCmd::Sleep { time, fade: Some(fade) }) => println!("{}", sleep_fading(room, time.as_deref(), &fade, &store, false)?),
        Cmd::Playback(PlaybackCmd::Sleep { time, fade: None }) => {
            let sp = speaker(room)?;
            println!(
                "{}",
                match time {
                    Some(t) => sleep::set(&sp, crate::domain::sleep::parse(&t)?)?,
                    None => sleep::status(&sp)?,
                }
            );
        }

        Cmd::More(MoreCmd::Queue { action }) => queue_command(room, queue_plan(action.unwrap_or(QueueCmd::List))?)?,

        Cmd::More(MoreCmd::History { cmd: Some(HistoryCmd::Record), .. }) => history_record(room)?,
        Cmd::More(MoreCmd::History { cmd, words, limit }) => history_cmd(&store, cmd.unwrap_or(HistoryCmd::Show { words, limit }))?,
        Cmd::More(MoreCmd::Scene { cmd }) => match cmd.unwrap_or(SceneCmd::List) {
            SceneCmd::Save { name, profile, sound, favourite } => println!("{}", scene_save(room, &store, &name, &crate::app::scene::Keep { profile, sound, favourite })?),
            SceneCmd::List => println!("{}", scene_list(&store)?),
            SceneCmd::Show { name } => println!("{}", crate::app::scene::show(&store, &name)?),
            SceneCmd::Run { name, dry_run, anyway, yes } => match scene_run(room, &store, &name, dry_run, anyway, yes)? {
                crate::app::scene::Outcome::Plan(text) => println!("{text}"),
                crate::app::scene::Outcome::Ran(report) => println!("{}", crate::app::scene::finish(&report)?),
            },
            SceneCmd::Remove { name, yes } => println!("{}", remove_scene_from(&store, &name, yes, false, std::io::stdin().is_terminal(), &mut std::io::stdin().lock())?),
        },
        Cmd::More(MoreCmd::Auto { cmd }) => match cmd {
            Some(AutoCmd::Add { rule }) => println!("{}", auto::add(&store, &rule.iter().map(String::as_str).collect::<Vec<_>>())?),
            Some(AutoCmd::Remove { number }) => println!("{}", auto::remove(&store, &number)?),
            Some(AutoCmd::List) => auto_list(room, &store)?,
            Some(AutoCmd::On) => println!("{}", auto::set_switch(&store, true)?),
            Some(AutoCmd::Off) => println!("{}", auto::set_switch(&store, false)?),
            None => auto_run(room, &store)?,
        },
        #[cfg(feature = "tray")]
        Cmd::More(MoreCmd::Tray { cmd: None, at_sign_in }) => crate::ui::tray::run(false, at_sign_in)?,
        #[cfg(feature = "tray")]
        Cmd::More(MoreCmd::Tray { cmd: Some(TrayCmd::Login { cmd }), .. }) => tray_login_cmd(cmd.unwrap_or(LoginCmd::Status))?,
        #[cfg(feature = "tray")]
        Cmd::More(MoreCmd::Tray { cmd: Some(TrayCmd::Keys { cmd }), .. }) => tray_keys_cmd(cmd.unwrap_or(KeysCmd::Status))?,
        Cmd::More(MoreCmd::Service { cmd }) => service_cmd(cmd.unwrap_or(ServiceCmd::Status), &store)?,
        Cmd::More(MoreCmd::Alarm { action: Some(AlarmCmd::Soft) }) => alarm_soft_run(room, &store)?,
        Cmd::More(MoreCmd::Alarm { action }) => {
            let sp = speaker(room)?;
            match action.unwrap_or(AlarmCmd::List) {
                AlarmCmd::List => print!("{}", alarm_table(&alarms::list_with(&sp, &store, sp.player())?)),
                AlarmCmd::Add { time, days, volume, play, soft, with } => println!("{}", alarm_add(&sp, &time, &days, &volume, play.as_deref(), soft.as_deref(), &with)?),
                AlarmCmd::Edit { id, time, days, volume, play, chime, length, soft, no_soft, with, no_with, in_room } => println!("{}", alarm_edit(&sp, &id, time.as_deref(), days.as_deref(), volume.as_deref(), play.as_deref(), chime, length.as_deref(), soft.as_deref(), no_soft, &with, no_with, in_room.as_deref())?),
                AlarmCmd::Snooze { length } => println!("{}", alarm_snooze(&sp, length.as_deref())?),
                AlarmCmd::On { id } => println!("{}", alarms::set_enabled_under(&sp, &store, sp.player(), &id, true)?),
                AlarmCmd::Off { id } => println!("{}", alarms::set_enabled_under(&sp, &store, sp.player(), &id, false)?),
                AlarmCmd::Remove { id } => println!("{}", crate::app::soft::remove(&sp, &store, sp.player(), &id)?),
                AlarmCmd::Soft => unreachable!("handled before the speaker is asked for"),
            }
        }

        Cmd::More(MoreCmd::Library { server, path, id, search, play, add, yes }) => library_command(room, server, path, id, search, play, add, yes)?,
        Cmd::More(MoreCmd::Favourites) => {
            let sp = speaker(room)?;
            print!("{}", library_table(&favourites::favourites(&sp)?, true));
        }
        Cmd::More(MoreCmd::Playlists { which: None, .. }) => {
            let sp = speaker(room)?;
            print!("{}", library_table(&favourites::playlists(&sp)?, false));
        }
        Cmd::More(MoreCmd::Playlists { which: Some(q), delete: true, yes }) => delete_playlist_run(&speaker(room)?, &q, yes, &ask_on_terminal)?.show(&|line| line.to_string()),
        Cmd::More(MoreCmd::Playlists { which: Some(q), delete: false, .. }) => {
            let sp = speaker(room)?;
            print!("{}", inside_table(&look_inside(&sp, &q)?.1));
        }
        Cmd::More(MoreCmd::Play { favourite: Some(q), yes, add, next, .. }) => play_library(room, true, &q, yes, queue_place(add, next), &mut |note| println!("{note}"), &ask_on_terminal)?.show(&|line| line.to_string()),
        Cmd::More(MoreCmd::Play { playlist: Some(q), yes, add, next, .. }) => play_library(room, false, &q, yes, queue_place(add, next), &mut |note| println!("{note}"), &ask_on_terminal)?.show(&|line| line.to_string()),
        Cmd::More(MoreCmd::Play { file, timing, shuffle, queue, add, yes, next, .. }) => {
            if next {
                return Err(next_needs_a_favourite().into());
            }
            let file = file.ok_or_else(|| msg!("cli-say-what-to-play"))?;
            if link::looks_like_link(&file.to_string_lossy()) {
                play_web(room, &file.to_string_lossy(), &link_flags(queue, add, shuffle, timing, yes))?.show(&|line| paint.dim(line));
                return Ok(());
            }
            if queue || add {
                if yes && add {
                    return Err(msg!("cli-add-no-yes").into());
                }
                if timing {
                    return Err(msg!("cli-timing-queue").into());
                }
                return queue_list(room, &file, shuffle, if add { Mode::Add } else { Mode::Replace }, yes, &paint);
            }
            if yes {
                return Err(msg!("cli-yes-needs").into());
            }
            if is_list(&file) {
                if timing {
                    return Err(msg!("cli-timing-one").into());
                }
                return play_list(room, &file, shuffle, &paint);
            }
            if shuffle {
                return Err(msg!("cli-shuffle-needs").into());
            }
            let (sp, lead) = playing_speaker(room)?;
            let served = play_file(&sp, &LocalServer, &file)?;
            println!("{}", lead.playing(&name_of(&file)).unwrap_or_else(|| msg!("cli-playing-on", title = name_of(&file), room = sp.player().room.as_str())));
            println!("{}", paint.dim(&msg!("cli-keep-open")));
            let hint = crate::app::play::firewall_hint(&*served, crate::app::play::FETCH_WAIT);
            if timing {
                match served.first_fetch_ms() {
                    0 => println!("{}", msg!("cli-timing-never")),
                    ms => println!("{}", msg!("cli-timing-ms", ms = ms.to_string())),
                }
            }
            if let Some(h) = hint {
                eprintln!("{h}");
            }
            hold(&*served);
        }
        Cmd::More(MoreCmd::Serve { file }) => {
            // only used to pick the right network; nothing is sent
            let toward = speaker(room).map(|s| s.player().address.clone()).unwrap_or_else(|_| "1.1.1.1".into());
            let srv = start_file_server(&file, &toward)?;
            println!("{}", msg!("cli-sharing", name = name_of(&file), url = srv.url.as_str()));
            println!("{}", paint.dim(&msg!("cli-share-warning")));
            hold(&srv);
        }
        Cmd::More(MoreCmd::Say { text, all, volume, anyway }) => {
            let words = text.join(" ");
            if words.trim().is_empty() {
                return Err(msg!("cli-say-what", command = "sonostune say dinner is ready").into());
            }
            announce_done(&announced(room, all, volume, Heard::Words(words), anyway, false)?)?
        }
        Cmd::More(MoreCmd::Announce { file, all, volume, anyway }) => announce_done(&announced(room, all, volume, Heard::File(file), anyway, false)?)?,

        #[cfg(feature = "spectrum")]
        Cmd::More(MoreCmd::Spectrum { file, bands }) => crate::ui::spectrum::terminal_spectrum(&file, bands.clamp(4, 200))?,

        Cmd::More(MoreCmd::Window) => unreachable!("handled in main"),
        Cmd::More(MoreCmd::Version { check: false }) => println!("{}", crate::app::version::current_text(env!("CARGO_PKG_VERSION"))),
        Cmd::More(MoreCmd::Version { check: true }) => println!("{}", crate::app::version::check(&crate::adapters::releases::GithubReleases, env!("CARGO_PKG_VERSION"))?.text()),
        Cmd::More(MoreCmd::Completions { shell }) => print!("{}", completions::script(shell)),
        Cmd::More(MoreCmd::Complete { current, words }) => {
            for line in crate::app::complete::candidates(&completions::tree(&help::command()), &store, &words, &current) {
                println!("{line}");
            }
        }
    }
    Ok(())
}

/// What `export --qr` prints: the text (to copy, or to send in a message), the code drawn with block characters, and a line that says
/// what the phone does. With colours the code is black on white, which reads on any theme; without them it is drawn the other way
/// round, which reads on the usual dark terminal, and a line says so. A code that can't be made (the profile is too long) leaves the text and says why.
pub(super) fn export_qr_text(text: &str, code: &Result<crate::domain::qr::Code, String>, name: &str, paint: &Paint) -> String {
    let mut out = format!("{text}\n\n");
    match code {
        Ok(code) => {
            for line in code.lines(paint.on) {
                out.push_str(&if paint.on { format!("  \x1b[30;47m{line}\x1b[0m\n") } else { format!("  {line}\n") });
            }
            out.push_str(&format!("\n{}\n", paint.dim(&msg!("cli-share-qr", name = name))));
            if !paint.on {
                out.push_str(&format!("{}\n", paint.dim(&msg!("cli-share-qr-dark"))));
            }
        }
        Err(why) => out.push_str(&format!("{why}\n")),
    }
    out
}

/// Under the list of rooms: how to choose one, with the first of the list as the example.
pub(super) fn rooms_pick(room: &str) -> String {
    msg!("cli-rooms-pick", command = shell::line("sonostune use", room, "", shell::quoted))
}

/// The same, for keeping a room in the list.
pub(super) fn rooms_pin(room: &str) -> String {
    msg!("cli-rooms-pin", command = shell::line("sonostune pin", room, "", shell::quoted))
}
