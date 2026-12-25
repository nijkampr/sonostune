//! Playing a folder or a playlist file, one track after another.
//!
//! The list lives on this computer. The speaker is handed one file at a time,
//! and we watch its transport state to know when to hand it the next. Nothing
//! blocks in here: the command line and the window call `poll` about once a
//! second and the buttons (`next`, `previous`, `quit`) whenever they are pressed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::play::play_file_keeping_url;
use super::ports::{MediaHost, Served, Speaker, Unreachable};
use crate::domain::tracklist::{is_audio, percent_decode, is_playlist, parse_m3u, shuffle, sort_paths, Listing, AUDIO_EXTENSIONS};
use crate::i18n::msg;
use crate::R;

/// Past this far into a track, "previous" starts the track again.
/// The most a playlist file may hold. A list of tens of thousands of songs is a few megabytes; more is not a playlist.
const MAX_LIST_FILE: u64 = 8 * 1024 * 1024;

/// A playlist file's bytes, never more than `MAX_LIST_FILE` of them held in memory.
fn read_list(path: &Path) -> R<Vec<u8>> {
    use std::io::Read;
    let cant = |e: std::io::Error| msg!("playlist-cant-read", file = path.display().to_string(), why = crate::i18n::io_reason(&e));
    let too_big = |size: u64| msg!("playlist-too-big", file = path.display().to_string(), size = size);
    let f = std::fs::File::open(path).map_err(cant)?;
    let size = f.metadata().map_err(cant)?.len();
    if size > MAX_LIST_FILE {
        return Err(too_big(size).into());
    }
    let mut bytes = Vec::new();
    f.take(MAX_LIST_FILE + 1).read_to_end(&mut bytes).map_err(cant)?;
    if bytes.len() as u64 > MAX_LIST_FILE {
        return Err(too_big(bytes.len() as u64).into());
    }
    Ok(bytes)
}

const RESTART_AFTER: Duration = Duration::from_secs(3);
/// A track the speaker hasn't started within this long is given up on.
const START_WITHIN: Duration = Duration::from_secs(20);
/// A speaker still showing another address this many polls after a track
/// started may just be slow to update; after that it is a takeover.
pub(crate) const LAG_POLLS: u32 = 3;
/// This many failed questions in a row and we stop.
const GIVE_UP_AFTER: u32 = 5;

/// A folder or a playlist file is a list; anything else is one file.
pub fn is_list(path: &Path) -> bool {
    path.is_dir() || is_playlist(path)
}

/// The tracks in a folder (and the folders in it) or a playlist file, in play
/// order, shuffled once when asked. Says what to do when there is nothing to play.
pub fn load(path: &Path, shuffle_with: Option<u64>) -> R<Listing> {
    let mut found = if path.is_dir() {
        let mut found = Listing::default();
        walk(path, &mut found, true)?;
        sort_paths(&mut found.tracks);
        found
    } else if is_playlist(path) {
        let bytes = read_list(path)?;
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        parse_m3u(&String::from_utf8_lossy(&bytes), &base, &|p| p.is_file())
    } else {
        return Err(msg!("playlist-not-a-playlist", file = path.display().to_string()).into());
    };
    if found.tracks.is_empty() {
        let kinds = crate::i18n::list_comma(&AUDIO_EXTENSIONS.iter().map(|k| k.to_string()).collect::<Vec<_>>());
        let mut msg = if path.is_dir() {
            msg!("playlist-no-songs-folder", file = path.display().to_string(), kinds = kinds)
        } else {
            msg!("playlist-no-songs-list", file = path.display().to_string(), kinds = kinds)
        };
        if let Some(l) = found.left_out() {
            msg.push(' ');
            msg.push_str(&l);
        }
        return Err(msg.into());
    }
    if let Some(seed) = shuffle_with {
        shuffle(&mut found.tracks, seed);
    }
    Ok(found)
}

/// Collect the songs under `dir`. A folder inside that can't be opened is
/// skipped and counted; only the one we were given failing is an error.
fn walk(dir: &Path, found: &mut Listing, top: bool) -> R<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if top => return Err(msg!("playlist-cant-open-folder", folder = dir.display().to_string(), why = crate::i18n::io_reason(&e)).into()),
        Err(_) => {
            found.unreadable += 1;
            return Ok(());
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            found.unreadable += 1;
            continue;
        };
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            found.unreadable += 1;
            continue;
        };
        if kind.is_dir() {
            walk(&path, found, false)?;
        } else if kind.is_symlink() && path.is_dir() {
            // a link to a folder is not followed (no loops), and we say so
            found.linked += 1;
        } else if is_audio(&path) && path.is_file() {
            found.tracks.push(path);
        }
    }
    Ok(())
}

/// Why a list stopped.
#[derive(Debug, PartialEq, Eq)]
pub enum Ending {
    /// The last track ended.
    Finished,
    /// Someone picked something else on the speaker.
    TakenOver,
    /// The person asked to stop.
    Quit,
    /// The person asked to stop, but we couldn't check the speaker first.
    QuitUnchecked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to report.
    Same,
    /// The speaker didn't start the track (yet); we try again on the next poll.
    Retrying { number: usize },
    /// "Previous" onto a track whose file is gone: nothing changed.
    Missing { number: usize, name: String, staying: usize },
    /// "Next" on the last track: nothing changed, it keeps playing.
    LastTrack,
    /// A track started: its place in the list (from 1), the size of the list and its name.
    Started { number: usize, of: usize, name: String },
    /// The list is over; `played` is how many tracks started.
    Over { ending: Ending, played: usize },
}

