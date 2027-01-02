//! The settings folder: the undo step, saved profiles, measurements and the
//! speaker used last time, as small text files a person can read.
//!
//! Where it lives (`sonostune paths` prints it):
//! * macOS: `~/Library/Application Support/sonostune`
//! * Windows: `%APPDATA%\sonostune`
//! * Linux and others: `$XDG_CONFIG_HOME/sonostune`, else `~/.config/sonostune`
//!
//! `SONOSTUNE_CONFIG` points it somewhere else (the tests use that).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::app::coded::{Code, Coded};
use crate::adapters::upnp::http::is_local_address;
use crate::app::ports::{BackupFiles, GroupStep, BrokenNote, LockOutcome, Store, TuningLog, TuningStore, WatchFile};
use crate::domain::auto::AutoFile;
use crate::domain::ceiling::{self, Ceiling};
use crate::domain::clock::ClockFile;
use crate::domain::history::{self, Entry as Played};
use crate::domain::note::{Job, Layout, Note, MAX_NOTE};
use crate::domain::paused::{self, Paused};
use crate::domain::tuning::{self, Tuning};
use crate::domain::{profile, rooms, Player, Setting, Sound};
use crate::i18n::msg;
use crate::R;

pub struct FileStore {
    /// `None` when there is no home folder and no SONOSTUNE_CONFIG: nothing is saved, nothing is found.
    dir: Option<PathBuf>,
    /// The notes entered in the list of what could not be put back (see `domain::left::Recorded`).
    recorded: crate::domain::left::Recorded,
}

/// Said when something needs the settings folder and there is none.
pub fn no_folder() -> String {
    msg!("store-no-folder")
}

/// The settings folder, or `None` when there is no home folder to find it in.
pub fn config_dir() -> Option<PathBuf> {
    match std::env::var_os("SONOSTUNE_CONFIG").filter(|v| !v.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        // the unit tests of the library never read or write the settings folder of whoever runs them: they get a folder of their own
        #[cfg(test)]
        None => Some(std::env::temp_dir().join(format!("sonostune-unit-tests-{}", std::process::id()))),
        #[cfg(not(test))]
        None => platform_dir(std::env::consts::OS, |k| std::env::var_os(k)),
    }
}

/// The settings folder for `os`, given a way to read environment variables.
/// `None` when there is no home folder to find it in.
pub fn platform_dir(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || var("HOME").or_else(|| var("USERPROFILE"));
    let base = match os {
        "macos" => home()?.join("Library").join("Application Support"),
        "windows" => var("APPDATA").or_else(|| home().map(|h| h.join("AppData").join("Roaming")))?,
        _ => var("XDG_CONFIG_HOME").filter(|p| p.is_absolute()).or_else(|| home().map(|h| h.join(".config")))?,
    };
    Some(base.join("sonostune"))
}

/// Profile text: one `key=value` per line, `#` starts a comment.
pub fn to_text(sound: &Sound) -> String {
    sound.iter().map(|(s, v)| format!("{}={}\n", s.key(), v.kept_text())).collect()
}

/// Lines that don't make sense (an unknown key, a garbled value) are skipped. A profile is read here: it holds
/// what a person could type, so a speech level kept while off (`off:4`) is not part of it.
pub fn from_text(txt: &str) -> Sound {
    read_lines(txt, |s, v| s.parse(v))
}

/// The same for the program's own memory of a speaker (the undo step), which may keep that level.
fn from_text_kept(txt: &str) -> Sound {
    read_lines(txt, |s, v| s.parse_kept(v))
}

fn read_lines(txt: &str, parse: impl Fn(Setting, &str) -> Result<crate::domain::Value, String>) -> Sound {
    // Notepad can save a file with an invisible mark at the start; it would hide the first line
    txt.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let s = Setting::from_key(k)?;
            Some((s, parse(s, v).ok()?))
        })
        .collect()
}

/// The folder with the person's own version of each built-in profile.
const OWN_PROFILES: &str = "own-profiles";

/// An own version of a built-in profile, read strictly: a line that makes no sense, or no setting at all, is damage and not
/// something to skip, because a skipped line would quietly change the sound of a button.
fn own_from_text(txt: &str) -> Option<Sound> {
    let lines = txt.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    let mut sound: Sound = Vec::new();
    for l in lines {
        let (k, v) = l.split_once('=')?;
        let s = Setting::from_key(k)?;
        sound.push((s, s.parse(v).ok()?));
    }
    (!sound.is_empty()).then_some(sound)
}

/// What to say about an own version that can't be read: it says how to put the original back and how to save again.
fn own_damaged(key: &str, path: &Path) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(crate::app::ports::OwnDamaged { name: key.to_string(), file: path.display().to_string() })
}

/// The comment line that starts an undo file with the identity of its step.
const STEP_MARK: &str = "# step ";

/// The identity in an undo file's text. None for a file with none (one an older version wrote) or one that is not plain.
fn step_id_of(text: &str) -> Option<String> {
    let id = text.trim_start_matches('\u{feff}').lines().next()?.strip_prefix(STEP_MARK)?.trim();
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| id.to_string())
}

/// The most rooms kept in the list of the house: a real home has a handful.
const MAX_HOUSE: usize = 16;

/// The longest address, id and room name read back from the settings folder, in characters.
const MAX_ADDRESS: usize = 64;
const MAX_ID: usize = 64;
const MAX_ROOM: usize = 80;

/// One remembered room: "address, id, name" with tabs between. None when the line is not one. What is read from a
/// file is not trusted: control characters go, the fields are cut short, and the address must be one on this network.
fn player_line(line: &str) -> Option<Player> {
    let mut f = line.splitn(3, '\t');
    let tidy = |s: &str, max: usize| s.chars().filter(|c| !c.is_control()).take(max).collect::<String>();
    let (address, uuid, room) = (tidy(f.next()?, MAX_ADDRESS), tidy(f.next()?, MAX_ID), tidy(f.next().unwrap_or(""), MAX_ROOM));
    // Player::new cleans the name once more: clean_text (domain/now.rs) drops control characters and the invisible
    // ones that reorder text (U+202E and the other direction marks, zero-width spaces), which `is_control` keeps
    (!address.is_empty() && !uuid.is_empty()).then(|| Player::new(&address, &uuid, &room))
}

/// The rooms of a list file: lines that are not rooms, rooms off this network and repeats of an id are left out.
fn house_of(text: &str) -> Vec<Player> {
    let mut out: Vec<Player> = Vec::new();
    for p in text.lines().filter_map(player_line) {
        if super::upnp::http::is_local_address(&p.address) && !out.iter().any(|o| o.uuid == p.uuid) && out.len() < MAX_HOUSE {
            out.push(p);
        }
    }
    out
}

impl FileStore {
    /// `append_history` with the way to write given, so a write that fails halfway can be tested. Whatever a failed write
    /// left in the file is cut away again, so the next entry does not start in the middle of a line.
    fn append_history_via(&self, entry: &Played, write: impl FnOnce(&mut fs::File, &[u8]) -> std::io::Result<()>) -> R<()> {
        let path = self.file("history.txt")?;
        self.mark_root();
        let cant = |why: String| msg!("store-cant-save", file = path.display().to_string(), why = why, folder = path.parent().unwrap_or(&path).display().to_string());
        let line = history::to_text(std::slice::from_ref(entry));
        let add = || -> std::io::Result<u64> {
            if let Some(parent) = path.parent() {
                make_private_dir(parent)?;
            }
            let mut f = private(fs::OpenOptions::new().create(true).append(true)).open(&path)?;
            let whole = f.metadata()?.len();
            if let Err(e) = write(&mut f, line.as_bytes()) {
                // a second handle: a file opened to append only may not be shortened on Windows. When the cut fails the file is
                // left as it is: the error is the one of the write
                let _ = fs::OpenOptions::new().write(true).open(&path).and_then(|h| h.set_len(whole));
                return Err(e);
            }
            Ok(f.metadata()?.len())
        };
        crate::app::ports::locked_change(self, "history", || {
            let size = add().map_err(|e| cant(crate::i18n::io_reason(&e)))?;
            if size > history::MAX_FILE {
                // cut it back to the newest; a file that can't be read is left as it is, not overwritten
                let all = self.load_history()?;
                self.write(path.clone(), &history::to_text(&history::trimmed(&all, history::CUT_TO)))?;
            }
            Ok(())
        })
    }

    pub fn open() -> FileStore {
        let dir = config_dir();
        if let Some(d) = &dir {
            tighten_root(d, std::env::var_os("SONOSTUNE_CONFIG").is_none_or(|v| v.is_empty()));
        }
        FileStore { dir, recorded: Default::default() }
    }

    pub fn at(dir: impl Into<PathBuf>) -> FileStore {
        let dir = dir.into();
        tighten_root(&dir, false);
        FileStore { dir: Some(dir), recorded: Default::default() }
    }

    /// The settings folder, `None` when there is no home folder.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The limit for the phone's volume keys, read so that a file we cannot read is told apart from no limit: nothing saved is
    /// `Ok(None)`, a file that is there but cannot be read or holds nonsense is an error. For the keys that act without the window,
    /// which must not take "unreadable" for "no limit".
    pub fn key_limit_checked(&self) -> R<Option<i64>> {
        let path = self.file("key_limit.txt")?;
        let text = match read_capped(&path, MAX_SMALL_FILE) {
            Ok(Some(t)) => t,
            Ok(None) => return Ok(None),
            Err(_) => return Err(msg!("keys-limit-unreadable").into()),
        };
        match text.trim().parse::<i64>() {
            Ok(n) if (1..=100).contains(&n) => Ok(Some(n)),
            _ => Err(msg!("keys-limit-unreadable").into()),
        }
    }

    /// The list of what the service left: empty when there is none, `None` when there is one and it can't be read (not
    /// text, too big, no access). A writer must not take that for empty: it would write over the records, or delete them.
    fn read_left(&self) -> Option<Vec<crate::domain::left::Left>> {
        let Ok(path) = self.file("service-left") else { return Some(Vec::new()) };
        match read_capped(&path, MAX_SMALL_FILE) {
            Ok(text) => Some(text.map(|t| crate::domain::left::from_text(&t)).unwrap_or_default()),
            Err(_) => None,
        }
    }

    /// The language the person chose in the window, `None` when they never did (or the file is unreadable): then the
    /// computer's language decides. Whether it is a language we have is for `i18n::pick` to tell. Read once at start.
    pub fn saved_language(&self) -> Option<String> {
        let path = self.file("language.txt").ok()?;
        read_capped(&path, MAX_SMALL_FILE).ok().flatten().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    }

    /// Keep the language chosen in the window. `None` goes back to following the computer's language.
    pub fn save_language(&self, language: Option<&str>) -> R<()> {
        let path = self.file("language.txt")?;
        match language {
            Some(code) => self.write(path, &format!("{code}\n")),
            None => match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
            },
        }
    }

    /// Is the switch "Expert settings" on? Off unless the file says `on`: no file, a file that can't be read and anything else all mean off,
    /// so a damaged file never shows more than the person chose. Read once at start.
    pub fn expert_on(&self) -> bool {
        let Ok(path) = self.file("expert.txt") else { return false };
        matches!(read_capped(&path, MAX_SMALL_FILE), Ok(Some(t)) if t.trim() == "on")
    }

    /// Keep the switch "Expert settings". Off removes the file: the usual state is no file. Only the switch is kept; it sends nothing to a speaker.
    pub fn save_expert(&self, on: bool) -> R<()> {
        let path = self.file("expert.txt")?;
        if on {
            return self.write(path, "on\n");
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
        }
    }

    /// Make the settings folder, with our marker, when it is not there yet (see `make_root`).
    fn mark_root(&self) {
        if let Some(d) = &self.dir {
            make_root(d);
        }
    }

    /// A path inside the settings folder. Every use of the folder goes through
    /// here, so nothing can forget there may be none.
    fn file(&self, name: &str) -> R<PathBuf> {
        Ok(self.dir.as_ref().ok_or_else(no_folder)?.join(name))
    }

    /// Changes whenever the file does (0 when there is none): modified time and size, so two quick edits in the same clock tick still differ.
    fn file_version(&self, name: &str) -> u64 {
        self.file(name)
            .ok()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| {
                let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
                t.wrapping_mul(31).wrapping_add(m.len())
            })
            .unwrap_or(0)
    }

    #[cfg(feature = "measure")]
    fn sub(&self, name: &str) -> R<PathBuf> {
        let d = self.file(name)?;
        self.mark_root();
        make_private_dir(&d).map_err(|e| msg!("store-cant-create-folder", folder = d.display().to_string(), why = crate::i18n::io_reason(&e)))?;
        Ok(d)
    }

    /// Save a settings file: write a copy next to it, then swap it in, so a crash or a full disk halfway never leaves
    /// a saved profile empty or cut short. The copy has a name no other thread or running copy shares, is created
    /// new (never into a file that is there) and is the owner's alone to read, like the history and the curves.
    fn write(&self, path: PathBuf, text: &str) -> R<()> {
        self.mark_root();
        sweep_tmp(path.parent());
        write_swapped(&path, text, || unique_tmp(&path)).map_err(|e| {
            let folder = path.parent().unwrap_or(&path).display();
            msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = folder.to_string()).into()
        })
    }

    /// One undo file per room, named by the room's Sonos unit id. The old single `undo.kv` is never read:
    /// it doesn't say which room it came from, and applying it to the wrong one would change that room's sound.
    fn undo_path(&self, room: &str) -> R<PathBuf> {
        Ok(self.file("undo")?.join(format!("{}.kv", safe_name(room))))
    }

    /// The step for a change to a whole group's volume, one file per room like `undo_path`.
    fn group_undo_path(&self, room: &str) -> R<PathBuf> {
        Ok(self.file("undo-group")?.join(format!("{}.kv", safe_name(room))))
    }

    /// One note per room, named by the room's Sonos unit id.
    fn note_path(&self, room: &str) -> R<PathBuf> {
        Ok(self.file("notes")?.join(format!("{}.json", safe_name(room))))
    }

    /// A saved profile is `profiles/<name>.kv`. The own version of a built-in one is `own-profiles/<name>.kv` with the name in
    /// small letters, whatever the capitals asked for, so it is one file on every system. An older sonostune has no such
    /// folder in its list and never looks in it.
    fn profile_path(&self, name: &str) -> R<PathBuf> {
        if let Some(key) = profile::built_in_key(name) {
            return Ok(self.file(OWN_PROFILES)?.join(format!("{key}.kv")));
        }
        profile::check_name(name)?;
        Ok(self.file("profiles")?.join(format!("{name}.kv")))
    }

    pub fn curves_dir(&self) -> Option<PathBuf> {
        self.file("curves").ok()
    }

    pub fn tuning_dir(&self) -> Option<PathBuf> {
        self.file("tuning").ok()
    }
}

/// Make a folder and the ones above it that are missing. Where the system has modes, each folder made is the owner's
/// alone (0700): the settings hold what played and which rooms are in the house.
pub(super) fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut make = fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(dir)
}

/// The small file sonostune puts in a settings folder it makes. A folder with it is ours to close to others; a folder
/// without it (a home folder that `SONOSTUNE_CONFIG` points at, a shared one) is never changed.
const MARKER: &str = ".sonostune";

/// Make the settings folder when it is not there yet, with the marker in it. A folder that is already there is never
/// marked: we did not make it, and it may be a person's own.
pub(super) fn make_root(dir: &Path) {
    if dir.exists() || make_private_dir(dir).is_err() {
        return;
    }
    let _ = write_new_private(&dir.join(MARKER), "This folder holds sonostune's settings.\n");
}

