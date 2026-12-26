//! Back up and put back, for the command line and the window: the real speakers and files behind app/backup.rs.

use std::path::Path;

use crate::adapters::store::{BackupDisk, FileStore};
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::backup::{self, Plan, Report};
use crate::app::coded::{Code, Coded};
use crate::domain::backup::Backup;
use crate::app::ports::{AlarmClock, Speaker};
use crate::app::recover::unix_now;
use crate::domain::{shell, Player};
use crate::i18n::msg;
use crate::R;

/// Read and check a backup file. It touches no speaker.
pub fn read(file: &Path) -> R<Backup> {
    backup::load(&BackupDisk, file)
}

/// Where the window puts a backup in the folder the person picked: the usual name, or the first one with a number
/// after it that is not taken. A file that is there is never replaced.
pub fn new_file_in(dir: &Path) -> std::path::PathBuf {
    let name = |n: u32| if n == 1 { backup::DEFAULT_FILE.to_string() } else { format!("sonostune-backup-{n}.txt") };
    (1..1000).map(|n| dir.join(name(n))).find(|p| !p.exists()).unwrap_or_else(|| dir.join(backup::DEFAULT_FILE))
}

/// Every room of the house, as speakers. A plan is made for these rooms in this order, so the same
/// list (the same players) is used to write it.
pub struct House {
    speakers: Vec<UpnpSpeaker>,
}

impl House {
    pub fn new(players: Vec<Player>) -> House {
        House { speakers: players.into_iter().map(UpnpSpeaker::new).collect() }
    }

    fn rooms(&self) -> Vec<&dyn Speaker> {
        self.speakers.iter().map(|s| s as &dyn Speaker).collect()
    }

    /// Any room answers for the alarms and the layout of the whole house.
    fn clock(&self) -> R<&dyn AlarmClock> {
        self.speakers.first().map(|s| s as &dyn AlarmClock).ok_or_else(|| msg!("backup-no-rooms").into())
    }

    /// Write a backup to a new file, and say what is in it. When some part could not be read the file is still
    /// written, and the answer is an error that lists what is missing, so a script notices.
    pub fn back_up(&self, path: &Path) -> R<String> {
        let taken = backup::take(&self.rooms(), self.clock()?, &FileStore::open(), unix_now())?;
        backup::save(&BackupDisk, path, &taken.backup)?;
        let b = &taken.backup;
        let shown = path.display().to_string();
        let command = restore_command(path);
        let said = msg!("backup-saved", file = shown, rooms = (b.rooms.len() as i64), profiles = (b.profiles.len() as i64), alarms = (b.alarms.len() as i64), command = command);
        if taken.problems.is_empty() {
            return Ok(said);
        }
        Err(Coded::boxed(Code::PartlyDone, format!("{said}\n{}\n{}", taken.problems.join("\n"), msg!("backup-some-missing"))))
    }

    /// Read every room and make the text of a backup file for the phone's picker. Nothing is written.
    pub fn make_for_phone(&self) -> R<crate::app::phone_backup::Made> {
        crate::app::phone_backup::make(&self.rooms(), self.clock()?, &FileStore::open(), unix_now())
    }

    /// Say what putting a backup back would change. Nothing is written.
    pub fn plan(&self, b: &Backup) -> R<Plan> {
        Ok(backup::plan(b, &self.rooms(), self.clock()?, &FileStore::open()))
    }

    /// Write a plan that was made for this house, after the person agreed to it.
    /// `stop` ends it early, putting back what was written (Ctrl-C).
    pub fn put_back(&self, plan: &Plan, stop: &backup::Stopper) -> R<String> {
        let report: Report = backup::apply(plan, &self.rooms(), self.clock()?, &FileStore::open(), stop);
        if report.is_ok() {
            Ok(report.text())
        } else {
            Err(Coded::boxed(stopped_code(&report), report.text()))
        }
    }
}

/// The code of a restore that stopped: a script can tell one that changed nothing from one that stopped halfway.
fn stopped_code(report: &Report) -> Code {
    if report.untouched { Code::Failed } else { Code::PartlyDone }
}

/// The command that puts a backup back, from the folder it was made in.
fn restore_command(path: &Path) -> String {
    if backup::is_default(path) {
        "sonostune restore".to_string()
    } else {
        shell::line("sonostune restore", &path.display().to_string(), "", shell::quoted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restore_that_changed_nothing_has_another_code_than_one_that_stopped_halfway() {
        assert_eq!(stopped_code(&Report { untouched: true, ..Default::default() }), Code::Failed);
        assert_eq!(stopped_code(&Report::default()), Code::PartlyDone);
    }

    #[test]
    fn the_command_that_puts_a_backup_back_can_be_pasted() {
        assert_eq!(restore_command(Path::new("house.txt")), "sonostune restore house.txt");
        assert_eq!(restore_command(Path::new("-house.txt")), "sonostune restore -- -house.txt");
        for odd in ["my house.txt", "$HOME.txt"] {
            assert_eq!(restore_command(Path::new(odd)), format!("sonostune restore {}", shell::shell_word(odd)));
        }
    }

    #[test]
    fn the_window_never_picks_a_name_that_is_taken() {
        let dir = std::env::temp_dir().join(format!("sonostune-backup-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(new_file_in(&dir), dir.join("sonostune-backup.txt"));
        std::fs::write(dir.join("sonostune-backup.txt"), "x").unwrap();
        assert_eq!(new_file_in(&dir), dir.join("sonostune-backup-2.txt"));
        std::fs::write(dir.join("sonostune-backup-2.txt"), "x").unwrap();
        assert_eq!(new_file_in(&dir), dir.join("sonostune-backup-3.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