impl Step {
    /// What to tell a person, if anything.
    pub fn say(&self) -> Option<String> {
        match self {
            Step::Same => None,
            Step::LastTrack => Some(msg!("playlist-last-track")),
            Step::Retrying { number } => Some(msg!("playlist-retrying", number = (*number as i64))),
            Step::Missing { number, name, staying } => Some(msg!("playlist-missing", number = (*number as i64), name = name.as_str(), staying = (*staying as i64))),
            Step::Started { number, of, name } => Some(msg!("playlist-started", number = (*number as i64), of = (*of as i64), name = name.as_str())),
            Step::Over { ending, played } => {
                let count = *played as i64;
                Some(match ending {
                    Ending::Finished => msg!("playlist-over-finished", count = count),
                    Ending::TakenOver => msg!("playlist-over-taken", count = count),
                    Ending::Quit => msg!("playlist-over-quit", count = count),
                    Ending::QuitUnchecked => msg!("playlist-over-unchecked", count = count),
                })
            }
        }
    }
    pub fn is_over(&self) -> bool {
        matches!(self, Step::Over { .. })
    }
}

struct Retry {
    index: usize,
    said: String,
    url: Option<String>,
}

/// The address without its scheme: a speaker may show our http address as
/// x-rincon-mp3radio://... and it is still the same file on the same server.
/// Both sides are percent-decoded first, so "%C3%AB" and "%c3%ab" and "ë" are one name.
pub(crate) fn same_address(a: &str, b: &str) -> bool {
    fn rest(s: &str) -> String {
        let s = s.split_once("://").map(|(_, r)| r).unwrap_or(s);
        percent_decode(s)
    }
    rest(a) == rest(b)
}

/// One list being played.
pub struct ListPlayer {
    tracks: Vec<PathBuf>,
    index: usize,
    /// The file the speaker is playing now; replacing it stops serving the old one.
    served: Option<Box<dyn Served>>,
    /// The addresses the speaker may show for our track.
    ours: Vec<String>,
    started_at: Instant,
    /// The speaker has played the current track (it may still be paused).
    heard: bool,
    started: HashSet<usize>,
    /// Questions to the speaker that failed in a row.
    failures: u32,
    /// Polls in a row that showed another address before our track was heard.
    foreign_polls: u32,
    /// Times in a row the speaker refused to start a track.
    start_failures: u32,
    /// A track the speaker could not start yet, to try again on the next poll:
    /// its place, what the speaker said, and the exact address it was given.
    retry: Option<Retry>,
    /// The last track that was missing or unreadable.
    last_missing: Option<String>,
}

impl ListPlayer {
    /// Start the first track.
    pub fn start(sp: &dyn Speaker, host: &dyn MediaHost, tracks: Vec<PathBuf>, now: Instant) -> R<(ListPlayer, Step)> {
        let mut me = ListPlayer {
            tracks,
            index: 0,
            served: None,
            ours: vec![],
            started_at: now,
            heard: false,
            started: HashSet::new(),
            failures: 0,
            foreign_polls: 0,
            start_failures: 0,
            retry: None,
            last_missing: None,
        };
        let step = me.begin(sp, host, 0, now)?;
        if let Some(r) = &me.retry {
            return Err(msg!("playlist-cant-start", why = r.said.as_str()).into());
        }
        if matches!(step, Step::Over { played: 0, .. }) {
            return Err(me.none_played().into());
        }
        Ok((me, step))
    }

    fn none_played(&self) -> String {
        match self.last_missing.as_deref() {
            Some(name) => msg!("playlist-none-played-named", name = name),
            None => msg!("playlist-none-played"),
        }
    }

    fn lost(&self, said: &str) -> String {
        msg!("playlist-lost", count = (self.started.len() as i64), why = said)
    }

    /// A file we can open. Only a missing or unreadable file is a reason to skip a track.
    fn readable(path: &Path) -> bool {
        path.is_file() && std::fs::File::open(path).is_ok()
    }

    /// Play track `from` (counting from 0), or the next one whose file is there. A
    /// speaker that refuses is not a reason to skip: the track is tried again on
    /// the next poll, and after a few refusals in a row the list ends with an error.
    fn begin(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, from: usize, now: Instant) -> R<Step> {
        let mut i = from;
        while i < self.tracks.len() {
            if !Self::readable(&self.tracks[i]) {
                self.last_missing = self.tracks[i].file_name().map(|n| n.to_string_lossy().to_string());
                i += 1;
                continue;
            }
            match play_file_keeping_url(sp, host, &self.tracks[i]) {
                Ok(served) => {
                    // only the address we served is ours: what the speaker shows right
                    // after may still be the source from before
                    (self.ours, self.served) = (vec![served.url().to_string()], Some(served));
                    (self.index, self.started_at, self.heard, self.failures, self.start_failures, self.retry) = (i, now, false, 0, 0, None);
                    self.foreign_polls = 0;
                    self.started.insert(i);
                    let name = self.tracks[i].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    return Ok(Step::Started { number: i + 1, of: self.tracks.len(), name });
                }
                Err((url, e)) => {
                    self.start_failures += 1;
                    let said = e.to_string();
                    if self.start_failures >= GIVE_UP_AFTER {
                        if e.downcast_ref::<Unreachable>().is_some() {
                            return Err(self.lost(&said).into());
                        }
                        let name = self.tracks[i].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        return Err(msg!("playlist-track-failed", number = ((i + 1) as i64), name = name.as_str(), why = said.as_str()).into());
                    }
                    self.retry = Some(Retry { index: i, said, url });
                    // say it once, not on every try
                    return Ok(if self.start_failures == 1 { Step::Retrying { number: i + 1 } } else { Step::Same });
                }
            }
        }
        self.retry = None;
        Ok(self.over(Ending::Finished))
    }

