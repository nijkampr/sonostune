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
    super::store::make_private_dir(&folder).map_err(|e| msg!("store-cant-create-folder", folder = folder.display().to_string(), why = e.to_string()))?;
    let path = folder.join(format!("auto-{safe}.lock"));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| msg!("lock-cant-open", file = path.display().to_string(), why = e.to_string()))?;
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
        Err(TryLockError::Error(e)) => Err(msg!("lock-cant-lock", file = path.display().to_string(), why = e.to_string()).into()),
    }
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
    fn dropping_the_lock_lets_the_next_one_in() {
        let _serial = serial();
        let d = dir("release");
        drop(take(&d, "RINCON_A").unwrap().got().unwrap());
        assert!(take(&d, "RINCON_A").unwrap().got().is_some());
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
        assert!(take(&d, "RINCON_A").unwrap().got().is_some());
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
        assert!(take(&d, "RINCON_A").unwrap().got().is_some(), "the system let go of it");
        let _ = fs::remove_dir_all(&d);
    }
}
