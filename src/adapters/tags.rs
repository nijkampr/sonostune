//! Reading a song's title, artist, album and length from the file itself
//! (ID3, Vorbis comments, MP4 and RIFF tags, through symphonia). Only the
//! start of the file is read; nothing is decoded. Without the `tags` feature
//! no audio library is built in, and every song is shown by its file name.

use std::path::Path;
#[cfg(feature = "tags")]
use std::time::Duration;

#[cfg(feature = "tags")]
use symphonia::core::formats::probe::Hint;
#[cfg(feature = "tags")]
use symphonia::core::formats::{FormatOptions, TrackType};
#[cfg(feature = "tags")]
use symphonia::core::io::MediaSourceStream;
#[cfg(feature = "tags")]
use symphonia::core::meta::{MetadataOptions, StandardTag};

use crate::app::ports::Tags;
use crate::domain::tracklist::TrackInfo;

/// The `Tags` the app uses.
pub struct FileTags;

impl Tags for FileTags {
    fn read(&self, file: &Path) -> TrackInfo {
        read_tags(file)
    }
}

/// What the file says about itself. A file we can't open, or that has no
/// tags, comes back with just its name as the title.
pub fn read_tags(path: &Path) -> TrackInfo {
    #[cfg(feature = "tags")]
    if let Some(info) = probe(path) {
        return info;
    }
    TrackInfo::from_file_name(path)
}

#[cfg(feature = "tags")]
fn probe(path: &Path) -> Option<TrackInfo> {
    let file = std::fs::File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).ok()?;
    let (mut title, mut artist, mut album_artist, mut album) = (None, None, None, None);
    if let Some(rev) = format.metadata().skip_to_latest() {
        for tag in &rev.media.tags {
            match &tag.std {
                Some(StandardTag::TrackTitle(v)) => title = title.or_else(|| Some(v.to_string())),
                Some(StandardTag::Artist(v)) => artist = artist.or_else(|| Some(v.to_string())),
                Some(StandardTag::AlbumArtist(v)) => album_artist = album_artist.or_else(|| Some(v.to_string())),
                Some(StandardTag::Album(v)) => album = album.or_else(|| Some(v.to_string())),
                _ => {}
            }
        }
    }
    let length = format.default_track(TrackType::Audio).and_then(|t| {
        let by_time = t.duration.zip(t.time_base).and_then(|(d, base)| base.calc_duration(d)).map(|t| t.as_secs_f64());
        let rate = t.codec_params.as_ref().and_then(|p| p.audio()).and_then(|a| a.sample_rate);
        let by_frames = t.num_frames.zip(rate).map(|(n, r)| n as f64 / f64::from(r.max(1)));
        by_time.or(by_frames)
    });
    let duration = length.filter(|s| s.is_finite() && *s > 0.0 && *s < 1e7).map(Duration::from_secs_f64);
    Some(TrackInfo::with_tags(path, title.as_deref(), artist.or(album_artist).as_deref(), album.as_deref(), duration))
}

#[cfg(all(test, not(feature = "tags")))]
mod plain_tests {
    use super::*;

    #[test]
    fn without_the_tags_feature_a_song_is_shown_by_its_file_name() {
        assert_eq!(read_tags(Path::new("/m/07_Some_Song.mp3")).title, "07 Some Song");
    }
}

