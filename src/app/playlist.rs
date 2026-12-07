//! Playing a folder or a playlist file, one track after another.
//!
//! The list lives on this computer. The speaker is handed one file at a time,
//! and we watch its transport state to know when to hand it the next. Nothing
//! blocks in here: the command line and the window call `poll` about once a
//! second and the buttons (`next`, `previous`, `quit`) whenever they are pressed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::play::play_file;
use super::ports::{MediaHost, Served, Speaker};
use crate::domain::tracklist::{is_audio, is_playlist, parse_m3u, shuffle, sort_paths, Listing, AUDIO_EXTENSIONS};
use crate::R;

/// Past this far into a track, "previous" starts the track again.
const RESTART_AFTER: Duration = Duration::from_secs(3);
/// A track the speaker hasn't started within this long is given up on.
const START_WITHIN: Duration = Duration::from_secs(20);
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
        let mut files = Vec::new();
        walk(path, &mut files)?;
        sort_paths(&mut files);
        Listing { tracks: files, ..Default::default() }
    } else if is_playlist(path) {
        let bytes = std::fs::read(path).map_err(|e| format!("couldn't read the playlist {}: {e}. Check the file is there and try again.", path.display()))?;
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        parse_m3u(&String::from_utf8_lossy(&bytes), &base, &|p| p.is_file())
    } else {
        return Err(format!("{} is not a folder or a playlist (.m3u or .m3u8). Give one of those, or use a single file with play.", path.display()).into());
    };
    if found.tracks.is_empty() {
        let kinds = AUDIO_EXTENSIONS.join(", ");
        let mut msg = if path.is_dir() {
            format!("No songs found in {} or the folders inside it. I looked for {kinds} files. Pick a folder that has some.", path.display())
        } else {
            format!("The playlist {} has no songs I can play. Check the paths in it are right: they start from the playlist's own folder, and I play {kinds} files from this computer.", path.display())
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

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> R<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("couldn't open the folder {}: {e}. Check it's there and you can read it.", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        // a link is followed once as a file, never as a folder: no loops
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&path, out)?;
        } else if is_audio(&path) && path.is_file() {
            out.push(path);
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
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to report.
    Same,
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
            Step::Started { number, of, name } => Some(format!("playing {number} of {of}: {name}")),
            Step::Over { ending, played } => {
                let n = format!("Played {played} {}.", if *played == 1 { "track" } else { "tracks" });
                Some(match ending {
                    Ending::Finished => n,
                    Ending::TakenOver => format!("Something else started playing on the speaker, so the list stopped. {n}"),
                    Ending::Quit => format!("Stopped. {n}"),
                })
            }
        }
    }
    pub fn is_over(&self) -> bool {
        matches!(self, Step::Over { .. })
    }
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
    failures: u32,
}

impl ListPlayer {
    /// Start the first track.
    pub fn start(sp: &dyn Speaker, host: &dyn MediaHost, tracks: Vec<PathBuf>, now: Instant) -> R<(ListPlayer, Step)> {
        let mut me = ListPlayer { tracks, index: 0, served: None, ours: vec![], started_at: now, heard: false, started: HashSet::new(), failures: 0 };
        let step = me.begin(sp, host, 0, now)?;
        Ok((me, step))
    }

