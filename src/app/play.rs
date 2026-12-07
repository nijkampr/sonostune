//! Playing a file from this computer on the speaker.

use std::path::Path;
use std::time::{Duration, Instant};

use super::ports::{MediaHost, Served, Speaker};
use crate::R;

/// What to say when the speaker doesn't fetch the file we serve: most often a firewall on this computer.
pub const FIREWALL_HINT: &str = "The speaker hasn't asked for the file. A firewall on this computer may be blocking it. On a Mac, allow sonostune in System Settings > Network > Firewall. On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall. Then try again.";

/// How long to wait for the speaker's first request before we say something.
pub const FETCH_WAIT: Duration = Duration::from_secs(6);

/// Wait up to `wait` for the speaker to ask for what we serve. None once it has; the firewall hint when it hasn't.
pub fn firewall_hint(served: &dyn Served, wait: Duration) -> Option<&'static str> {
    let end = Instant::now() + wait;
    while served.first_fetch_ms() == 0 {
        if Instant::now() >= end {
            return Some(FIREWALL_HINT);
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    None
}

/// Serve `file` and start it on the speaker. Playback lasts as long as the
/// returned handle lives.
pub fn play_file(sp: &dyn Speaker, host: &dyn MediaHost, file: &Path) -> R<Box<dyn Served>> {
    play_file_keeping_url(sp, host, file).map_err(|(_, e)| e)
}

/// The address the speaker was given (if anything reached it) and why it said no.
pub type Refused = (Option<String>, Box<dyn std::error::Error + Send + Sync>);

/// Like `play_file`, but when the speaker refuses it also says which address
/// it was given (the speaker may already show it), so a caller can tell our
/// own attempt from someone else's music. The address is `None` when nothing
/// reached the speaker.
pub fn play_file_keeping_url(sp: &dyn Speaker, host: &dyn MediaHost, file: &Path) -> Result<Box<dyn Served>, Refused> {
    if !file.is_file() {
        return Err((None, format!("can't find the file {}. Check the spelling, or drag the file into the terminal window to paste its full path.", file.display()).into()));
    }
    let served = host.serve_file(file, &sp.player().address).map_err(|e| (None, e))?;
    let title = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    sp.play_url(served.url(), &title).map_err(|e| (Some(served.url().to_string()), e))?;
    Ok(served)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeSpeaker};

    #[test]
    fn a_file_is_served_then_played() {
        let sp = FakeSpeaker::new();
        let f = std::env::temp_dir().join(format!("sonostune-play-{}.flac", std::process::id()));
        std::fs::write(&f, b"fLaC").unwrap();
        let served = play_file(&sp, &FakeHost::default(), &f).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(sp.media().unwrap().uri, served.url());
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    struct Fetched(u64);
    impl Served for Fetched {
        fn url(&self) -> &str {
            "http://192.0.2.1:5000/x"
        }
        fn first_fetch_ms(&self) -> u64 {
            self.0
        }
    }

    #[test]
    fn a_speaker_that_never_asks_gets_the_firewall_hint() {
        let t = Instant::now();
        let hint = firewall_hint(&Fetched(0), Duration::from_millis(150)).expect("a hint");
        assert!(t.elapsed() >= Duration::from_millis(150) && t.elapsed() < Duration::from_secs(2));
        assert!(hint.contains("firewall") && hint.contains("Windows") && hint.contains("Mac") && hint.contains("Linux") && hint.contains("try again"), "{hint}");
    }

    #[test]
    fn a_speaker_that_asked_is_not_waited_on() {
        let t = Instant::now();
        assert_eq!(firewall_hint(&Fetched(300), Duration::from_secs(5)), None);
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn a_missing_file_is_named() {
        let Err(e) = play_file(&FakeSpeaker::new(), &FakeHost::default(), Path::new("/nope/song.flac")) else { panic!("a missing file must fail") };
        assert!(e.to_string().contains("/nope/song.flac"));
    }
}
