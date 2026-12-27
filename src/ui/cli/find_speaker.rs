//! Finding the room to talk to, and the commands that only look at the network.

use super::*;

/// The backup a check is compared with, opened before the check starts so that a file that cannot be used stops it at once.
pub(super) struct OpenedBackup {
    /// The backup and its file name (without the folder).
    found: Option<(crate::domain::backup::Backup, String)>,
    /// The usual file in this folder was there but could not be read: its name. The check goes on without it and says so.
    unreadable: Option<String>,
}

/// Open the backup for `check`. A file named here must be a backup we can read: an error, before anything is looked at. Without
/// one, the usual file name in this folder is used when it is there, and when it is there but cannot be read (damaged, or from
/// a newer sonostune) the check goes on and says it did not compare.
pub(super) fn open_backup(backup: Option<&std::path::Path>) -> R<OpenedBackup> {
    open_backup_in(backup, std::path::Path::new(crate::app::backup::DEFAULT_FILE))
}

fn open_backup_in(backup: Option<&std::path::Path>, usual: &std::path::Path) -> R<OpenedBackup> {
    let name_of = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match backup {
        Some(file) => Ok(OpenedBackup { found: Some((crate::ui::backup::read(file)?, name_of(file))), unreadable: None }),
        None => {
            let file = usual;
            if !file.exists() {
                return Ok(OpenedBackup { found: None, unreadable: None });
            }
            Ok(match crate::ui::backup::read(file) {
                Ok(b) => OpenedBackup { found: Some((b, name_of(file))), unreadable: None },
                Err(_) => OpenedBackup { found: None, unreadable: Some(name_of(file)) },
            })
        }
    }
}

/// Look at the speakers and report. Reads only: nothing changes and nothing plays. The rooms are compared with `opened`.
pub(super) fn run_check(opened: &OpenedBackup) -> R<crate::domain::check::Report> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let offset = crate::adapters::clock::local_offset();
    let against = opened.found.as_ref().map(|(backup, name)| crate::app::check::Against { backup, file: Some(name.as_str()), offset });
    let mut report = crate::app::check::check_setup_against(&crate::adapters::upnp::UpnpSurvey, &|address| Box::new(UpnpEvents::new(address)), crate::app::check::REACH_WAIT, &FileStore::open(), now, offset, against.as_ref());
    if let Some(name) = &opened.unreadable {
        report.not_compared = Some(crate::domain::channels::NotCompared::new(crate::domain::channels::Why::Unreadable, 0, offset, Some(name)));
    }
    Ok(report)
}

/// `check --nerds`: the network numbers of every speaker of the room. Reads only: nothing changes and nothing plays.
/// Ctrl-C ends it at once, and a second press leaves without waiting.
pub(super) fn run_nerds(room: Option<&str>) -> R<crate::domain::nerds::Report> {
    let address = if crate::adapters::demo::active() {
        crate::adapters::demo::player().address
    } else {
        // the refusal of a test or a demo says what to do; the room is only looked for after it
        crate::adapters::demo::refuse()?;
        speaker_without_recovery(room)?.player().address.clone()
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    if let Err(e) = ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        if presses.fetch_add(1, Ordering::SeqCst) > 0 {
            std::process::exit(130);
        }
    }) {
        return Err(msg!("dropoff-no-ctrlc", why = e.to_string()).into());
    }
    crate::app::nerds::nerds(&crate::adapters::upnp::UpnpWire, &crate::app::nerds::StopFlag::new(stop), &[address])
}

/// `check --watch`: look at every speaker every little while until Ctrl-C, and write down the ones that stop answering.
/// Reads only: nothing changes and nothing plays. The lines go to the screen as they happen, the summary at the end.
pub(super) fn check_watch(interval: u64) -> R<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP: the first ends the watch with its summary, a second leaves at once
    if let Err(e) = ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        if presses.fetch_add(1, Ordering::SeqCst) > 0 {
            std::process::exit(130);
        }
    }) {
        return Err(msg!("dropoff-no-ctrlc", why = e.to_string()).into());
    }
    let every = Duration::from_secs(crate::domain::dropoff::clamp_every(interval));
    use crate::app::dropoff::Told;
    let summary = crate::app::dropoff::watch(
        &crate::adapters::upnp::UpnpSurvey,
        &SystemClock::new(),
        every,
        &mut |by| {
            let until = Instant::now() + by;
            while !stop.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(200).min(until.saturating_duration_since(Instant::now())));
            }
            !stop.load(Ordering::SeqCst)
        },
        // a closed pipe must not end the watch. The offset from UTC is read again for every line: summer time can start in a long run
        &mut |told| {
            let line = match told {
                Told::Started { count, missed } => {
                    let start = msg!("dropoff-start", count = (*count as i64), every = (every.as_secs() as i64), zone = crate::domain::dropoff::zone(crate::adapters::clock::local_offset()));
                    if missed.is_empty() { start } else { format!("{start}\n{}", msg!("dropoff-not-watched", count = (missed.len() as i64), list = list_comma(missed))) }
                }
                Told::Change(change) => crate::domain::dropoff::change_text(change, crate::adapters::clock::local_offset()),
            };
            let _ = writeln!(std::io::stdout(), "{line}");
            let _ = std::io::stdout().flush();
        },
    )?;
    // a closed pipe is not worth an error: the summary was asked for and the person is gone
    let _ = writeln!(std::io::stdout(), "\n{}", summary.text(crate::adapters::clock::local_offset()));
    Ok(())
}

