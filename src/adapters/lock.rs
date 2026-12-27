//! One automatic-profiles loop per room, across every sonostune that runs on this
//! computer. The loop holds an operating-system lock on a file named after the room
//! for as long as it runs. The system lets go of it when the program ends, however
//! it ends (a crash, a kill, a power cut), so no lock is ever left behind.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use std::collections::HashSet;
use std::sync::Mutex;

use crate::app::ports::LockOutcome;
use crate::i18n::msg;
use crate::R;

/// The rooms this process holds, so a refusal can say whether it was us or another sonostune.
static HELD_HERE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Held while the loop for one room runs; dropping it lets the next one start.
struct RoomLock {
    /// The lock lives as long as this file is open.
    file: Option<File>,
    id: String,
}

impl Drop for RoomLock {
    fn drop(&mut self) {
        // let go of the file and forget the room under one hold of the mutex, so `take` never sees one without the other
        let mut held = HELD_HERE.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.file.take());
        if let Some(set) = held.as_mut() {
            set.remove(&self.id);
        }
    }
}

/// Take the lock for room `uuid` in `dir`, or say who holds it.
pub fn take(dir: &Path, uuid: &str) -> R<LockOutcome> {
    let safe: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    super::store::make_root(dir);
    let folder = dir.join("locks");
    super::store::make_private_dir(&folder).map_err(|e| msg!("store-cant-create-folder", folder = folder.display().to_string(), why = crate::i18n::io_reason(&e)))?;
    let path = folder.join(format!("auto-{safe}.lock"));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| msg!("lock-cant-open", file = path.display().to_string(), why = crate::i18n::io_reason(&e)))?;
    let id = format!("{}/{safe}", dir.display());
    let mut held = HELD_HERE.lock().unwrap_or_else(|e| e.into_inner());
    match file.try_lock() {
        Ok(()) => {
            held.get_or_insert_with(HashSet::new).insert(id.clone());
            Ok(LockOutcome::Got(Box::new(RoomLock { file: Some(file), id })))
        }
        Err(TryLockError::WouldBlock) => {
            let here = held.as_ref().is_some_and(|s| s.contains(&id));
            Ok(if here { LockOutcome::HeldHere } else { LockOutcome::HeldElsewhere })
        }
        Err(TryLockError::Error(e)) => Err(msg!("lock-cant-lock", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into()),
    }
}

/// The file that says a job wants the room: whoever holds its lock is asking.
fn marker_path(dir: &Path, uuid: &str, kind: &str) -> R<std::path::PathBuf> {
    let safe: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let folder = dir.join("locks");
    super::store::make_root(dir);
    super::store::make_private_dir(&folder).map_err(|e| msg!("store-cant-create-folder", folder = folder.display().to_string(), why = crate::i18n::io_reason(&e)))?;
    Ok(folder.join(format!("auto-{safe}.{kind}")))
}

fn open_ask(path: &Path) -> R<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| msg!("lock-cant-open", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into())
}

/// Ask for room `uuid`: the ask lasts as long as the returned marker lives. Like the room's lock it is an operating
/// system lock on a file, so a job that crashes withdraws it, and a loop in another sonostune sees it too.
/// None when someone else is asking right now.
pub fn ask(dir: &Path, uuid: &str) -> R<Option<Box<dyn Send>>> {
    ask_kind(dir, uuid, "ask")
}

/// The same ask under another name: the background service is asked to stand down (put its sound back and let go of
/// the room), which is not what a loop is asked when it lends the room.
pub fn ask_kind(dir: &Path, uuid: &str, kind: &str) -> R<Option<Box<dyn Send>>> {
    let file = open_ask(&marker_path(dir, uuid, kind)?)?;
    Ok(match file.try_lock() {
        Ok(()) => Some(Box::new(file) as Box<dyn Send>),
        Err(_) => None,
    })
}

/// Is somebody asking for room `uuid`? A look only: it briefly takes the ask lock itself, and a job that asks in
/// that moment finds it busy and asks again a moment later.
pub fn asked(dir: &Path, uuid: &str) -> bool {
    asked_kind(dir, uuid, "ask")
}

