//! Starting another sonostune on its own: the window from the icon, and the icon from the window. The new program is this
//! program again, with a command, so it is the same version and finds the same settings folder (the environment goes with it).

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::i18n::msg;
use crate::R;

/// A program started by `start`. It only says whether the program still runs; dropping it does not stop the program.
pub struct Started {
    done: Arc<AtomicBool>,
    #[cfg(all(test, unix))]
    id: u32,
}

impl Started {
    /// A program that is said to run, or not, for a test of what is done with one. Nothing is started.
    #[cfg(all(test, feature = "tray"))]
    pub fn pretend(running: bool) -> Started {
        Started {
            done: Arc::new(AtomicBool::new(!running)),
            #[cfg(all(test, unix))]
            id: 0,
        }
    }

    pub fn running(&self) -> bool {
        !self.done.load(Ordering::SeqCst)
    }
}

/// Start `sonostune <args>` and let it run on its own: it reads nothing, says nothing, and has no console window on Windows.
/// It has a process group of its own on Mac and Linux, so Ctrl-C in the terminal that started it does not reach it (and the
/// other way round).
pub fn start(args: &[&str]) -> R<Started> {
    let exe = std::env::current_exe().map_err(|e| msg!("launch-cant-find-program", why = crate::i18n::io_reason(&e)))?;
    spawn(&exe, args)
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

fn spawn(program: &Path, args: &[&str]) -> R<Started> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the program is a console program, and a console window must not flash up beside the icon.
        // CREATE_BREAKAWAY_FROM_JOB: an icon that Task Scheduler started is in the task's job object, and a program in a job
        // can be ended with it. A job that does not allow a breakaway refuses this flag, so it is tried without below.
        command.creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB);
    }
    #[cfg(windows)]
    let spawned = command.spawn().or_else(|_| {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
        command.spawn()
    });
    #[cfg(not(windows))]
    let spawned = command.spawn();
    let mut child = spawned.map_err(|e| msg!("launch-cant-start", why = crate::i18n::io_reason(&e)))?;
    let done = Arc::new(AtomicBool::new(false));
    let started = Started {
        done: done.clone(),
        #[cfg(all(test, unix))]
        id: child.id(),
    };
    // a program that ends is collected at once, so it does not stay behind as a zombie while this one keeps running
    std::thread::spawn(move || {
        let _ = child.wait();
        done.store(true, Ordering::SeqCst);
    });
    Ok(started)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn ps(field: &str, id: u32) -> String {
        let out = Command::new("ps").args(["-o", &format!("{field}="), "-p", &id.to_string()]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn wait_until(mut ok: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn a_program_that_is_not_there_is_said_in_our_words_not_the_systems() {
        let said = spawn(Path::new("/no/such/program/sonostune-x"), &[]).err().expect("nothing starts").to_string();
        assert!(said.contains("the file or folder is not there") && !said.contains("os error"), "{said}");
    }

    #[test]
    fn the_program_runs_in_a_group_of_its_own() {
        let p = spawn(Path::new("/bin/sleep"), &["5"]).unwrap();
        assert!(p.running());
        let group = ps("pgid", p.id);
        assert_eq!(group, p.id.to_string(), "its own group, led by itself");
        assert_ne!(group, unsafe { libc::getpgrp() }.to_string());
        unsafe { libc::kill(p.id as i32, libc::SIGTERM) };
        assert!(wait_until(|| !p.running()));
    }

    #[test]
    fn a_program_that_ends_is_collected_and_not_left_as_a_zombie() {
        let p = spawn(Path::new("/bin/sh"), &["-c", "exit 0"]).unwrap();
        assert!(wait_until(|| !p.running()), "the end is noticed");
        // nothing is left in the process table: a zombie would still show here, with a state starting with Z
        assert!(wait_until(|| ps("stat", p.id).is_empty()), "left behind: {}", ps("stat", p.id));
    }

    #[test]
    fn a_program_that_does_not_exist_is_an_error() {
        assert!(spawn(Path::new("/no/such/program"), &[]).is_err());
    }
}