/// Every room on the network, or what to check when there are none.
pub(super) fn found_rooms() -> R<Vec<Player>> {
    let found = UpnpNetwork.find()?;
    if found.is_empty() {
        return Err(not_found());
    }
    Ok(found)
}

/// The speaker to control, or a sentence on what to do about it.
pub(super) fn speaker(room: Option<&str>) -> R<UpnpSpeaker> {
    let sp = speaker_without_recovery(room)?;
    // a run that was killed halfway left a note: put the speaker back first. Said on stderr, so --json stays clean.
    use crate::app::recover::Looked;
    if let Looked::Said(said) | Looked::Stuck(said) | Looked::LockFailed(said) = crate::app::recover::recover(&sp, &FileStore::open()) {
        eprintln!("{said}");
    }
    Ok(sp)
}

/// The room, found the same way, without looking for a note (`recover --forget` throws the note away unread).
pub(super) fn speaker_without_recovery(room: Option<&str>) -> R<UpnpSpeaker> {
    let store = FileStore::open();
    match connect_once(&UpnpNetwork, &store, room)? {
        Connected::Ready(p) => Ok(UpnpSpeaker::new(p)),
        Connected::Pick(list) => Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
    }
}

/// `recover`: the start of any command already puts the speaker back, so this says where things stand; with
/// `--forget` it throws the note away instead.
pub(super) fn recover_cmd(room: Option<&str>, forget: bool) -> R<()> {
    use crate::app::recover::{recover, Looked};
    let store = FileStore::open();
    let sp = speaker_without_recovery(room)?;
    if forget {
        println!("{}", crate::app::recover::forget(sp.player(), &store)?);
        return Ok(());
    }
    let name = clean_text(&sp.player().room);
    match recover(&sp, &store) {
        Looked::Nothing => println!("{}", msg!("cli-recover-nothing", name = name.as_str())),
        Looked::Stuck(m) => return Err(m.into()),
        Looked::Said(m) => println!("{m}"),
        Looked::Busy => return Err(msg!("cli-recover-busy").into()),
        Looked::LockFailed(m) => return Err(m.into()),
    }
    Ok(())
}

/// The speaker to ask to play something directly: the room that leads the
/// group when the room we picked plays together with others (asking a member
/// takes it out of the group), and the line to say when a group plays it.
pub(super) fn playing_speaker(room: Option<&str>) -> R<(UpnpSpeaker, Lead)> {
    leading(&UpnpNetwork, speaker(room)?)
}

pub(super) fn pick_message(list: &[Player]) -> String {
    // rooms that share a name can only be told apart by address
    let arg = |p: &Player| if matches!(find_room(list, &p.room), Found::Several(_)) { clean_text(&p.address) } else { p.room_arg() };
    let mut s = msg!("cli-pick-head");
    for p in list {
        s += &format!("\n  {}", crate::app::regroup::line("sonostune use", &arg(p), "", crate::app::regroup::quoted));
    }
    let first = list.first().map(arg).unwrap_or_else(|| "Kitchen".into());
    s += &format!("\n{}", msg!("cli-pick-tail", command = format!("sonostune {} status", crate::app::regroup::option_plain("--room", &first))));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_that_cannot_be_read_is_an_error_when_named_and_a_note_when_it_is_the_usual_file() {
        let dir = std::env::temp_dir().join(format!("sonostune-open-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let usual = dir.join("sonostune-backup.txt");
        // no file: nothing to compare with, and nothing to say
        let none = open_backup_in(None, &usual).unwrap();
        assert!(none.found.is_none() && none.unreadable.is_none());
        // a damaged one: the check goes on and says so
        std::fs::write(&usual, "this is not a backup").unwrap();
        let damaged = open_backup_in(None, &usual).unwrap();
        assert!(damaged.found.is_none());
        assert_eq!(damaged.unreadable.as_deref(), Some("sonostune-backup.txt"));
        // a good one is used
        std::fs::write(&usual, crate::domain::backup::encode(&crate::domain::backup::Backup { created: 1_765_187_000, ..Default::default() })).unwrap();
        let good = open_backup_in(None, &usual).unwrap();
        assert_eq!(good.found.as_ref().map(|f| f.1.as_str()), Some("sonostune-backup.txt"));
        assert!(good.unreadable.is_none());
        // a named file that cannot be read stops the check, and one that is not there too
        let named = dir.join("mine.txt");
        std::fs::write(&named, "garbage").unwrap();
        assert!(open_backup_in(Some(&named), &usual).is_err());
        assert!(open_backup_in(Some(&dir.join("missing.txt")), &usual).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