    fn over(&mut self, ending: Ending) -> Step {
        self.served = None;
        Step::Over { ending, played: self.started.len() }
    }

    /// Look at the speaker; hand it the next track when ours has ended.
    pub fn poll(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        let seen = sp.transport().and_then(|t| sp.media().map(|m| (t, m.uri)));
        let (transport, uri) = match seen {
            Ok(x) => x,
            Err(e) => {
                self.failures += 1;
                if self.failures >= GIVE_UP_AFTER {
                    return Err(self.lost(&e.to_string()).into());
                }
                return Ok(Step::Same);
            }
        };
        self.failures = 0;
        // a track we tried to start may have put its exact address on the speaker already
        let attempted = self.retry.as_ref().and_then(|r| r.url.as_ref());
        if !self.ours.iter().chain(attempted).any(|o| same_address(o, &uri)) {
            // right after a start the speaker may not show our address yet: wait a
            // few polls, without ever treating that other address as ours
            if !self.heard && self.foreign_polls < LAG_POLLS {
                self.foreign_polls += 1;
                return Ok(Step::Same);
            }
            return Ok(self.over(Ending::TakenOver));
        }
        self.foreign_polls = 0;
        if let Some(i) = self.retry.as_ref().map(|r| r.index) {
            return self.begin_checked(sp, host, i, now);
        }
        match transport.as_str() {
            "PLAYING" | "TRANSITIONING" => {
                self.heard = true;
                Ok(Step::Same)
            }
            // paused: the person is listening to us, wait
            "STOPPED" if self.heard || now.saturating_duration_since(self.started_at) > START_WITHIN => self.advance(sp, host, now),
            _ => Ok(Step::Same),
        }
    }

    fn advance(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        self.begin_checked(sp, host, self.index + 1, now)
    }

    /// Like `begin` but a run of tracks that never played is an error.
    fn begin_checked(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, from: usize, now: Instant) -> R<Step> {
        let step = self.begin(sp, host, from, now)?;
        if matches!(step, Step::Over { played: 0, .. }) {
            return Err(self.none_played().into());
        }
        Ok(step)
    }

    /// The next track. On the last one nothing happens: the speaker keeps playing
    /// it and we keep serving it.
    pub fn next(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        match (self.index + 1..self.tracks.len()).find(|&j| Self::readable(&self.tracks[j])) {
            Some(j) => self.begin_checked(sp, host, j, now),
            None => Ok(Step::LastTrack),
        }
    }

    /// Back one track, or the start of this one when it is more than 3 seconds in.
    pub fn previous(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        let far_in = sp.now_playing().ok().and_then(|n| n.position).is_some_and(|p| p > RESTART_AFTER);
        let to = if far_in { self.index } else { self.index.saturating_sub(1) };
        if to != self.index && !Self::readable(&self.tracks[to]) {
            let name = self.tracks[to].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            return Ok(Step::Missing { number: to + 1, name, staying: self.index + 1 });
        }
        self.begin_checked(sp, host, to, now)
    }

