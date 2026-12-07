//! One automatic-profiles loop per room, across every sonostune that runs on this
//! computer: a lock file named after the room, holding the process number. A lock
//! whose process is gone (a crash, a power cut) is stale and is taken over.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::R;

/// A lock file nobody has written a process number into yet is still being made, until it is this old.
const STILL_BEING_MADE: Duration = Duration::from_secs(5);

/// Held while the loop for one room runs; dropping it lets the next one start.
pub struct RoomLock {
    path: PathBuf,
    pid: u32,
}

/// Take the lock for room `uuid` in `dir`. None when another sonostune holds it.
pub fn take(dir: &Path, uuid: &str) -> R<Option<RoomLock>> {
    let safe: String = uuid.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let path = dir.join("locks").join(format!("auto-{safe}.lock"));
    let pid = std::process::id();
    fs::create_dir_all(path.parent().unwrap_or(dir)).map_err(|e| format!("can't create the settings folder {}: {e}", dir.display()))?;
    for _ in 0..2 {
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(pid.to_string().as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("can't write {}: {e}", path.display()))?;
                return Ok(Some(RoomLock { path, pid }));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if held(&path) {
                    return Ok(None);
                }
                // stale: the process that took it is gone. Remove it and try once more.
                let _ = fs::remove_file(&path);
            }
            Err(e) => return Err(format!("can't write {}: {e}. Check that you can write to that folder, then try again.", path.display()).into()),
        }
    }
    Ok(None)
}

fn held(path: &Path) -> bool {
    match fs::read_to_string(path).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
        Some(pid) => alive(pid),
        None => fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|age| age < STILL_BEING_MADE),
    }
}

fn alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    let out = if cfg!(windows) {
        std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
    } else {
        std::process::Command::new("kill").args(["-0", &pid.to_string()]).output().map(|o| o.status.success())
    };
    // when we can't tell, assume it runs: two loops on one room is the worse mistake
    out.unwrap_or(true)
}

impl Drop for RoomLock {
    fn drop(&mut self) {
        // only our own file: a stale one taken over by someone else is theirs now
        if fs::read_to_string(&self.path).ok().and_then(|t| t.trim().parse::<u32>().ok()) == Some(self.pid) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[cfg(unix)]
    #[test]
    fn a_lock_left_by_a_process_that_is_gone_is_taken_over() {
        let d = dir("stale");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let gone = child.id();
        child.wait().unwrap();
        fs::create_dir_all(d.join("locks")).unwrap();
        fs::write(d.join("locks/auto-RINCON_A.lock"), gone.to_string()).unwrap();
        let lock = take(&d, "RINCON_A").unwrap();
        assert!(lock.is_some(), "stale lock taken over");
        assert_eq!(fs::read_to_string(d.join("locks/auto-RINCON_A.lock")).unwrap(), std::process::id().to_string());
        drop(lock);
        assert!(!d.join("locks/auto-RINCON_A.lock").exists(), "released");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_that_is_still_being_written_counts_as_held() {
        let d = dir("fresh");
        fs::create_dir_all(d.join("locks")).unwrap();
        fs::write(d.join("locks/auto-RINCON_A.lock"), "").unwrap();
        assert!(take(&d, "RINCON_A").unwrap().is_none());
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
}
