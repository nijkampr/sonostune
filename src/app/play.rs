//! Playing a file from this computer on the speaker.

use std::path::Path;

use super::ports::{MediaHost, Served, Speaker};
use crate::R;

/// Serve `file` and start it on the speaker. Playback lasts as long as the
/// returned handle lives.
pub fn play_file(sp: &dyn Speaker, host: &dyn MediaHost, file: &Path) -> R<Box<dyn Served>> {
    if !file.is_file() {
        return Err(format!("can't find the file {}", file.display()).into());
    }
    let served = host.serve_file(file, &sp.player().address)?;
    let title = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
    sp.play_url(served.url(), &title)?;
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
