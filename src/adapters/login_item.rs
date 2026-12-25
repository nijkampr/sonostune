//! The login item of each system: what makes a sonostune job start at sign-in (the background service, or the small remote's
//! icon: see `domain::service::Job`), written where the system looks for it and, for a job that starts now, started with the
//! system's own tool. A Mac gets a LaunchAgent in the person's own
//! `~/Library/LaunchAgents`, Linux a user unit in `~/.config/systemd/user` (the service) or an autostart entry of the desktop in
//! `~/.config/autostart` (the icon, which needs the desktop's environment), Windows a task that runs when this
//! person signs in. None of them needs admin rights, and removing one takes away everything it made.
//!
//! The text is made in `domain::service`. The system's tools (`launchctl`, `systemctl`, `schtasks`) are called
//! through a `Runner`, so a test reads and writes a temporary folder and runs nothing.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use crate::app::service::{Installed, LoginItem};
use crate::domain::service::{desktop_entry, desktop_exec, mac_plist, systemd_unit, systemd_word, task_command, windows_task_xml, xml_escape, Job, Linux};
use crate::i18n::msg;
use crate::R;

/// What a system tool answered.
pub struct Ran {
    pub ok: bool,
    /// What it said, whole, for the person when it did not accept the call.
    pub said: String,
}

/// Runs the system's own tools.
pub trait Runner: Send + Sync {
    fn run(&self, program: &str, args: &[String]) -> R<Ran>;
}

/// The real thing: starts the program and waits for it.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[String]) -> R<Ran> {
        let out = Command::new(program).args(args).output().map_err(|e| msg!("service-cant-run", program = program, why = crate::i18n::io_reason(&e)))?;
        let mut said = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !err.is_empty() {
            said = if said.is_empty() { err } else { format!("{said} {err}") };
        }
        Ok(Ran { ok: out.status.success(), said })
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// A tool that did not accept the call: its own words, and where to look next.
fn refused(job: &Job, program: &str, ran: &Ran) -> Box<dyn std::error::Error + Send + Sync> {
    // one line is enough for a person, and it keeps a long answer out of the message
    let said: String = ran.said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
    msg!("service-system-said", program = program, said = said.as_str(), command = job.status).into()
}

/// The program as the text the files hold it.
fn text_of(exe: &Path) -> String {
    exe.to_string_lossy().into_owned()
}

fn write_file(path: &Path, bytes: &[u8]) -> R<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| msg!("service-cant-write", file = path.display().to_string(), why = crate::i18n::io_reason(&e)))?;
    }
    let said = |e: std::io::Error| -> Box<dyn std::error::Error + Send + Sync> { msg!("service-cant-write", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into() };
    let mut file = private_options().write(true).create(true).truncate(true).open(path).map_err(said)?;
    // a file that was there already keeps its old mode when it is opened, so set it too
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600)).map_err(said)?;
    }
    file.write_all(bytes).map_err(said)
}