/// A settings folder that is already there, ours and open to others (an older version made it with the system's
/// default), is closed to everyone but the owner. Only a folder sonostune made: the default settings folder (`is_default`),
/// or one with our marker, so a `SONOSTUNE_CONFIG` that points at a home or shared folder is never changed.
/// A link, a folder that is someone else's and a folder that is not there are left alone too. Nothing here may fail
/// the program: when it cannot be done, the folder stays as it was.
fn tighten_root(dir: &Path, is_default: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let Ok(m) = fs::symlink_metadata(dir) else { return };
        if !is_default && !dir.join(MARKER).is_file() {
            return;
        }
        // SAFETY: geteuid has no arguments and cannot fail
        let me = unsafe { libc::geteuid() };
        if m.is_dir() && m.uid() == me && m.mode() & 0o077 != 0 {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    #[cfg(not(unix))]
    let _ = (dir, is_default);
}

/// Make a file that is created only the owner's to read (mode 0600) where the system has modes.
fn private(opts: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}

/// Save a text as a file that is not there yet. A file that is there is never replaced (the history export
/// writes where the person says, and must not take a file of theirs away).
/// Only the owner can read it, on systems that have such a thing (what played is private).
pub fn save_new_file(path: &Path, text: &str) -> R<()> {
    match write_new_private(path, text) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(msg!("history-export-exists", file = path.display().to_string()).into()),
        Err(e) => Err(msg!("history-export-cant", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into()),
    }
}

/// Create a file that is not there yet (`AlreadyExists` when it is: nothing is ever replaced), private to the owner,
/// and write the text into it. A write that fails takes the half-written file away again.
fn write_new_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut f = private(fs::OpenOptions::new().write(true).create_new(true)).open(path)?;
    std::io::Write::write_all(&mut f, text.as_bytes()).and_then(|_| f.sync_all()).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// How many names are tried for a copy before a save gives up: a stale copy of a crashed run with the same process id
/// and count is stepped over, never a reason to fail.
const TMP_TRIES: usize = 5;

/// Write `text` to a new copy named by `name` (called again for a next name when one is taken), then swap it in for `path`.
/// A copy that is not ours (it was already there) is never touched; one that we made and could not finish is taken away.
fn write_swapped(path: &Path, text: &str, name: impl FnMut() -> PathBuf) -> std::io::Result<()> {
    write_swapped_with(path, text, name, |from, to| fs::rename(from, to), RETRY_PAUSE)
}

/// [write_swapped] with the swap given, so a test can make it be denied. A denied swap is tried again like a denied removal.
fn write_swapped_with(path: &Path, text: &str, mut name: impl FnMut() -> PathBuf, mut swap: impl FnMut(&Path, &Path) -> std::io::Result<()>, pause: std::time::Duration) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        make_private_dir(parent)?;
    }
    let mut taken = None;
    for _ in 0..TMP_TRIES {
        let tmp = name();
        match write_new_private(&tmp, text) {
            Ok(()) => {
                return retry_denied(pause, || swap(&tmp, path), || None).inspect_err(|_| {
                    let _ = fs::remove_file(&tmp);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => taken = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(taken.unwrap_or_else(|| std::io::Error::from(std::io::ErrorKind::AlreadyExists)))
}

/// How many times a removal or a swap is tried, and the first wait between tries (it doubles). A read-only folder gives up in a fraction of a second.
const RETRIES: u32 = 5;
const RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);

/// Run `op`; on "access denied" try again a few times with a short wait. On Windows a file that another program is deleting,
/// replacing or has open for a moment answers that way. `settled` is asked after each denial: Some(result) when the denial turns
/// out to have settled things (the file we wanted gone is gone), which ends the tries. A folder that really can't be changed is
/// still an error, after the last try. Other errors are returned at once.
fn retry_denied<T>(first_pause: std::time::Duration, mut op: impl FnMut() -> std::io::Result<T>, mut settled: impl FnMut() -> Option<T>) -> std::io::Result<T> {
    let mut pause = first_pause;
    for left in (0..RETRIES).rev() {
        match op() {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                if let Some(done) = settled() {
                    return Ok(done);
                }
                if left == 0 {
                    return Err(e);
                }
                std::thread::sleep(pause);
                pause *= 2;
            }
            other => return other,
        }
    }
    unreachable!("the last try returns")
}

/// Take a file away. Ok(true): removed. Ok(false): it was not there, or it was gone by the time we looked again after a denial.
fn remove_retrying(path: &Path, mut remove: impl FnMut(&Path) -> std::io::Result<()>, first_pause: std::time::Duration) -> std::io::Result<bool> {
    let op = || match remove(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    retry_denied(first_pause, op, || (!path.exists()).then_some(false))
}

/// The name of a copy to write next to `path`: process id and a count, so two threads or two running copies never share one.
fn unique_tmp(path: &Path) -> PathBuf {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{}.tmp", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    path.with_file_name(name)
}

/// The most a small settings file may hold: a saved sound, a profile, the last speaker, a limit. Real ones are under a kilobyte.
const MAX_SMALL_FILE: u64 = 64 * 1024;
/// The most the rules file may hold. A few hundred rules are tens of kilobytes.
const MAX_AUTO_FILE: u64 = 1024 * 1024;

/// Why a settings file could not be read (a file that is not there is not a failure: it comes back as `None`).
enum Unread {
    /// Bigger than the cap, in bytes.
    TooBig(u64),
    /// The computer's reason.
    Other(String),
}

impl Unread {
    /// A short reason for a message that says what to do next itself.
    fn why(&self) -> String {
        match self {
            // no size here: the reason sits inside brackets in some messages
            Unread::TooBig(_) => msg!("store-reason-too-big"),
            Unread::Other(why) => why.clone(),
        }
    }
}

/// The bytes of a settings file, at most `max` of them ever held in memory: the size is checked on the opened file
/// and the read is cut one byte past the cap, so a file that grows meanwhile is stopped too.
fn read_capped_bytes(path: &Path, max: u64) -> Result<Option<Vec<u8>>, Unread> {
    read_capped_bytes_with(path, max, |p| fs::File::open(p), cfg!(windows).then_some(RETRY_PAUSE))
}

/// [read_capped_bytes] with the open given, so a test can make it be denied. On Windows a file that another program is saving
/// answers "access denied" for a moment, so a denied open is tried again like a denied swap (`retry` is the first wait). Elsewhere
/// a denial is a file that can't be read, and it is said at once: `None`.
fn read_capped_bytes_with(path: &Path, max: u64, mut open: impl FnMut(&Path) -> std::io::Result<fs::File>, retry: Option<std::time::Duration>) -> Result<Option<Vec<u8>>, Unread> {
    use std::io::Read;
    let other = |e: std::io::Error| Unread::Other(crate::i18n::io_reason(&e));
    let opened = match retry {
        Some(pause) => retry_denied(pause, || open(path), || None),
        None => open(path),
    };
    let f = match opened {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(other(e)),
    };
    let size = f.metadata().map_err(other)?.len();
    if size > max {
        return Err(Unread::TooBig(size));
    }
    let mut bytes = Vec::new();
    f.take(max + 1).read_to_end(&mut bytes).map_err(other)?;
    if bytes.len() as u64 > max {
        return Err(Unread::TooBig(bytes.len() as u64));
    }
    Ok(Some(bytes))
}

/// Like `read_capped_bytes`, as text. A file that is not text is a failure.
fn read_capped(path: &Path, max: u64) -> Result<Option<String>, Unread> {
    read_capped_bytes(path, max)?.map(|b| String::from_utf8(b).map_err(|_| Unread::Other(msg!("store-reason-not-text")))).transpose()
}

/// Whether a file name is one of our half-written copies, exactly the form `unique_tmp` writes:
/// `name.<process id>.<count>.tmp`. Nothing else is ours: a person's own `report.2024.tmp` or `notes.tmp` is not.
fn is_our_tmp(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some(stem) = name.strip_suffix(".tmp") else { return false };
    let Some((rest, count)) = stem.rsplit_once('.') else { return false };
    let Some((base, pid)) = rest.rsplit_once('.') else { return false };
    digits(count) && digits(pid) && !base.is_empty() && !base.ends_with('.')
}

/// Remove half-written copies (`name.<pid>.<count>.tmp`) that a killed run left behind, once they are a minute old. A
/// younger one may be another sonostune writing right now.
fn sweep_old_tmp(dir: &Path) {
    let old = std::time::Duration::from_secs(60);
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let aged = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= old);
        if is_our_tmp(&e.file_name().to_string_lossy()) && aged {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// `sweep_old_tmp` before a save, but once per folder and process: a dead run's copies are there when we start, so the
/// folder is not read again on every save.
fn sweep_tmp(dir: Option<&Path>) {
    static SWEPT: std::sync::Mutex<Option<std::collections::HashSet<PathBuf>>> = std::sync::Mutex::new(None);
    let Some(dir) = dir else { return };
    let first = SWEPT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(dir.to_path_buf());
    if first {
        sweep_old_tmp(dir);
    }
}

/// A room's unit id as a file name: nothing in it can leave the folder.
fn safe_name(room: &str) -> String {
    let safe: String = room.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_string() } else { format!("~{:x}", c as u32) }).collect();
    if safe.is_empty() { "room".to_string() } else { safe }
}

/// The sentence for an undo file that is there but can't be used.
fn unreadable_undo(path: &Path, why: &str) -> Box<dyn std::error::Error + Send + Sync> {
    Coded::boxed(Code::UndoUnreadable, msg!("store-undo-unreadable", file = path.display().to_string(), why = why))
}

/// A list of pinned rooms is a few lines. Anything much bigger is not one.
const MAX_PINS_FILE: u64 = 1024 * 1024;
/// Room, id, time and fingerprint for at most 64 rooms is a few kilobytes.
const MAX_PAUSED_FILE: u64 = 64 * 1024;
/// The most the clock rules' file may hold (bytes): twenty misses are a few kilobytes.
const MAX_CLOCK_FILE: u64 = 64 * 1024;

/// A saved tuning is a few kilobytes. Anything much bigger is not one.
const MAX_TUNING_FILE: u64 = 16 * 1024 * 1024;

/// A watch file that is open for appending. Every entry is flushed to the disk before `append` returns.
struct OpenWatch {
    /// How much of the file is whole entries: what a failed write is cut back to.
    whole: u64,
    /// A cut-back failed: what is after `whole` is a part of an entry, and the next entry starts on a new line.
    dirty: bool,
    file: fs::File,
    path: PathBuf,
}

impl WatchFile for OpenWatch {
    fn path(&self) -> &Path {
        &self.path
    }

    fn append(&mut self, text: &str) -> R<()> {
        self.append_with(text, std::io::Write::write_all)
    }
}

impl OpenWatch {
    /// The writer puts the bytes in the file. When it or the sync fails, whatever got in is cut away again, so the
    /// retry does not leave half an entry in front of a whole one.
    fn append_with(&mut self, text: &str, write: impl FnOnce(&mut fs::File, &[u8]) -> std::io::Result<()>) -> R<()> {
        let path = self.path.clone();
        self.append_cutting(text, write, |len| fs::OpenOptions::new().write(true).open(&path)?.set_len(len))
    }

    /// The same with the way to cut given. It is a second handle opened for writing: a file opened to append only may
    /// not be shortened on Windows. When the cut fails, the next entry starts on a new line so the file stays readable.
    fn append_cutting(&mut self, text: &str, write: impl FnOnce(&mut fs::File, &[u8]) -> std::io::Result<()>, cut: impl FnOnce(u64) -> std::io::Result<()>) -> R<()> {
        let text = if self.dirty { format!("\n{text}") } else { text.to_string() };
        match write(&mut self.file, text.as_bytes()).and_then(|_| self.file.sync_data()) {
            Ok(()) => {
                self.whole += text.len() as u64;
                self.dirty = false;
                Ok(())
            }
            Err(e) => {
                // a cut that works takes the file back to `whole`, which still ends in the part of an earlier failure when `dirty`:
                // the next entry then still starts on a new line
                if cut(self.whole).is_err() {
                    // what is in the file after the whole entries is unknown: count it, and start the next entry fresh
                    self.dirty = true;
                    if let Ok(m) = self.file.metadata() {
                        self.whole = m.len();
                    }
                }
                Err(msg!("tuning-watch-cant-keep", file = self.path.display().to_string(), why = crate::i18n::io_reason(&e)).into())
            }
        }
    }
}

impl TuningLog for FileStore {
    fn begin_watch(&self, started_unix: u64, header: &str) -> R<Box<dyn WatchFile>> {
        let dir = self.tuning_dir().ok_or_else(no_folder)?;
        self.mark_root();
        let stamp = tuning::stamp(started_unix);
        let folder = dir.display().to_string();
        let cant = |path: &Path, why: String| msg!("store-cant-save", file = path.display().to_string(), why = why, folder = folder.as_str());
        make_private_dir(&dir).map_err(|e| cant(&dir, crate::i18n::io_reason(&e)))?;
        // like a saved tuning: created new, so a file from an earlier watch is never touched
        for n in 1..1000 {
            let path = dir.join(if n == 1 { format!("watch-{stamp}.txt") } else { format!("watch-{stamp}-{n}.txt") });
            match private(fs::OpenOptions::new().append(true).create_new(true)).open(&path) {
                Ok(mut file) => {
                    // a header that can't be written takes the empty file away again
                    if let Err(e) = std::io::Write::write_all(&mut file, header.as_bytes()).and_then(|_| file.sync_all()) {
                        let _ = fs::remove_file(&path);
                        return Err(cant(&path, crate::i18n::io_reason(&e)).into());
                    }
                    return Ok(Box::new(OpenWatch { whole: header.len() as u64, dirty: false, file, path }));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(cant(&path, crate::i18n::io_reason(&e)).into()),
            }
        }
        Err(msg!("store-too-many-tunings").into())
    }
}

impl TuningStore for FileStore {
    fn save_tuning(&self, t: &Tuning) -> R<PathBuf> {
        let dir = self.tuning_dir().ok_or_else(no_folder)?;
        self.mark_root();
        let stamp = tuning::stamp(t.saved_unix);
        let (text, folder) = (t.to_text(), dir.display().to_string());
        let cant = |path: &Path, why: String| msg!("store-cant-save", file = path.display().to_string(), why = why, folder = folder.as_str());
        make_private_dir(&dir).map_err(|e| cant(&dir, crate::i18n::io_reason(&e)))?;
        // a second save in the same second gets its own file. The file is created new, so an old one is never replaced,
        // not even by a save that runs at the same moment
        for n in 1..1000 {
            let path = dir.join(if n == 1 { format!("tuning-{stamp}.txt") } else { format!("tuning-{stamp}-{n}.txt") });
            match write_new_private(&path, &text) {
                Ok(()) => return Ok(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(cant(&path, crate::i18n::io_reason(&e)).into()),
            }
        }
        Err(msg!("store-too-many-tunings").into())
    }

    fn load_tuning(&self, path: &Path) -> R<Tuning> {
        let name = path.display();
        let name = name.to_string();
        let size = fs::metadata(path).map_err(|e| msg!("store-tuning-cant-read", file = name.as_str(), why = crate::i18n::io_reason(&e), command = "sonostune paths"))?.len();
        if size > MAX_TUNING_FILE {
            return Err(msg!("store-tuning-too-big", file = name.as_str(), size = size, command = "sonostune tuning save").into());
        }
        let text = fs::read_to_string(path).map_err(|e| msg!("store-tuning-cant-read-pick", file = name.as_str(), why = crate::i18n::io_reason(&e), command = "sonostune tuning save"))?;
        Tuning::from_text(&text).map_err(|e| msg!("store-tuning-cant-use", file = name.as_str(), why = e, command = "sonostune tuning save").into())
    }
}

/// Backup files, on the disk, wherever the person chose.
pub struct BackupDisk;

/// More than a backup can be: a file bigger than this is not one.
const MAX_BACKUP_FILE: u64 = crate::domain::backup::MAX_BYTES as u64;

impl BackupFiles for BackupDisk {
    fn write_new(&self, path: &Path, text: &str) -> R<()> {
        let file = path.display().to_string();
        // the backup holds the rooms and what was set: private to the owner. A file that is only half there is worse than
        // none: write_new_private takes it away when the write fails
        match write_new_private(path, text) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(msg!("backup-file-exists", file = file.as_str()).into()),
            Err(e) => Err(msg!("backup-cant-write", file = file.as_str(), why = crate::i18n::io_reason(&e)).into()),
        }
    }

    fn read(&self, path: &Path) -> R<String> {
        let file = path.display().to_string();
        let cant = |e: std::io::Error| msg!("backup-cant-read", file = file.as_str(), why = crate::i18n::io_reason(&e));
        let bytes = match read_capped_bytes(path, MAX_BACKUP_FILE) {
            Ok(Some(b)) => b,
            Ok(None) => return Err(cant(std::io::Error::from(std::io::ErrorKind::NotFound)).into()),
            Err(Unread::TooBig(_)) => return Err(msg!("backup-too-big").into()),
            Err(Unread::Other(why)) => return Err(msg!("backup-cant-read", file = file.as_str(), why = why).into()),
        };
        // not text at all (a picture, a zip) is not a backup either
        String::from_utf8(bytes).map_err(|_| msg!("backup-not-ours", command = crate::domain::backup::COMMAND).into())
    }
}

/// The folder of our own tunings: one file per room, named by the unit id of the room's own speaker.
const OWN_TUNINGS: &str = "own-tunings";

impl FileStore {
    fn own_path(&self, uuid: &str) -> R<PathBuf> {
        Ok(self.file(OWN_TUNINGS)?.join(format!("{}.txt", safe_name(uuid))))
    }

    /// Read one record file. A file that is not there is no record. One that can't be used is an error that names it.
    fn read_own(&self, path: &Path) -> R<Option<crate::domain::own_tuning_record::Record>> {
        use crate::domain::own_tuning_record::{from_text, Damaged, MAX_BYTES};
        // the folder, not the file: the file is named after the speaker's unit id, which is never shown
        let file = path.parent().map_or_else(String::new, |d| d.display().to_string());
        match read_capped(path, MAX_BYTES) {
            Ok(None) => Ok(None),
            Ok(Some(text)) => from_text(&text).map(Some).map_err(|d| match d {
                Damaged::Line(number) => msg!("own-store-bad-line", folder = file, number = (number as i64)).into(),
                Damaged::Newer => msg!("own-store-newer", folder = file).into(),
            }),
            Err(Unread::TooBig(_)) => Err(msg!("own-store-cant-read", folder = file, why = msg!("store-reason-too-big")).into()),
            Err(Unread::Other(why)) => Err(msg!("own-store-cant-read", folder = file, why = why).into()),
        }
    }
}

impl crate::app::ports::OwnTunings for FileStore {
    fn load_own(&self, room: &Player) -> R<crate::domain::own_tuning_record::Record> {
        // an older settings folder has no such file: nothing sent yet
        let Ok(path) = self.own_path(&room.uuid) else { return Ok(crate::domain::own_tuning_record::Record::new(&room.room)) };
        Ok(self.read_own(&path)?.unwrap_or_else(|| crate::domain::own_tuning_record::Record::new(&room.room)))
    }

    fn save_own(&self, room: &Player, record: &crate::domain::own_tuning_record::Record) -> R<()> {
        let text = crate::domain::own_tuning_record::to_text(record);
        if text.len() as u64 > crate::domain::own_tuning_record::MAX_BYTES {
            return Err(msg!("own-store-too-big").into());
        }
        self.write(self.own_path(&room.uuid)?, &text)
    }

    fn all_own(&self) -> R<(Vec<crate::domain::own_tuning_record::Record>, Vec<String>)> {
        let Ok(dir) = self.file(OWN_TUNINGS) else { return Ok((Vec::new(), Vec::new())) };
        let Ok(entries) = fs::read_dir(&dir) else { return Ok((Vec::new(), Vec::new())) };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        paths.sort();
        let (mut records, mut warnings) = (Vec::new(), Vec::new());
        for path in paths {
            match self.read_own(&path) {
                Ok(Some(r)) => records.push(r),
                Ok(None) => {}
                Err(e) => warnings.push(e.to_string()),
            }
        }
        records.sort_by_key(|a| a.room.to_lowercase());
        Ok((records, warnings))
    }
}

impl Store for FileStore {
    fn save_undo_marked(&self, room: &str, sound: &Sound) -> R<String> {
        // the identity is the first line, a comment: a version that does not know it skips the line, and an old file has none
        let id = crate::app::control::new_step_id();
        self.write(self.undo_path(room)?, &format!("{STEP_MARK}{id}\n{}", to_text(sound)))?;
        Ok(id)
    }

    fn undo_id(&self, room: &str) -> Option<String> {
        let path = self.undo_path(room).ok()?;
        step_id_of(&read_capped(&path, MAX_SMALL_FILE).ok()??)
    }

    fn load_undo_step(&self, room: &str) -> R<Option<(Sound, Option<String>)>> {
        // one read, so the sound and its identity are from the same file
        let Ok(path) = self.undo_path(room) else { return Ok(None) };
        let text = match read_capped(&path, MAX_SMALL_FILE) {
            Ok(Some(t)) => t,
            Ok(None) => return Ok(None),
            Err(e) => return Err(unreadable_undo(&path, &e.why())),
        };
        let sound = from_text_kept(&text);
        if sound.is_empty() {
            return Err(unreadable_undo(&path, "it holds no settings"));
        }
        Ok(Some((sound, step_id_of(&text))))
    }

    fn load_undo(&self, room: &str) -> R<Option<Sound>> {
        Ok(self.load_undo_step(room)?.map(|(sound, _)| sound))
    }

    fn clear_undo(&self, room: &str) {
        if let Ok(path) = self.undo_path(room) {
            let _ = fs::remove_file(path);
        }
    }

    fn save_group_undo(&self, room: &str, step: &GroupStep) -> R<()> {
        let mut text = format!("lead:{}\n", step.lead);
        text.extend(step.volumes.iter().map(|(uuid, v)| format!("{uuid}={v}\n")));
        self.write(self.group_undo_path(room)?, &text)
    }

    fn load_group_undo(&self, room: &str) -> R<Option<GroupStep>> {
        let Ok(path) = self.group_undo_path(room) else { return Ok(None) };
        let text = match read_capped(&path, MAX_SMALL_FILE) {
            Ok(Some(t)) => t,
            Ok(None) => return Ok(None),
            Err(e) => return Err(unreadable_undo(&path, &e.why())),
        };
        let mut lead = None;
        let mut volumes = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Some(uuid) = line.strip_prefix("lead:") {
                if lead.is_some() {
                    return Err(unreadable_undo(&path, "it names the lead twice"));
                }
                lead = Some(uuid.trim().to_string()).filter(|u| !u.is_empty());
                continue;
            }
            let parsed = line.split_once('=').and_then(|(uuid, v)| Some((uuid.trim().to_string(), v.trim().parse::<i64>().ok()?))).filter(|(uuid, v)| !uuid.is_empty() && (0..=100).contains(v));
            volumes.push(parsed.ok_or_else(|| unreadable_undo(&path, "a line is not a room and a volume"))?);
        }
        let Some(lead) = lead else { return Err(unreadable_undo(&path, "it doesn't say which room led the group")) };
        if volumes.is_empty() {
            return Err(unreadable_undo(&path, "it holds no rooms"));
        }
        Ok(Some(GroupStep { lead, volumes }))
    }

    fn clear_group_undo(&self, room: &str) {
        if let Ok(path) = self.group_undo_path(room) {
            let _ = fs::remove_file(path);
        }
    }

    fn save_profile(&self, name: &str, sound: &Sound) -> R<()> {
        self.write(self.profile_path(name)?, &to_text(sound))
    }

    fn load_profile(&self, name: &str) -> R<Option<Sound>> {
        let Ok(path) = self.profile_path(name) else { return Ok(None) };
        let own = profile::built_in_key(name);
        match read_capped(&path, MAX_SMALL_FILE) {
            Ok(Some(t)) if own.is_some() => own_from_text(&t).map(Some).ok_or_else(|| own_damaged(own.unwrap_or_default(), &path)),
            Ok(t) => Ok(t.map(|t| from_text(&t))),
            Err(Unread::TooBig(_)) if own.is_some() => Err(own_damaged(own.unwrap_or_default(), &path)),
            Err(Unread::TooBig(size)) => Err(msg!("store-file-too-big", file = path.display().to_string(), size = size).into()),
            // not "no such profile": say the file is there and can't be read
            Err(e) => Err(msg!("store-profile-cant-read", name = name, file = path.display().to_string(), why = e.why()).into()),
        }
    }

    fn remove_profile(&self, name: &str) -> R<bool> {
        // the same check as saving: a name that reaches out of the folder never gets to a file; a built-in name is its own version
        let path = self.profile_path(name)?;
        remove_retrying(&path, |p| fs::remove_file(p), RETRY_PAUSE).map_err(|e| msg!("store-profile-cant-remove", name = name, file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into())
    }

    fn changed_built_ins(&self) -> Vec<String> {
        let dir = self.file(OWN_PROFILES).ok();
        profile::BUILT_IN.iter().filter(|key| dir.as_ref().is_some_and(|d| d.join(format!("{key}.kv")).is_file())).map(|k| k.to_string()).collect()
    }

    fn saved_profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = self.file("profiles")
            .and_then(|d| Ok(fs::read_dir(d)?))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "kv"))
                    .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
                    // a file by hand with a built-in name is not a saved profile: the own version lives in its own folder
                    .filter(|n| profile::built_in_key(n).is_none())
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|n| n.to_lowercase());
        v
    }

    fn remember(&self, p: &Player) {
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
        let line = format!("{}\t{}\t{}\n", clean(&p.address), clean(&p.uuid), clean(&p.room));
        let _ = self.file("speaker").and_then(|p| self.write(p, &line));
    }

    fn load_auto(&self) -> R<AutoFile> {
        let Ok(path) = self.file("auto.txt") else { return Ok(AutoFile::default()) };
        match read_capped(&path, MAX_AUTO_FILE) {
            Ok(t) => Ok(t.map_or_else(AutoFile::default, |t| AutoFile::from_text(&t))),
            Err(Unread::TooBig(size)) => Err(msg!("store-file-too-big", file = path.display().to_string(), size = size).into()),
            // not read as "no rules": the next save would wipe the real ones
            Err(e) => Err(msg!("store-cant-read-file", file = path.display().to_string(), why = e.why()).into()),
        }
    }

    fn load_clock(&self) -> R<ClockFile> {
        let Ok(path) = self.file("clock.txt") else { return Ok(ClockFile::default()) };
        let cant = |why: &str| msg!("store-cant-read-file", file = path.display().to_string(), why = why);
        // the size first, so a huge file is never read into memory
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_CLOCK_FILE) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read(&path) {
            // strict: a line that is not exactly ours is left out (see ClockFile::from_text)
            Ok(bytes) => Ok(ClockFile::from_text(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ClockFile::default()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_clock(&self, file: &ClockFile) -> R<()> {
        self.write(self.file("clock.txt")?, &file.to_text())
    }

    fn lock_raw(&self, room: &str) -> R<LockOutcome> {
        super::lock::take(self.dir.as_deref().ok_or_else(no_folder)?, room)
    }

    fn ask_for_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        super::lock::ask(self.dir.as_deref().ok_or_else(no_folder)?, room)
    }

    fn room_asked(&self, room: &str) -> bool {
        self.dir.as_deref().is_some_and(|d| super::lock::asked(d, room))
    }

    fn lend_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        super::lock::lend(self.dir.as_deref().ok_or_else(no_folder)?, room)
    }

    fn room_lent(&self, room: &str) -> bool {
        self.dir.as_deref().is_some_and(|d| super::lock::lent(d, room))
    }

    fn auto_version(&self) -> u64 {
        self.file_version("auto.txt")
    }

    fn load_pins(&self) -> R<Vec<String>> {
        let Ok(path) = self.file("pinned.txt") else { return Ok(Vec::new()) };
        let cant = |why: &str| msg!("store-pins-cant-read", file = path.display().to_string(), why = why);
        // the size first, so a huge file is never read into memory
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_PINS_FILE) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read_to_string(&path) {
            Ok(t) => Ok(rooms::from_text(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_pins(&self, pinned: &[String]) -> R<()> {
        self.write(self.file("pinned.txt")?, &rooms::to_text(pinned))
    }

    fn load_soft(&self) -> R<Vec<crate::domain::soft::Soft>> {
        let Ok(path) = self.file("soft_alarms.txt") else { return Ok(Vec::new()) };
        let cant = |why: &str| msg!("store-soft-cant-read", file = path.display().to_string(), why = why);
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_PINS_FILE) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read_to_string(&path) {
            Ok(t) => Ok(crate::domain::soft::from_text(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_soft(&self, list: &[crate::domain::soft::Soft]) -> R<()> {
        self.write(self.file("soft_alarms.txt")?, &crate::domain::soft::to_text(list))
    }

    fn load_update_told(&self, room: &str) -> Option<String> {
        let text = read_capped(&self.file("update_told").ok()?.join(format!("{}.txt", safe_name(room))), MAX_SMALL_FILE).ok()??;
        Some(crate::domain::check::scrub(text.lines().next()?.trim())).filter(|s| !s.is_empty())
    }

    fn save_update_told(&self, room: &str, software: &str) -> R<()> {
        self.write(self.file("update_told")?.join(format!("{}.txt", safe_name(room))), &format!("{}\n", crate::domain::check::scrub(software)))
    }

    fn load_setup(&self) -> Option<crate::domain::setup::Saved> {
        let text = read_capped(&self.file("setup.txt").ok()?, MAX_SMALL_FILE).ok()??;
        crate::domain::setup::Saved::from_text(&text)
    }

    fn save_setup(&self, saved: &crate::domain::setup::Saved) -> R<()> {
        self.write(self.file("setup.txt")?, &saved.to_text())
    }

    fn load_key_limit(&self) -> Option<i64> {
        let path = self.file("key_limit.txt").ok()?;
        let text = read_capped(&path, MAX_SMALL_FILE).ok()??;
        text.trim().parse::<i64>().ok().filter(|n| (1..=100).contains(n))
    }

    fn save_key_limit(&self, limit: Option<i64>) -> R<()> {
        let path = self.file("key_limit.txt")?;
        match limit {
            Some(n) => self.write(path, &format!("{}\n", n.clamp(1, 100))),
            None => match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.into()),
            },
        }
    }

    fn load_media_keys(&self) -> bool {
        let Ok(path) = self.file("media_keys.txt") else { return false };
        matches!(read_capped(&path, MAX_SMALL_FILE), Ok(Some(text)) if text.trim() == "on")
    }

    fn save_media_keys(&self, on: bool) -> R<()> {
        let path = self.file("media_keys.txt")?;
        if on {
            return self.write(path, "on\n");
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn load_paused(&self) -> R<Vec<Paused>> {
        let Ok(path) = self.file("paused.txt") else { return Ok(Vec::new()) };
        let cant = |why: &str| msg!("store-paused-cant-read", file = path.display().to_string(), why = why);
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_PAUSED_FILE) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read_to_string(&path) {
            Ok(t) => Ok(paused::from_text(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_paused(&self, list: &[Paused]) -> R<()> {
        if list.is_empty() {
            // nothing to keep: take the file away, and there is nothing to do when there is no folder
            let Ok(path) = self.file("paused.txt") else { return Ok(()) };
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
            };
        }
        self.write(self.file("paused.txt")?, &paused::to_text(list))
    }

    fn ask_service_for_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        super::lock::ask_kind(self.dir.as_deref().ok_or_else(no_folder)?, room, "stand-down")
    }

    fn mark_service_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        super::lock::ask_kind(self.dir.as_deref().ok_or_else(no_folder)?, room, "serving")
    }

    fn service_holds(&self, room: &str) -> bool {
        self.dir.as_deref().is_some_and(|d| super::lock::asked_kind(d, room, "serving"))
    }

    fn service_asked(&self, room: &str) -> bool {
        self.dir.as_deref().is_some_and(|d| super::lock::asked_kind(d, room, "stand-down"))
    }

    fn service_stop_request(&self) -> Option<u64> {
        let path = self.file("service-stop").ok()?;
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    fn set_service_stop_request(&self, at: Option<u64>) -> R<()> {
        let path = self.file("service-stop")?;
        if let Some(at) = at {
            return self.write(path, &format!("{at}\n"));
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
        }
    }

    fn service_pause_until(&self) -> Option<u64> {
        let path = self.file("service-pause").ok()?;
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    fn set_service_pause(&self, until: Option<u64>) -> R<()> {
        let path = self.file("service-pause")?;
        if let Some(until) = until {
            return self.write(path, &format!("{until}\n"));
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
        }
    }

    fn load_left(&self) -> Vec<crate::domain::left::Left> {
        self.read_left().unwrap_or_default()
    }

    // read, change and write again under a lock file: the service and the window are separate programs, and the rooms of the
    // service start together
    fn add_left(&self, left: &crate::domain::left::Left) -> Result<(), crate::app::ports::NotKept> {
        use crate::app::ports::NotKept;
        if self.recorded.has(left) {
            return Ok(());
        }
        let kept = crate::app::ports::locked(self, "service-left", || {
            // a list that can't be read is not an empty one: writing now would lose the records in it
            let Some(kept) = self.read_left() else { return false };
            let list = crate::domain::left::add(kept, left.clone(), left.at);
            self.file("service-left").and_then(|p| self.write(p, &crate::domain::left::to_text(&list))).is_ok()
        });
        match kept {
            Some(true) => {
                self.recorded.note(left);
                Ok(())
            }
            Some(false) => Err(NotKept::CantWrite),
            None => Err(NotKept::Busy),
        }
    }

    fn forget_left(&self, left: &crate::domain::left::Left) {
        self.recorded.forget(left);
    }

    fn clear_left(&self, seen: &[crate::domain::left::Left]) -> bool {
        crate::app::ports::locked(self, "service-left", || {
            let Ok(path) = self.file("service-left") else { return false };
            let Some(kept) = self.read_left() else { return false };
            let list = crate::domain::left::without(kept, seen);
            if list.is_empty() {
                !path.exists() || fs::remove_file(&path).is_ok()
            } else {
                self.write(path, &crate::domain::left::to_text(&list)).is_ok()
            }
        })
        .unwrap_or(false)
    }

    fn history_enabled(&self) -> bool {
        self.file("history-on").is_ok_and(|p| p.exists())
    }

    fn history_version(&self) -> Option<u64> {
        Some(self.file_version("history.txt"))
    }

    fn has_history(&self) -> bool {
        self.file("history.txt").is_ok_and(|p| p.exists())
    }

    fn set_history_enabled(&self, on: bool) -> R<()> {
        let path = self.file("history-on")?;
        if on {
            return self.write(path, "on\n");
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
        }
    }

    fn load_history(&self) -> R<Vec<Played>> {
        let Ok(path) = self.file("history.txt") else { return Ok(Vec::new()) };
        let cant = |why: &str| msg!("store-history-cant-read", file = path.display().to_string(), why = why, command = "sonostune history clear");
        if fs::metadata(&path).is_ok_and(|m| m.len() > history::MAX_READ) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read(&path) {
            Ok(bytes) => Ok(history::from_text(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    // the add, the cut back and the emptying are read, change and write steps on one file, and the window and the background service are
    // separate programs: each takes the history's lock for its whole step (as the list of what was left does), so a cut back never
    // writes over an entry added meanwhile, and an emptying is not undone by a cut back that read the file before it
    fn append_history(&self, entry: &Played) -> R<()> {
        self.append_history_via(entry, std::io::Write::write_all)
    }

    fn clear_history(&self) -> R<usize> {
        let Ok(path) = self.file("history.txt") else { return Ok(0) };
        // no file, nothing to empty: no lock is taken (a folder that can't be written has none to take)
        if fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Ok(0);
        }
        crate::app::ports::locked_change(self, "history", || {
            // a file too big or unreadable still goes: that is the way out
            let count = match read_capped_bytes(&path, history::MAX_READ) {
                Ok(b) => b.map_or(0, |b| history::from_text(&String::from_utf8_lossy(&b)).len()),
                // too big to hold (or unreadable): it goes without a count
                Err(_) => 0,
            };
            match fs::remove_file(&path) {
                Ok(()) => Ok(count),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
                Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
            }
        })
    }

    fn load_scenes(&self) -> R<Vec<crate::domain::scene::Scene>> {
        use crate::app::ports::{ScenesDamaged, ScenesTrouble};
        use crate::domain::scene::{self, Damaged};
        let Ok(path) = self.file("scenes.txt") else { return Ok(Vec::new()) };
        let file = path.display().to_string();
        let damaged = |trouble: ScenesTrouble, text: String| -> Box<dyn std::error::Error + Send + Sync> { Box::new(ScenesDamaged { trouble, text }) };
        // the size first, so a huge file is never read into memory
        if fs::metadata(&path).is_ok_and(|m| m.len() > scene::MAX_BYTES) {
            return Err(damaged(ScenesTrouble::Unreadable, msg!("store-scenes-cant-read", file = file, why = msg!("store-reason-too-big"))));
        }
        match fs::read_to_string(&path) {
            Ok(t) => scene::from_text(&t).map_err(|d| match d {
                Damaged::Line(number) => damaged(ScenesTrouble::Unreadable, msg!("store-scenes-bad-line", file = file, number = (number as i64))),
                Damaged::Newer(_) => damaged(ScenesTrouble::Newer, msg!("store-scenes-newer", file = file)),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(damaged(ScenesTrouble::Unreadable, msg!("store-scenes-cant-read", file = file, why = e.to_string()))),
        }
    }

    fn save_scenes(&self, list: &[crate::domain::scene::Scene]) -> R<()> {
        let text = crate::domain::scene::to_text(list);
        if text.len() as u64 > crate::domain::scene::MAX_BYTES {
            return Err(msg!("scene-too-big").into());
        }
        self.write(self.file("scenes.txt")?, &text)
    }

    fn load_scene_undo(&self) -> R<Option<crate::domain::scene::Step>> {
        let Ok(path) = self.file("scene-undo.txt") else { return Ok(None) };
        if fs::metadata(&path).is_ok_and(|m| m.len() > crate::domain::scene::MAX_BYTES) {
            return Ok(None);
        }
        // a step we can't read is no step: undo then says there is nothing to undo
        Ok(fs::read_to_string(&path).ok().and_then(|t| crate::domain::scene::step_from_text(&t)))
    }

    fn save_scene_undo(&self, step: &crate::domain::scene::Step) -> R<()> {
        self.write(self.file("scene-undo.txt")?, &crate::domain::scene::step_to_text(step))
    }

    fn clear_scene_undo(&self) {
        if let Ok(path) = self.file("scene-undo.txt") {
            let _ = fs::remove_file(path);
        }
    }

    fn load_ceilings(&self) -> R<Vec<Ceiling>> {
        let Ok(path) = self.file("ceilings.txt") else { return Ok(Vec::new()) };
        let cant = |why: &str| msg!("store-ceilings-cant-read", file = path.display().to_string(), why = why);
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_PAUSED_FILE) {
            return Err(cant(&msg!("store-reason-too-big")).into());
        }
        match fs::read_to_string(&path) {
            Ok(t) => ceiling::from_text(&t).map_err(|bad| match bad {
                ceiling::Bad::Line(line) => msg!("store-ceilings-bad-line", file = path.display().to_string(), number = (line as i64)).into(),
                ceiling::Bad::TooMany => msg!("store-ceilings-too-many", file = path.display().to_string(), max = (ceiling::MAX_KEPT as i64)).into(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(cant(&crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_ceilings(&self, list: &[Ceiling]) -> R<()> {
        if list.is_empty() {
            // nothing to keep: take the file away, and there is nothing to do when there is no folder
            let Ok(path) = self.file("ceilings.txt") else { return Ok(()) };
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(msg!("store-cant-save", file = path.display().to_string(), why = crate::i18n::io_reason(&e), folder = path.parent().unwrap_or(&path).display().to_string()).into()),
            };
        }
        self.write(self.file("ceilings.txt")?, &ceiling::to_text(list))
    }

    fn save_note(&self, note: &Note) -> R<()> {
        let text = note.to_text();
        if text.len() as u64 > MAX_NOTE {
            return Err(msg!("store-note-too-big").into());
        }
        let path = self.note_path(&note.room)?;
        self.write(path, &text)
    }

    fn load_note(&self, room: &str) -> R<Option<Note>> {
        // no settings folder: no note was ever kept
        let Ok(path) = self.note_path(room) else { return Ok(None) };
        let said = |why: &str| msg!("store-note-unusable", file = path.display().to_string(), why = why);
        // content problems are a BrokenNote (the note goes); a file that can't be read now is any other error (it stays)
        let broken = |why: &str| -> Box<dyn std::error::Error + Send + Sync> { Box::new(BrokenNote(said(why))) };
        let size = match fs::metadata(&path) {
            Ok(m) => m.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(said(&e.to_string()).into()),
        };
        // the size first, and a cap on the read, so a huge file is never held in memory
        if size > MAX_NOTE {
            return Err(broken(&msg!("store-reason-too-big-size", size = size)));
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(fs::File::open(&path).map_err(|e| said(&e.to_string()))?, MAX_NOTE + 1), &mut bytes).map_err(|e| said(&e.to_string()))?;
        if bytes.len() as u64 > MAX_NOTE {
            return Err(broken(&msg!("store-reason-too-big")));
        }
        let text = String::from_utf8(bytes).map_err(|_| broken(&msg!("store-reason-not-text")))?;
        let note = Note::from_text(&text).map_err(|why| broken(&why))?;
        if note.room != room {
            return Err(broken(&msg!("store-reason-other-room")));
        }
        // the rooms to join again are only trusted when they are on this network, like any room a speaker tells us about
        let players: Vec<&Player> = match &note.job {
            Job::Measure(m) => match &m.group {
                Some(Layout::Follows(p)) => vec![p],
                Some(Layout::Leads(ms)) => ms.iter().collect(),
                None => Vec::new(),
            },
            Job::Announce(a) => a.volumes.iter().map(|r| &r.room).collect(),
            Job::Fade(_) => Vec::new(),
            Job::Auto { .. } => Vec::new(),
        };
        if let Some(p) = players.iter().find(|p| !is_local_address(&p.address) || p.uuid.is_empty()) {
            return Err(broken(&msg!("store-reason-bad-address", room = p.room.as_str())));
        }
        Ok(Some(note))
    }

    fn note_file(&self, room: &str) -> Option<String> {
        self.note_path(room).ok().map(|p| p.display().to_string())
    }

    fn clear_note(&self, room: &str) -> R<()> {
        let path = match self.note_path(room) {
            Ok(p) => p,
            Err(_) => return Ok(()), // no settings folder: there is no note
        };
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(msg!("store-cant-remove", file = path.display().to_string(), why = crate::i18n::io_reason(&e)).into()),
        }
    }

    fn save_auto(&self, file: &AutoFile) -> R<()> {
        self.write(self.file("auto.txt")?, &file.to_text())
    }

    fn remembered(&self) -> Option<Player> {
        let txt = read_capped(&self.file("speaker").ok()?, MAX_SMALL_FILE).ok()??;
        player_line(txt.trim_end_matches('\n')).filter(|p| super::upnp::http::is_local_address(&p.address))
    }

    fn remember_house(&self, rooms: &[Player]) {
        let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
        let text: String = rooms.iter().take(MAX_HOUSE).map(|p| format!("{}\t{}\t{}\n", clean(&p.address), clean(&p.uuid), clean(&p.room))).collect();
        // an empty list would wipe a good one
        if !text.is_empty() {
            let _ = self.file("house").and_then(|p| self.write(p, &text));
        }
    }

    fn remembered_house(&self) -> Vec<Player> {
        let kept = self.file("house").ok().and_then(|p| read_capped(&p, MAX_SMALL_FILE).ok().flatten()).map(|t| house_of(&t)).unwrap_or_default();
        if kept.is_empty() {
            self.remembered().into_iter().filter(|p| super::upnp::http::is_local_address(&p.address)).collect()
        } else {
            kept
        }
    }
}


#[cfg(feature = "measure")]
impl crate::app::ports::CurveStore for FileStore {
    fn save_curve(&self, c: &crate::domain::measurement::Curve) -> R<PathBuf> {
        let path = self.sub("curves")?.join(format!("{}-{}.csv", c.change.setting.key(), c.when));
        // it names the room (its unit id): only the owner reads it, like the history
        self.write(path.clone(), &curve_csv::to_csv(c))?;
        Ok(path)
    }

    fn curves(&self, max: usize) -> Vec<crate::domain::measurement::Curve> {
        let mut files: Vec<PathBuf> = self.curves_dir().and_then(|d| fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "csv")).collect())
            .unwrap_or_default();
        curve_csv::newest_first(&mut files);
        files.iter().filter_map(|p| curve_csv::load(p).ok()).take(max).collect()
    }

    fn newest_where(&self, keep: &dyn Fn(&crate::domain::measurement::Curve) -> bool) -> Option<crate::domain::measurement::Curve> {
        let mut files: Vec<PathBuf> = self.curves_dir().and_then(|d| fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "csv")).collect())
            .unwrap_or_default();
        curve_csv::newest_first(&mut files);
        // one file at a time, newest first: it stops at the first that fits, and never parses 100 files for it
        files.iter().filter_map(|p| curve_csv::load(p).ok()).find(|c| keep(c))
    }

    fn recent_where(&self, keep: &dyn Fn(&crate::domain::measurement::Curve) -> bool, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        let mut files: Vec<PathBuf> = self.curves_dir().and_then(|d| fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "csv")).collect())
            .unwrap_or_default();
        curve_csv::newest_first(&mut files);
        let (mut found, mut skipped) = (Vec::new(), Vec::new());
        // reads on until `max` fit, so files of other kinds in between never push the ones we want out
        for p in files {
            if found.len() >= max {
                break;
            }
            match curve_csv::load(&p) {
                Ok(c) if keep(&c) => found.push(c),
                Ok(_) => {}
                Err(e) => skipped.push(msg!("store-skipped", file = p.file_name().unwrap_or_default().to_string_lossy().to_string(), why = e.to_string())),
            }
        }
        (found, skipped)
    }

    fn recent(&self, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        let mut files: Vec<PathBuf> = self.curves_dir().and_then(|d| fs::read_dir(d).ok())
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "csv")).collect())
            .unwrap_or_default();
        curve_csv::newest_first(&mut files);
        let (mut found, mut skipped) = (Vec::new(), Vec::new());
        for p in files {
            if found.len() >= max {
                break;
            }
            match curve_csv::load(&p) {
                Ok(c) => found.push(c),
                Err(e) => skipped.push(msg!("store-skipped", file = p.file_name().unwrap_or_default().to_string_lossy().to_string(), why = e.to_string())),
            }
        }
        (found, skipped)
    }

    fn load_curve(&self, path: &Path) -> R<crate::domain::measurement::Curve> {
        curve_csv::load(path)
    }
}

/// Measurements as CSV: comment lines for the conditions, then one row per band.
#[cfg(feature = "measure")]
pub mod curve_csv {
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    use crate::domain::measurement::{offset_of, room_db, Band, Curve};
    use crate::domain::{Change, Setting};
    use crate::i18n::msg;
    use crate::R;

    /// A measurement is a few kilobytes; anything much bigger is something else.
    const MAX_CSV_BYTES: u64 = 5_000_000;
    /// A measurement has about 55 bands.
    const MAX_BANDS: usize = 2000;

    /// Newest first, by the time in the name (`trueplay-<time>.csv`, `sub-<time>.csv`): the first words differ.
    pub fn newest_first(files: &mut [std::path::PathBuf]) {
        let when = |p: &std::path::PathBuf| p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit('-').next()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        files.sort_by(|a, b| when(b).cmp(&when(a)).then_with(|| b.cmp(a)));
    }

    pub fn to_csv(c: &Curve) -> String {
        let mut s = format!(
            "# sonostune trueplay curve\n# when={}\n# vol={}\n# secs={}\n# pairs={}\n# mic={}\n# mic_sr={}\n# offset_db={:.2}\n",
            c.when,
            c.vol,
            c.secs,
            c.pairs,
            c.mic.replace(['\n', '\r'], " "),
            c.mic_sr,
            c.offset_db
        );
        // a speaker that could not say, and the files from before this was kept, have no line
        let software = crate::domain::check::scrub(&c.software);
        if !software.is_empty() {
            s += &format!("# software={software}\n");
        }
        let room = crate::domain::now::clean_text(&c.room);
        if !room.is_empty() {
            s += &format!("# room={room}\n");
        }
        // a measurement that is not of a seat has no line, and an older version skips the line like any other comment
        let seat = crate::domain::seats::clean_name(&c.seat).unwrap_or_default();
        if !seat.is_empty() {
            s += &format!("# seat={seat}\n");
        }
        if !c.change.is_trueplay() {
            // on_db is the second value, off_db the first; a file without these lines is a Trueplay measurement
            s += &format!("# setting={}\n# first={}\n# second={}\n", c.change.setting.key(), c.change.first.text(), c.change.second.text());
        }
        // where the sub, bass and treble were: a suggestion from this file holds only while they are still there
        if !c.dials.is_empty() {
            s += &format!("# dials={}\n", c.dials.iter().map(|(d, n)| format!("{}:{n}", d.key())).collect::<Vec<_>>().join(","));
        }
        s += "# on_db and off_db are band averages, so with pink noise they fall about 3 dB per octave.\n";
        s += "# room_on_db and room_off_db add that back (relative to 1 kHz): the room's response, flat when the room is.\n";
        s += "hz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant,room_on_db,room_off_db\n";
        for b in &c.bands {
            s += &format!(
                "{:.1},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.1},{},{:.2},{:.2}\n",
                b.hz,
                b.on_db,
                b.off_db,
                b.diff_db,
                c.shape(b),
                b.ci_db,
                b.null_db,
                b.snr_db,
                b.significant(c.offset_db) as u8,
                room_db(b.hz, b.on_db),
                room_db(b.hz, b.off_db)
            );
        }
        s
    }

    /// The dials line of a file, read as strictly as the rest: only the sub, bass and treble, only whole numbers in their
    /// range. Anything else is left out, and a file with none is one without a record.
    fn curve_dials(raw: &str) -> Vec<(Setting, i64)> {
        raw.split(',')
            .filter_map(|part| {
                let (key, n) = part.trim().split_once(':')?;
                let setting = Setting::from_key(key).filter(|s| matches!(s, Setting::Sub | Setting::Bass | Setting::Treble))?;
                let n: i64 = n.trim().parse().ok()?;
                setting.in_range(n).then_some((setting, n))
            })
            .collect()
    }

    /// Read a saved curve (older one-pass files load too, without statistics).
    pub fn load(path: &Path) -> R<Curve> {
        // a folder, or a pipe that never ends, is not a measurement
        if !fs::metadata(path).is_ok_and(|m| m.is_file()) {
            return Err(msg!("csv-not-a-file", file = path.display().to_string(), command1 = "sonostune paths", command2 = "sonostune measure").into());
        }
        let cant = |e: std::io::Error| {
            msg!("csv-cant-read", file = path.display().to_string(), why = crate::i18n::io_reason(&e), command = "sonostune paths")
        };
        // read at most one byte over the cap, so a huge file (or /dev/zero) never fills the memory
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(fs::File::open(path).map_err(cant)?, MAX_CSV_BYTES + 1), &mut bytes).map_err(cant)?;
        if bytes.len() as u64 > MAX_CSV_BYTES {
            return Err(msg!("csv-too-big", file = path.display().to_string(), mb = (MAX_CSV_BYTES / 1_000_000).to_string()).into());
        }
        let txt = String::from_utf8(bytes).map_err(|_| {
            msg!("csv-not-text", file = path.display().to_string(), command = "sonostune measure")
        })?;
        let mut meta = HashMap::new();
        let mut header: Vec<String> = Vec::new();
        let mut bands = Vec::new();
        let mut seen: HashMap<i64, usize> = HashMap::new();
        for (n, line) in txt.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(m) = line.strip_prefix("# ") {
                if let Some((k, v)) = m.split_once('=') {
                    meta.insert(k.to_string(), v.to_string());
                }
                continue;
            }
            if header.is_empty() {
                header = line.split(',').map(str::to_string).collect();
                continue;
            }
            let cols: Vec<f64> = line.split(',').map(|v| v.parse().unwrap_or(f64::NAN)).collect();
            let get = |name: &str| header.iter().position(|h| h == name).and_then(|i| cols.get(i).copied());
            let (Some(hz), Some(on), Some(off)) =
                (get("hz"), get("on_db").or(get("trueplay_on_db")), get("off_db").or(get("trueplay_off_db")))
            else {
                continue;
            };
            if !(hz.is_finite() && hz > 0.0 && on.is_finite() && off.is_finite()) {
                return Err(msg!("csv-not-a-number", file = path.display().to_string(), line = (n + 1).to_string(), command = "sonostune measure").into());
            }
            if let Some(first) = seen.insert(crate::domain::compare::band_key(hz), n + 1) {
                return Err(msg!("csv-twice", file = path.display().to_string(), hz = hz.to_string(), first = first, line = (n + 1).to_string(), command = "sonostune measure").into());
            }
            if bands.len() >= MAX_BANDS {
                return Err(msg!("csv-too-many-bands", file = path.display().to_string(), max = MAX_BANDS).into());
            }
            bands.push(Band {
                hz,
                on_db: on,
                off_db: off,
                diff_db: get("diff_db").unwrap_or(on - off),
                null_db: get("null_db").unwrap_or(f64::NAN),
                ci_db: get("ci95_db").unwrap_or(f64::NAN),
                snr_db: get("snr_db").unwrap_or(f64::NAN),
            });
        }
        if bands.is_empty() {
            return Err(msg!("csv-no-bands", file = path.display().to_string(), command = "sonostune measure").into());
        }
        let num = |k: &str| meta.get(k).and_then(|v| v.parse::<f64>().ok());
        let when = num("when").map(|v| v as u64).unwrap_or_else(|| {
            // older files: trueplay-<unix time>.csv
            path.file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.rsplit('-').next())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        });
        let offset_db = num("offset_db").unwrap_or_else(|| offset_of(&bands));
        let change = match meta.get("setting") {
            None => Change::trueplay(),
            Some(key) => {
                let bad = || msg!("csv-bad-setting", file = path.display().to_string(), command = "sonostune measure");
                let setting = Setting::from_key(key).ok_or_else(bad)?;
                let value = |k: &str| meta.get(k).and_then(|raw| setting.parse(raw).ok().filter(|v| v.text() == *raw)).ok_or_else(bad);
                let change = Change { setting, first: value("first")?, second: value("second")? };
                change.problem().map_or(Ok(change), |_| Err(bad()))?
            }
        };
        Ok(Curve {
            bands,
            offset_db,
            pairs: num("pairs").unwrap_or(1.0) as usize,
            secs: num("secs").unwrap_or(0.0),
            vol: num("vol").unwrap_or(0.0) as i64,
            mic: meta.get("mic").cloned().unwrap_or_else(|| "?".into()),
            mic_sr: num("mic_sr").unwrap_or(0.0) as u32,
            when,
            change,
            dials: meta.get("dials").map(|v| curve_dials(v)).unwrap_or_default(),
            // read from a file anyone may have edited: scrubbed again, and one line
            software: meta.get("software").map(|v| crate::domain::check::scrub(v)).unwrap_or_default(),
            room: meta.get("room").map(|v| crate::domain::now::clean_text(v).chars().take(80).collect()).unwrap_or_default(),
            // read from a file anyone may have edited: cleaned again, and one line
            seat: meta.get("seat").and_then(|v| crate::domain::seats::clean_name(v).ok()).unwrap_or_default(),
            file: Some(path.to_path_buf()),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_dials_are_kept_and_a_bad_line_is_read_as_far_as_it_goes() {
            let mut c = Curve { bands: vec![Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 }], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Mic".into(), mic_sr: 48_000, when: 5, change: Change::trueplay(), dials: vec![(Setting::Sub, 2), (Setting::Bass, -1), (Setting::Treble, 0)], software: String::new(), room: String::new(), seat: String::new(), file: None };
            let dir = std::env::temp_dir().join(format!("sonostune-dials-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("a.csv");
            let csv = to_csv(&c);
            assert!(csv.contains("# dials=sub:2,bass:-1,treble:0\n"), "{csv}");
            fs::write(&path, &csv).unwrap();
            assert_eq!(load(&path).unwrap().dials, c.dials);
            // only the three dials, only numbers in their range (sub 99 and bass x are left out)
            fs::write(&path, csv.replace("sub:2,bass:-1,treble:0", "sub:99,bass:x,volume:5,treble:3, bass : 2")).unwrap();
            assert_eq!(load(&path).unwrap().dials, vec![(Setting::Treble, 3), (Setting::Bass, 2)], "spaces are let go, the rest is not");
            // no record: no line, and an old file loads with none
            c.dials.clear();
            let csv = to_csv(&c);
            assert!(!csv.contains("# dials"), "{csv}");
            fs::write(&path, csv).unwrap();
            assert!(load(&path).unwrap().dials.is_empty());
            let _ = fs::remove_dir_all(&dir);
        }

        #[test]
        fn the_seat_is_kept_one_line_and_a_file_without_one_has_none() {
            let band = Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 };
            let mut c = Curve { bands: vec![band], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Mic".into(), mic_sr: 48_000, when: 5, change: Change::trueplay(), software: String::new(), room: String::new(), seat: String::new(), dials: Vec::new(), file: None };
            let dir = std::env::temp_dir().join(format!("sonostune-seat-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("a.csv");
            assert!(!to_csv(&c).contains("# seat="), "no seat, no line");
            fs::write(&path, to_csv(&c)).unwrap();
            assert_eq!(load(&path).unwrap().seat, "");
            c.seat = "Sofa, left".into();
            fs::write(&path, to_csv(&c)).unwrap();
            assert_eq!(load(&path).unwrap().seat, "Sofa, left");
            // a name with a line break cannot start another line
            c.seat = "Sofa\n# setting=sub".into();
            assert!(!to_csv(&c).lines().any(|l| l.starts_with("# setting=")), "{}", to_csv(&c));
            // an edited file with a name that is too long has none
            fs::write(&path, to_csv(&Curve { seat: "Sofa".into(), ..c.clone() }).replace("# seat=Sofa", &format!("# seat={}", "x".repeat(60)))).unwrap();
            assert_eq!(load(&path).unwrap().seat, "");
            // the rest of the file is read as before by a reader that does not know the line: it is a comment
            fs::write(&path, to_csv(&Curve { seat: "Sofa".into(), ..c.clone() })).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.lines().filter(|l| l.starts_with("# seat=")).all(|l| l.starts_with("# ")));
            let _ = fs::remove_dir_all(&dir);
        }

        #[test]
        fn the_software_version_is_kept_one_line_and_an_old_file_has_none() {
            let mut c = Curve { bands: vec![Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 }], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Mic".into(), mic_sr: 48_000, when: 5, change: Change::trueplay(), software: "99.9-12345 (17.0)".into(), room: String::new(), dials: Vec::new(), seat: String::new(), file: None };
            let dir = std::env::temp_dir().join(format!("sonostune-sw-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("a.csv");
            fs::write(&path, to_csv(&c)).unwrap();
            assert_eq!(load(&path).unwrap().software, "99.9-12345 (17.0)");
            // the room is not a version, and the unit id is kept as it is
            c.room = "RINCON_5CAAFD1A2B3C01400".into();
            fs::write(&path, to_csv(&c)).unwrap();
            assert_eq!(load(&path).unwrap().room, "RINCON_5CAAFD1A2B3C01400");
            c.room = "RINCON_A\n# setting=sub".into();
            assert!(!to_csv(&c).lines().any(|l| l.starts_with("# setting=")));
            c.room = String::new();
            assert!(!to_csv(&c).contains("# room="), "an unknown room has no line");
            // a version with a new line in it cannot start a line of its own (like "# setting=")
            c.software = "1.0\n# setting=sub".into();
            let csv = to_csv(&c);
            assert!(!csv.lines().any(|l| l.starts_with("# setting=")), "{csv}");
            // unknown: no line at all, and a file without one loads with an empty version
            c.software = String::new();
            let csv = to_csv(&c);
            assert!(!csv.contains("# software"), "{csv}");
            fs::write(&path, csv).unwrap();
            assert_eq!(load(&path).unwrap().software, "");
            // a file written by hand with an address in it is scrubbed on the way in
            fs::write(&path, to_csv(&Curve { software: "1.0".into(), ..c }).replace("# software=1.0", "# software=1.0 192.168.1.77")).unwrap();
            assert_eq!(load(&path).unwrap().software, "1.0 192.168.1.x");
            let _ = fs::remove_dir_all(&dir);
        }

        #[test]
        fn csv_round_trips() {
            let c = Curve {
                bands: vec![
                    Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 },
                    Band { hz: 4000.0, on_db: -50.0, off_db: -53.0, diff_db: 3.0, null_db: 0.2, ci_db: 0.23, snr_db: 25.0 },
                ],
                offset_db: 0.5,
                pairs: 3,
                secs: 10.0,
                vol: 12,
                mic: "Test Mic".into(),
                mic_sr: 48_000,
                when: 1_700_000_000,
                change: Change::trueplay(),
                software: "98.1-83231 (16.2)".into(),
                room: "RINCON_A01400".into(),
                dials: Vec::new(), seat: String::new(), file: None,
            };
            let path = std::env::temp_dir().join(format!("sonostune-test-{}.csv", std::process::id()));
            let csv = to_csv(&c);
            // 4 kHz is two octaves up: +6.02 dB, so -53 reads as -46.98
            assert!(csv.lines().any(|l| l.starts_with("4000.0,") && l.ends_with(",-43.98,-46.98")), "{csv}");
            fs::write(&path, csv).unwrap();
            let back = load(&path).unwrap();
            let _ = fs::remove_file(&path);
            assert_eq!(back.bands.len(), 2);
            assert_eq!(back.pairs, 3);
            assert_eq!(back.vol, 12);
            assert_eq!(back.when, 1_700_000_000);
            assert_eq!(back.mic, "Test Mic");
            assert_eq!(back.software, "98.1-83231 (16.2)");
            assert!((back.offset_db - 0.5).abs() < 1e-9);
            assert!((back.bands[0].diff_db + 4.0).abs() < 1e-9);
            assert!(back.bands[0].significant(back.offset_db));
        }

        #[test]
        fn a_measurement_of_another_setting_keeps_what_it_switched() {
            let band = Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 };
            let mut c = Curve { bands: vec![band], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Test Mic".into(), mic_sr: 48_000, when: 1_700_000_001, change: Change::levels(Setting::Sub, 0, 4).unwrap(), software: String::new(), room: String::new(), dials: Vec::new(), seat: String::new(), file: None };
            let csv = to_csv(&c);
            assert!(csv.contains("# setting=sub\n# first=0\n# second=4\n"), "{csv}");
            let path = std::env::temp_dir().join(format!("sonostune-test-sub-{}.csv", std::process::id()));
            fs::write(&path, &csv).unwrap();
            let back = load(&path).unwrap();
            assert_eq!(back.change, c.change);
            // a Trueplay measurement writes none of it, and a file without it is a Trueplay measurement
            c.change = Change::trueplay();
            assert!(!to_csv(&c).contains("# setting="));
            // a setting we don't know, or a value out of its range, is not read as something else
            for bad in [csv.replace("setting=sub", "setting=sofa"), csv.replace("second=4", "second=40"), csv.replace("second=4", "second=0"), csv.replace("first=0", "first=loud")] {
                fs::write(&path, bad).unwrap();
                let e = load(&path).unwrap_err().to_string();
                assert!(e.contains("which setting it measured"), "{e}");
            }
            let _ = fs::remove_file(&path);
        }

        #[test]
        fn the_newest_comes_first_whatever_the_setting() {
            let mut files: Vec<std::path::PathBuf> = ["trueplay-100.csv", "sub-300.csv", "loudness-200.csv", "trueplay-90.csv"].iter().map(Into::into).collect();
            newest_first(&mut files);
            let names: Vec<&str> = files.iter().map(|f| f.to_str().unwrap()).collect();
            assert_eq!(names, ["sub-300.csv", "loudness-200.csv", "trueplay-100.csv", "trueplay-90.csv"]);
        }

        fn fixture(name: &str) -> std::path::PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
        }

        #[test]
        fn loads_a_0_1_1_file_and_a_0_2_0_file_alike() {
            use crate::domain::compare::{compare, Which};
            let old = load(&fixture("curve-0.1.1.csv")).unwrap();
            let new = load(&fixture("curve-0.2.0.csv")).unwrap();
            assert_eq!((old.bands.len(), new.bands.len()), (6, 6));
            assert_eq!((old.when, new.when), (1_796_000_000, 1_796_100_000));
            assert!((old.bands[0].ci_db - 0.5).abs() < 1e-9 && (new.bands[0].ci_db - 0.5).abs() < 1e-9);
            // the room columns of the new file are what the old file gets computed
            assert!((room_db(63.0, new.bands[0].on_db) - 4.0).abs() < 0.01);
            assert!((room_db(63.0, old.bands[0].on_db)).abs() < 0.01);
            // both formats take part in a comparison, with Trueplay on and for the room alone
            for which in [Which::TrueplayOn, Which::RoomOnly] {
                let c = compare(&old, &new, which);
                assert_eq!(c.summary(), "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.");
            }
        }

        #[test]
        fn the_0_1_1_fixture_is_what_0_1_1_wrote() {
            // the header and comment lines of to_csv in v0.1.1 (git show v0.1.1:src/adapters/store.rs)
            let txt = fs::read_to_string(fixture("curve-0.1.1.csv")).unwrap();
            let lines: Vec<&str> = txt.lines().collect();
            let keys: Vec<&str> = lines[..8].iter().map(|l| l.split('=').next().unwrap()).collect();
            assert_eq!(keys, ["# sonostune trueplay curve", "# when", "# vol", "# secs", "# pairs", "# mic", "# mic_sr", "# offset_db"]);
            assert_eq!(lines[8], "hz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant");
            assert!(!txt.contains("room_on_db"));
        }

        #[test]
        fn a_file_from_before_the_noise_check_loads_but_cannot_be_judged() {
            use crate::domain::compare::{compare, Which};
            let single = load(&fixture("curve-single-pass.csv")).unwrap();
            let new = load(&fixture("curve-0.2.0.csv")).unwrap();
            assert_eq!(single.bands.len(), 6);
            let s = compare(&single, &new, Which::TrueplayOn).summary();
            assert!(s.contains("older version") && s.contains("nothing could be judged"), "{s}");
        }

        #[test]
        fn a_broken_file_is_named_in_the_message() {
            let err = load(&fixture("curve-broken.csv")).unwrap_err().to_string();
            assert!(err.contains("curve-broken.csv") && err.contains("sonostune measure"), "{err}");
            let gone = load(&fixture("curve-gone.csv")).unwrap_err().to_string();
            assert!(gone.contains("curve-gone.csv") && gone.contains("sonostune paths"), "{gone}");
        }

        #[test]
        fn a_row_that_isnt_a_number_is_refused_with_its_line() {
            let head = "hz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant\n";
            for (name, row, line) in [("nan", "NaN,-50.0,-45.0,-5.0,0,0.5,0.3,20,0", 2), ("abc", "100.0,abc,-45.0,-5.0,0,0.5,0.3,20,0", 2), ("inf", "100.0,-50.0,inf,-5.0,0,0.5,0.3,20,0", 2)] {
                let path = std::env::temp_dir().join(format!("sonostune-bad-{name}-{}.csv", std::process::id()));
                fs::write(&path, format!("{head}{row}\n")).unwrap();
                let err = load(&path).unwrap_err().to_string();
                let _ = fs::remove_file(&path);
                assert!(err.contains(&format!("sonostune-bad-{name}")) && err.contains(&format!("line {line}")), "{err}");
            }
        }

        #[test]
        fn zero_or_negative_frequencies_blank_lines_binary_files_and_too_many_bands() {
            let head = "hz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant\n";
            let try_load = |name: &str, bytes: Vec<u8>| {
                let path = std::env::temp_dir().join(format!("sonostune-{name}-{}.csv", std::process::id()));
                fs::write(&path, bytes).unwrap();
                let r = load(&path);
                let _ = fs::remove_file(&path);
                r
            };
            let err = try_load("zero", format!("{head}\n100.0,-50,-45,-5,0,0.5,0.3,20,0\n0.0,-50,-45,-5,0,0.5,0.3,20,0\n").into_bytes()).unwrap_err().to_string();
            assert!(err.contains("sonostune-zero") && err.contains("line 4"), "{err}");
            let err = try_load("neg", format!("{head}-100.0,-50,-45,-5,0,0.5,0.3,20,0\n").into_bytes()).unwrap_err().to_string();
            assert!(err.contains("line 2"), "{err}");
            // blank lines, also before the header, are skipped
            let ok = try_load("blank", format!("\n{head}\n100.0,-50,-45,-5,0,0.5,0.3,20,0\n\n200.0,-50,-45,-5,0,0.5,0.3,20,0\n").into_bytes()).unwrap();
            assert_eq!(ok.bands.len(), 2);
            let err = try_load("binary", vec![0xff, 0xfe, 0x00, 0x80]).unwrap_err().to_string();
            assert!(err.contains("sonostune-binary") && err.contains("isn't a text file") && !err.contains("Check the file name"), "{err}");
            let many: String = (0..=MAX_BANDS).map(|i| format!("{:.3},-50,-45,-5,0,0.5,0.3,20,0\n", 50.0 * 1.01f64.powi(i as i32))).collect();
            let err = try_load("many", format!("{head}{many}").into_bytes()).unwrap_err().to_string();
            assert!(err.contains("more than 2000 bands"), "{err}");
        }

        #[test]
        fn a_repeated_frequency_a_folder_and_unreadable_newest_files() {
            let head = "hz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant\n";
            let dir = std::env::temp_dir().join(format!("sonostune-recent-{}", std::process::id()));
            let curves = dir.join("curves");
            fs::create_dir_all(&curves).unwrap();
            let row = |hz: &str| format!("{hz},-50,-45,-5,0,0.5,0.3,20,0\n");
            let dup = curves.join("trueplay-3.csv");
            fs::write(&dup, format!("{head}{}{}{}", row("100.0"), row("200.0"), row("100.0"))).unwrap();
            let err = load(&dup).unwrap_err().to_string();
            assert!(err.contains("trueplay-3.csv") && err.contains("line 2") && err.contains("line 4"), "{err}");
            let folder = load(&dir).unwrap_err().to_string();
            assert!(folder.contains("isn't a file"), "{folder}");
            fs::write(curves.join("trueplay-1.csv"), format!("{head}{}", row("100.0"))).unwrap();
            fs::write(curves.join("trueplay-2.csv"), format!("{head}{}", row("100.0"))).unwrap();
            let store = crate::adapters::store::FileStore::at(&dir);
            let (found, skipped) = crate::app::ports::CurveStore::recent(&store, 2);
            let _ = fs::remove_dir_all(&dir);
            assert_eq!(found.len(), 2);
            assert_eq!(skipped.len(), 1);
            assert!(skipped[0].starts_with("Skipped trueplay-3.csv: ") && skipped[0].contains("line 4"), "{skipped:?}");
        }

        #[test]
        fn recent_where_reads_on_past_other_files_until_enough_fit() {
            let head = "# seat=Sofa\nhz,on_db,off_db,diff_db,shape_db,ci95_db,null_db,snr_db,significant\n100.0,-50,-45,-5,0,0.5,0.3,20,0\n";
            let dir = std::env::temp_dir().join(format!("sonostune-where-{}", std::process::id()));
            let curves = dir.join("curves");
            fs::create_dir_all(&curves).unwrap();
            // two seat files, then 30 newer files that are not seats
            fs::write(curves.join("trueplay-1.csv"), head).unwrap();
            fs::write(curves.join("trueplay-2.csv"), head).unwrap();
            for i in 10..40 {
                fs::write(curves.join(format!("trueplay-{i}.csv")), head.replace("# seat=Sofa\n", "")).unwrap();
            }
            let store = crate::adapters::store::FileStore::at(&dir);
            let (found, skipped) = crate::app::ports::CurveStore::recent_where(&store, &|c| !c.seat.is_empty(), 5);
            let (one, _) = crate::app::ports::CurveStore::recent_where(&store, &|c| !c.seat.is_empty(), 1);
            let _ = fs::remove_dir_all(&dir);
            assert_eq!((found.len(), skipped.len()), (2, 0));
            assert_eq!(one.len(), 1, "stops at max");
        }

        #[test]
        fn a_huge_file_is_refused_without_reading_it() {
            let path = std::env::temp_dir().join(format!("sonostune-huge-{}.csv", std::process::id()));
            fs::write(&path, vec![b'a'; MAX_CSV_BYTES as usize + 1]).unwrap();
            let err = load(&path).unwrap_err().to_string();
            let _ = fs::remove_file(&path);
            assert!(err.contains("sonostune-huge") && err.contains("too big"), "{err}");
        }

        #[test]
        fn loads_the_old_single_pass_format() {
            let path = std::env::temp_dir().join(format!("trueplay-1796640806-{}.csv", std::process::id()));
            fs::write(&path, "hz,trueplay_on_db,trueplay_off_db,diff_db,shape_db,snr_db\n99.2,-50.0,-45.7,-4.3,-5.2,12.0\n")
                .unwrap();
            let c = load(&path).unwrap();
            let _ = fs::remove_file(&path);
            assert_eq!(c.bands.len(), 1);
            assert!((c.bands[0].diff_db + 4.3).abs() < 1e-9);
            assert!(!c.bands[0].significant(c.offset_db), "no null test = never significant");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setting::MusicMode;
    use crate::domain::{Speech, Value};

    fn temp_store(tag: &str) -> FileStore {
        let d = std::env::temp_dir().join(format!("sonostune-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        FileStore::at(d)
    }

    #[test]
    fn the_record_of_own_tunings_is_kept_privately_and_read_back() {
        use crate::app::ports::OwnTunings;
        use crate::domain::own_tuning::Tuning;
        use crate::domain::own_tuning_record::{On, Record};
        let store = temp_store("own-tunings-record");
        let room = Player::new("192.0.2.10", "RINCON_FAKE1001400", "Living Room");
        // an older settings folder has nothing: that is an empty record and not an error
        let empty = store.load_own(&room).unwrap();
        assert_eq!((empty.room.as_str(), empty.kept.len(), empty.on.clone()), ("Living Room", 0, On::Unknown));
        assert_eq!(store.all_own().unwrap(), (Vec::new(), Vec::new()));
        let mut record = Record::new("Living Room");
        let n = record.add(Tuning::parse("name Evening\nL peak 400 -8 1.4\n", "x").unwrap(), 1_800_000_000);
        store.save_own(&room, &record).unwrap();
        assert_eq!(store.load_own(&room).unwrap().get(n).unwrap().tuning.name, "Evening");
        assert_eq!(store.all_own().unwrap().0.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = store.own_path(&room.uuid).unwrap();
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(file.parent().unwrap()).unwrap().permissions().mode() & 0o077, 0, "the folder is private too");
        }
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_damaged_or_newer_record_is_named_and_never_written_over() {
        use crate::app::ports::OwnTunings;
        use crate::domain::own_tuning_record::Record;
        let store = temp_store("own-tunings-damaged");
        let room = Player::new("192.0.2.10", "RINCON_FAKE1001400", "Living Room");
        store.save_own(&room, &Record::new("Living Room")).unwrap();
        let file = store.own_path(&room.uuid).unwrap();
        for (text, says) in [("nonsense\n", "damaged"), ("sonostune-own-tunings 99\nroom X\n", "newer")] {
            fs::write(&file, text).unwrap();
            let e = store.load_own(&room).unwrap_err().to_string();
            assert!(e.contains(says), "{e}");
            // the speaker's unit id is in the file name and never in the words
            assert!(!e.contains("RINCON"), "{e}");
            // `tuning list` says the same, and lists what it could read
            let (records, warnings) = store.all_own().unwrap();
            assert!(records.is_empty() && warnings.len() == 1 && warnings[0].contains(says), "{warnings:?}");
            assert_eq!(fs::read_to_string(&file).unwrap(), text, "the file is left as it was");
        }
        // too big to read: refused, not read whole
        fs::write(&file, vec![b'x'; crate::domain::own_tuning_record::MAX_BYTES as usize + 1]).unwrap();
        assert!(store.load_own(&room).is_err());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_file_where_the_lock_folder_should_be_is_a_folder_problem_and_not_a_busy_list() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::ports::Speaker;
        use crate::domain::alarm::{Recurrence, TimeOfDay};
        let store = temp_store("locks-is-a-file");
        let dir = store.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("locks"), "not a folder").unwrap();
        let sp = FakeSpeaker::new();
        let started = std::time::Instant::now();
        let e = crate::app::soft::add(&sp, &store, &sp.player().clone(), TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, 30, None, std::time::Duration::from_secs(300)).unwrap_err().to_string();
        assert!(e.contains("was not made") && e.contains("settings folder") && e.contains("try again"), "{e}");
        assert!(!e.contains("another copy") && !e.contains("Wait a moment"), "waiting would never help: {e}");
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "no wait for a lock that can't be looked at: {:?}", started.elapsed());
        assert_eq!(sp.alarm_calls(), ["create", "destroy 1"], "the alarm just made is taken away again");
        assert!(sp.stored_alarms().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_programs_adding_and_clearing_at_once_lose_nothing() {
        use crate::domain::left::{Left, Why};
        let dir = temp_store("left-race").dir().unwrap().to_path_buf();
        let entry = |t: u64, i: u64| Left::new(&format!("RINCON_{t}_{i}"), "Den", Why::TooOld, 1_000 + t * 10 + i, 90_000, "sub was 4");
        let handles: Vec<_> = (0..4)
            .map(|t| {
                let dir = dir.clone();
                // each thread has its own store on the same folder, like the service and the window
                std::thread::spawn(move || {
                    let store = FileStore::at(dir);
                    for i in 0..4 {
                        // a slow computer can hold the lock past the 3 seconds one try waits: "busy" is an answer, so ask again
                        let tries = (0..20).find_map(|_| match store.add_left(&entry(t, i)) {
                            Err(crate::app::ports::NotKept::Busy) => None,
                            other => Some(other),
                        });
                        tries.expect("still busy after 20 tries").unwrap();
                        if i == 1 {
                            // "Got it" for the first one, while the others add theirs
                            assert!((0..20).any(|_| store.clear_left(&[entry(t, 0)])), "not cleared after 20 tries");
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        // 4 threads x (4 added, 1 cleared) = 12, the most the list keeps
        let left = FileStore::at(dir).load_left();
        assert_eq!(left.len(), 12, "{left:?}");
        assert!(left.iter().all(|l| !l.uuid.ends_with("_0")), "a cleared entry stayed: {left:?}");
    }

    /// The interleaving is forced, not hoped for: this test holds the list's lock itself, the way another program does in the
    /// middle of its read, change and write. A clear or an add that does not take the lock gets in anyway and changes the file.
    fn hold_the_list(store: &FileStore) -> Box<dyn Send> {
        match store.lock_raw("service-left").unwrap() {
            LockOutcome::Got(g) => g,
            _ => panic!("the lock is free"),
        }
    }

    fn one_entry(n: u64) -> crate::domain::left::Left {
        crate::domain::left::Left::new(&format!("RINCON_{n}"), "Den", crate::domain::left::Why::TooOld, 1_000 + n, 90_000, "sub was 4")
    }

    #[test]
    fn clearing_the_list_waits_for_the_lock_and_changes_nothing_while_it_is_held() {
        let store = temp_store("left-clear-lock");
        store.add_left(&one_entry(1)).unwrap();
        let held = hold_the_list(&store);
        assert!(!store.clear_left(&[one_entry(1)]), "turned away: the list is in use");
        assert_eq!(store.load_left().len(), 1, "nothing was removed while another program held the lock");
        drop(held);
        assert!(store.clear_left(&[one_entry(1)]));
        assert!(store.load_left().is_empty());
    }

    #[test]
    fn adding_to_the_list_while_the_lock_is_held_is_busy_and_writes_nothing() {
        use crate::app::ports::NotKept;
        let store = temp_store("left-add-lock");
        let held = hold_the_list(&store);
        assert_eq!(store.add_left(&one_entry(2)), Err(NotKept::Busy));
        assert!(store.load_left().is_empty());
        drop(held);
        store.add_left(&one_entry(2)).unwrap();
        // a folder that can't be written is another thing than a busy list
        let blocked = temp_store("left-add-blocked");
        fs::create_dir_all(blocked.dir().unwrap().join("service-left")).unwrap();
        assert_eq!(blocked.add_left(&one_entry(3)), Err(NotKept::CantWrite));
    }

    #[test]
    fn a_list_of_what_was_left_that_cannot_be_read_is_never_written_over_or_deleted() {
        use crate::app::ports::NotKept;
        let store = temp_store("left-unreadable");
        let dir = store.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        // not text: the records may be fine on a disk that reads again, so they stay as they are
        let bytes = [0xff, 0xfe, 0x00, 0xc3, 0x28];
        fs::write(dir.join("service-left"), bytes).unwrap();
        assert_eq!(store.add_left(&one_entry(1)), Err(NotKept::CantWrite));
        assert_eq!(fs::read(dir.join("service-left")).unwrap(), bytes);
        assert!(!store.clear_left(&[one_entry(1)]), "nothing is cleared that was not read");
        assert_eq!(fs::read(dir.join("service-left")).unwrap(), bytes);
        // an unreadable list shows as empty (it is only for showing), and a new one is not started beside it
        assert!(store.load_left().is_empty());
        // a file that does not exist is an empty list, as before
        let fresh = temp_store("left-missing");
        fresh.add_left(&one_entry(2)).unwrap();
        assert_eq!(fresh.load_left().len(), 1);
    }

    fn some_tuning(at: u64) -> Tuning {
        // MADE UP values
        Tuning { saved_unix: at, room: "Den".into(), event: vec![crate::domain::tuning::Field { name: "RoomCalibrationID".into(), value: "MADE-UP".into(), raw: "MADE-UP".into() }], ..Tuning::default() }
    }

    /// Where the computer's reason is the system's own text ("No such file or directory (os error 2)"), the person gets our words instead.
    #[test]
    fn a_file_the_computer_cannot_use_is_said_without_the_system_text() {
        let store = temp_store("no-os-text");
        let dir = store.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut said: Vec<(&str, String)> = vec![
            ("playlist, missing file", crate::app::playlist::load(&dir.join("none.m3u"), None).map(|_| String::new()).unwrap_err().to_string()),
            ("backup, missing file", BackupDisk.read(&dir.join("none.txt")).unwrap_err().to_string()),
        ];
        // a folder the person may not write in (Mac and Linux)
        #[cfg(unix)]
        {
            use crate::app::ports::Store;
            use std::os::unix::fs::PermissionsExt;
            let shut = dir.join("shut");
            fs::create_dir_all(&shut).unwrap();
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o500)).unwrap();
            // a user who may write anyway (root) has nothing to refuse
            if fs::write(shut.join("probe"), "x").is_err() {
                let inside = FileStore::at(shut.clone());
                said.push(("write, no permission", inside.write(shut.join("x.txt"), "x").unwrap_err().to_string()));
                said.push(("history, no permission", inside.append_history(&played(1, "Song")).unwrap_err().to_string()));
                said.push(("lock, no permission", crate::adapters::lock::take(&shut, "RINCON_X").map(|_| ()).unwrap_err().to_string()));
            }
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for (what, text) in &said {
            assert!(!text.contains("os error") && !text.contains("No such file") && !text.contains("Permission denied") && !text.contains("entity not found"), "{what}: {text}");
            assert!(text.contains("the file or folder is not there") || text.contains("this computer does not let sonostune use it"), "{what}: {text}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_file_is_new_never_replaced_and_read_whole() {
        let s = temp_store("backup-file");
        let dir = s.dir().unwrap();
        fs::create_dir_all(dir).unwrap();
        let path = dir.join("one.txt");
        BackupDisk.write_new(&path, "sonostune-backup 1\nend\n").unwrap();
        assert_eq!(BackupDisk.read(&path).unwrap(), "sonostune-backup 1\nend\n");
        let e = BackupDisk.write_new(&path, "other").unwrap_err().to_string();
        assert!(e.contains("There is already a file called") && e.contains("Pick another name"), "{e}");
        assert_eq!(BackupDisk.read(&path).unwrap(), "sonostune-backup 1\nend\n", "the first one is untouched");
        // a folder that isn't there says what to do, and leaves nothing behind
        let e = BackupDisk.write_new(&dir.join("no-such-folder").join("x.txt"), "x").unwrap_err().to_string();
        assert!(e.contains("Couldn't write") && e.contains("Check that the folder exists"), "{e}");
        let missing = BackupDisk.read(&dir.join("missing.txt")).unwrap_err().to_string();
        assert!(missing.contains("Couldn't read") && missing.contains("(the file or folder is not there)") && !missing.contains("entity not found"), "{missing}");
        // in Dutch the computer's reason is Dutch too, not the system's English
        let missing_nl = crate::i18n::tests::in_language("nl", || BackupDisk.read(&dir.join("missing.txt")).unwrap_err().to_string());
        assert!(missing_nl.contains("Kon") && missing_nl.contains("(het bestand of de map is er niet)") && !missing_nl.contains("not found"), "{missing_nl}");
        let no_folder_nl = crate::i18n::tests::in_language("nl", || BackupDisk.write_new(&dir.join("no-such-folder").join("x.txt"), "x").unwrap_err().to_string());
        assert!(no_folder_nl.contains("het bestand of de map is er niet"), "{no_folder_nl}");
        // too big, and not text
        let big = dir.join("big.txt");
        fs::write(&big, vec![b'a'; MAX_BACKUP_FILE as usize + 1]).unwrap();
        assert!(BackupDisk.read(&big).unwrap_err().to_string().contains("too big"));
        let bin = dir.join("bin.dat");
        fs::write(&bin, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(BackupDisk.read(&bin).unwrap_err().to_string().contains("isn't a sonostune backup"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pinned_rooms_are_saved_in_order_and_read_back() {
        let store = temp_store("pins");
        assert_eq!(store.load_pins().unwrap(), Vec::<String>::new(), "nothing saved yet is an empty list, not an error");
        let pins = vec!["Office".to_string(), "Living Room".to_string()];
        store.save_pins(&pins).unwrap();
        assert_eq!(store.load_pins().unwrap(), pins);
        assert_eq!(fs::read_to_string(store.dir().unwrap().join("pinned.txt")).unwrap(), "Office\nLiving Room\n", "a plain text file a person can read");
        store.save_pins(&[]).unwrap();
        assert_eq!(store.load_pins().unwrap(), Vec::<String>::new());
        assert!(tmp_files(store.dir().unwrap()).is_empty());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn paused_rooms_are_kept_read_back_and_forgotten_and_a_bad_file_says_what_to_do() {
        let store = temp_store("paused");
        assert!(store.load_paused().unwrap().is_empty(), "nothing saved yet is an empty list, not an error");
        let list = vec![Paused { uuid: "RINCON_1".into(), room: "Den".into(), at: 5, seen: 0xabc }];
        store.save_paused(&list).unwrap();
        assert_eq!(store.load_paused().unwrap(), list);
        let text = fs::read_to_string(store.dir().unwrap().join("paused.txt")).unwrap();
        assert_eq!(text, "RINCON_1\t5\tabc\tDen\n", "the room, the time and a number: no words of the music");
        store.save_paused(&[]).unwrap();
        assert!(!store.dir().unwrap().join("paused.txt").exists());
        store.save_paused(&[]).unwrap();
        assert!(tmp_files(store.dir().unwrap()).is_empty());
        fs::write(store.dir().unwrap().join("paused.txt"), vec![b'x'; 70 * 1024]).unwrap();
        let e = store.load_paused().unwrap_err().to_string();
        assert!(e.contains("paused.txt") && e.contains("too big") && e.contains("Delete that file"), "{e}");
        fs::write(store.dir().unwrap().join("paused.txt"), "garbage\n").unwrap();
        assert!(store.load_paused().unwrap().is_empty(), "a line that makes no sense reads as no room");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    fn played(at: u64, title: &str) -> Played {
        Played { at, room: "Den".into(), source: "queue".into(), title: title.into(), artist: "Band".into(), album: String::new() }
    }

    #[test]
    fn a_remembered_speaker_off_this_network_is_not_used() {
        let store = temp_store("remembered-off-net");
        let dir = store.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("speaker"), "203.0.113.5\tRINCON_X\tDen\n").unwrap();
        assert!(store.remembered().is_none());
        fs::write(dir.join("speaker"), "192.168.1.20\tRINCON_X\tDen\n").unwrap();
        assert_eq!(store.remembered().unwrap().uuid, "RINCON_X");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_history_write_that_fails_halfway_leaves_no_half_line_in_front_of_the_next_entry() {
        let store = temp_store("history-half-write");
        store.append_history(&played(1, "One")).unwrap();
        let e = store.append_history_via(&played(2, "Two"), |f, bytes| {
            std::io::Write::write_all(f, &bytes[..bytes.len() / 2])?;
            Err(std::io::Error::other("disk full"))
        });
        assert!(e.is_err());
        store.append_history(&played(3, "Three")).unwrap();
        assert_eq!(store.load_history().unwrap(), vec![played(1, "One"), played(3, "Three")]);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn history_is_off_until_turned_on_and_off_again_at_once() {
        let store = temp_store("history-flag");
        assert!(!store.history_enabled(), "off by default");
        store.set_history_enabled(true).unwrap();
        assert!(store.history_enabled());
        assert!(FileStore::at(store.dir().unwrap()).history_enabled(), "another copy of the program sees it");
        store.set_history_enabled(false).unwrap();
        assert!(!store.history_enabled());
        store.set_history_enabled(false).unwrap();
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn history_is_added_to_read_back_emptied_and_never_holds_more_than_the_words() {
        let store = temp_store("history");
        assert!(store.load_history().unwrap().is_empty());
        assert_eq!(store.clear_history().unwrap(), 0, "nothing to empty is not an error");
        store.append_history(&played(1, "One")).unwrap();
        store.append_history(&played(2, "Two")).unwrap();
        assert_eq!(store.load_history().unwrap(), vec![played(1, "One"), played(2, "Two")]);
        let text = fs::read_to_string(store.dir().unwrap().join("history.txt")).unwrap();
        assert_eq!(text, "1\tDen\tqueue\tOne\tBand\t\n2\tDen\tqueue\tTwo\tBand\t\n", "the time, the room and the words");
        assert_eq!(store.clear_history().unwrap(), 2);
        assert!(!store.dir().unwrap().join("history.txt").exists());
        assert!(tmp_files(store.dir().unwrap()).is_empty());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_history_that_grows_too_big_is_cut_back_to_the_newest() {
        let store = temp_store("history-cut");
        let big = "x".repeat(history::MAX_FIELD);
        let per = history::to_text(&[played(0, &big)]).len() as u64;
        let n = history::MAX_FILE / per + 5;
        for i in 0..n {
            store.append_history(&played(i, &big)).unwrap();
        }
        let size = fs::metadata(store.dir().unwrap().join("history.txt")).unwrap().len();
        assert!(size <= history::MAX_FILE, "the file stays within its limit: {size}");
        let list = store.load_history().unwrap();
        assert_eq!(list.last().unwrap().at, n - 1, "the newest is kept");
        assert!(list.first().unwrap().at > 0, "the oldest went");
        assert!(tmp_files(store.dir().unwrap()).is_empty());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    /// What another program does in the middle of its read, change and write: it holds the history's lock for a while, and lets go.
    fn another_program_holds_the_history(store: &FileStore) -> Box<dyn Send> {
        match store.lock_raw("history").unwrap() {
            LockOutcome::Got(g) => g,
            _ => panic!("the lock is free"),
        }
    }

    /// Runs `job` on another thread and says whether it was still waiting after a moment, with the lock held.
    fn waits_while_held(job: impl FnOnce() + Send + 'static, held: Box<dyn Send>) -> bool {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        let worker = std::thread::spawn(move || {
            job();
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(std::time::Duration::from_millis(400));
        let waited = !done.load(std::sync::atomic::Ordering::SeqCst);
        drop(held);
        worker.join().unwrap();
        waited
    }

    #[test]
    fn adding_to_the_history_waits_while_another_program_changes_it() {
        let store = temp_store("history-wait-append");
        let held = another_program_holds_the_history(&store);
        let again = FileStore::at(store.dir().unwrap());
        assert!(waits_while_held(move || again.append_history(&played(1, "One")).unwrap(), held), "an add went through while another program held the history");
        assert_eq!(store.load_history().unwrap(), vec![played(1, "One")], "and it was made once the other let go");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn cutting_the_history_back_waits_while_another_program_changes_it() {
        let store = temp_store("history-wait-cut");
        let big = "x".repeat(history::MAX_FIELD);
        let per = history::to_text(&[played(0, &big)]).len() as u64 + 4;
        // a little under the limit (and under the most entries); the job adds enough to go over it
        let n = history::MAX_FILE / per - 20;
        for i in 0..n {
            store.append_history(&played(i, &big)).unwrap();
        }
        let size = || fs::metadata(store.dir().unwrap().join("history.txt")).unwrap().len();
        let before = size();
        assert!(before <= history::MAX_FILE, "not cut back yet");
        let held = another_program_holds_the_history(&store);
        let again = FileStore::at(store.dir().unwrap());
        let more = big.clone();
        assert!(
            waits_while_held(
                move || {
                    for i in n..n + 80 {
                        again.append_history(&played(i, &more)).unwrap();
                    }
                },
                held
            ),
            "the adds went through while another program held the history"
        );
        assert!(size() <= history::MAX_FILE && size() < before, "the file was cut back once the other let go: {} from {before}", size());
        assert_eq!(store.load_history().unwrap().last().unwrap().at, n + 79, "the newest is kept");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn emptying_the_history_waits_while_another_program_changes_it() {
        let store = temp_store("history-wait-clear");
        store.append_history(&played(1, "One")).unwrap();
        let held = another_program_holds_the_history(&store);
        let again = FileStore::at(store.dir().unwrap());
        assert!(waits_while_held(move || assert_eq!(again.clear_history().unwrap(), 1), held), "emptying went through while another program held the history");
        assert!(store.load_history().unwrap().is_empty());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn emptying_a_history_that_is_not_there_says_none_even_in_a_folder_that_can_not_be_written() {
        use std::os::unix::fs::PermissionsExt;
        let store = temp_store("history-none-readonly");
        let dir = store.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        // (a program that runs as the owner of everything, as root does, can write anyway: then there is nothing to show)
        let writable = fs::File::create(dir.join("probe")).is_ok();
        let result = store.clear_history();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let _ = fs::remove_dir_all(&dir);
        if !writable {
            assert_eq!(result.unwrap(), 0, "nothing was there to empty");
        }
    }

    #[test]
    fn a_history_that_stays_in_use_is_busy_and_nothing_is_changed() {
        let store = temp_store("history-busy");
        store.append_history(&played(1, "One")).unwrap();
        let held = another_program_holds_the_history(&store);
        let e = store.append_history(&played(2, "Two")).unwrap_err();
        assert!(e.downcast_ref::<crate::app::ports::ListBusy>().is_some(), "told apart by type: {e}");
        let e = store.clear_history().unwrap_err();
        assert!(e.downcast_ref::<crate::app::ports::ListBusy>().is_some(), "{e}");
        drop(held);
        assert_eq!(store.load_history().unwrap(), vec![played(1, "One")], "nothing was added or emptied while it was in use");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    /// Two programs (the window and the background service) add to the same file: an entry is never lost to the other's cut back, and what is
    /// emptied does not come back.
    #[test]
    fn two_programs_adding_to_a_history_that_is_cut_back_lose_nothing_that_is_newest() {
        let store = temp_store("history-two");
        let big = "x".repeat(history::MAX_FIELD);
        let per = history::to_text(&[played(0, &big)]).len() as u64;
        // each starts a little under the limit, so the cut backs come often
        let start = history::MAX_FILE / per - 3;
        for i in 0..start {
            store.append_history(&played(i, &big)).unwrap();
        }
        let dir = store.dir().unwrap().to_path_buf();
        let workers: Vec<_> = (0..2u64)
            .map(|w| {
                let (dir, big) = (dir.clone(), big.clone());
                std::thread::spawn(move || {
                    let mine = FileStore::at(&dir);
                    for i in 0..3000 {
                        let entry = Played { room: format!("Room {w}"), ..played(1_000_000 + i, &big) };
                        // a slow computer can hold the lock past what one try waits: "busy" is an answer, so ask again
                        let tries = (0..20).find_map(|_| match mine.append_history(&entry) {
                            Err(e) if e.downcast_ref::<crate::app::ports::ListBusy>().is_some() => None,
                            other => Some(other),
                        });
                        tries.expect("still busy after 20 tries").unwrap();
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        let list = store.load_history().unwrap();
        for w in 0..2u64 {
            let room = format!("Room {w}");
            let mine: Vec<u64> = list.iter().filter(|e| e.room == room).map(|e| e.at).collect();
            assert_eq!(mine.last(), Some(&(1_000_000 + 2999)), "{room}: the newest entry was lost");
            assert!(mine.windows(2).all(|p| p[1] == p[0] + 1), "{room}: an entry in the middle was lost, {} are kept of the last {}", mine.len(), mine.last().unwrap() - mine.first().unwrap() + 1);
        }
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_history_file_that_is_not_ours_says_what_to_do_and_is_not_overwritten() {
        let store = temp_store("history-bad");
        let path = store.dir().unwrap().join("history.txt");
        fs::create_dir_all(store.dir().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; 3 * 1024 * 1024]).unwrap();
        let e = store.load_history().unwrap_err().to_string();
        assert!(e.contains("history.txt") && e.contains("too big") && e.contains("sonostune history clear"), "{e}");
        assert!(store.append_history(&played(1, "One")).is_err(), "it can't cut back what it can't read");
        assert!(fs::metadata(&path).unwrap().len() >= 3 * 1024 * 1024, "the file was not replaced");
        assert_eq!(store.clear_history().unwrap(), 0, "clearing is the way out");
        assert!(!path.exists());
        fs::write(&path, "garbage\n").unwrap();
        assert!(store.load_history().unwrap().is_empty(), "a line that makes no sense reads as nothing");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn the_history_and_an_export_can_only_be_read_by_their_owner() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let store = temp_store("history-mode");
        store.append_history(&played(1, "One")).unwrap();
        let file = store.dir().unwrap().join("history.txt");
        assert_eq!(mode(&file), 0o600);
        // cut back: the rewritten file is private too
        let big = "x".repeat(history::MAX_FIELD);
        for i in 0..(history::MAX_FILE / 400 + 5) {
            store.append_history(&played(i, &big)).unwrap();
        }
        assert_eq!(mode(&file), 0o600, "after a cut back");
        let out = store.dir().unwrap().join("out.csv");
        save_new_file(&out, "x").unwrap();
        assert_eq!(mode(&out), 0o600);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn an_export_makes_a_new_file_and_never_replaces_one() {
        let store = temp_store("history-export");
        fs::create_dir_all(store.dir().unwrap()).unwrap();
        let file = store.dir().unwrap().join("out.csv");
        save_new_file(&file, "one").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        let e = save_new_file(&file, "two").unwrap_err().to_string();
        assert!(e.contains("out.csv") && e.contains("already there") && e.contains("another file name"), "{e}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "one", "the file that was there is untouched");
        let e = save_new_file(&store.dir().unwrap().join("no-such-folder").join("x.csv"), "x").unwrap_err().to_string();
        assert!(e.contains("x.csv") && e.contains("folder you can write to"), "{e}");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[cfg(all(feature = "measure", unix))]
    #[test]
    fn a_measurement_file_is_private_because_it_names_the_room() {
        use crate::app::ports::CurveStore;
        use std::os::unix::fs::PermissionsExt;
        let store = temp_store("curve-private");
        let band = crate::domain::measurement::Band { hz: 100.0, on_db: -40.0, off_db: -36.0, diff_db: -4.0, null_db: 0.3, ci_db: 0.35, snr_db: 20.0 };
        let c = crate::domain::measurement::Curve { bands: vec![band], offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Mic".into(), mic_sr: 48_000, when: 7, change: crate::domain::Change::trueplay(), software: "1.0".into(), room: "RINCON_A01400".into(), dials: Vec::new(), seat: String::new(), file: None };
        let path = store.save_curve(&c).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(store.load_curve(&path).unwrap().room, "RINCON_A01400");
        // the newest one that fits is found past newer ones that do not
        store.save_curve(&crate::domain::measurement::Curve { when: 8, room: "RINCON_B01400".into(), ..c.clone() }).unwrap();
        let found = store.newest_where(&|x| x.room == "RINCON_A01400").unwrap();
        assert_eq!(found.when, 7);
        assert!(store.newest_where(&|x| x.room == "RINCON_C01400").is_none());
    }

    #[test]
    fn the_setup_is_kept_read_back_and_a_note_that_is_not_ours_reads_as_none() {
        use crate::domain::setup::{Room, Saved, Setup};
        let store = temp_store("setup");
        assert_eq!(store.load_setup(), None);
        let room = |name: &str| Room { name: name.to_string(), address: "192.168.1.x".to_string(), end: "60".into() };
        let saved = Saved { setup: Setup { rooms: [("u1".into(), room("Den")), ("u2".into(), room("Kitchen"))].into(), subs: ["u1".into()].into(), ..Setup::default() }, seen: 1_700_000_000, missing: [("u2".into(), 1)].into() };
        store.save_setup(&saved).unwrap();
        assert_eq!(store.load_setup(), Some(saved));
        assert_eq!(
            fs::read_to_string(store.dir().unwrap().join("setup.txt")).unwrap(),
            "seen\t1700000000\nunits\t2\nmissing\t1\tKitchen\nroom\tDen\nroom\tKitchen\nsub\tDen\nunit\tu1\t0\tu\t192.168.1.x\t60\tDen\nunit\tu2\t1\t-\t192.168.1.x\t60\tKitchen\n"
        );
        // a note written by 0.5.0 (names only) is still read
        fs::write(store.dir().unwrap().join("setup.txt"), "seen\t5\nroom\tDen\nsub\tDen\n").unwrap();
        assert_eq!(store.load_setup().unwrap().setup.rooms.keys().map(|k| k.0.as_str()).collect::<Vec<_>>(), vec!["n:Den"]);
        fs::write(store.dir().unwrap().join("setup.txt"), "not a note").unwrap();
        assert_eq!(store.load_setup(), None);
        sparse(&store.dir().unwrap().join("setup.txt"), MAX_SMALL_FILE + 1);
        assert_eq!(store.load_setup(), None, "too big to be ours");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_update_told_is_kept_for_each_room_on_its_own() {
        let store = temp_store("update-told");
        assert_eq!(store.load_update_told("RINCON_A01400"), None);
        store.save_update_told("RINCON_A01400", "99.9-12345").unwrap();
        assert_eq!(store.load_update_told("RINCON_A01400").as_deref(), Some("99.9-12345"));
        assert_eq!(store.load_update_told("RINCON_B01400"), None, "another room is not told");
        store.save_update_told("RINCON_B01400", "100.2").unwrap();
        assert_eq!(store.load_update_told("RINCON_A01400").as_deref(), Some("99.9-12345"));
    }

    #[test]
    fn ceilings_are_kept_read_back_and_forgotten_and_a_bad_file_says_what_to_do() {
        let store = temp_store("ceilings");
        assert!(store.load_ceilings().unwrap().is_empty(), "nothing saved yet is an empty list, not an error");
        let list = vec![Ceiling { uuid: "RINCON_1".into(), room: "Kids".into(), level: 25 }];
        store.save_ceilings(&list).unwrap();
        assert_eq!(store.load_ceilings().unwrap(), list);
        assert_eq!(fs::read_to_string(store.dir().unwrap().join("ceilings.txt")).unwrap(), "25\tRINCON_1\tKids\n");
        store.save_ceilings(&[]).unwrap();
        assert!(!store.dir().unwrap().join("ceilings.txt").exists());
        store.save_ceilings(&[]).unwrap();
        assert!(tmp_files(store.dir().unwrap()).is_empty());
        fs::write(store.dir().unwrap().join("ceilings.txt"), vec![b'x'; 70 * 1024]).unwrap();
        let e = store.load_ceilings().unwrap_err().to_string();
        assert!(e.contains("ceilings.txt") && e.contains("too big") && e.contains("Delete that file"), "{e}");
        for bad in ["garbage\n", "0\tRINCON_1\tKids\n", "101\tRINCON_1\tKids\n"] {
            fs::write(store.dir().unwrap().join("ceilings.txt"), format!("30\tRINCON_2\tDen\n{bad}")).unwrap();
            let e = store.load_ceilings().unwrap_err().to_string();
            assert!(e.contains("Line 2") && e.contains("ceilings.txt") && e.contains("delete the file"), "{bad:?}: {e}");
        }
        // a file edited by hand to hold more rooms than we keep is an error that says what to do, never a list that loses the rest
        let many = |n: usize| (0..n).map(|i| format!("30\tRINCON_{i}\tRoom {i}\n")).collect::<String>();
        fs::write(store.dir().unwrap().join("ceilings.txt"), many(ceiling::MAX_KEPT + 1)).unwrap();
        let e = store.load_ceilings().unwrap_err().to_string();
        assert!(e.contains("ceilings.txt") && e.contains("more than 64") && e.contains("Delete"), "{e}");
        fs::write(store.dir().unwrap().join("ceilings.txt"), many(ceiling::MAX_KEPT)).unwrap();
        assert_eq!(store.load_ceilings().unwrap().len(), ceiling::MAX_KEPT, "the most we keep still reads");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn scenes_are_private_capped_and_a_damaged_file_is_never_written_over() {
        use crate::domain::scene::{Scene, SceneRoom};
        let store = temp_store("scenes");
        assert!(store.load_scenes().unwrap().is_empty(), "nothing saved yet is an empty list, not an error");
        assert!(store.load_scene_undo().unwrap().is_none());
        let made = Scene { name: "Dinner".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: None }], profile: Some("Music".into()), favourite: Some("Jazz".into()) };
        store.save_scenes(std::slice::from_ref(&made)).unwrap();
        assert_eq!(store.load_scenes().unwrap(), std::slice::from_ref(&made));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.dir().unwrap().join("scenes.txt")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        // a file that is too big is named and not read
        let path = store.dir().unwrap().join("scenes.txt");
        fs::write(&path, vec![b'x'; 70 * 1024]).unwrap();
        let e = store.load_scenes().unwrap_err().to_string();
        assert!(e.contains("scenes.txt") && e.contains("too big"), "{e}");
        // a damaged line is named, and a change (a remove, a save) stops without touching the file
        let damaged = format!("{}garbage\n", crate::domain::scene::to_text(std::slice::from_ref(&made)));
        fs::write(&path, &damaged).unwrap();
        let e = store.load_scenes().unwrap_err().to_string();
        assert!(e.contains("scenes.txt") && e.contains("Line"), "{e}");
        assert!(crate::app::scene::remove(&store, "Dinner").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), damaged, "a damaged file is never written over");
        // a file from a newer sonostune is left alone and says to update
        fs::write(&path, "sonostune-scenes 99\n").unwrap();
        let e = store.load_scenes().unwrap_err().to_string();
        assert!(e.contains("newer"), "{e}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "sonostune-scenes 99\n");
        // the undo step: kept, read back, and taken away; an unreadable one is none
        let step = crate::domain::scene::Step { name: "Dinner".into(), lead: Some("RINCON_K".into()), lead_followed: None, started: Some("Jazz".into()), rooms: vec![crate::domain::scene::Before { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some((10, 20)), sound: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(3))], followed: None }] };
        store.save_scene_undo(&step).unwrap();
        assert_eq!(store.load_scene_undo().unwrap(), Some(step));
        fs::write(store.dir().unwrap().join("scene-undo.txt"), "junk").unwrap();
        assert!(store.load_scene_undo().unwrap().is_none());
        store.clear_scene_undo();
        assert!(!store.dir().unwrap().join("scene-undo.txt").exists());
        // no settings folder: nothing can be kept, and that is said
        let nowhere = FileStore { dir: None, recorded: Default::default() };
        assert!(nowhere.load_scenes().unwrap().is_empty());
        assert!(nowhere.save_scenes(&[made]).is_err());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_soft_alarms_are_kept_as_plain_lines_and_a_bad_file_is_said() {
        use crate::domain::soft::Soft;
        let store = temp_store("soft-alarms");
        assert!(store.load_soft().unwrap().is_empty(), "nothing saved is none");
        let list = vec![Soft { id: "14".into(), room: "RINCON_A".into(), to: 30, length: std::time::Duration::from_secs(600) }];
        store.save_soft(&list).unwrap();
        assert_eq!(fs::read_to_string(store.dir().unwrap().join("soft_alarms.txt")).unwrap(), "14 RINCON_A 30 600\n");
        assert_eq!(store.load_soft().unwrap(), list);
        // a line that does not read is dropped, never guessed at
        fs::write(store.dir().unwrap().join("soft_alarms.txt"), "junk\n14 RINCON_A 30 600\n").unwrap();
        assert_eq!(store.load_soft().unwrap(), list);
        // a file that can't be read is an error that says what to do
        fs::write(store.dir().unwrap().join("soft_alarms.txt"), vec![b'x'; 1024 * 1024 + 1]).unwrap();
        let e = store.load_soft().unwrap_err().to_string();
        assert!(e.contains("soft_alarms.txt") && e.contains("Delete that file"), "{e}");
        // no settings folder: nothing can be kept, and that is said
        let nowhere = FileStore { dir: None, recorded: Default::default() };
        assert!(nowhere.load_soft().unwrap().is_empty());
        assert!(nowhere.save_soft(&list).is_err());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_expert_switch_is_off_by_default_kept_across_a_restart_and_a_bad_file_means_off() {
        let store = temp_store("expert");
        let file = store.dir().unwrap().join("expert.txt");
        assert!(!store.expert_on(), "no file is off");
        store.save_expert(true).unwrap();
        assert!(store.expert_on());
        // the next start: a new store over the same folder
        assert!(FileStore::at(store.dir().unwrap()).expert_on(), "it survives a restart");
        store.save_expert(false).unwrap();
        assert!(!file.exists() && !store.expert_on(), "off takes the file away");
        store.save_expert(false).unwrap();
        // anything but "on" is off: nonsense, an empty file, bytes that are not text, a file too big to be ours, a folder in its place
        for junk in ["", "yes", "1", "true", "ON now"] {
            fs::write(&file, junk).unwrap();
            assert!(!store.expert_on(), "{junk:?} is off");
        }
        fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(!store.expert_on(), "not text is off");
        fs::write(&file, "on\n".repeat(100_000)).unwrap();
        assert!(!store.expert_on(), "too big is off");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(!store.expert_on(), "unreadable is off");
        fs::remove_dir(&file).unwrap();
        fs::write(&file, "  on \n").unwrap();
        assert!(store.expert_on(), "spaces around it do not matter");
    }

    #[test]
    fn the_media_keys_switch_is_off_until_turned_on_and_a_stray_file_reads_as_off() {
        let store = temp_store("media-keys");
        assert!(!store.load_media_keys(), "nothing saved is off");
        store.save_media_keys(true).unwrap();
        assert!(store.load_media_keys());
        assert_eq!(fs::read_to_string(store.dir().unwrap().join("media_keys.txt")).unwrap(), "on\n");
        for junk in ["", "yes", "1", "onn"] {
            fs::write(store.dir().unwrap().join("media_keys.txt"), junk).unwrap();
            assert!(!store.load_media_keys(), "{junk:?} is off");
        }
        store.save_media_keys(true).unwrap();
        store.save_media_keys(false).unwrap();
        assert!(!store.load_media_keys());
        assert!(!store.dir().unwrap().join("media_keys.txt").exists(), "off leaves no file");
        store.save_media_keys(false).unwrap();
    }

    #[test]
    fn the_key_limit_is_kept_and_taken_away_and_nonsense_reads_as_no_limit() {
        let store = temp_store("key-limit");
        assert_eq!(store.load_key_limit(), None, "nothing saved is no limit");
        store.save_key_limit(Some(45)).unwrap();
        assert_eq!(store.load_key_limit(), Some(45));
        assert_eq!(fs::read_to_string(store.dir().unwrap().join("key_limit.txt")).unwrap(), "45\n");
        store.save_key_limit(Some(500)).unwrap();
        assert_eq!(store.load_key_limit(), Some(100), "never more than 100");
        for junk in ["", "loud", "0", "-5", "101", "4.5"] {
            fs::write(store.dir().unwrap().join("key_limit.txt"), junk).unwrap();
            assert_eq!(store.load_key_limit(), None, "{junk:?} is no limit");
        }
        store.save_key_limit(None).unwrap();
        assert_eq!(store.load_key_limit(), None);
        store.save_key_limit(None).unwrap();
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_checked_key_limit_tells_a_file_it_cannot_read_from_no_limit() {
        let store = temp_store("key-limit-checked");
        assert_eq!(store.key_limit_checked().unwrap(), None, "nothing saved is no limit");
        store.save_key_limit(Some(45)).unwrap();
        assert_eq!(store.key_limit_checked().unwrap(), Some(45));
        let file = store.dir().unwrap().join("key_limit.txt");
        for junk in ["", "loud", "0", "101", "4.5"] {
            fs::write(&file, junk).unwrap();
            assert!(store.key_limit_checked().unwrap_err().to_string().contains("Open sonostune"), "{junk:?} is not a limit we can trust");
        }
        // bytes that are not text
        fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(store.key_limit_checked().is_err());
        // a folder where the file should be cannot be read
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(store.key_limit_checked().is_err());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_broken_pinned_file_is_an_error_that_says_what_to_do_and_text_with_odd_lines_still_reads() {
        let store = temp_store("pins-broken");
        fs::create_dir_all(store.dir().unwrap()).unwrap();
        let path = store.dir().unwrap().join("pinned.txt");
        // not text at all
        fs::write(&path, [0xff, 0xfe, 0x00, 0x41]).unwrap();
        let e = store.load_pins().unwrap_err().to_string();
        assert!(e.contains("pinned.txt") && e.contains("Delete that file"), "{e}");
        // a folder where the file should be
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(store.load_pins().unwrap_err().to_string().contains("Delete that file"));
        fs::remove_dir(&path).unwrap();
        // far too big
        fs::write(&path, "x\n".repeat(MAX_PINS_FILE as usize)).unwrap();
        assert!(store.load_pins().unwrap_err().to_string().contains("too big"));
        // odd lines are skipped, the rest is kept
        fs::write(&path, "Den\n\n\x1b[2J\nden\nKitchen").unwrap();
        assert_eq!(store.load_pins().unwrap(), vec!["Den".to_string(), "Kitchen".to_string()]);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    /// A file of exactly `len` bytes that takes no disk (sparse).
    fn sparse(path: &Path, len: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(path).unwrap().set_len(len).unwrap();
    }

    #[test]
    fn settings_files_over_their_cap_are_refused_unread_and_say_what_to_do() {
        use crate::app::coded::{code_of, Code};
        let s = temp_store("caps");
        let d = s.dir().unwrap().to_path_buf();
        // undo, group undo: the undo error, with the size in it
        sparse(&d.join("undo").join("RINCON_K.kv"), MAX_SMALL_FILE + 1);
        let e = s.load_undo("RINCON_K").unwrap_err();
        assert_eq!(code_of(&*e), Code::UndoUnreadable);
        assert!(e.to_string().contains("too big"), "{e}");
        sparse(&d.join("undo-group").join("RINCON_K.kv"), MAX_SMALL_FILE + 1);
        assert_eq!(code_of(&*s.load_group_undo("RINCON_K").unwrap_err()), Code::UndoUnreadable);
        // a profile and the rules
        sparse(&d.join("profiles").join("big.kv"), MAX_SMALL_FILE + 1);
        let e = s.load_profile("big").unwrap_err().to_string();
        assert!(e.contains("too big") && e.contains("big.kv") && e.contains("delete it"), "{e}");
        sparse(&d.join("auto.txt"), MAX_AUTO_FILE + 1);
        let e = s.load_auto().unwrap_err().to_string();
        assert!(e.contains("too big") && e.contains("auto.txt") && e.contains("try again"), "{e}");
        // the last speaker, the house, the update note and the keys' limit are skipped, never read whole
        for name in ["speaker", "house", "key_limit.txt"] {
            sparse(&d.join(name), MAX_SMALL_FILE + 1);
        }
        sparse(&d.join("update_told").join("RINCON_K.txt"), MAX_SMALL_FILE + 1);
        assert!(s.remembered().is_none() && s.remembered_house().is_empty() && s.load_key_limit().is_none() && s.load_update_told("RINCON_K").is_none());
        assert!(s.key_limit_checked().is_err(), "the keys must not take a file too big for no limit");
        // a backup
        sparse(&d.join("backup.txt"), MAX_BACKUP_FILE + 1);
        assert!(BackupDisk.read(&d.join("backup.txt")).unwrap_err().to_string().contains("too big"));
        assert!(BackupDisk.read(&d.join("nothing.txt")).unwrap_err().to_string().contains("nothing.txt"));
        // clearing a history that is too big still works, without reading it
        sparse(&d.join("history.txt"), history::MAX_READ + 1);
        assert_eq!(s.clear_history().unwrap(), 0);
        assert!(!d.join("history.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_exactly_at_its_cap_is_still_read() {
        let s = temp_store("caps-edge");
        let d = s.dir().unwrap().to_path_buf();
        let mut text = String::from("sub=+3\n");
        text.push_str(&" ".repeat(MAX_SMALL_FILE as usize - text.len()));
        fs::create_dir_all(d.join("profiles")).unwrap();
        fs::write(d.join("profiles").join("edge.kv"), &text).unwrap();
        assert_eq!(s.load_profile("edge").unwrap(), Some(vec![(Setting::Sub, Value::Level(3))]));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copies_have_their_own_names_and_settings_files_are_private() {
        let s = temp_store("tmp-names");
        let p = s.dir().unwrap().join("x.txt");
        let (a, b) = (unique_tmp(&p), unique_tmp(&p));
        assert_ne!(a, b, "two copies in one process never share a name");
        assert!(a.to_string_lossy().ends_with(".tmp"));
        // many threads saving the same file at once: every save lands whole, none leaves a copy behind
        let s = std::sync::Arc::new(s);
        let handles: Vec<_> = (0..8).map(|i| { let s = s.clone(); std::thread::spawn(move || { for n in 0..10 { s.save_profile("race", &vec![(Setting::Sub, Value::Level(i + n))]).unwrap(); } }) }).collect();
        handles.into_iter().for_each(|h| h.join().unwrap());
        assert!(s.load_profile("race").unwrap().is_some());
        let left: Vec<_> = fs::read_dir(s.dir().unwrap().join("profiles")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(left, ["race.kv"], "no half-written copy is left");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            s.save_undo("RINCON_K", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
            s.save_auto(&AutoFile::default()).unwrap();
            for f in ["profiles/race.kv", "undo/RINCON_K.kv", "auto.txt"] {
                let mode = fs::metadata(s.dir().unwrap().join(f)).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600, "{f}");
            }
        }
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn a_stale_copy_from_a_crashed_run_never_makes_a_save_fail() {
        let s = temp_store("stale-tmp");
        let d = s.dir().unwrap().to_path_buf();
        fs::create_dir_all(&d).unwrap();
        let (path, stale1, stale2, fresh) = (d.join("x.txt"), d.join("x.txt.1.0.tmp"), d.join("x.txt.1.1.tmp"), d.join("x.txt.1.2.tmp"));
        fs::write(&stale1, "old").unwrap();
        fs::write(&stale2, "older").unwrap();
        let mut names = vec![stale1.clone(), stale2.clone(), fresh].into_iter();
        write_swapped(&path, "new", || names.next().unwrap()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::read_to_string(&stale1).unwrap(), "old", "a copy that is not ours is left alone");
        assert!(!d.join("x.txt.1.2.tmp").exists(), "ours was swapped in");
        // every name taken: an error that says so, and nothing replaced
        fs::write(&path, "kept").unwrap();
        let e = write_swapped(&path, "newer", || stale1.clone()).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "kept");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tuning_file_is_created_new_even_when_the_name_is_taken_meanwhile() {
        let s = temp_store("tuning-new");
        let t = some_tuning(1_700_000_000);
        let first = s.save_tuning(&t).unwrap();
        fs::write(&first, "mine").unwrap();
        // the same second again: a new name, and the file that was there is untouched
        let second = s.save_tuning(&t).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(&first).unwrap(), "mine");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&second).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn a_write_that_fails_halfway_is_cut_away_so_the_retry_does_not_double_it() {
        let store = temp_store("watch-cut");
        let dir = store.tuning_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("watch-cut.txt");
        let mut file = fs::OpenOptions::new().append(true).create_new(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, b"# header\n").unwrap();
        let mut open = OpenWatch { whole: 9, dirty: false, file, path: path.clone() };
        open.append("one\n").unwrap();
        // the disk fills up after half of the next entry
        let failed = open.append_with("two two\n", |f, bytes| {
            std::io::Write::write_all(f, &bytes[..4])?;
            Err(std::io::Error::other("disk full"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "# header\none\n", "no half entry stays in the file");
        open.append("two two\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# header\none\ntwo two\n", "the retry is whole and once");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn when_the_cut_back_fails_the_next_entry_starts_on_a_new_line() {
        let store = temp_store("watch-nocut");
        let dir = store.tuning_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("watch-nocut.txt");
        let mut file = fs::OpenOptions::new().append(true).create_new(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, b"# header\n").unwrap();
        let mut open = OpenWatch { whole: 9, dirty: false, file, path: path.clone() };
        let failed = open.append_cutting("two two\n", |f, bytes| {
            std::io::Write::write_all(f, &bytes[..4])?;
            Err(std::io::Error::other("disk full"))
        }, |_| Err(std::io::Error::other("no cut")));
        assert!(failed.is_err());
        open.append("three\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# header\ntwo \nthree\n", "the part is a line of its own, the entry is whole");
        open.append("four\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# header\ntwo \nthree\nfour\n", "and only once");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn two_failed_writes_the_second_with_a_cut_that_works_lose_no_good_entry() {
        let store = temp_store("watch-two-fails");
        let dir = store.tuning_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("watch-two-fails.txt");
        let mut file = fs::OpenOptions::new().append(true).create_new(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, b"# header\n").unwrap();
        let mut open = OpenWatch { whole: 9, dirty: false, file, path: path.clone() };
        open.append("one\n").unwrap();
        // the first failure leaves a part of an entry that can't be cut away
        let half = |f: &mut fs::File, bytes: &[u8]| {
            std::io::Write::write_all(f, &bytes[..4])?;
            Err(std::io::Error::other("disk full"))
        };
        assert!(open.append_cutting("two two\n", half, |_| Err(std::io::Error::other("no cut"))).is_err());
        // the second failure can be cut, but only back to where the first part ended: the part of the first is still in the file
        assert!(open.append_with("three\n", half).is_err());
        open.append("three\n").unwrap();
        open.append("four\n").unwrap();
        let kept = fs::read_to_string(&path).unwrap();
        assert_eq!(kept.lines().collect::<Vec<_>>(), ["# header", "one", "two ", "three", "four"], "every whole entry is a line of its own: {kept:?}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_watch_file_is_new_private_and_on_the_disk_after_every_entry() {
        let store = temp_store("watch");
        let mut one = store.begin_watch(1_000_000_000, "# header\n").unwrap();
        let mut two = store.begin_watch(1_000_000_000, "# header 2\n").unwrap();
        assert!(one.path().ends_with("tuning/watch-20010909-014640.txt"), "{:?}", one.path());
        assert!(two.path().ends_with("tuning/watch-20010909-014640-2.txt"), "a second watch in the same second never takes the first one over: {:?}", two.path());
        one.append("entry one\n").unwrap();
        // read through another handle while the first is still open: what was appended is already there
        assert_eq!(fs::read_to_string(one.path()).unwrap(), "# header\nentry one\n");
        one.append("entry two\n").unwrap();
        two.append("other\n").unwrap();
        assert_eq!(fs::read_to_string(one.path()).unwrap(), "# header\nentry one\nentry two\n");
        assert_eq!(fs::read_to_string(two.path()).unwrap(), "# header 2\nother\n");
        assert!(tmp_files(&store.tuning_dir().unwrap()).is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(one.path()).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(fs::metadata(store.tuning_dir().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn a_watch_that_cannot_start_names_the_file_and_leaves_no_empty_one() {
        let store = temp_store("watch-bad");
        let dir = store.tuning_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        // the name it wants is taken by a folder, and so is every other: it gives up with a plain message
        for n in 1..1000 {
            let name = if n == 1 { "watch-20010909-014640.txt".to_string() } else { format!("watch-20010909-014640-{n}.txt") };
            fs::write(dir.join(name), "mine").unwrap();
        }
        let err = store.begin_watch(1_000_000_000, "h\n").err().unwrap().to_string();
        assert!(err.contains("too many"), "{err}");
        assert_eq!(fs::read_to_string(dir.join("watch-20010909-014640.txt")).unwrap(), "mine", "nothing of anyone's was touched");
    }

    #[test]
    fn tunings_get_dated_files_and_none_is_replaced() {
        let store = temp_store("tuning");
        let t = some_tuning(1_000_000_000);
        let first = store.save_tuning(&t).unwrap();
        let second = store.save_tuning(&t).unwrap();
        assert!(first.ends_with("tuning/tuning-20010909-014640.txt"), "{first:?}");
        assert!(second.ends_with("tuning/tuning-20010909-014640-2.txt"), "{second:?}");
        assert_eq!(store.load_tuning(&first).unwrap(), t);
        assert!(tmp_files(&store.tuning_dir().unwrap()).is_empty());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn show_never_refuses_what_save_wrote_at_the_biggest_notice() {
        // the biggest notice we accept (1 MiB), as the notice document, the raw text and the value of a part
        let big = "é".repeat(crate::app::ports::MAX_NOTICE / 2);
        let part = |name: &str| crate::domain::tuning::Field { name: name.into(), value: big.clone(), raw: big.clone() };
        let t = Tuning { saved_unix: 5, names: big.clone(), event: vec![part("RoomCalibrationCoefficients"), part("RoomCalibrationX")], status: vec![part("RoomCalibrationY")], ..Tuning::default() };
        let store = temp_store("tuning-big");
        let path = store.save_tuning(&t).unwrap();
        let size = fs::metadata(&path).unwrap().len();
        assert!(size > 4 * 1024 * 1024 && size < MAX_TUNING_FILE, "{size}");
        assert_eq!(store.load_tuning(&path).unwrap(), t);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_tuning_file_that_cannot_be_used_is_named_and_explained() {
        let store = temp_store("tuning-bad");
        let dir = store.tuning_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.txt");
        fs::write(&junk, "room=x\n").unwrap();
        let big = dir.join("big.txt");
        fs::write(&big, vec![b'x'; (MAX_TUNING_FILE + 1) as usize]).unwrap();
        let e1 = store.load_tuning(&junk).err().unwrap().to_string();
        let e2 = store.load_tuning(&big).err().unwrap().to_string();
        let e3 = store.load_tuning(&dir.join("missing.txt")).err().unwrap().to_string();
        assert!(e1.contains("junk.txt") && e1.contains("Pick a file"), "{e1}");
        assert!(e2.contains("big.txt") && e2.contains("too big"), "{e2}");
        assert!(e3.contains("missing.txt") && e3.contains("Check the file name"), "{e3}");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    fn tmp_files(d: &Path) -> Vec<PathBuf> {
        fs::read_dir(d).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tmp")).collect()
    }

    #[test]
    fn a_save_leaves_no_temp_file_behind() {
        let s = temp_store("tmp-ok");
        let dir = s.dir().unwrap().to_path_buf();
        s.write(dir.join("a.txt"), "one").unwrap();
        s.write(dir.join("a.txt"), "two").unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "two");
        assert!(tmp_files(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_that_fails_says_what_to_do_and_leaves_no_temp_file() {
        let s = temp_store("tmp-fail");
        let dir = s.dir().unwrap().to_path_buf();
        fs::create_dir_all(&dir).unwrap();
        // a folder (not empty) where the file should go: the copy is written,
        // then the swap fails, and the copy must be cleaned up
        let target = dir.join("a.txt");
        fs::create_dir_all(target.join("inside")).unwrap();
        let err = s.write(target, "one").unwrap_err().to_string();
        assert!(err.contains("Check that you can write to"), "{err}");
        assert!(tmp_files(&dir).is_empty(), "the copy was left behind");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_text_round_trips_and_skips_nonsense() {
        let sound = vec![(Setting::Sub, Value::Level(4)), (Setting::Speech, Value::Speech(Speech::Off))];
        let txt = format!("# a comment\n\n{}nonsense=3\nbass=loud\n", to_text(&sound));
        assert_eq!(from_text(&txt), sound);
    }

    #[test]
    fn a_kept_speech_level_is_read_back_from_an_undo_step_but_not_from_a_profile() {
        let store = temp_store("kept-level");
        let sound = vec![(Setting::Sub, Value::Level(2)), (Setting::Speech, Value::Speech(Speech::OffAt(4)))];
        store.save_undo("RINCON_K", &sound).unwrap();
        let back = store.load_undo("RINCON_K").unwrap().unwrap();
        assert_eq!(back.iter().map(|(s, v)| (s.key(), v.kept_text())).collect::<Vec<_>>(), [("sub", "2".to_string()), ("speech", "off:4".to_string())]);
        assert!(to_text(&sound).contains("speech=off:4\n"), "the file keeps the level");
        // a profile is not our own memory of a speaker: the line is skipped like any other the program does not read
        store.save_profile("mine", &sound).unwrap();
        let profile = store.load_profile("mine").unwrap().unwrap();
        assert_eq!(profile, vec![(Setting::Sub, Value::Level(2))]);
    }

    #[test]
    fn the_home_theatre_settings_are_kept_in_a_profile_and_a_bad_one_is_skipped() {
        let sound = vec![
            (Setting::SurroundsOn, Value::On(false)),
            (Setting::MusicMode, Value::MusicMode(MusicMode::Full)),
            (Setting::MusicSurround, Value::Level(-3)),
            (Setting::AudioDelay, Value::Level(2)),
            (Setting::Crossover, Value::Level(90)),
        ];
        let txt = to_text(&sound);
        assert_eq!(txt, "surrounds=off\nmusicmode=full\nmusicsurround=-3\ndelay=2\ncrossover=90\n");
        assert_eq!(from_text(&txt), sound);
        // a word that is not a mode is skipped, never read as one; a number out of range is pulled into it
        assert_eq!(from_text("musicmode=loud\ndelay=9\ncrossover=10\n"), vec![(Setting::AudioDelay, Value::Level(5)), (Setting::Crossover, Value::Level(50))]);
    }

    #[test]
    fn the_rear_distances_are_kept_as_words_and_a_step_that_is_not_one_is_skipped() {
        use crate::domain::setting::Distance;
        let sound = vec![(Setting::LeftRearDistance, Value::Distance(Distance::Far)), (Setting::RightRearDistance, Value::Distance(Distance::Near))];
        let txt = to_text(&sound);
        assert_eq!(txt, "leftrear=far\nrightrear=near\n");
        assert_eq!(from_text(&txt), sound);
        assert_eq!(from_text("leftrear=1\nrightrear=middle\n"), vec![(Setting::LeftRearDistance, Value::Distance(Distance::Middle)), (Setting::RightRearDistance, Value::Distance(Distance::Middle))]);
        assert_eq!(from_text("leftrear=3\nrightrear=-1\nleftrear=close\n"), vec![], "never pulled to a step");
    }

    #[test]
    fn the_folder_follows_each_platforms_custom() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v))
        };
        let home = &[("HOME", "/home/x")];
        assert_eq!(platform_dir("macos", env(home)), Some(PathBuf::from("/home/x/Library/Application Support/sonostune")));
        assert_eq!(platform_dir("linux", env(home)), Some(PathBuf::from("/home/x/.config/sonostune")));
        // "/cfg" only counts as an absolute path on Unix, where XDG applies
        #[cfg(unix)]
        assert_eq!(platform_dir("linux", env(&[("HOME", "/home/x"), ("XDG_CONFIG_HOME", "/cfg")])), Some(PathBuf::from("/cfg/sonostune")));
        assert_eq!(
            platform_dir("linux", env(&[("HOME", "/home/x"), ("XDG_CONFIG_HOME", "relative")])),
            Some(PathBuf::from("/home/x/.config/sonostune")),
            "a relative XDG_CONFIG_HOME is ignored, as the spec says"
        );
        assert_eq!(platform_dir("windows", env(&[("APPDATA", "C:/Users/x/AppData/Roaming")])), Some(PathBuf::from("C:/Users/x/AppData/Roaming/sonostune")));
    }

    #[test]
    fn without_a_home_folder_there_is_no_folder_and_nothing_is_saved_in_the_current_one() {
        let none = |_: &str| None::<OsString>;
        for os in ["macos", "linux", "windows"] {
            assert_eq!(platform_dir(os, none), None, "{os}");
        }
        assert_eq!(platform_dir("windows", |k: &str| (k == "USERPROFILE").then(|| OsString::from("C:/Users/x"))), Some(PathBuf::from("C:/Users/x/AppData/Roaming/sonostune")));
        assert_eq!(platform_dir("linux", |k: &str| (k == "HOME").then(|| OsString::from(""))), None, "an empty HOME is no HOME");
        let s = FileStore { dir: None, recorded: Default::default() };
        let say = s.save_undo("RINCON_A", &vec![(Setting::Sub, Value::Level(1))]).unwrap_err().to_string();
        assert!(say.contains("SONOSTUNE_CONFIG"), "{say}");
        assert!(s.save_profile("mine", &vec![(Setting::Sub, Value::Level(1))]).is_err());
        assert!(s.save_pins(&["Den".to_string()]).is_err());
        assert!(s.save_auto(&AutoFile::default()).is_err());
        assert!(s.lock_auto("Den").is_err());
        assert!(s.dir().is_none() && s.curves_dir().is_none() && s.tuning_dir().is_none(), "no made-up folder to show");
        // reading finds nothing, and nothing appears in the current folder
        assert_eq!(s.load_undo("RINCON_A").unwrap(), None);
        assert_eq!(s.load_auto().unwrap(), AutoFile::default());
        assert!(s.load_pins().unwrap().is_empty());
        assert!(s.saved_profiles().is_empty());
        assert!(s.remembered().is_none());
        assert_eq!(s.auto_version(), 0);
        s.remember(&Player { address: "1.2.3.4".into(), uuid: "u".into(), room: "Den".into() });
        assert!(!Path::new("no-settings-folder").exists());
    }

    #[test]
    fn settings_survive_a_restart_in_a_folder_that_did_not_exist_yet() {
        // the phone gives the app its own files folder and the app makes "sonostune" inside it on the first save
        let files = std::env::temp_dir().join(format!("sonostune-store-phone-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&files);
        fs::create_dir_all(&files).unwrap();
        let folder = files.join("sonostune");
        assert!(!folder.exists());
        {
            let first_run = FileStore::at(folder.clone());
            assert!(first_run.remembered().is_none() && first_run.load_pins().unwrap().is_empty(), "nothing yet, and no error for it");
            first_run.remember(&Player { address: "192.168.1.20".into(), uuid: "RINCON_A".into(), room: "Den".into() });
            first_run.save_pins(&["Den".to_string()]).unwrap();
            first_run.save_profile("my-late-night", &vec![(Setting::Sub, Value::Level(4))]).unwrap();
        }
        // the process ended: a new one opens the same folder
        let second_run = FileStore::at(folder);
        assert_eq!(second_run.remembered().unwrap().address, "192.168.1.20");
        assert_eq!(second_run.load_pins().unwrap(), ["Den"]);
        assert_eq!(second_run.load_profile("my-late-night").unwrap(), Some(vec![(Setting::Sub, Value::Level(4))]));
        let _ = fs::remove_dir_all(files);
    }

    fn room(name: &str, id: &str, ip: &str) -> Player {
        Player { address: ip.into(), uuid: id.into(), room: name.into() }
    }

    #[test]
    fn every_room_of_the_house_is_kept_and_read_back_in_order() {
        let store = temp_store("house");
        assert!(store.remembered_house().is_empty(), "nothing yet");
        let house = vec![room("Den", "RINCON_A", "192.168.1.20"), room("Kitchen & Dining", "RINCON_B", "192.168.1.21")];
        store.remember_house(&house);
        assert_eq!(FileStore::at(store.dir().unwrap()).remembered_house(), house, "a new process reads the same list");
        // an empty list would wipe a good one: it is ignored
        store.remember_house(&[]);
        assert_eq!(store.remembered_house(), house);
        // a new house replaces the old
        store.remember_house(&house[1..]);
        assert_eq!(store.remembered_house(), house[1..]);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn without_a_list_the_one_remembered_room_is_the_list() {
        let store = temp_store("house-fallback");
        store.remember(&room("Den", "RINCON_A", "192.168.1.20"));
        assert_eq!(store.remembered_house(), [room("Den", "RINCON_A", "192.168.1.20")]);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_list_of_the_house_is_short_clean_and_forgiving() {
        let store = temp_store("house-odd");
        let many: Vec<Player> = (1..=40).map(|i| room(&format!("Room {i}"), &format!("RINCON_{i}"), &format!("192.168.1.{i}"))).collect();
        store.remember_house(&many);
        assert_eq!(store.remembered_house().len(), MAX_HOUSE);
        store.remember_house(&[room("Bad\tName\n\u{1b}[2J", "RINCON_X", "192.168.1.9")]);
        let kept = store.remembered_house();
        assert_eq!(kept.len(), 1);
        assert!(!kept[0].room.chars().any(|c| c.is_control()), "{:?}", kept[0].room);
        // a damaged line is skipped, the good ones stay
        fs::write(store.dir().unwrap().join("house"), "garbage\n192.168.1.5\tRINCON_A\tDen\n\t\t\n").unwrap();
        assert_eq!(store.remembered_house(), [room("Den", "RINCON_A", "192.168.1.5")]);
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn the_list_read_back_is_not_trusted() {
        let store = temp_store("house-read");
        let long = "x".repeat(500);
        let kit = "Kit\u{1b}[2Jchen\u{202E}";
        let file = format!(
            "192.168.1.5\tRINCON_A\tDen\n\
             8.8.8.8\tRINCON_PUBLIC\tOn the internet\n\
             evil.example.com\tRINCON_NAME\tA name\n\
             192.168.1.6\tRINCON_A\tDen again\n\
             192.168.1.7\tRINCON_B\t{kit}\n\
             192.168.1.8\t{long}\t{long}\n"
        );
        fs::create_dir_all(store.dir().unwrap()).unwrap();
        fs::write(store.dir().unwrap().join("house"), file).unwrap();
        let kept = store.remembered_house();
        let rooms: Vec<&str> = kept.iter().map(|p| p.room.as_str()).collect();
        assert_eq!(kept.len(), 3, "{rooms:?}");
        assert_eq!(kept[0].room, "Den", "an id is kept once, the first time");
        assert!(kept.iter().all(|p| crate::adapters::upnp::http::is_local_address(&p.address)), "addresses off this network are skipped");
        assert_eq!(kept[1].room, "Kit[2Jchen", "control and direction characters are gone");
        assert!(kept[2].room.chars().count() <= MAX_ROOM && kept[2].uuid.chars().count() <= MAX_ID);
        // the same checks for the one speaker note
        fs::write(store.dir().unwrap().join("speaker"), "8.8.8.8\tRINCON_PUBLIC\tOn the internet\n").unwrap();
        fs::remove_file(store.dir().unwrap().join("house")).unwrap();
        assert!(store.remembered_house().is_empty(), "the single room has to be on this network too");
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[test]
    fn a_byte_order_mark_does_not_hide_the_first_line() {
        let sound = vec![(Setting::Sub, Value::Level(4)), (Setting::Night, Value::On(true))];
        assert_eq!(from_text(&format!("\u{feff}{}", to_text(&sound))), sound);
        let f = AutoFile::from_text("\u{feff}switch on\ntv late\n");
        assert!(f.on, "the first line counts");
        assert_eq!(f.rules.len(), 1);
    }

    #[test]
    fn undo_is_a_file_per_room_and_the_old_shared_file_is_never_used() {
        let s = temp_store("undo-rooms");
        let kitchen = vec![(Setting::Sub, Value::Level(9))];
        let living = vec![(Setting::Sub, Value::Level(-2))];
        s.save_undo("RINCON_K", &kitchen).unwrap();
        s.save_undo("RINCON_L", &living).unwrap();
        assert_eq!(s.load_undo("RINCON_K").unwrap(), Some(kitchen));
        assert_eq!(s.load_undo("RINCON_L").unwrap(), Some(living));
        assert_eq!(s.load_undo("RINCON_X").unwrap(), None, "a room with no step has none");
        s.clear_undo("RINCON_K");
        assert_eq!(s.load_undo("RINCON_K").unwrap(), None);
        assert!(s.load_undo("RINCON_L").unwrap().is_some(), "clearing one room leaves the others");
        // the single file an older version wrote doesn't say which room it was for
        fs::write(s.dir().unwrap().join("undo.kv"), "sub=+5\n").unwrap();
        assert_eq!(s.load_undo("RINCON_X").unwrap(), None);
        // odd characters in an id can't climb out of the folder
        s.save_undo("../../x", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        assert!(s.load_undo("../../x").unwrap().is_some());
        assert!(!s.dir().unwrap().join("x.kv").exists());
    }

    #[test]
    fn an_undo_step_keeps_its_identity_in_the_file_and_an_old_file_without_one_still_works() {
        let s = temp_store("undo-identity");
        let sound = vec![(Setting::Sub, Value::Level(9))];
        let first = s.save_undo_marked("RINCON_K", &sound).unwrap();
        assert_eq!(s.undo_id("RINCON_K"), Some(first.clone()));
        assert_eq!(s.load_undo_step("RINCON_K").unwrap(), Some((sound.clone(), Some(first.clone()))));
        // a newer step, by whoever saves it, is another identity; the plain save marks too
        s.save_undo("RINCON_K", &sound).unwrap();
        let second = s.undo_id("RINCON_K").unwrap();
        assert_ne!(first, second);
        // what is in the file is plain: the identity is a comment line first, the settings as before
        let text = fs::read_to_string(s.dir().unwrap().join("undo").join("RINCON_K.kv")).unwrap();
        assert_eq!(text, format!("# step {second}\nsub=9\n"));
        // an undo file an older version wrote has no line: it loads, and has no identity
        fs::write(s.dir().unwrap().join("undo").join("RINCON_K.kv"), "sub=+5\n").unwrap();
        assert_eq!(s.load_undo("RINCON_K").unwrap(), Some(vec![(Setting::Sub, Value::Level(5))]));
        assert_eq!(s.undo_id("RINCON_K"), None);
        // a line that is not one of ours is no identity (and the settings under it still load)
        fs::write(s.dir().unwrap().join("undo").join("RINCON_K.kv"), "# step ../../x y\nsub=+5\n").unwrap();
        assert_eq!((s.undo_id("RINCON_K"), s.load_undo("RINCON_K").unwrap().is_some()), (None, true));
        s.clear_undo("RINCON_K");
        assert_eq!((s.undo_id("RINCON_K"), s.load_undo_step("RINCON_K").unwrap()), (None, None));
    }

    #[test]
    fn a_group_undo_step_is_a_file_per_room_and_garbage_says_what_to_do() {
        let s = temp_store("undo-group");
        let before = GroupStep { lead: "RINCON_D".into(), volumes: vec![("RINCON_K".to_string(), 10), ("RINCON_D".to_string(), 20)] };
        assert_eq!(s.load_group_undo("RINCON_K").unwrap(), None, "no step is none");
        s.save_group_undo("RINCON_K", &before).unwrap();
        assert_eq!(s.load_group_undo("RINCON_K").unwrap(), Some(before.clone()), "the lead comes back with the volumes");
        assert_eq!(s.load_group_undo("RINCON_D").unwrap(), None, "another room has none");
        s.clear_group_undo("RINCON_K");
        assert_eq!(s.load_group_undo("RINCON_K").unwrap(), None);
        for bad in ["lead:RINCON_D\nRINCON_K=loud\n", "lead:RINCON_D\nRINCON_K=101\n", "lead:RINCON_D\nno equals sign\n", "lead:RINCON_D\n=5\n", "lead:RINCON_D\n", "lead:RINCON_D\nlead:RINCON_K\nRINCON_K=10\n", "RINCON_K=10\n", "lead:\nRINCON_K=10\n", "\n"] {
            fs::write(s.dir().unwrap().join("undo-group").join("RINCON_K.kv"), bad).unwrap();
            let e = s.load_group_undo("RINCON_K").unwrap_err();
            assert_eq!(crate::app::coded::code_of(&*e), Code::UndoUnreadable, "{bad:?}");
        }
        // odd characters in an id can't climb out of the folder
        s.save_group_undo("../../x", &before).unwrap();
        assert!(!s.dir().unwrap().join("x.kv").exists());
    }

    #[test]
    fn a_profile_that_cannot_be_read_is_an_error_and_a_missing_one_is_none() {
        let s = temp_store("profile-read");
        assert_eq!(s.load_profile("nothing").unwrap(), None);
        // a folder where the file should be: it exists, and reading it fails
        fs::create_dir_all(s.dir().unwrap().join("profiles").join("broken.kv")).unwrap();
        let e = s.load_profile("broken").unwrap_err().to_string();
        assert!(e.contains("can't read the profile 'broken'"), "{e}");
    }

    #[test]
    fn your_own_version_of_a_built_in_profile_is_one_file_whatever_the_capitals_and_apart_from_the_saved_ones() {
        let s = temp_store("own-builtin");
        let dir = s.dir().unwrap().to_path_buf();
        let sound = vec![(Setting::Sub, Value::Level(-2)), (Setting::Night, Value::On(true))];
        s.save_profile("Music", &sound).unwrap();
        s.save_profile("evening", &sound).unwrap();
        assert!(dir.join("own-profiles").join("music.kv").is_file(), "one file, in small letters");
        assert!(!dir.join("profiles").join("music.kv").exists() && !dir.join("profiles").join("Music.kv").exists(), "an older version never sees it as a profile");
        assert_eq!(s.saved_profiles(), ["evening"]);
        assert_eq!(s.changed_built_ins(), ["music"]);
        for name in ["music", "MUSIC", "mUsIc"] {
            assert_eq!(s.load_profile(name).unwrap(), Some(sound.clone()), "{name}");
        }
        assert_eq!(s.load_profile("film").unwrap(), None);
        s.save_profile("MUSIC", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        assert_eq!(fs::read_dir(dir.join("own-profiles")).unwrap().count(), 1, "capitals never make a second file");
        // a file by hand with a built-in name among the saved ones is not a saved profile
        fs::write(dir.join("profiles").join("Film.kv"), "sub=1\n").unwrap();
        assert_eq!(s.saved_profiles(), ["evening"]);
        // removing puts the original back: the file is gone and the saved ones stay
        assert!(s.remove_profile("Music").unwrap());
        assert!(!s.remove_profile("music").unwrap(), "already the original");
        assert!(s.changed_built_ins().is_empty() && s.load_profile("music").unwrap().is_none());
        assert_eq!(s.saved_profiles(), ["evening"]);
    }

    #[test]
    fn a_damaged_own_version_is_an_error_with_what_to_do_whatever_is_wrong_with_it() {
        let s = temp_store("own-damaged");
        let dir = s.dir().unwrap().to_path_buf();
        fs::create_dir_all(dir.join("own-profiles")).unwrap();
        let file = dir.join("own-profiles").join("late.kv");
        // a saved profile skips what makes no sense; an own version never does, because a skipped line would change a button's sound
        for text in ["", "# nothing\n", "sub=3\nbass=banana\n", "sub=3\nwhatever\n", "nonsense=3\n", "\u{0}\u{1}garbage"] {
            fs::write(&file, text).unwrap();
            let e = s.load_profile("Late").unwrap_err().to_string();
            assert!(e.contains("sonostune remove late") && e.contains("sonostune save late") && e.contains("late.kv"), "{text:?}: {e}");
            assert_eq!(s.changed_built_ins(), ["late"], "it still shows as changed, so it can be put back");
        }
        // too big to be one
        fs::write(&file, "sub=1\n".repeat(100_000)).unwrap();
        assert!(s.load_profile("late").unwrap_err().to_string().contains("sonostune remove late"));
        // a good one next to the same rules reads fine, with comments and a mark at the start
        fs::write(&file, "\u{feff}# mine\nsub=3\nbass=-1\n").unwrap();
        assert_eq!(s.load_profile("late").unwrap(), Some(vec![(Setting::Sub, Value::Level(3)), (Setting::Bass, Value::Level(-1))]));
        // saving again replaces a damaged one
        fs::write(&file, "junk").unwrap();
        s.save_profile("late", &vec![(Setting::Sub, Value::Level(2))]).unwrap();
        assert!(s.load_profile("late").is_ok());
    }

    #[test]
    fn a_saved_profile_is_removed_by_name_and_only_that_file() {
        let s = temp_store("profile-remove");
        let sound = vec![(Setting::Sub, Value::Level(-2))];
        s.save_profile("movie night", &sound).unwrap();
        s.save_profile("quiet", &sound).unwrap();
        let dir = s.dir().unwrap().to_path_buf();
        // a file next to the profiles that is not one of them stays, whatever the name asked for
        fs::write(dir.join("auto.txt"), "keep me\n").unwrap();
        assert!(s.remove_profile("movie night").unwrap());
        assert_eq!(s.saved_profiles(), ["quiet"]);
        assert_eq!(s.load_profile("movie night").unwrap(), None);
        // a second removal (another program was first) is "already gone", not an error
        assert!(!s.remove_profile("movie night").unwrap());
        assert!(!s.remove_profile("never saved").unwrap());
        assert_eq!(fs::read_to_string(dir.join("auto.txt")).unwrap(), "keep me\n");
        // a name that would reach out of the folder is refused and touches nothing
        fs::write(dir.join("evil.kv"), "sub=1\n").unwrap();
        for bad in ["../evil", "..", "a/b", "", " x", "x "] {
            assert!(s.remove_profile(bad).is_err(), "{bad:?}");
        }
        assert!(dir.join("evil.kv").exists() && dir.join("auto.txt").exists());
        assert_eq!(s.saved_profiles(), ["quiet"]);
        // saving again after a removal works, and leaves no scraps
        s.save_profile("movie night", &sound).unwrap();
        assert_eq!(s.saved_profiles(), ["movie night", "quiet"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_removal_that_is_denied_for_a_moment_is_tried_again_and_a_file_that_went_is_gone() {
        use std::io::{Error, ErrorKind};
        use std::time::{Duration, Instant};
        let none = Duration::ZERO;
        let denied = || Error::from(ErrorKind::PermissionDenied);
        let dir = std::env::temp_dir().join(format!("sonostune-retry-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let here = dir.join("here.kv");
        fs::write(&here, "x").unwrap();
        let gone = dir.join("gone.kv");

        // denied twice, then it works
        let mut calls = 0;
        assert!(remove_retrying(&here, |_| { calls += 1; if calls < 3 { Err(denied()) } else { Ok(()) } }, none).unwrap());
        assert_eq!(calls, 3);
        // denied, and the file is gone when we look again (the other program finished deleting it): not an error
        let mut calls = 0;
        assert!(!remove_retrying(&gone, |_| { calls += 1; Err(denied()) }, none).unwrap());
        assert_eq!(calls, 1, "no point in waiting for a file that is not there");
        // denied every time and the file is there: an error, after every try and no more
        let mut calls = 0;
        let e = remove_retrying(&here, |_| { calls += 1; Err(denied()) }, none).unwrap_err();
        assert_eq!((e.kind(), calls), (ErrorKind::PermissionDenied, RETRIES));
        // another kind of error is not tried again
        let mut calls = 0;
        assert_eq!(remove_retrying(&here, |_| { calls += 1; Err(Error::from(ErrorKind::InvalidInput)) }, none).unwrap_err().kind(), ErrorKind::InvalidInput);
        assert_eq!(calls, 1);
        // not there at all
        assert!(!remove_retrying(&here, |_| Err(Error::from(ErrorKind::NotFound)), none).unwrap());
        // the waits are really made: 20 ms doubling over four waits is 300 ms, so a retry loop with no waiting is caught
        let started = Instant::now();
        let _ = remove_retrying(&here, |_| Err(denied()), Duration::from_millis(20));
        assert!(started.elapsed() >= Duration::from_millis(280), "{:?}", started.elapsed());
        // the waits are short: a folder that can't be changed is an error within seconds, not minutes (the waits add up to 150 ms; the rest is a busy computer)
        let started = Instant::now();
        let _ = remove_retrying(&here, |_| Err(denied()), RETRY_PAUSE);
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_read_that_is_denied_for_a_moment_is_tried_again_and_one_that_stays_denied_is_an_error() {
        use std::io::{Error, ErrorKind};
        let dir = std::env::temp_dir().join(format!("sonostune-readdenied-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("auto.txt");
        fs::write(&path, "tv late\n").unwrap();
        let denied = || Error::from(ErrorKind::PermissionDenied);
        let none = Some(std::time::Duration::ZERO);
        // denied twice (another program is saving), then it opens
        let mut calls = 0;
        let got = read_capped_bytes_with(&path, 100, |p| { calls += 1; if calls < 3 { Err(denied()) } else { fs::File::open(p) } }, none).ok().flatten();
        assert_eq!((calls, got), (3, Some(b"tv late\n".to_vec())));
        // denied every time: an error after every try, not "no file"
        let mut calls = 0;
        assert!(matches!(read_capped_bytes_with(&path, 100, |_| { calls += 1; Err(denied()) }, none), Err(Unread::Other(_))));
        assert_eq!(calls, RETRIES);
        // a file that is not there is not tried again, and is not an error
        let mut calls = 0;
        assert!(read_capped_bytes_with(&dir.join("none.txt"), 100, |p| { calls += 1; fs::File::open(p) }, none).ok().flatten().is_none());
        assert_eq!(calls, 1);
        // without the retry (not Windows) a denial is an error at once, after one try
        let mut calls = 0;
        assert!(matches!(read_capped_bytes_with(&path, 100, |_| { calls += 1; Err(denied()) }, None), Err(Unread::Other(_))));
        assert_eq!(calls, 1);
        // the size cap still holds
        assert!(matches!(read_capped_bytes_with(&path, 3, |p| fs::File::open(p), none), Err(Unread::TooBig(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_swap_that_is_denied_for_a_moment_is_tried_again_and_one_that_stays_denied_leaves_nothing() {
        use std::io::{Error, ErrorKind};
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("sonostune-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target = dir.join("p.kv");
        let name = || dir.join(format!("p.kv.{}.tmp", std::process::id()));
        let denied = || Error::from(ErrorKind::PermissionDenied);
        // denied twice, then it works: the file is there and no copy is left
        let mut calls = 0;
        write_swapped_with(&target, "one\n", name, |a, b| { calls += 1; if calls < 3 { Err(denied()) } else { fs::rename(a, b) } }, Duration::ZERO).unwrap();
        assert_eq!((calls, fs::read_to_string(&target).unwrap()), (3, "one\n".to_string()));
        // denied every time: the error is the denial after every try, the old file is as it was and the copy is taken away
        let mut calls = 0;
        let e = write_swapped_with(&target, "two\n", name, |_, _| { calls += 1; Err(denied()) }, Duration::ZERO).unwrap_err();
        assert_eq!((e.kind(), calls), (ErrorKind::PermissionDenied, RETRIES));
        assert_eq!(fs::read_to_string(&target).unwrap(), "one\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no copy left");
        // the waits are made (20 ms doubling over four waits is 300 ms)
        let started = Instant::now();
        let _ = write_swapped_with(&target, "three\n", name, |_, _| Err(denied()), Duration::from_millis(20));
        assert!(started.elapsed() >= Duration::from_millis(280), "{:?}", started.elapsed());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_saved_into_a_folder_that_cannot_be_changed_fails_at_once_with_the_usual_message() {
        use std::os::unix::fs::PermissionsExt;
        let s = temp_store("profile-save-readonly");
        s.save_profile("first", &vec![]).unwrap();
        let folder = s.dir().unwrap().join("profiles");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
        let can_still_write = fs::write(folder.join("probe"), "x").is_ok();
        let started = std::time::Instant::now();
        let result = s.save_profile("second", &vec![]);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        if !can_still_write {
            let e = result.unwrap_err().to_string();
            assert!(e.contains("can't save") && e.contains("second"), "{e}");
            assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
        }
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_in_a_folder_that_cannot_be_changed_is_an_error_and_not_a_long_wait() {
        use std::os::unix::fs::PermissionsExt;
        let s = temp_store("profile-remove-readonly");
        s.save_profile("stuck", &vec![]).unwrap();
        let folder = s.dir().unwrap().join("profiles");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
        // a user that may write anyway (root) can't make the folder read-only
        let can_still_write = fs::write(folder.join("probe"), "x").is_ok();
        let started = std::time::Instant::now();
        let result = s.remove_profile("stuck");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        if !can_still_write {
            let e = result.unwrap_err().to_string();
            assert!(e.contains("can't remove the profile 'stuck'"), "{e}");
            assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
            assert_eq!(s.saved_profiles(), ["stuck"]);
        }
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn a_profile_that_cannot_be_taken_away_is_an_error_that_says_what_to_do() {
        let s = temp_store("profile-remove-fails");
        // a folder where the file should be: it is there, and removing it as a file fails
        fs::create_dir_all(s.dir().unwrap().join("profiles").join("stuck.kv")).unwrap();
        let e = s.remove_profile("stuck").unwrap_err().to_string();
        assert!(e.contains("can't remove the profile 'stuck'") && e.contains("try again"), "{e}");
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn two_programs_removing_and_saving_profiles_at_once_lose_nothing_else() {
        let dir = temp_store("profile-remove-race").dir().unwrap().to_path_buf();
        FileStore::at(dir.clone()).save_profile("keep", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        let handles: Vec<_> = (0..4)
            .map(|t| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let store = FileStore::at(dir);
                    let mut removed = 0;
                    for i in 0..30 {
                        // everyone saves and removes the same name: one removal wins each file, the others see it gone
                        store.save_profile("shared", &vec![(Setting::Sub, Value::Level((t + i) % 5))]).unwrap();
                        if store.remove_profile("shared").unwrap() {
                            removed += 1;
                        }
                    }
                    removed
                })
            })
            .collect();
        let removed: i32 = handles.into_iter().map(|h| h.join().unwrap()).sum();
        // saves on top of each other count once, so only "someone removed it" is certain, and no call failed
        assert!(removed >= 1);
        let store = FileStore::at(dir.clone());
        assert_eq!(store.load_profile("keep").unwrap().unwrap().len(), 1, "the other profile is untouched");
        store.remove_profile("shared").unwrap();
        assert_eq!(store.saved_profiles(), ["keep"]);
        let left: Vec<_> = fs::read_dir(dir.join("profiles")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| n.ends_with(".kv")), "no scraps of a copy: {left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_undo_file_that_is_there_but_unusable_is_reported() {
        use crate::app::coded::{code_of, Code};
        let s = temp_store("undo-broken");
        fs::create_dir_all(s.dir().unwrap().join("undo")).unwrap();
        fs::write(s.dir().unwrap().join("undo").join("RINCON_K.kv"), "this is not a sound\n").unwrap();
        let e = s.load_undo("RINCON_K").unwrap_err();
        assert_eq!(code_of(&*e), Code::UndoUnreadable);
        assert!(e.to_string().contains("can't be read") && e.to_string().contains("RINCON_K.kv"), "{e}");
    }

    #[test]
    fn profiles_undo_and_the_last_speaker_survive_a_restart() {
        let s = temp_store("restart");
        let sound = vec![(Setting::Sub, Value::Level(-2)), (Setting::Night, Value::On(true))];
        s.save_profile("movie night", &sound).unwrap();
        s.save_undo("RINCON_A", &sound).unwrap();
        let p = Player { address: "192.168.1.49".into(), uuid: "RINCON_A".into(), room: "Living\tRoom\n".into() };
        s.remember(&p);
        let again = FileStore::at(s.dir().unwrap().to_path_buf());
        assert_eq!(again.load_profile("movie night").unwrap(), Some(sound.clone()));
        assert_eq!(again.load_undo("RINCON_A").unwrap(), Some(sound));
        assert_eq!(again.saved_profiles(), ["movie night"]);
        let back = again.remembered().unwrap();
        assert_eq!((back.address.as_str(), back.uuid.as_str(), back.room.as_str()), ("192.168.1.49", "RINCON_A", "LivingRoom"));
        assert!(again.save_profile("../escape", &vec![]).is_err());

        // saving again replaces the file whole and leaves no scraps behind
        let louder = vec![(Setting::Sub, Value::Level(3))];
        again.save_profile("movie night", &louder).unwrap();
        assert_eq!(again.load_profile("movie night").unwrap(), Some(louder));
        let left: Vec<_> = fs::read_dir(again.dir().unwrap().join("profiles")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["movie night.kv"]);
        assert_eq!(again.load_profile("../escape").unwrap(), None);
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn the_rules_and_the_switch_survive_a_restart() {
        let s = temp_store("auto");
        assert_eq!(s.load_auto().unwrap(), AutoFile::default(), "nothing saved yet is no rules, switched off");
        let mut f = AutoFile::from_text("switch on\ntv 22:00-07:00 Late\nmusic Movie night\n");
        f.unread.push("something by hand".into());
        s.save_auto(&f).unwrap();
        let again = FileStore::at(s.dir().unwrap().to_path_buf());
        assert_eq!(again.load_auto().unwrap(), f);
        assert!(fs::read_to_string(s.dir().unwrap().join("auto.txt")).unwrap().contains("something by hand"));
        assert!(tmp_files(s.dir().unwrap()).is_empty());
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn the_rules_version_changes_when_the_file_does() {
        let s = temp_store("auto-version");
        assert_eq!(s.auto_version(), 0, "no file yet");
        s.save_auto(&AutoFile::from_text("tv late")).unwrap();
        let one = s.auto_version();
        assert_ne!(one, 0);
        assert_eq!(s.auto_version(), one, "untouched, the same");
        s.save_auto(&AutoFile::from_text("tv late\nmusic film")).unwrap();
        assert_ne!(s.auto_version(), one);
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn an_unreadable_rules_file_is_an_error_not_an_empty_list() {
        let s = temp_store("auto-bad");
        // a folder where the file should be: can't be read as text
        fs::create_dir_all(s.dir().unwrap().join("auto.txt")).unwrap();
        let e = s.load_auto().unwrap_err().to_string();
        assert!(e.contains("can't read") && e.contains("try again"), "{e}");
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    #[test]
    fn the_history_version_changes_only_when_the_file_does() {
        let s = temp_store("history-version");
        assert_eq!(s.history_version(), Some(0), "no file yet");
        s.append_history(&played(10, "One")).unwrap();
        let one = s.history_version();
        assert_ne!(one, Some(0));
        assert_eq!(s.history_version(), one, "untouched, the same");
        s.append_history(&played(20, "Two")).unwrap();
        assert_ne!(s.history_version(), one);
        let _ = fs::remove_dir_all(s.dir().unwrap());
    }

    fn a_note(room: &str) -> Note {
        Note { room: room.into(), name: "Den".into(), since: 1_700_000_000, job: crate::domain::note::Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))], group: None, played: None } }
    }

    #[test]
    fn a_note_is_kept_per_room_and_taken_away() {
        let store = temp_store("notes");
        assert_eq!(store.load_note("RINCON_A").unwrap(), None, "no note is not an error");
        store.save_note(&a_note("RINCON_A")).unwrap();
        store.save_note(&a_note("RINCON_B")).unwrap();
        assert_eq!(store.load_note("RINCON_A").unwrap(), Some(a_note("RINCON_A")));
        store.clear_note("RINCON_A").unwrap();
        store.clear_note("RINCON_A").unwrap(); // twice is fine
        assert_eq!(store.load_note("RINCON_A").unwrap(), None);
        assert!(store.load_note("RINCON_B").unwrap().is_some(), "the other room's note stays");
        assert!(fs::read_dir(store.dir().unwrap().join("notes")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")), "no half-written copy is left");
    }

    #[test]
    fn a_note_that_cannot_be_used_is_an_error_that_names_the_file() {
        let store = temp_store("notes-bad");
        let path = store.note_path("RINCON_A").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for (what, bytes) in [
            ("garbage", b"hello".to_vec()),
            ("not text", vec![0xff, 0xfe, 0x00]),
            ("too big", vec![b' '; MAX_NOTE as usize + 1]),
            ("another room", a_note("RINCON_B").to_text().into_bytes()),
        ] {
            fs::write(&path, bytes).unwrap();
            let e = store.load_note("RINCON_A").unwrap_err();
            assert!(e.downcast_ref::<BrokenNote>().is_some(), "{what}: bad content is a broken note");
            let e = e.to_string();
            assert!(e.contains(&path.display().to_string()) && e.contains("can't be used"), "{what}: {e}");
        }
        // a file that can't be read right now (here: a folder where it should be) is not bad content: the note may be fine
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let e = store.load_note("RINCON_A").unwrap_err();
        assert!(e.downcast_ref::<BrokenNote>().is_none(), "{e}");
    }

    fn measure_note(group_address: &str) -> Note {
        use crate::domain::note::{Job, Layout, Measure};
        let kitchen = Player { address: group_address.into(), uuid: "RINCON_K".into(), room: "Kitchen".into() };
        let m = Measure { volume: 33, set_volume: 20, change: crate::domain::Change::trueplay(), was: crate::domain::Value::On(true), null: false, media: None, named: None, open_setting: false, only_setting: false, fallback: "x-rincon-queue:A#0".into(), ours: None, group: Some(Layout::Follows(kitchen)) };
        Note { room: "RINCON_A".into(), name: "Den".into(), since: 1_700_000_000, job: Job::Measure(Box::new(m)) }
    }

    #[test]
    fn a_hand_edited_note_is_refused_when_it_names_a_room_off_this_network_or_a_wild_volume() {
        let store = temp_store("notes-edited");
        store.save_note(&measure_note("192.168.1.9")).unwrap();
        assert!(store.load_note("RINCON_A").unwrap().is_some(), "a room on this network is fine");
        for bad in ["8.8.8.8", "evil.example.com", "192.168.1.9.evil.com", ""] {
            store.save_note(&measure_note(bad)).unwrap();
            let e = store.load_note("RINCON_A").unwrap_err();
            assert!(e.downcast_ref::<BrokenNote>().is_some() && e.to_string().contains("isn't on this network"), "{bad}: {e}");
        }
        // the volume, edited in the file itself
        store.save_note(&measure_note("192.168.1.9")).unwrap();
        let path = store.note_path("RINCON_A").unwrap();
        let text = fs::read_to_string(&path).unwrap().replace("\"volume\": 33", "\"volume\": 400");
        fs::write(&path, text).unwrap();
        let e = store.load_note("RINCON_A").unwrap_err();
        assert!(e.downcast_ref::<BrokenNote>().is_some() && e.to_string().contains("outside 0 to 100"), "{e}");
    }

    #[test]
    fn only_our_own_copy_names_are_swept() {
        for ours in ["x.txt.1.2.tmp", "RINCON_A.json.222.0.tmp", "a.kv.4242.17.tmp", "x.1.2.tmp"] {
            assert!(is_our_tmp(ours), "{ours}");
        }
        for not in ["notes.tmp", "x.txt", "x.tmp", ".tmp", "x.txt.12.tmp.bak", "x.txt..1.tmp", "my.draft.tmp", ".1.2.tmp", "report.2024.tmp", "x.txt.111.tmp", "RINCON_A.json.222.tmp", "a.b.1.tmp", "x.1.b.tmp", "x.1.2.3.tmp.tmp"] {
            assert!(!is_our_tmp(not), "{not}");
        }
    }

    #[test]
    fn old_copies_are_swept_once_per_folder_and_other_tmp_files_are_left() {
        let store = temp_store("sweep-any");
        let dir = store.dir().unwrap().join("profiles");
        fs::create_dir_all(&dir).unwrap();
        let (old, young, theirs, report) = (dir.join("a.kv.111.0.tmp"), dir.join("a.kv.222.0.tmp"), dir.join("draft.tmp"), dir.join("report.2024.tmp"));
        for p in [&old, &young, &theirs, &report] {
            fs::write(p, "half").unwrap();
        }
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for p in [&old, &theirs, &report] {
            fs::File::options().write(true).open(p).unwrap().set_modified(long_ago).unwrap();
        }
        store.save_profile("b", &vec![(Setting::Sub, Value::Level(2))]).unwrap();
        assert!(!old.exists(), "an old copy of ours goes");
        assert!(young.exists(), "a young one may be live");
        assert!(theirs.exists() && report.exists(), "a file that is not our pattern is never touched");
        // the folder is read once per process: a copy that turns up later waits for the next start
        let later = dir.join("a.kv.333.0.tmp");
        fs::write(&later, "half").unwrap();
        fs::File::options().write(true).open(&later).unwrap().set_modified(long_ago).unwrap();
        store.save_profile("c", &vec![(Setting::Sub, Value::Level(3))]).unwrap();
        assert!(later.exists(), "no second sweep in the same process");
        sweep_old_tmp(&dir);
        assert!(!later.exists());
        let _ = fs::remove_dir_all(store.dir().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn the_tuning_and_history_folders_are_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let tuning = temp_store("private-tuning");
        tuning.save_tuning(&some_tuning(1_700_000_000)).unwrap();
        let root = tuning.dir().unwrap().to_path_buf();
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(&root.join("tuning")), 0o700);
        let _ = fs::remove_dir_all(&root);
        let history = temp_store("private-history");
        history.append_history(&played(1, "One")).unwrap();
        let root = history.dir().unwrap().to_path_buf();
        assert_eq!(mode(&root), 0o700, "a root made by the first thing played");
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn the_settings_folder_and_what_is_made_in_it_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let store = temp_store("private-dirs");
        let root = store.dir().unwrap().to_path_buf();
        store.save_profile("a", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        store.save_undo("RINCON_K", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        assert_eq!(mode(&root), 0o700, "a root made by a save");
        for sub in ["profiles", "undo"] {
            assert_eq!(mode(&root.join(sub)), 0o700, "{sub}");
        }
        #[cfg(feature = "measure")]
        {
            let d = store.sub("curves").unwrap();
            assert_eq!(mode(&d), 0o700);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_settings_folder_we_make_gets_the_marker_and_one_that_was_there_does_not() {
        let store = temp_store("marker");
        let root = store.dir().unwrap().to_path_buf();
        store.save_profile("a", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        assert!(root.join(MARKER).is_file(), "made by us, so marked");
        let _ = fs::remove_dir_all(&root);
        // a folder that was already there (someone's home) is not marked by saving in it
        fs::create_dir_all(&root).unwrap();
        store.save_profile("a", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
        assert!(!root.join(MARKER).exists());
        let _ = fs::remove_dir_all(&root);
        // the first thing played makes it too
        store.append_history(&played(1, "One")).unwrap();
        assert!(root.join(MARKER).is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn an_older_open_settings_folder_of_ours_is_closed_at_start() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("sonostune-store-tighten-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        // a folder with nothing of ours in it (a home folder, a shared one) is not ours to change
        let _ = FileStore::at(&d);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o755, "no sign of sonostune, so it is left alone");
        fs::write(d.join("somebody-elses.txt"), "x").unwrap();
        tighten_root(&d, false);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o755);
        // the default folder is ours even when it is empty
        tighten_root(&d, true);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        // one with the marker is closed
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        // a folder that only has a "notes" folder in it, as a home folder may, is still not ours
        fs::create_dir_all(d.join("notes")).unwrap();
        fs::write(d.join("history.txt"), "x").unwrap();
        tighten_root(&d, false);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o755, "our file names are no sign");
        fs::write(d.join(MARKER), "x").unwrap();
        let _ = FileStore::at(&d);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        // already tighter: left as it is
        fs::set_permissions(&d, fs::Permissions::from_mode(0o500)).unwrap();
        let _ = FileStore::at(&d);
        assert_eq!(fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o500);
        // a link to a folder is not followed
        let target = std::env::temp_dir().join(format!("sonostune-store-tighten-target-{}", std::process::id()));
        let _ = fs::remove_dir_all(&target);
        fs::create_dir_all(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
        let link = std::env::temp_dir().join(format!("sonostune-store-tighten-link-{}", std::process::id()));
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).unwrap();
        fs::write(target.join(MARKER), "x").unwrap();
        let _ = FileStore::at(&link);
        tighten_root(&link, true);
        assert_eq!(fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o755, "the folder behind a link is not ours to change");
        // not there: nothing is made by looking
        let nothing = std::env::temp_dir().join(format!("sonostune-store-tighten-none-{}", std::process::id()));
        let _ = FileStore::at(&nothing);
        assert!(!nothing.exists());
        fs::set_permissions(&d, fs::Permissions::from_mode(0o700)).unwrap();
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&target);
        let _ = fs::remove_file(&link);
    }

    #[test]
    fn half_written_copies_from_a_killed_run_are_swept_when_a_note_is_saved() {
        let store = temp_store("notes-sweep");
        let notes = store.dir().unwrap().join("notes");
        fs::create_dir_all(&notes).unwrap();
        let (old, young) = (notes.join("RINCON_A.json.111.0.tmp"), notes.join("RINCON_A.json.222.0.tmp"));
        for p in [&old, &young] {
            fs::write(p, "half").unwrap();
        }
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();
        store.save_note(&a_note("RINCON_A")).unwrap();
        store.save_note(&a_note("RINCON_B")).unwrap();
        assert!(!old.exists(), "a copy from an hour ago is a dead run's");
        assert!(young.exists(), "a copy from a moment ago may be another sonostune writing right now");
        assert!(store.load_note("RINCON_A").unwrap().is_some(), "and the notes are untouched");
    }

    #[test]
    fn the_note_file_is_named_for_the_message_that_asks_to_delete_it() {
        let store = temp_store("notes-file");
        let said = store.note_file("RINCON_A").unwrap();
        assert!(said.ends_with("RINCON_A.json") && said.contains("notes"), "{said}");
        assert_eq!(FileStore { dir: None, recorded: Default::default() }.note_file("RINCON_A"), None);
    }

    #[test]
    fn a_room_name_cannot_make_a_note_leave_its_folder() {
        let store = temp_store("notes-name");
        store.save_note(&a_note("../../evil")).unwrap();
        let notes = store.dir().unwrap().join("notes");
        assert_eq!(fs::read_dir(&notes).unwrap().count(), 1);
        assert!(!store.dir().unwrap().parent().unwrap().join("evil.json").exists());
    }

    #[test]
    fn without_a_settings_folder_there_is_no_note_and_saying_so_is_plain() {
        let store = FileStore { dir: None, recorded: Default::default() };
        assert_eq!(store.load_note("RINCON_A").unwrap(), None);
        store.clear_note("RINCON_A").unwrap();
        assert_eq!(store.save_note(&a_note("RINCON_A")).unwrap_err().to_string(), no_folder());
    }

    #[test]
    fn a_note_too_big_to_read_back_is_not_written() {
        let store = temp_store("notes-big");
        let mut n = a_note("RINCON_A");
        n.name = "x".repeat(MAX_NOTE as usize);
        assert!(store.save_note(&n).is_err());
        assert_eq!(store.load_note("RINCON_A").unwrap(), None);
    }

}