#[cfg(all(test, feature = "tags"))]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut c = id.to_vec();
        c.extend((body.len() as u32).to_le_bytes());
        c.extend(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    }

    /// One second of silence as a WAV file (symphonia doesn't hand out WAV tags, so none are written).
    fn wav() -> Vec<u8> {
        let mut fmt = Vec::new();
        fmt.extend(1u16.to_le_bytes()); // PCM
        fmt.extend(1u16.to_le_bytes()); // mono
        fmt.extend(8000u32.to_le_bytes());
        fmt.extend(16000u32.to_le_bytes());
        fmt.extend(2u16.to_le_bytes());
        fmt.extend(16u16.to_le_bytes());
        let mut body = b"WAVE".to_vec();
        body.extend(chunk(b"fmt ", &fmt));
        body.extend(chunk(b"data", &vec![0u8; 16000]));
        chunk(b"RIFF", &body)
    }

    /// An MP3 file of silent frames with an ID3 tag in front.
    fn mp3(tags: &[(&str, &str)]) -> Vec<u8> {
        let mut frames = Vec::new();
        for (id, text) in tags {
            let mut body = vec![0u8]; // ISO-8859-1
            body.extend(text.as_bytes());
            frames.extend(id.as_bytes());
            frames.extend((body.len() as u32).to_be_bytes());
            frames.extend([0, 0]);
            frames.extend(body);
        }
        let mut out = Vec::new();
        if !tags.is_empty() {
            let n = frames.len() as u32;
            out.extend(b"ID3\x03\x00\x00");
            out.extend([(n >> 21 & 0x7f) as u8, (n >> 14 & 0x7f) as u8, (n >> 7 & 0x7f) as u8, (n & 0x7f) as u8]);
            out.extend(frames);
        }
        for _ in 0..12 {
            // MPEG 1 layer III, 128 kbit/s, 44.1 kHz: 417 bytes a frame
            out.extend([0xFF, 0xFB, 0x90, 0x00]);
            out.extend(vec![0u8; 413]);
        }
        out
    }

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            let d = std::env::temp_dir().join(format!("sonostune-tags-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
        fn file(&self, name: &str, bytes: &[u8]) -> std::path::PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn tags_and_length_come_from_the_file() {
        let d = Scratch::new("read");
        let p = d.file("track.mp3", &mp3(&[("TIT2", "Tom & Jerry"), ("TPE1", "The Band"), ("TALB", "Live")]));
        let i = read_tags(&p);
        assert_eq!((i.title.as_str(), i.artist.as_str(), i.album.as_str()), ("Tom & Jerry", "The Band", "Live"));
    }

    #[test]
    fn the_album_artist_stands_in_for_a_missing_artist() {
        let d = Scratch::new("albumartist");
        let i = read_tags(&d.file("t.mp3", &mp3(&[("TIT2", "Song"), ("TPE2", "Various")])));
        assert_eq!((i.title.as_str(), i.artist.as_str()), ("Song", "Various"));
    }

    #[test]
    fn a_file_with_no_tags_is_named_by_its_file_name_but_keeps_its_length() {
        let d = Scratch::new("untagged");
        let i = read_tags(&d.file("07_No_Tags.wav", &wav()));
        assert_eq!((i.title.as_str(), i.artist.as_str(), i.album.as_str()), ("07 No Tags", "", ""));
        let secs = i.duration.expect("a length").as_secs_f64();
        assert!((secs - 1.0).abs() < 0.01, "{secs}");
    }

    #[test]
    fn a_title_missing_from_the_tags_falls_back_to_the_file_name() {
        let d = Scratch::new("notitle");
        let i = read_tags(&d.file("fallback.mp3", &mp3(&[("TPE1", "The Band"), ("TIT2", "")])));
        assert_eq!((i.title.as_str(), i.artist.as_str()), ("fallback", "The Band"));
    }

    #[test]
    fn garbage_a_missing_file_and_an_unknown_type_fall_back_to_the_file_name() {
        let d = Scratch::new("garbage");
        assert_eq!(read_tags(&d.file("broken.mp3", b"this is not music at all, not even close")), TrackInfo::from_file_name(Path::new("broken.mp3")));
        assert_eq!(read_tags(&d.file("empty.flac", b"")).title, "empty");
        assert_eq!(read_tags(&d.file("weird.xyz", &mp3(&[("TIT2", "Hidden")]))).title, "Hidden", "the type is a hint, the content decides");
        assert_eq!(read_tags(&d.0.join("gone.ogg")), TrackInfo::from_file_name(Path::new("gone.ogg")));
        assert_eq!(read_tags(&d.0).title, d.0.file_name().unwrap().to_string_lossy());
    }
}