/// Writes a file that must not be there yet, so a file or a link someone else left at that name is never followed or overwritten.
fn write_new_file(path: &Path, bytes: &[u8]) -> R<()> {
    let said = |e: std::io::Error| -> Box<dyn std::error::Error + Send + Sync> { msg!("service-cant-write", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into() };
    let mut file = private_options().write(true).create_new(true).open(path).map_err(said)?;
    if let Err(e) = file.write_all(bytes) {
        // the file is ours, made a moment ago: do not leave half of it behind
        drop(file);
        let _ = fs::remove_file(path);
        return Err(said(e));
    }
    Ok(())
}

/// Open options for a file only this person may read or write (on Windows the folder's own rights apply).
fn private_options() -> fs::OpenOptions {
    #[allow(unused_mut)] // only changed on Unix
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// Delete a file; one that is not there is not a problem.
fn delete_file(path: &Path) -> R<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(msg!("service-cant-remove", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into()),
    }
}

fn read_file(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// A Mac: a LaunchAgent, started with `launchctl` in the person's own session.
pub struct MacItem {
    pub job: &'static Job,
    pub home: PathBuf,
    pub runner: Arc<dyn Runner>,
}

impl MacItem {
    fn file(&self) -> PathBuf {
        self.home.join("Library").join("LaunchAgents").join(format!("{}.plist", self.job.label))
    }

    fn domain(&self) -> R<String> {
        let ran = self.runner.run("id", &args(&["-u"]))?;
        let uid = ran.said.trim();
        if !ran.ok || uid.is_empty() || !uid.chars().all(|c| c.is_ascii_digit()) {
            return Err(refused(self.job, "id", &ran));
        }
        Ok(format!("gui/{uid}"))
    }
}

impl LoginItem for MacItem {
    fn check(&self, exe: &Path) -> R<Installed> {
        Ok(match read_file(&self.file()) {
            None => Installed::No,
            Some(t) if t.contains(&format!("<string>{}</string>", xml_escape(&text_of(exe)))) => {
                // the file is right: is the system running it? (when that can't be asked, the file is taken at its word)
                // an item that is not started now is loaded by the system at the next sign-in: there is nothing more to ask
                let loaded = !self.job.now || self.domain().and_then(|d| self.runner.run("launchctl", &args(&["print", &format!("{d}/{}", self.job.label)]))).map_or(true, |ran| ran.ok);
                if loaded { Installed::Yes } else { Installed::Unloaded }
            }
            Some(_) => Installed::Stale,
        })
    }

    fn install(&self, exe: &Path) -> R<()> {
        let file = self.file();
        let was = read_file(&file);
        if !self.job.now {
            // the system loads it at the next sign-in: nothing is started or stopped now
            return write_file(&file, mac_plist(self.job, &text_of(exe)).as_bytes());
        }
        let domain = self.domain()?;
        write_file(&file, mac_plist(self.job, &text_of(exe)).as_bytes())?;
        // an older copy is let go of first, so the new one starts (a failure only means it was not loaded)
        let _ = self.runner.run("launchctl", &args(&["bootout", &format!("{domain}/{}", self.job.label)]));
        let ran = self.runner.run("launchctl", &args(&["bootstrap", &domain, &file.to_string_lossy()]))?;
        if !ran.ok {
            // nothing is left of a try that did not work
            match was {
                Some(old) => write_file(&file, old.as_bytes())?,
                None => delete_file(&file)?,
            }
            return Err(refused(self.job, "launchctl", &ran));
        }
        Ok(())
    }

    fn remove(&self) -> R<()> {
        // a job that is not started now is not stopped now either: a running icon stays
        if self.job.now {
            if let Ok(domain) = self.domain() {
                let _ = self.runner.run("launchctl", &args(&["bootout", &format!("{domain}/{}", self.job.label)]));
            }
        }
        delete_file(&self.file())
    }
}

/// Linux: a systemd user unit (a job with no screen: the service).
pub struct LinuxItem {
    pub job: &'static Job,
    /// The person's config folder (`$XDG_CONFIG_HOME`, or `~/.config`).
    pub config: PathBuf,
    pub runner: Arc<dyn Runner>,
}

impl LinuxItem {
    /// The name of the unit (a job that is not a unit never gets here: `for_this_system` picks the item by the job).
    fn unit(&self) -> &'static str {
        match self.job.linux {
            Linux::Unit { name, .. } => name,
            Linux::Autostart { file, .. } => file,
        }
    }

    fn file(&self) -> PathBuf {
        self.config.join("systemd").join("user").join(self.unit())
    }

    fn ctl(&self, rest: &[&str]) -> R<Ran> {
        let mut all = vec!["--user"];
        all.extend_from_slice(rest);
        self.runner.run("systemctl", &args(&all))
    }
}

impl LoginItem for LinuxItem {
    fn check(&self, exe: &Path) -> R<Installed> {
        let line = format!("ExecStart={} {} {}", systemd_word(&text_of(exe)), self.job.args[0], self.job.args[1]);
        Ok(match read_file(&self.file()) {
            None => Installed::No,
            Some(t) if t.lines().any(|l| l == line) => {
                let enabled = self.ctl(&["is-enabled", self.unit()]).map_or(true, |ran| ran.ok);
                if enabled { Installed::Yes } else { Installed::Unloaded }
            }
            Some(_) => Installed::Stale,
        })
    }

    fn install(&self, exe: &Path) -> R<()> {
        let file = self.file();
        let was = read_file(&file);
        write_file(&file, systemd_unit(self.job, &text_of(exe)).as_bytes())?;
        // `--now` starts it too
        let enable: &[&str] = &["enable", "--now", self.unit()];
        let done = self.ctl(&["daemon-reload"]).and_then(|ran| if ran.ok { self.ctl(enable) } else { Ok(ran) });
        match done {
            Ok(ran) if ran.ok => Ok(()),
            other => {
                match was {
                    Some(old) => write_file(&file, old.as_bytes())?,
                    None => delete_file(&file)?,
                }
                let _ = self.ctl(&["daemon-reload"]);
                match other {
                    Ok(ran) => Err(refused(self.job, "systemctl", &ran)),
                    Err(e) => Err(e),
                }
            }
        }
    }

    fn remove(&self) -> R<()> {
        // a failure here only means it was not enabled
        let _ = self.ctl(&["disable", "--now", self.unit()]);
        delete_file(&self.file())?;
        let _ = self.ctl(&["daemon-reload"]);
        Ok(())
    }
}

/// Linux: an autostart entry of the desktop (a job with an icon: the small remote). The desktop starts it when the session starts,
/// in the session's own environment, so a window the icon opens finds the display. A unit would start before that and, when the
/// icon ends, the system would end everything it started. No tool runs for it: it is a file that is written or deleted, and that the
/// desktop's own list of startup programs shows and can switch off (`Hidden=true`, or `X-GNOME-Autostart-enabled=false`).
pub struct AutostartItem {
    pub job: &'static Job,
    /// The person's config folder (`$XDG_CONFIG_HOME`, or `~/.config`).
    pub config: PathBuf,
}

/// What a key of a desktop entry says, in the `[Desktop Entry]` group only (the same key in another group is another thing). The
/// Desktop Entry Specification allows spaces around the `=`, so they are not part of the key or the value.
fn desktop_values(text: &str, key: &str) -> Vec<String> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if inside {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    found.push(v.trim().to_string());
                }
            }
        }
    }
    found
}

