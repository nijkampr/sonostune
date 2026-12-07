//! Playing a file from this computer on the speaker.

use std::path::Path;

use super::ports::{MediaHost, Served, Speaker};
use crate::R;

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

    #[test]
    fn a_missing_file_is_named() {
        let Err(e) = play_file(&FakeSpeaker::new(), &FakeHost::default(), Path::new("/nope/song.flac")) else { panic!("a missing file must fail") };
        assert!(e.to_string().contains("/nope/song.flac"));
    }
}