/// Is somebody asking under this name?
pub fn asked_kind(dir: &Path, uuid: &str, kind: &str) -> bool {
    let Ok(path) = marker_path(dir, uuid, kind) else { return false };
    let Ok(file) = open_ask(&path) else { return false };
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

/// Say that a loop waits for room `uuid`, which it lent to a job: as long as the marker lives. Like the ask, it is an
/// operating system lock on a file, so it goes when the loop dies.
pub fn lend(dir: &Path, uuid: &str) -> R<Option<Box<dyn Send>>> {
    let file = open_ask(&marker_path(dir, uuid, "lent")?)?;
    Ok(match file.try_lock() {
        Ok(()) => Some(Box::new(file) as Box<dyn Send>),
        Err(_) => None,
    })
}

/// Does a live loop wait for room `uuid`, which it lent to a job?
pub fn lent(dir: &Path, uuid: &str) -> bool {
    let Ok(path) = marker_path(dir, uuid, "lent") else { return false };
    let Ok(file) = open_ask(&path) else { return false };
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::path::PathBuf;

    /// A child process briefly shares the open lock files of the moment it is spawned, so the test that
    /// spawns one must not run alongside the tests that drop a lock and take it again.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Is it so within ten seconds? For what must be true after a lock is let go of: a program that any other test starts
    /// at that moment shares our open files until it is up, and the system keeps the lock until the last one is closed.
    fn soon(mut so: impl FnMut() -> bool) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !so() {
            if std::time::Instant::now() > end {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        true
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sonostune-lock-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_second_loop_for_the_same_room_is_refused_and_another_room_is_not() {
        let _serial = serial();
        let d = dir("refuse");
        let first = take(&d, "RINCON_A").unwrap().got().expect("the first one gets it");
        assert!(matches!(take(&d, "RINCON_A").unwrap(), LockOutcome::HeldHere), "held, and by this very process");
        assert!(take(&d, "RINCON_B").unwrap().got().is_some(), "another room is free");
        drop(first);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_ask_is_seen_while_it_lives_and_one_asker_at_a_time() {
        let _serial = serial();
        let d = dir("ask");
        assert!(!asked(&d, "RINCON_A"), "nobody asked");
        let ask1 = ask(&d, "RINCON_A").unwrap().expect("the first one asks");
        assert!(asked(&d, "RINCON_A"));
        assert!(ask(&d, "RINCON_A").unwrap().is_none(), "a second asker is told to try again");
        assert!(!asked(&d, "RINCON_B"), "another room is not asked for");
        drop(ask1);
        assert!(soon(|| !asked(&d, "RINCON_A")), "withdrawn when the marker goes, as it does when the job crashes");
        assert!(soon(|| ask(&d, "RINCON_A").unwrap().is_some()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_loop_that_lent_its_room_says_so_until_it_ends_or_dies() {
        let _serial = serial();
        let d = dir("lent");
        assert!(!lent(&d, "RINCON_A"));
        let marker = lend(&d, "RINCON_A").unwrap().expect("the loop says it waits");
        assert!(lent(&d, "RINCON_A"));
        assert!(!lent(&d, "RINCON_B"));
        assert!(!asked(&d, "RINCON_A"), "a different thing from an ask");
        drop(marker);
        assert!(soon(|| !lent(&d, "RINCON_A")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn dropping_the_lock_lets_the_next_one_in() {
        let _serial = serial();
        let d = dir("release");
        drop(take(&d, "RINCON_A").unwrap().got().unwrap());
        assert!(soon(|| take(&d, "RINCON_A").unwrap().got().is_some()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_lock_is_let_go_of_when_the_holding_thread_ends() {
        let _serial = serial();
        let d = dir("thread");
        let d2 = d.clone();
        std::thread::spawn(move || {
            let _lock = take(&d2, "RINCON_A").unwrap().got().unwrap();
        })
        .join()
        .unwrap();
        assert!(soon(|| take(&d, "RINCON_A").unwrap().got().is_some()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_file_left_over_from_before_is_just_a_file() {
        let d = dir("leftover");
        fs::create_dir_all(d.join("locks")).unwrap();
        fs::write(d.join("locks/auto-RINCON_A.lock"), "12345").unwrap();
        assert!(take(&d, "RINCON_A").unwrap().got().is_some(), "nothing holds it, so it is free");
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn the_lock_folders_are_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("private");
        let _lock = take(&d, "RINCON_A").unwrap().got().unwrap();
        for p in [&d, &d.join("locks")] {
            assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o700, "{}", p.display());
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_room_id_cannot_leave_the_folder() {
        let d = dir("name");
        let lock = take(&d, "../../evil").unwrap().got().unwrap();
        assert!(fs::read_dir(d.join("locks")).unwrap().flatten().all(|e| e.file_name().to_string_lossy().starts_with("auto-")));
        drop(lock);
        let _ = fs::remove_dir_all(&d);
    }

    /// Run by the next test in a child process: take the lock, say so, and hold it until told to stop.
    #[test]
    fn child_process_that_holds_the_lock() {
        let Ok(d) = std::env::var("SONOSTUNE_LOCK_TEST_DIR") else { return };
        let _lock = take(Path::new(&d), "RINCON_A").unwrap().got().expect("the child gets it");
        println!("HOLDING");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }

    #[test]
    fn the_lock_is_let_go_of_when_the_holding_process_dies() {
        let _serial = serial();
        let d = dir("process");
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["adapters::lock::tests::child_process_that_holds_the_lock", "--exact", "--nocapture", "--test-threads=1"])
            .env("SONOSTUNE_LOCK_TEST_DIR", &d)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("HOLDING") {
            line.clear();
            assert!(out.read_line(&mut line).unwrap() > 0, "the child never said it holds the lock");
        }
        assert!(matches!(take(&d, "RINCON_A").unwrap(), LockOutcome::HeldElsewhere), "another process holds it");
        child.kill().unwrap(); // not a clean exit: no chance to tidy up
        child.wait().unwrap();
        assert!(soon(|| take(&d, "RINCON_A").unwrap().got().is_some()), "the system let go of it");
        let _ = fs::remove_dir_all(&d);
    }
}