impl AutostartItem {
    fn file(&self) -> PathBuf {
        let name = match self.job.linux {
            Linux::Autostart { file, .. } => file,
            Linux::Unit { name, .. } => name,
        };
        self.config.join("autostart").join(name)
    }
}

impl LoginItem for AutostartItem {
    fn check(&self, exe: &Path) -> R<Installed> {
        let want = desktop_exec(self.job, &text_of(exe));
        let want = want.strip_prefix("Exec=").unwrap_or(&want);
        Ok(match read_file(&self.file()) {
            None => Installed::No,
            Some(t) if desktop_values(&t, "Exec").iter().any(|v| v == want) => {
                // switched off in the desktop's list of startup programs: the file is still right
                let off = desktop_values(&t, "Hidden").iter().any(|v| v == "true") || desktop_values(&t, "X-GNOME-Autostart-enabled").iter().any(|v| v == "false");
                if off { Installed::Unloaded } else { Installed::Yes }
            }
            Some(_) => Installed::Stale,
        })
    }

    fn install(&self, exe: &Path) -> R<()> {
        // nothing is started now: the desktop starts it with the next session
        write_file(&self.file(), desktop_entry(self.job, &text_of(exe)).as_bytes())
    }

    fn remove(&self) -> R<()> {
        // a running icon is left alone
        delete_file(&self.file())
    }
}

/// Windows: a task that runs when this person signs in.
pub struct WindowsItem {
    pub job: &'static Job,
    /// `DOMAIN\\name`.
    pub user: String,
    /// Where the task's XML is put for `schtasks` to read, and taken away again.
    pub scratch: PathBuf,
    pub runner: Arc<dyn Runner>,
}

