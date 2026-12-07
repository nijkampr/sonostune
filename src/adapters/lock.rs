//! One automatic-profiles loop per room, across every sonostune that runs on this
//! computer. The loop holds an operating-system lock on a file named after the room
//! for as long as it runs. The system lets go of it when the program ends, however
//! it ends (a crash, a kill, a power cut), so no lock is ever left behind.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;

use crate::R;

/// Held while the loop for one room runs; dropping it lets the next one start.
pub struct RoomLock {
    /// The lock lives as long as this file is open.
    _file: File,
}

/// Take the lock for room `uuid` in `dir`. None when another sonostune holds it.
pub fn take(dir: &Path, uuid: &str) -> R<Option<RoomLock>> {
    let safe: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let folder = dir.join("locks");
    fs::create_dir_all(&folder).map_err(|e| format!("can't create the settings folder {}: {e}", folder.display()))?;
    let path = folder.join(format!("auto-{safe}.lock"));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("can't open {}: {e}. Check that you can write to that folder, then try again.", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(RoomLock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(format!("can't lock {}: {e}", path.display()).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::path::PathBuf;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sonostune-lock-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_second_loop_for_the_same_room_is_refused_and_another_room_is_not() {
        let d = dir("refuse");
        let first = take(&d, "RINCON_A").unwrap().expect("the first one gets it");
        assert!(take(&d, "RINCON_A").unwrap().is_none(), "held");
        assert!(take(&d, "RINCON_B").unwrap().is_some(), "another room is free");
        drop(first);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn dropping_the_lock_lets_the_next_one_in() {
        let d = dir("release");
        drop(take(&d, "RINCON_A").unwrap().unwrap());
        assert!(take(&d, "RINCON_A").unwrap().is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_lock_is_let_go_of_when_the_holding_thread_ends() {
        let d = dir("thread");
        let d2 = d.clone();
        std::thread::spawn(move || {
            let _lock = take(&d2, "RINCON_A").unwrap().unwrap();
        })
        .join()
        .unwrap();
        assert!(take(&d, "RINCON_A").unwrap().is_some());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_file_left_over_from_before_is_just_a_file() {
        let d = dir("leftover");
        fs::create_dir_all(d.join("locks")).unwrap();
        fs::write(d.join("locks/auto-RINCON_A.lock"), "12345").unwrap();
        assert!(take(&d, "RINCON_A").unwrap().is_some(), "nothing holds it, so it is free");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_room_id_cannot_leave_the_folder() {
        let d = dir("name");
        let lock = take(&d, "../../evil").unwrap().unwrap();
        assert!(fs::read_dir(d.join("locks")).unwrap().flatten().all(|e| e.file_name().to_string_lossy().starts_with("auto-")));
        drop(lock);
        let _ = fs::remove_dir_all(&d);
    }

    /// Run by the next test in a child process: take the lock, say so, and hold it until told to stop.
    #[test]
    fn child_process_that_holds_the_lock() {
        let Ok(d) = std::env::var("SONOSTUNE_LOCK_TEST_DIR") else { return };
        let _lock = take(Path::new(&d), "RINCON_A").unwrap().expect("the child gets it");
        println!("HOLDING");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }

    #[test]
    fn the_lock_is_let_go_of_when_the_holding_process_dies() {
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
        assert!(take(&d, "RINCON_A").unwrap().is_none(), "another process holds it");
        child.kill().unwrap(); // not a clean exit: no chance to tidy up
        child.wait().unwrap();
        assert!(take(&d, "RINCON_A").unwrap().is_some(), "the system let go of it");
        let _ = fs::remove_dir_all(&d);
    }
}