    /// Play track `from` (counting from 0), or the next one that works.
    fn begin(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, from: usize, now: Instant) -> R<Step> {
        let mut i = from;
        while i < self.tracks.len() {
            match play_file(sp, host, &self.tracks[i]) {
                Ok(served) => {
                    let mut ours = vec![served.url().to_string()];
                    ours.extend(sp.media().ok().map(|m| m.uri));
                    (self.ours, self.served) = (ours, Some(served));
                    (self.index, self.started_at, self.heard, self.failures) = (i, now, false, 0);
                    self.started.insert(i);
                    let name = self.tracks[i].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    return Ok(Step::Started { number: i + 1, of: self.tracks.len(), name });
                }
                // the first track failing is the person's problem; later ones are skipped
                Err(e) if self.started.is_empty() && i + 1 >= self.tracks.len() => return Err(e),
                Err(_) => i += 1,
            }
        }
        self.served = None;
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
                    return Err(format!("lost touch with the speaker after {} {} ({e}). Check it's on and on the same network, then play the list again.", self.started.len(), if self.started.len() == 1 { "track" } else { "tracks" }).into());
                }
                return Ok(Step::Same);
            }
        };
        self.failures = 0;
        if !self.ours.contains(&uri) {
            return Ok(self.over(Ending::TakenOver));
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

    /// Like `begin` but an empty run of tracks that never played is an error.
    fn begin_checked(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, from: usize, now: Instant) -> R<Step> {
        let step = self.begin(sp, host, from, now)?;
        if matches!(step, Step::Over { played: 0, .. }) {
            return Err("none of the tracks could be played. Check the files are still there, then try again.".into());
        }
        Ok(step)
    }

    pub fn next(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        self.advance(sp, host, now)
    }

    /// Back one track, or the start of this one when it is more than 3 seconds in.
    pub fn previous(&mut self, sp: &dyn Speaker, host: &dyn MediaHost, now: Instant) -> R<Step> {
        let far_in = sp.now_playing().ok().and_then(|n| n.position).is_some_and(|p| p > RESTART_AFTER);
        let to = if far_in { self.index } else { self.index.saturating_sub(1) };
        self.begin_checked(sp, host, to, now)
    }

    /// Stop the list. The speaker is stopped only while it is still ours: if
    /// someone picked something else, it is left alone.
    pub fn quit(&mut self, sp: &dyn Speaker) -> R<Step> {
        let still_ours = sp.media().map(|m| self.ours.contains(&m.uri)).unwrap_or(false);
        let stopped = if still_ours { sp.stop() } else { Ok(()) };
        let step = self.over(Ending::Quit);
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
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::Over { ending: Ending::Finished, played: 2 });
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
        assert_eq!(lp.next(&sp, &host, at(t0, 2)).unwrap(), Step::Over { ending: Ending::Finished, played: 2 });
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

    #[test]
    fn losing_the_speaker_for_good_is_an_error_that_says_what_to_do() {
        let (_d, sp, host, mut lp, t0) = setup(2);
        // a speaker that stops answering
        struct Gone<'a>(&'a FakeSpeaker);
        impl Speaker for Gone<'_> {
            fn player(&self) -> &crate::domain::Player { self.0.player() }
            fn read(&self) -> R<crate::domain::State> { self.0.read() }
            fn write(&self, s: crate::domain::Setting, v: crate::domain::Value) -> R<()> { self.0.write(s, v) }
            fn input_format(&self) -> R<crate::domain::AudioFormat> { self.0.input_format() }
            fn media(&self) -> R<Media> { Err("can't reach 192.0.2.49: timed out".into()) }
            fn set_media(&self, m: &Media) -> R<()> { self.0.set_media(m) }
            fn play_url(&self, u: &str, t: &str) -> R<()> { self.0.play_url(u, t) }
            fn play(&self) -> R<()> { self.0.play() }
            fn stop(&self) -> R<()> { self.0.stop() }
            fn transport(&self) -> R<String> { self.0.transport() }
            fn now_playing(&self) -> R<NowPlaying> { self.0.now_playing() }
            fn pause(&self) -> R<()> { self.0.pause() }
            fn next(&self) -> R<()> { self.0.next() }
            fn previous(&self) -> R<()> { self.0.previous() }
            fn seek(&self, to: Duration) -> R<()> { self.0.seek(to) }
            fn grouped_with(&self) -> R<Vec<String>> { self.0.grouped_with() }
        }
        let gone = Gone(&sp);
        for i in 1..GIVE_UP_AFTER {
            assert_eq!(lp.poll(&gone, &host, at(t0, i as u64)).unwrap(), Step::Same);
        }
        let e = lp.poll(&gone, &host, at(t0, 9)).unwrap_err().to_string();
        assert!(e.contains("lost touch") && e.contains("same network") && e.contains("timed out"), "{e}");
    }

}