/// The XML as the bytes `schtasks` reads: UTF-16, little endian, with its mark.
fn utf16(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

impl LoginItem for WindowsItem {
    fn check(&self, exe: &Path) -> R<Installed> {
        // asked through cmd with the UTF-8 code page, so a path with a letter that is not ASCII comes back as it was written
        let ran = self.runner.run("cmd", &args(&["/c", &format!("chcp 65001>nul&&schtasks /Query /TN {} /XML", self.job.task)]))?;
        if !ran.ok {
            return Ok(Installed::No);
        }
        // the program is read back from the task and compared as a path (Windows ignores case), not as text of XML
        Ok(match task_command(&ran.said) {
            Some(found) if found.to_lowercase() == text_of(exe).to_lowercase() => Installed::Yes,
            _ => Installed::Stale,
        })
    }

    fn install(&self, exe: &Path) -> R<()> {
        write_new_file(&self.scratch, &utf16(&windows_task_xml(self.job, &text_of(exe), &self.user)))?;
        let made = self.runner.run("schtasks", &args(&["/Create", "/TN", self.job.task, "/XML", &self.scratch.to_string_lossy(), "/F"]));
        // the file was only for this call
        let gone = delete_file(&self.scratch);
        let ran = made?;
        if !ran.ok {
            return Err(refused(self.job, "schtasks", &ran));
        }
        gone?;
        // start it now, as the sign-in will: a failure here leaves a task that works at the next sign-in
        if self.job.now {
            let _ = self.runner.run("schtasks", &args(&["/Run", "/TN", self.job.task]));
        }
        Ok(())
    }

    fn remove(&self) -> R<()> {
        // a job that is not started now is not stopped now either: a running icon stays
        if self.job.now {
            let _ = self.runner.run("schtasks", &args(&["/End", "/TN", self.job.task]));
        }
        let ran = self.runner.run("schtasks", &args(&["/Delete", "/TN", self.job.task, "/F"]))?;
        if ran.ok {
            Ok(())
        } else {
            Err(refused(self.job, "schtasks", &ran))
        }
    }
}

/// A number that is different on every call, for a file name nobody can guess.
fn unique() -> String {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{nanos}-{}", COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// The login item of a job on the system this runs on, for this person.
pub fn for_this_system(job: &'static Job) -> R<Box<dyn LoginItem>> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let runner: Arc<dyn Runner> = Arc::new(SystemRunner);
    if cfg!(target_os = "macos") {
        let home = env("HOME").ok_or_else(|| msg!("service-no-home"))?;
        Ok(Box::new(MacItem { job, home, runner }))
    } else if cfg!(target_os = "windows") {
        let name = std::env::var("USERNAME").map_err(|_| msg!("service-no-home"))?;
        let user = match std::env::var("USERDOMAIN") {
            Ok(domain) if !domain.is_empty() => format!("{domain}\\{name}"),
            _ => name,
        };
        Ok(Box::new(WindowsItem { job, user, scratch: std::env::temp_dir().join(format!("sonostune-task-{}-{}.xml", std::process::id(), unique())), runner }))
    } else if cfg!(target_os = "linux") {
        let config = env("XDG_CONFIG_HOME").filter(|p| p.is_absolute()).or_else(|| env("HOME").map(|h| h.join(".config"))).ok_or_else(|| msg!("service-no-home"))?;
        Ok(match job.linux {
            Linux::Unit { .. } => Box::new(LinuxItem { job, config, runner }),
            Linux::Autostart { .. } => Box::new(AutostartItem { job, config }),
        })
    } else {
        Err(msg!("service-unsupported", command = crate::app::service::RUN).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::service::{SERVICE, TRAY};
    use std::sync::Mutex;

    /// Remembers every call and answers as told. Never starts anything.
    struct Fake {
        calls: Mutex<Vec<String>>,
        /// The first word after the program that makes it answer no.
        no_to: Option<&'static str>,
        said: &'static str,
    }

    impl Fake {
        fn new() -> Arc<Fake> {
            Arc::new(Fake { calls: Mutex::default(), no_to: None, said: "" })
        }
        fn saying(said: &'static str) -> Arc<Fake> {
            Arc::new(Fake { calls: Mutex::default(), no_to: None, said })
        }
        fn failing(word: &'static str) -> Arc<Fake> {
            Arc::new(Fake { calls: Mutex::default(), no_to: Some(word), said: "Operation not permitted" })
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for Fake {
        fn run(&self, program: &str, args: &[String]) -> R<Ran> {
            self.calls.lock().unwrap().push(format!("{program} {}", args.join(" ")));
            if program == "id" {
                return Ok(Ran { ok: true, said: "501".into() });
            }
            let no = self.no_to.is_some_and(|w| args.iter().any(|a| a == w));
            Ok(Ran { ok: !no, said: self.said.into() })
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sonostune-login-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn a_mac_gets_one_launch_agent_in_the_home_folder_and_it_goes_again() {
        let home = temp("mac");
        let run = Fake::new();
        let item = MacItem { job: &SERVICE, home: home.clone(), runner: run.clone() };
        let exe = Path::new("/Applications/sonostune.app/Contents/MacOS/sonostune");
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        item.install(exe).unwrap();
        let plist = home.join("Library/LaunchAgents").join(format!("{}.plist", SERVICE.label));
        assert!(fs::read_to_string(&plist).unwrap().contains("/Applications/sonostune.app/Contents/MacOS/sonostune"));
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        assert_eq!(files_under(&home), vec![plist.clone()]);
        let calls = run.calls();
        // compared as paths: Windows spells the separators of a joined path in two ways
        assert!(calls.iter().any(|c| c.strip_prefix("launchctl bootstrap gui/501 ").is_some_and(|p| Path::new(p) == plist)), "{calls:?}");
        // twice is the same one file
        item.install(exe).unwrap();
        assert_eq!(files_under(&home), vec![plist.clone()]);
        // the app moved: it is told apart, and one more install points it right
        let moved = Path::new("/Users/me/sonostune");
        assert_eq!(item.check(moved).unwrap(), Installed::Stale);
        item.install(moved).unwrap();
        assert_eq!(item.check(moved).unwrap(), Installed::Yes);
        item.remove().unwrap();
        assert!(files_under(&home).is_empty(), "{:?}", files_under(&home));
        assert!(run.calls().iter().any(|c| c == "launchctl bootout gui/501/io.github.nijkampr.sonostune.service"));
        // removing what is not there is fine
        item.remove().unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_mac_that_says_no_is_left_as_it_was() {
        let home = temp("mac-no");
        let item = MacItem { job: &SERVICE, home: home.clone(), runner: Fake::failing("bootstrap") };
        let e = item.install(Path::new("/x/sonostune")).unwrap_err().to_string();
        assert!(e.contains("launchctl did not accept it: Operation not permitted") && e.contains("sonostune service status"), "{e}");
        assert!(files_under(&home).is_empty(), "a try that failed leaves no file");
        // an older install that was there stays as it was
        let old = MacItem { job: &SERVICE, home: home.clone(), runner: Fake::new() };
        old.install(Path::new("/old/sonostune")).unwrap();
        let again = MacItem { job: &SERVICE, home: home.clone(), runner: Fake::failing("bootstrap") };
        assert!(again.install(Path::new("/new/sonostune")).is_err());
        assert_eq!(again.check(Path::new("/old/sonostune")).unwrap(), Installed::Yes);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn linux_gets_one_user_unit_and_the_enable_goes_with_it() {
        let config = temp("linux");
        let run = Fake::new();
        let item = LinuxItem { job: &SERVICE, config: config.clone(), runner: run.clone() };
        let exe = Path::new("/opt/my apps/sonostune");
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        item.install(exe).unwrap();
        item.install(exe).unwrap();
        let unit = config.join("systemd/user/sonostune.service");
        assert_eq!(files_under(&config), vec![unit.clone()]);
        assert!(fs::read_to_string(&unit).unwrap().contains("ExecStart=\"/opt/my apps/sonostune\" service run\n"));
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        assert_eq!(item.check(Path::new("/elsewhere/sonostune")).unwrap(), Installed::Stale);
        let calls = run.calls();
        assert!(calls.contains(&"systemctl --user enable --now sonostune.service".to_string()), "{calls:?}");
        assert!(calls.iter().all(|c| !c.contains("sudo") && !c.contains("--system")), "{calls:?}");
        item.remove().unwrap();
        assert!(files_under(&config).is_empty());
        assert!(run.calls().contains(&"systemctl --user disable --now sonostune.service".to_string()));
        item.remove().unwrap();
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn an_item_that_is_there_but_not_loaded_is_told_apart_and_loaded_again() {
        let home = temp("mac-unloaded");
        let exe = Path::new("/x/sonostune");
        MacItem { job: &SERVICE, home: home.clone(), runner: Fake::new() }.install(exe).unwrap();
        let item = MacItem { job: &SERVICE, home: home.clone(), runner: Fake::failing("print") };
        assert_eq!(item.check(exe).unwrap(), Installed::Unloaded);
        // the repair is the same install: the file is written again and loaded
        let run = Fake::new();
        let again = MacItem { job: &SERVICE, home: home.clone(), runner: run.clone() };
        again.install(exe).unwrap();
        assert!(run.calls().iter().any(|c| c.starts_with("launchctl bootstrap gui/501 ")), "{:?}", run.calls());
        assert_eq!(again.check(exe).unwrap(), Installed::Yes);
        let _ = fs::remove_dir_all(&home);
        let config = temp("linux-unloaded");
        LinuxItem { job: &SERVICE, config: config.clone(), runner: Fake::new() }.install(exe).unwrap();
        assert_eq!(LinuxItem { job: &SERVICE, config: config.clone(), runner: Fake::failing("is-enabled") }.check(exe).unwrap(), Installed::Unloaded);
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn a_task_for_a_path_with_letters_and_quotes_is_not_stale_for_ever() {
        let exe = Path::new("C:\\Users\\Zoë\\O'Neil\\sonostune.exe");
        let has: &'static str = Box::leak(windows_task_xml(&SERVICE, &exe.to_string_lossy(), "PC\\zoe").into_boxed_str());
        let dir = temp("win-utf");
        let item = WindowsItem { job: &SERVICE, user: "PC\\zoe".into(), scratch: dir.join("t.xml"), runner: Fake::saying(has) };
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn linux_without_a_user_manager_leaves_no_unit() {
        let config = temp("linux-no");
        let item = LinuxItem { job: &SERVICE, config: config.clone(), runner: Fake::failing("enable") };
        let e = item.install(Path::new("/x/sonostune")).unwrap_err().to_string();
        assert!(e.contains("systemctl did not accept it"), "{e}");
        assert!(files_under(&config).is_empty());
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn windows_makes_a_task_from_a_temporary_file_that_is_taken_away_again() {
        let dir = temp("win");
        let scratch = dir.join("task.xml");
        let run = Fake::new();
        let item = WindowsItem { job: &SERVICE, user: "PC\\rene".into(), scratch: scratch.clone(), runner: run.clone() };
        item.install(Path::new("C:\\Apps\\sonostune.exe")).unwrap();
        assert!(!scratch.exists(), "the file for schtasks is gone");
        let calls = run.calls();
        assert!(calls.iter().any(|c| c.starts_with("schtasks /Create /TN sonostune /XML ") && c.ends_with(" /F")), "{calls:?}");
        assert!(calls.contains(&"schtasks /Run /TN sonostune".to_string()), "{calls:?}");
        assert!(calls.iter().all(|c| !c.contains("/RU") && !c.contains("/RL HIGHEST")), "no other user, no admin: {calls:?}");
        item.remove().unwrap();
        assert!(run.calls().contains(&"schtasks /Delete /TN sonostune /F".to_string()));
        assert!(files_under(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_reads_what_the_task_starts_and_says_when_it_was_refused() {
        let exe = Path::new("C:\\Apps\\sonostune.exe");
        let xml = windows_task_xml(&SERVICE, "C:\\Apps\\sonostune.exe", "PC\\rene");
        let has: &'static str = Box::leak(xml.into_boxed_str());
        let dir = temp("win-q");
        let item = WindowsItem { job: &SERVICE, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: Fake::saying(has) };
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        assert_eq!(item.check(Path::new("c:\\apps\\SONOSTUNE.exe")).unwrap(), Installed::Yes, "Windows paths ignore case");
        assert_eq!(item.check(Path::new("D:\\Other\\sonostune.exe")).unwrap(), Installed::Stale);
        let none = WindowsItem { job: &SERVICE, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: Fake::failing("/c") };
        assert_eq!(none.check(exe).unwrap(), Installed::No);
        let denied = WindowsItem { job: &SERVICE, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: Fake::failing("/Create") };
        assert!(denied.install(exe).unwrap_err().to_string().contains("schtasks did not accept it"));
        assert!(!dir.join("t.xml").exists(), "also after a refusal");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_never_writes_over_a_file_that_is_already_at_the_scratch_name() {
        let dir = temp("win-there");
        let scratch = dir.join("task.xml");
        fs::write(&scratch, "someone else's file").unwrap();
        let run = Fake::new();
        let item = WindowsItem { job: &SERVICE, user: "PC\\rene".into(), scratch: scratch.clone(), runner: run.clone() };
        assert!(item.install(Path::new("C:\\Apps\\sonostune.exe")).is_err());
        assert_eq!(fs::read_to_string(&scratch).unwrap(), "someone else's file", "not overwritten and not deleted");
        assert!(run.calls().is_empty(), "schtasks never read it: {:?}", run.calls());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_scratch_names_are_never_the_same() {
        assert_ne!(unique(), unique());
    }

    #[cfg(unix)]
    #[test]
    fn the_files_for_the_system_are_only_for_this_person_also_when_they_were_there_before() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("private");
        let file = dir.join("a").join("item.plist");
        write_file(&file, b"one").unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
        write_file(&file, b"two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "not group writable");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_task_file_is_utf16_with_its_mark() {
        assert_eq!(utf16("a"), vec![0xFF, 0xFE, b'a', 0]);
    }

    #[test]
    fn the_icons_item_on_a_mac_is_one_more_file_and_runs_no_tool() {
        let home = temp("mac-tray");
        let exe = Path::new("/Applications/sonostune.app/Contents/MacOS/sonostune");
        let service_run = Fake::new();
        let service = MacItem { job: &SERVICE, home: home.clone(), runner: service_run.clone() };
        service.install(exe).unwrap();
        let service_file = home.join("Library/LaunchAgents").join(format!("{}.plist", SERVICE.label));
        let before = fs::read(&service_file).unwrap();
        let run = Fake::new();
        let item = MacItem { job: &TRAY, home: home.clone(), runner: run.clone() };
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        item.install(exe).unwrap();
        let tray_file = home.join("Library/LaunchAgents").join(format!("{}.plist", TRAY.label));
        assert_ne!(tray_file, service_file);
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        assert!(run.calls().is_empty(), "nothing is loaded or stopped now: {:?}", run.calls());
        assert!(fs::read_to_string(&tray_file).unwrap().contains("<string>--at-sign-in</string>"));
        // the service's file and its tools are as they were
        assert_eq!(fs::read(&service_file).unwrap(), before);
        assert_eq!(service.check(exe).unwrap(), Installed::Yes);
        // the app moved: told apart, and one install points it right
        assert_eq!(item.check(Path::new("/Users/me/sonostune")).unwrap(), Installed::Stale);
        item.remove().unwrap();
        assert!(run.calls().is_empty(), "a running icon is left alone: {:?}", run.calls());
        assert_eq!(files_under(&home), vec![service_file.clone()]);
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        assert_eq!(fs::read(&service_file).unwrap(), before);
        // taking away what is not there is fine
        item.remove().unwrap();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_icons_item_on_linux_is_an_autostart_file_and_runs_no_tool() {
        let config = temp("linux-tray");
        let exe = Path::new("/opt/sono/sonostune");
        let run = Fake::new();
        let service = LinuxItem { job: &SERVICE, config: config.clone(), runner: run.clone() };
        service.install(exe).unwrap();
        let service_unit = config.join("systemd/user/sonostune.service");
        let before = fs::read(&service_unit).unwrap();
        let calls_before = run.calls();
        let item = AutostartItem { job: &TRAY, config: config.clone() };
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        item.install(exe).unwrap();
        let file = config.join("autostart/sonostune-tray.desktop");
        assert!(fs::read_to_string(&file).unwrap().contains("\nExec=\"/opt/sono/sonostune\" tray --at-sign-in\n"));
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        // the app moved: told apart
        assert_eq!(item.check(Path::new("/elsewhere/sonostune")).unwrap(), Installed::Stale);
        // no tool ran for the icon (the fake is the service's too, and saw nothing new)
        assert_eq!(run.calls(), calls_before);
        item.remove().unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::No);
        assert_eq!(files_under(&config), vec![service_unit.clone()]);
        assert_eq!(fs::read(&service_unit).unwrap(), before);
        assert_eq!(run.calls(), calls_before);
        // taking away what is not there is fine
        item.remove().unwrap();
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn an_autostart_entry_the_desktop_switched_off_is_told_apart_either_way_it_does_it() {
        let config = temp("linux-tray-off");
        let exe = Path::new("/opt/sono/sonostune");
        let item = AutostartItem { job: &TRAY, config: config.clone() };
        item.install(exe).unwrap();
        let file = config.join("autostart/sonostune-tray.desktop");
        let on = fs::read_to_string(&file).unwrap();
        for line in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
            fs::write(&file, format!("{on}{line}\n")).unwrap();
            assert_eq!(item.check(exe).unwrap(), Installed::Unloaded, "{line}");
        }
        // switched on explicitly, or Hidden=false: still on
        for line in ["Hidden=false", "X-GNOME-Autostart-enabled=true"] {
            fs::write(&file, format!("{on}{line}\n")).unwrap();
            assert_eq!(item.check(exe).unwrap(), Installed::Yes, "{line}");
        }
        // the specification allows spaces around the = , and the keys count only in the entry's own group
        for line in ["Hidden = true", "  X-GNOME-Autostart-enabled  =  false  "] {
            fs::write(&file, format!("{on}{line}\n")).unwrap();
            assert_eq!(item.check(exe).unwrap(), Installed::Unloaded, "{line:?}");
        }
        fs::write(&file, format!("{on}\n[Desktop Action other]\nHidden=true\n")).unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::Yes, "a key of another group says nothing about the entry");
        fs::write(&file, on.replace("Exec=", "Exec = ")).unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::Yes, "spaces around the = of Exec");
        // another program in it counts as moved, also when it is switched off
        fs::write(&file, format!("{}Hidden=true\n", on.replace("/opt/sono/sonostune", "/other/sonostune"))).unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::Stale);
        // one install makes it right and on again
        item.install(exe).unwrap();
        assert_eq!(item.check(exe).unwrap(), Installed::Yes);
        assert_eq!(fs::read_to_string(&file).unwrap(), on);
        let _ = fs::remove_dir_all(&config);
    }

    #[test]
    fn the_icon_gets_an_autostart_entry_and_the_service_a_unit() {
        // `for_this_system` picks the item by this
        assert!(matches!(SERVICE.linux, Linux::Unit { .. }) && matches!(TRAY.linux, Linux::Autostart { .. }));
    }

    #[test]
    fn the_icons_task_on_windows_has_its_own_name_and_is_neither_run_nor_ended() {
        let dir = temp("win-tray");
        let run = Fake::new();
        let item = WindowsItem { job: &TRAY, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: run.clone() };
        item.install(Path::new("C:\\Apps\\sonostune.exe")).unwrap();
        item.remove().unwrap();
        let calls = run.calls();
        assert!(calls.iter().any(|c| c.starts_with("schtasks /Create /TN sonostune-tray /XML ") && c.ends_with(" /F")), "{calls:?}");
        assert!(calls.contains(&"schtasks /Delete /TN sonostune-tray /F".to_string()), "{calls:?}");
        assert!(calls.iter().all(|c| !c.contains("/Run") && !c.contains("/End") && !c.contains("/TN sonostune ")), "{calls:?}");
        // it asks for its own task, never the service's
        let ask = WindowsItem { job: &TRAY, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: run.clone() };
        let _ = ask.check(Path::new("C:\\Apps\\sonostune.exe"));
        assert!(run.calls().last().unwrap().contains("/Query /TN sonostune-tray /XML"), "{:?}", run.calls());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refusal_of_the_icons_item_points_at_the_icons_own_status_command() {
        let dir = temp("win-tray-no");
        let item = WindowsItem { job: &TRAY, user: "PC\\rene".into(), scratch: dir.join("t.xml"), runner: Fake::failing("/Create") };
        let e = item.install(Path::new("C:\\x\\sonostune.exe")).unwrap_err().to_string();
        assert!(e.contains("sonostune tray login") && !e.contains("service status"), "{e}");
        assert!(files_under(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
