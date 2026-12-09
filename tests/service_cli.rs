//! The service commands, from the outside: the real program with SONOSTUNE_NO_NETWORK set, in a fresh temporary
//! settings folder. Every command that would touch the computer's login items, ask the system's tools or open a
//! connection to a speaker must refuse before it does, so none of this changes the machine it runs on.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-service-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).env("SONOSTUNE_LANGUAGE", "en").args(args).env("SONOSTUNE_NO_NETWORK", "1").env("SONOSTUNE_CONFIG", &self.0).env_remove("NO_COLOR").output().unwrap()
    }

    fn files(&self) -> Vec<String> {
        std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn install_remove_status_and_run_refuse_at_once_and_leave_the_settings_folder_empty() {
    let home = Home::new("refuse");
    for args in [&["service", "install"][..], &["service", "remove"], &["service", "status"], &["service"], &["service", "run"]] {
        let o = home.run(args);
        assert!(!o.status.success(), "{args:?} must refuse");
        let said = String::from_utf8_lossy(&o.stderr).to_string() + &String::from_utf8_lossy(&o.stdout);
        assert!(said.contains("SONOSTUNE_NO_NETWORK"), "{args:?} says why: {said}");
        assert!(o.stdout.is_empty(), "{args:?} printed nothing before it refused: {said}");
    }
    assert!(home.files().is_empty(), "nothing was written: {:?}", home.files());
}

#[test]
fn pause_and_resume_only_write_a_note_in_the_settings_folder() {
    let home = Home::new("pause");
    let paused = home.run(&["service", "pause", "5"]);
    assert!(paused.status.success(), "{}", String::from_utf8_lossy(&paused.stderr));
    assert!(!home.files().is_empty(), "the pause is a note in the folder");
    let resumed = home.run(&["service", "resume"]);
    assert!(resumed.status.success(), "{}", String::from_utf8_lossy(&resumed.stderr));
}