    /// Stop the list. The speaker is stopped only while it is still ours: if
    /// someone picked something else, it is left alone.
    pub fn quit(&mut self, sp: &dyn Speaker) -> R<Step> {
        // a track the speaker was still being given counts as ours too
        let attempted = self.retry.as_ref().and_then(|r| r.url.as_ref());
        let (ending, stopped) = match sp.media() {
            Ok(m) if self.ours.iter().chain(attempted).any(|o| same_address(o, &m.uri)) => (Ending::Quit, sp.stop()),
            Ok(_) => (Ending::Quit, Ok(())),
            // can't tell whose music it is: leave it, and don't claim it stopped
            Err(_) => (Ending::QuitUnchecked, Ok(())),
        };
        let step = self.over(ending);
        stopped.map(|_| step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeSpeaker};
    use crate::domain::{Media, NowPlaying, Play};

    /// A scratch folder that is removed afterwards.
    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("sonostune-list-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self, rel: &str) -> PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"x").unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(l: &Listing) -> Vec<String> {
        l.tracks.iter().map(|t| t.file_name().unwrap().to_string_lossy().to_string()).collect()
    }

    #[test]
    fn a_folder_gives_its_songs_in_natural_order_including_folders_inside() {
        let d = Dir::new("folder");
        for f in ["10 ten.mp3", "2 two.MP3", "Cover.jpg", "notes.txt", "sub/1 sub.flac", "sub/deeper/0 deep.wav", "B first.ogg"] {
            d.file(f);
        }
        let l = load(&d.0, None).unwrap();
        assert_eq!(names(&l), ["2 two.MP3", "10 ten.mp3", "B first.ogg", "sub/1 sub.flac", "sub/deeper/0 deep.wav"].map(|s| s.rsplit('/').next().unwrap().to_string()));
        assert!(is_list(&d.0));
    }

    #[test]
    fn a_folder_without_songs_says_what_was_looked_for() {
        let d = Dir::new("empty");
        d.file("cover.jpg");
        let e = load(&d.0, None).unwrap_err().to_string();
        assert!(e.contains("No songs found") && e.contains("flac") && e.contains("mp3"), "{e}");
    }

    #[test]
    fn a_playlist_reads_relative_absolute_missing_and_web_lines() {
        let d = Dir::new("m3u");
        let abs = d.file("elsewhere/abs.mp3");
        d.file("music/Zoë – één.flac");
        d.file("music/back.wav");
        let list = d.0.join("music").join("mix.m3u8");
        let text = format!("#EXTM3U\n#EXTINF:1,x\nZoë – één.flac\nsub\\..\\nope.mp3\nhttp://radio.example/live\n{}\nfile://{}\ntxt.txt\n", abs.display(), d.0.join("music/back.wav").display());
        std::fs::write(&list, text).unwrap();
        let l = load(&list, None).unwrap();
        assert_eq!(names(&l), ["Zoë – één.flac", "abs.mp3", "back.wav"]);
        assert_eq!((l.missing, l.web, l.unsupported), (1, 1, 1));
        assert!(is_list(&list));
    }

    #[test]
    fn a_playlist_with_nothing_playable_says_what_to_check() {
        let d = Dir::new("m3u-empty");
        let list = d.0.join("x.m3u");
        std::fs::write(&list, "gone.mp3\nhttp://a.example/b\n").unwrap();
        let e = load(&list, None).unwrap_err().to_string();
        assert!(e.contains("no songs I can play") && e.contains("Left out: 1 not found, 1 web address."), "{e}");
        let e = load(&d.0.join("missing.m3u"), None).unwrap_err().to_string();
        assert!(e.contains("couldn't read the playlist"), "{e}");
        let e = load(&d.file("song.mp3"), None).unwrap_err().to_string();
        assert!(e.contains("not a folder or a playlist"), "{e}");
    }

    #[test]
    fn a_playlist_file_that_is_far_too_big_is_refused_and_says_what_to_do() {
        let d = Dir::new("m3u-big");
        let list = d.0.join("huge.m3u");
        let f = std::fs::File::create(&list).unwrap();
        // a sparse file: no real disk used
        f.set_len(MAX_LIST_FILE + 1).unwrap();
        let e = load(&list, None).unwrap_err().to_string();
        assert!(e.contains("too big") && e.contains("huge.m3u") && e.contains("Use a shorter list"), "{e}");
        // exactly at the cap is still read (and has no songs)
        f.set_len(MAX_LIST_FILE).unwrap();
        assert!(load(&list, None).unwrap_err().to_string().contains("no songs I can play"));
    }

    #[test]
    fn shuffle_keeps_the_same_songs_and_follows_the_seed() {
        let d = Dir::new("shuffle");
        for n in 0..12 {
            d.file(&format!("{n:02}.mp3"));
        }
        let plain = load(&d.0, None).unwrap().tracks;
        let a = load(&d.0, Some(5)).unwrap().tracks;
        assert_eq!(a, load(&d.0, Some(5)).unwrap().tracks);
        assert_ne!(a, plain);
        let mut sorted = a;
        sort_paths(&mut sorted);
        assert_eq!(sorted, plain);
    }

    // the use case, against the fake speaker

    fn tracks(d: &Dir, n: usize) -> Vec<PathBuf> {
        (1..=n).map(|i| d.file(&format!("{i}.mp3"))).collect()
    }

    fn url(name: &str) -> String {
        format!("http://192.0.2.9:5000/{name}")
    }

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    fn setup(n: usize) -> (Dir, FakeSpeaker, FakeHost, ListPlayer, Instant) {
        let d = Dir::new(&format!("uc-{n}-{:?}", std::thread::current().id()).replace(['(', ')'], ""));
        let sp = FakeSpeaker::new();
        let host = FakeHost::default();
        let t0 = Instant::now();
        let (lp, step) = ListPlayer::start(&sp, &host, tracks(&d, n), t0).unwrap();
        assert_eq!(step, Step::Started { number: 1, of: n, name: "1.mp3".into() });
        (d, sp, host, lp, t0)
    }

    fn state(sp: &FakeSpeaker, s: &str) {
        sp.edit(|st| st.transport = s.into());
    }

    #[test]
    fn it_advances_when_the_speaker_stops_but_not_when_it_pauses() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        assert_eq!(sp.media().unwrap().uri, url("1.mp3"));
        assert_eq!(lp.poll(&sp, &host, at(t0, 1)).unwrap(), Step::Same);
        state(&sp, "PAUSED_PLAYBACK");
        assert_eq!(lp.poll(&sp, &host, at(t0, 2)).unwrap(), Step::Same);
        assert_eq!(sp.media().unwrap().uri, url("1.mp3"));
        state(&sp, "PLAYING");
        lp.poll(&sp, &host, at(t0, 3)).unwrap();
        state(&sp, "STOPPED");
        let step = lp.poll(&sp, &host, at(t0, 4)).unwrap();
        assert_eq!(step, Step::Started { number: 2, of: 3, name: "2.mp3".into() });
        assert_eq!(sp.media().unwrap().uri, url("2.mp3"));
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn a_stop_before_the_track_was_heard_playing_waits_then_gives_up_on_it() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        state(&sp, "STOPPED"); // still starting up
        assert_eq!(lp.poll(&sp, &host, at(t0, 2)).unwrap(), Step::Same);
        assert_eq!(sp.media().unwrap().uri, url("1.mp3"));
        let step = lp.poll(&sp, &host, at(t0, 25)).unwrap();
        assert!(matches!(step, Step::Started { number: 2, .. }), "{step:?}");
    }

    #[test]
    fn it_stops_when_someone_picks_something_else_and_leaves_the_speaker_alone() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        lp.poll(&sp, &host, at(t0, 1)).unwrap();
        sp.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        state(&sp, "PLAYING");
        let step = lp.poll(&sp, &host, at(t0, 2)).unwrap();
        assert_eq!(step, Step::Over { ending: Ending::TakenOver, played: 1 });
        assert!(step.say().unwrap().contains("Something else started playing"));
        assert_eq!(sp.media().unwrap().uri, "x-sonos-spotify:abc");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert!(sp.actions().iter().filter(|a| *a == "play").count() == 1, "no track after the takeover");
    }

    #[test]
    fn the_last_track_ending_finishes_the_list() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        lp.poll(&sp, &host, at(t0, 1)).unwrap();
        state(&sp, "STOPPED");
        lp.poll(&sp, &host, at(t0, 2)).unwrap();
        lp.poll(&sp, &host, at(t0, 3)).unwrap(); // playing track 2
        state(&sp, "STOPPED");
        let step = lp.poll(&sp, &host, at(t0, 4)).unwrap();
        assert_eq!(step, Step::Over { ending: Ending::Finished, played: 2 });
        assert_eq!(step.say().unwrap(), "Played 2 tracks.");
        assert_eq!(Step::Over { ending: Ending::Finished, played: 1 }.say().unwrap(), "Played 1 track.");
    }

    #[test]
    fn next_skips_ahead_and_past_the_end_finishes() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        assert!(matches!(lp.next(&sp, &host, at(t0, 1)).unwrap(), Step::Started { number: 2, .. }));
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::LastTrack);
        // the track ending is what finishes the list
        lp.poll(&sp, &host, at(t0, 3)).unwrap();
        state(&sp, "STOPPED");
        assert_eq!(lp.poll(&sp, &host, at(t0, 4)).unwrap(), Step::Over { ending: Ending::Finished, played: 2 });
    }

    #[test]
    fn previous_goes_back_a_track_or_restarts_one_that_is_far_in() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        lp.next(&sp, &host, at(t0, 1)).unwrap();
        lp.next(&sp, &host, at(t0, 2)).unwrap();
        assert_eq!(sp.media().unwrap().uri, url("3.mp3"));
        sp.set_now(NowPlaying { position: Some(Duration::from_secs(2)), state: Play::Playing, ..Default::default() });
        assert!(matches!(lp.previous(&sp, &host, at(t0, 3)).unwrap(), Step::Started { number: 2, .. }));
        sp.set_now(NowPlaying { position: Some(Duration::from_secs(40)), state: Play::Playing, ..Default::default() });
        assert!(matches!(lp.previous(&sp, &host, at(t0, 4)).unwrap(), Step::Started { number: 2, .. }), "far in restarts track 2");
        sp.set_now(NowPlaying { position: Some(Duration::from_secs(1)), state: Play::Playing, ..Default::default() });
        lp.previous(&sp, &host, at(t0, 5)).unwrap();
        // at the first track, previous starts it again
        assert!(matches!(lp.previous(&sp, &host, at(t0, 6)).unwrap(), Step::Started { number: 1, .. }));
        assert_eq!(sp.media().unwrap().uri, url("1.mp3"));
    }

    #[test]
    fn a_track_that_disappeared_is_skipped() {
        let (d, sp, host, mut lp, t0) = setup(3);
        std::fs::remove_file(d.0.join("2.mp3")).unwrap();
        let step = lp.next(&sp, &host, at(t0, 1)).unwrap();
        assert!(matches!(step, Step::Started { number: 3, .. }), "{step:?}");
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::LastTrack);
        lp.poll(&sp, &host, at(t0, 3)).unwrap();
        state(&sp, "STOPPED");
        assert_eq!(lp.poll(&sp, &host, at(t0, 4)).unwrap(), Step::Over { ending: Ending::Finished, played: 2 });
    }

    #[test]
    fn a_first_track_that_cannot_start_is_an_error() {
        let d = Dir::new("first-fails");
        let sp = FakeSpeaker::new();
        let r = ListPlayer::start(&sp, &FakeHost::default(), vec![d.0.join("gone.mp3")], Instant::now());
        assert!(r.err().unwrap().to_string().contains("gone.mp3"));
    }

    #[test]
    fn quit_stops_the_speaker_while_the_track_is_ours() {
        let (_d, sp, _host, mut lp, _t0) = setup(2);
        assert_eq!(lp.quit(&sp).unwrap(), Step::Over { ending: Ending::Quit, played: 1 });
        assert_eq!(sp.transport().unwrap(), "STOPPED");
        assert_eq!(Step::Over { ending: Ending::Quit, played: 3 }.say().unwrap(), "Stopped. Played 3 tracks.");
    }

    #[test]
    fn quit_leaves_someone_elses_music_alone() {
        let (_d, sp, _host, mut lp, _t0) = setup(2);
        sp.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        state(&sp, "PLAYING");
        lp.quit(&sp).unwrap();
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    /// The fake speaker, with a way to make it answer oddly.
    struct Wrap<'a> {
        inner: &'a FakeSpeaker,
        /// "what's loaded?" fails, like a speaker that stopped answering
        media_down: bool,
        /// the speaker shows another address than the one we gave it
        rewrite: bool,
        /// the speaker takes the address but keeps showing the old source
        lag: bool,
    }
    impl Speaker for Wrap<'_> {
        fn player(&self) -> &crate::domain::Player { self.inner.player() }
        fn read(&self) -> R<crate::domain::State> { self.inner.read() }
        fn write(&self, s: crate::domain::Setting, v: crate::domain::Value) -> R<()> { self.inner.write(s, v) }
        fn input_format(&self) -> R<crate::domain::AudioFormat> { self.inner.input_format() }
        fn media(&self) -> R<Media> {
            if self.media_down {
                return Err(Unreachable::boxed("192.0.2.49", "timed out"));
            }
            self.inner.media()
        }
        fn set_media(&self, m: &Media) -> R<()> { self.inner.set_media(m) }
        fn play_url(&self, u: &str, t: &str) -> R<()> {
            if self.lag {
                return self.inner.play();
            }
            if self.rewrite {
                return self.inner.play_url(&u.replace("http://", "x-rincon-mp3radio://"), t);
            }
            self.inner.play_url(u, t)
        }
        fn play(&self) -> R<()> { self.inner.play() }
        fn stop(&self) -> R<()> { self.inner.stop() }
        fn transport(&self) -> R<String> { self.inner.transport() }
        fn now_playing(&self) -> R<NowPlaying> { self.inner.now_playing() }
        fn pause(&self) -> R<()> { self.inner.pause() }
        fn next(&self) -> R<()> { self.inner.next() }
        fn previous(&self) -> R<()> { self.inner.previous() }
        fn seek(&self, to: Duration) -> R<()> { self.inner.seek(to) }
        fn grouped_with(&self) -> R<Vec<String>> { self.inner.grouped_with() }
        fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> { self.inner.set_sleep_timer(after) }
        fn sleep_timer(&self) -> R<Option<Duration>> { self.inner.sleep_timer() }
        fn coordinator_of(&self, uuid: &str) -> R<String> { self.inner.coordinator_of(uuid) }
        fn join(&self, coordinator_uuid: &str) -> R<()> { self.inner.join(coordinator_uuid) }
        fn leave(&self) -> R<()> { self.inner.leave() }
    }

    #[test]
    fn losing_the_speaker_for_good_is_an_error_that_says_what_to_do() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        let gone = Wrap { inner: &sp, media_down: true, rewrite: false, lag: false };
        for i in 1..GIVE_UP_AFTER {
            assert_eq!(lp.poll(&gone, &host, at(t0, i as u64)).unwrap(), Step::Same);
        }
        let e = lp.poll(&gone, &host, at(t0, 9)).unwrap_err().to_string();
        assert!(e.contains("lost touch") && e.contains("same network") && e.contains("timed out"), "{e}");
    }

    #[test]
    fn a_speaker_that_refuses_a_track_does_not_make_us_skip_it() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        sp.cut_buttons(true);
        assert_eq!(lp.next(&sp, &host, at(t0, 1)).unwrap(), Step::Retrying { number: 2 });
        assert_eq!(lp.poll(&sp, &host, at(t0, 2)).unwrap(), Step::Same);
        assert_eq!(lp.poll(&sp, &host, at(t0, 3)).unwrap(), Step::Same);
        sp.cut_buttons(false);
        // track 2 is tried again, not track 3
        let step = lp.poll(&sp, &host, at(t0, 4)).unwrap();
        assert_eq!(step, Step::Started { number: 2, of: 3, name: "2.mp3".into() });
        assert_eq!(sp.media().unwrap().uri, url("2.mp3"));
    }

    #[test]
    fn a_speaker_that_keeps_refusing_ends_the_list_as_lost_touch_not_as_played() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        sp.cut_buttons(true);
        assert_eq!(lp.next(&sp, &host, at(t0, 1)).unwrap(), Step::Retrying { number: 2 });
        for i in 2..GIVE_UP_AFTER {
            assert_eq!(lp.poll(&sp, &host, at(t0, i as u64)).unwrap(), Step::Same);
        }
        let e = lp.poll(&sp, &host, at(t0, 9)).unwrap_err().to_string();
        assert!(e.contains("lost touch") && e.contains("same network") && e.contains("can't reach"), "{e}");
        assert!(!e.contains("Played"), "{e}");
    }

    #[test]
    fn a_speaker_that_answers_no_every_time_is_named_by_track_not_lost() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        sp.fail_buttons(true); // the speaker answers, and the answer is no
        assert_eq!(lp.next(&sp, &host, at(t0, 1)).unwrap(), Step::Retrying { number: 2 });
        for i in 2..GIVE_UP_AFTER {
            assert_eq!(lp.poll(&sp, &host, at(t0, i as u64)).unwrap(), Step::Same);
        }
        let e = lp.poll(&sp, &host, at(t0, 9)).unwrap_err().to_string();
        assert!(e.starts_with("Couldn't start track 2 (2.mp3)") && e.contains("Sonos app"), "{e}");
        assert!(!e.contains("lost touch") && !e.contains("Played"), "{e}");
    }

    #[test]
    fn during_a_retry_only_the_exact_address_we_tried_is_ours() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        lp.poll(&sp, &host, at(t0, 1)).unwrap(); // heard playing
        sp.cut_buttons(true);
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::Retrying { number: 2 });
        // the speaker already shows the track we tried: still ours
        assert_eq!(sp.media().unwrap().uri, url("2.mp3"));
        assert_eq!(lp.poll(&sp, &host, at(t0, 3)).unwrap(), Step::Same);
        // someone else's file on our own address is not
        sp.set_media(&Media { uri: url("someone-elses.mp3"), meta: String::new() }).unwrap();
        state(&sp, "PLAYING");
        let step = lp.poll(&sp, &host, at(t0, 4)).unwrap();
        assert_eq!(step, Step::Over { ending: Ending::TakenOver, played: 1 });
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn during_a_retry_the_speakers_rewritten_form_of_that_address_is_still_ours() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        lp.poll(&sp, &host, at(t0, 1)).unwrap();
        sp.cut_buttons(true);
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::Retrying { number: 2 });
        sp.set_media(&Media { uri: "x-rincon-mp3radio://192.0.2.9:5000/2.mp3".into(), meta: String::new() }).unwrap();
        assert_eq!(lp.poll(&sp, &host, at(t0, 3)).unwrap(), Step::Same);
        sp.cut_buttons(false);
        assert!(matches!(lp.poll(&sp, &host, at(t0, 4)).unwrap(), Step::Started { number: 2, .. }));
    }

    #[test]
    fn a_speaker_that_catches_up_on_the_second_poll_is_not_a_takeover() {
        let d = Dir::new("lag-catches-up");
        let sp = FakeSpeaker::new();
        let lagging = Wrap { inner: &sp, media_down: false, rewrite: false, lag: true };
        let host = FakeHost::default();
        let t0 = Instant::now();
        let (mut lp, _) = ListPlayer::start(&lagging, &host, tracks(&d, 2), t0).unwrap();
        // poll 1: still the old source, not adopted and not a takeover yet
        assert_eq!(lp.poll(&lagging, &host, at(t0, 1)).unwrap(), Step::Same);
        sp.set_media(&Media { uri: url("1.mp3"), meta: String::new() }).unwrap();
        state(&sp, "PLAYING");
        // poll 2: it shows our track
        assert_eq!(lp.poll(&lagging, &host, at(t0, 2)).unwrap(), Step::Same);
        state(&sp, "STOPPED");
        let step = lp.poll(&lagging, &host, at(t0, 3)).unwrap();
        assert!(matches!(step, Step::Started { number: 2, .. }), "{step:?}");
    }

    #[test]
    fn a_speaker_that_never_shows_our_address_is_a_takeover_after_three_polls() {
        let d = Dir::new("lag-never");
        let sp = FakeSpeaker::new();
        let before = sp.media().unwrap().uri; // the TV
        let lagging = Wrap { inner: &sp, media_down: false, rewrite: false, lag: true };
        let host = FakeHost::default();
        let t0 = Instant::now();
        let (mut lp, _) = ListPlayer::start(&lagging, &host, tracks(&d, 2), t0).unwrap();
        assert_eq!(sp.media().unwrap().uri, before);
        for i in 1..=LAG_POLLS {
            assert_eq!(lp.poll(&lagging, &host, at(t0, i as u64)).unwrap(), Step::Same);
        }
        let step = lp.poll(&lagging, &host, at(t0, 9)).unwrap();
        assert_eq!(step, Step::Over { ending: Ending::TakenOver, played: 1 });
        // the old source was never adopted: it was left alone and quit leaves it alone
        state(&sp, "PLAYING");
        lp.quit(&lagging).unwrap();
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn once_our_track_was_heard_a_foreign_address_is_a_takeover_at_once() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        lp.poll(&sp, &host, at(t0, 1)).unwrap();
        sp.set_media(&Media { uri: "x-sonos-spotify:abc".into(), meta: String::new() }).unwrap();
        assert!(lp.poll(&sp, &host, at(t0, 2)).unwrap().is_over());
    }

    #[test]
    fn the_retry_is_announced_once() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        sp.cut_buttons(true);
        let first = lp.next(&sp, &host, at(t0, 1)).unwrap();
        assert_eq!(first.say().unwrap(), "The speaker didn't start track 2, trying again...");
        assert_eq!(lp.poll(&sp, &host, at(t0, 2)).unwrap(), Step::Same);
    }

    #[test]
    fn addresses_match_whatever_way_the_name_is_encoded() {
        assert!(same_address("http://192.0.2.9:5000/t/Zo\u{eb} \u{2013} \u{e9}\u{e9}n.mp3", "x-rincon-mp3radio://192.0.2.9:5000/t/Zo%C3%AB%20%E2%80%93%20%C3%A9%C3%A9n.mp3"));
        assert!(same_address("http://h:1/Zo%c3%ab.mp3", "http://h:1/Zo%C3%AB.mp3"));
        assert!(!same_address("http://h:1/a.mp3", "http://h:1/b.mp3"));
        assert!(!same_address("http://h:1/a%2Fb.mp3", "http://h:1/a-b.mp3"));
    }

    #[test]
    fn a_track_with_an_accented_name_stays_ours_when_the_speaker_encodes_it() {
        let d = Dir::new("accent");
        let files = vec![d.file("Zo\u{eb} \u{2013} \u{e9}\u{e9}n.mp3"), d.file("2.mp3")];
        let sp = FakeSpeaker::new();
        let host = FakeHost::default();
        let t0 = Instant::now();
        let (mut lp, _) = ListPlayer::start(&sp, &host, files, t0).unwrap();
        sp.set_media(&Media { uri: "http://192.0.2.9:5000/Zo%c3%ab%20%e2%80%93%20%c3%a9%c3%a9n.mp3".into(), meta: String::new() }).unwrap();
        state(&sp, "PLAYING");
        assert_eq!(lp.poll(&sp, &host, at(t0, 1)).unwrap(), Step::Same);
        state(&sp, "STOPPED");
        assert!(matches!(lp.poll(&sp, &host, at(t0, 2)).unwrap(), Step::Started { number: 2, .. }));
    }

    #[test]
    fn quit_during_a_retry_counts_the_attempted_track_as_ours() {
        let (_d, sp, host, mut lp, t0) = setup(3);
        sp.cut_buttons(true);
        lp.next(&sp, &host, at(t0, 1)).unwrap();
        // the speaker shows the track we were handing it, and plays something
        assert_eq!(sp.media().unwrap().uri, url("2.mp3"));
        state(&sp, "PLAYING");
        lp.quit(&sp).unwrap();
        assert_eq!(sp.transport().unwrap(), "STOPPED");
    }

    #[test]
    fn quit_that_cannot_check_the_speaker_does_not_say_stopped() {
        let (_d, sp, _host, mut lp, _t0) = setup(2);
        let gone = Wrap { inner: &sp, media_down: true, rewrite: false, lag: false };
        let step = lp.quit(&gone).unwrap();
        assert_eq!(step, Step::Over { ending: Ending::QuitUnchecked, played: 1 });
        let said = step.say().unwrap();
        assert!(said.starts_with("Couldn't check the speaker, so it may still be playing. Check the Sonos app.") && !said.contains("Stopped"), "{said}");
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn previous_onto_a_missing_file_says_so_and_stays_put() {
        let (d, sp, host, mut lp, t0) = setup(3);
        lp.next(&sp, &host, at(t0, 1)).unwrap();
        lp.next(&sp, &host, at(t0, 2)).unwrap(); // on track 3
        std::fs::remove_file(d.0.join("2.mp3")).unwrap();
        sp.set_now(NowPlaying { position: Some(Duration::from_secs(1)), state: Play::Playing, ..Default::default() });
        let step = lp.previous(&sp, &host, at(t0, 3)).unwrap();
        assert_eq!(step, Step::Missing { number: 2, name: "2.mp3".into(), staying: 3 });
        assert!(step.say().unwrap().contains("isn't there any more"));
        assert_eq!(sp.media().unwrap().uri, url("3.mp3"));
        assert_eq!(lp.poll(&sp, &host, at(t0, 4)).unwrap(), Step::Same);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_not_followed_and_is_counted() {
        let d = Dir::new("linked");
        d.file("real/1.mp3");
        std::os::unix::fs::symlink(d.0.join("real"), d.0.join("alias")).unwrap();
        let found = load(&d.0, None).unwrap();
        assert_eq!(names(&found), ["1.mp3"]);
        assert_eq!(found.linked, 1);
        assert_eq!(found.left_out().unwrap(), "Left out: 1 linked folder not opened.");
    }

    #[test]
    fn a_speaker_that_refuses_the_first_track_is_an_error_at_once() {
        let d = Dir::new("first-refused");
        let sp = FakeSpeaker::new();
        sp.cut_buttons(true);
        let r = ListPlayer::start(&sp, &FakeHost::default(), tracks(&d, 2), Instant::now());
        let e = r.err().unwrap().to_string();
        assert!(e.contains("couldn't start playing") && e.contains("same network"), "{e}");
    }

    #[test]
    fn next_on_the_last_track_changes_nothing() {
        let (d, sp, host, mut lp, t0) = setup(3);
        std::fs::remove_file(d.0.join("3.mp3")).unwrap();
        assert!(matches!(lp.next(&sp, &host, at(t0, 1)).unwrap(), Step::Started { number: 2, .. }));
        // nothing playable after track 2: the speaker keeps playing it
        let step = lp.next(&sp, &host, at(t0, 2)).unwrap();
        assert_eq!(step, Step::LastTrack);
        assert_eq!(step.say().unwrap(), "This is the last track.");
        assert!(!step.is_over());
        assert_eq!(sp.media().unwrap().uri, url("2.mp3"));
        assert_eq!(sp.transport().unwrap(), "PLAYING");
        assert_eq!(lp.poll(&sp, &host, at(t0, 3)).unwrap(), Step::Same);
        // the track ending still finishes the list
        state(&sp, "STOPPED");
        assert_eq!(lp.poll(&sp, &host, at(t0, 4)).unwrap(), Step::Over { ending: Ending::Finished, played: 2 });
    }

    #[test]
    fn a_speaker_that_shows_a_slightly_different_address_is_still_ours() {
        let d = Dir::new("rewrite");
        let sp = FakeSpeaker::new();
        let wrapped = Wrap { inner: &sp, media_down: false, rewrite: true, lag: false };
        let host = FakeHost::default();
        let t0 = Instant::now();
        let (mut lp, _) = ListPlayer::start(&wrapped, &host, tracks(&d, 2), t0).unwrap();
        assert_eq!(sp.media().unwrap().uri, "x-rincon-mp3radio://192.0.2.9:5000/1.mp3");
        assert_eq!(lp.poll(&wrapped, &host, at(t0, 1)).unwrap(), Step::Same);
        state(&sp, "STOPPED");
        let step = lp.poll(&wrapped, &host, at(t0, 2)).unwrap();
        assert!(matches!(step, Step::Started { number: 2, .. }), "{step:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_inside_that_cannot_be_opened_is_skipped_and_counted() {
        use std::os::unix::fs::PermissionsExt;
        let d = Dir::new("locked");
        d.file("ok/1.mp3");
        d.file("locked/2.mp3");
        let locked = d.0.join("locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let found = load(&d.0, None);
        let readable_anyway = std::fs::read_dir(&locked).is_ok(); // running as the owner of everything
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        if readable_anyway {
            return;
        }
        let found = found.unwrap();
        assert_eq!(names(&found), ["1.mp3"]);
        assert_eq!(found.unreadable, 1);
        assert_eq!(found.left_out().unwrap(), "Left out: 1 folder that couldn't be opened.");
    }
}
