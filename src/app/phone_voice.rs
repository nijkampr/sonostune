//! The phone's own text to speech (Android's `TextToSpeech`), behind the `Voice` port (`adapters::voice::PhoneSpeech`).
//! Java holds what Android owns: the engine, the sound file it writes and the phone's wake and Wi-Fi locks. This file
//! says what Rust asks of it and what the answers mean. On a computer nothing is installed and none of this is asked.

use std::path::Path;
use std::sync::{Arc, OnceLock};

/// How a message that is being turned into a sound file is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The engine is still starting or still speaking into the file.
    Working,
    /// The file is written.
    Ready,
    /// The voice has no data for the language, or the data is not installed yet.
    NoVoiceData,
    /// The voice does not speak the language at all.
    NoLanguage,
    /// The engine stopped, refused, or died.
    Failed,
}

impl Progress {
    /// The numbers `Speech.java` gives: 0 working, 1 ready, 2 no voice data, 4 no such language, anything else failed.
    pub fn from_code(code: i32) -> Progress {
        match code {
            0 => Progress::Working,
            1 => Progress::Ready,
            2 => Progress::NoVoiceData,
            4 => Progress::NoLanguage,
            _ => Progress::Failed,
        }
    }
}

/// What the phone does for a spoken message.
pub trait PhoneVoice: Send + Sync {
    /// Is a text to speech engine installed? Cheap: the window asks while it draws.
    fn engine(&self) -> bool;
    /// Start turning `text` into a sound file at `file`, in `language` (a tag such as `nl`; no other language
    /// is tried, see [`Progress`] for what comes back then). False: it could not even start. The answer comes through [`PhoneVoice::progress`].
    fn begin(&self, text: &str, language: &str, file: &Path) -> bool;
    /// How the message started by the last `begin` is going.
    fn progress(&self) -> Progress;
    /// Cut it off and let go of the engine. Safe when nothing runs.
    fn cancel(&self);
    /// Keep the phone's processor and Wi-Fi awake (true) or let them go (false), so the speaker can still fetch the file and
    /// the music is put back with the screen off. Java lets go by itself after a few minutes, whatever happens here.
    fn awake(&self, on: bool);
}

static PHONE: OnceLock<Arc<dyn PhoneVoice>> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn PhoneVoice>) {
    let _ = PHONE.set(phone);
}

/// The phone's voice, when this runs on a phone.
pub fn phone() -> Option<&'static Arc<dyn PhoneVoice>> {
    PHONE.get()
}

/// Holds the phone awake while it lives, and lets go on every way out (drop runs when the job ends, fails or panics).
pub struct Awake<'a>(&'a dyn PhoneVoice);

impl<'a> Awake<'a> {
    pub fn hold(phone: &'a dyn PhoneVoice) -> Awake<'a> {
        phone.awake(true);
        Awake(phone)
    }
}

impl Drop for Awake<'_> {
    fn drop(&mut self) {
        self.0.awake(false);
    }
}

/// Does `file` look like a sound the speaker plays: a RIFF WAVE file with some sound after its header?
/// (Android's engines write 16 bit PCM in a WAVE file; the speaker takes that as `audio/wav`.)
pub fn is_wave(file: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(file) else { return false };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = [0u8; 12];
    size > 44 && f.read_exact(&mut head).is_ok() && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE"
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// A phone that says what the test tells it to.
    pub struct FakePhoneVoice {
        pub engine: bool,
        pub starts: bool,
        /// The answers of `progress`, in order; the last one repeats.
        pub script: Mutex<Vec<Progress>>,
        /// What `begin` writes to the file (nothing when None), once the script reaches `Ready`.
        pub writes: Option<Vec<u8>>,
        pub begun: Mutex<Vec<(String, String)>>,
        pub file: Mutex<Option<std::path::PathBuf>>,
        pub cancelled: Mutex<usize>,
        /// true each time the phone is told to hold awake, false when let go.
        pub awake_calls: Mutex<Vec<bool>>,
    }

    /// A 44 byte header and some sound.
    pub fn some_wave() -> Vec<u8> {
        let mut v = b"RIFF\x40\x00\x00\x00WAVEfmt ".to_vec();
        v.resize(80, 1);
        v
    }

    impl FakePhoneVoice {
        pub fn new(script: &[Progress]) -> FakePhoneVoice {
            FakePhoneVoice { engine: true, starts: true, script: Mutex::new(script.to_vec()), writes: Some(some_wave()), begun: Mutex::new(Vec::new()), file: Mutex::new(None), cancelled: Mutex::new(0), awake_calls: Mutex::new(Vec::new()) }
        }
    }

    impl PhoneVoice for FakePhoneVoice {
        fn engine(&self) -> bool {
            self.engine
        }
        fn begin(&self, text: &str, language: &str, file: &Path) -> bool {
            self.begun.lock().unwrap().push((text.to_string(), language.to_string()));
            *self.file.lock().unwrap() = Some(file.to_path_buf());
            if let Some(bytes) = &self.writes {
                let _ = std::fs::write(file, bytes);
            }
            self.starts
        }
        fn progress(&self) -> Progress {
            let mut s = self.script.lock().unwrap();
            if s.len() > 1 {
                s.remove(0)
            } else {
                s.first().copied().unwrap_or(Progress::Failed)
            }
        }
        fn cancel(&self) {
            *self.cancelled.lock().unwrap() += 1;
        }
        fn awake(&self, on: bool) {
            self.awake_calls.lock().unwrap().push(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;

    #[test]
    fn the_numbers_of_the_java_side_mean_what_they_say() {
        let all: Vec<_> = (0..6).map(Progress::from_code).collect();
        assert_eq!(all, [Progress::Working, Progress::Ready, Progress::NoVoiceData, Progress::Failed, Progress::NoLanguage, Progress::Failed]);
        assert_eq!(Progress::from_code(-1), Progress::Failed, "a number nobody knows is a failure");
    }

    #[test]
    fn the_phone_is_held_awake_until_the_guard_goes_whatever_the_way_out() {
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        {
            let _awake = Awake::hold(&phone);
            assert_eq!(*phone.awake_calls.lock().unwrap(), [true]);
        }
        assert_eq!(*phone.awake_calls.lock().unwrap(), [true, false]);
        // a panic lets go too
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _awake = Awake::hold(&phone);
            panic!("a bug");
        }));
        assert!(r.is_err());
        assert_eq!(*phone.awake_calls.lock().unwrap(), [true, false]);
    }

    #[test]
    fn only_a_wave_file_with_sound_in_it_counts() {
        let dir = std::env::temp_dir().join(format!("sonostune-wave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert!(is_wave(&write("good.wav", &some_wave())));
        assert!(!is_wave(&write("empty.wav", b"")));
        assert!(!is_wave(&write("header-only.wav", &some_wave()[..44])), "a header and no sound");
        let mut mp3 = some_wave();
        mp3[0..4].copy_from_slice(b"ID3\x04");
        assert!(!is_wave(&write("not-riff.wav", &mp3)));
        let mut aiff = some_wave();
        aiff[8..12].copy_from_slice(b"AIFF");
        assert!(!is_wave(&write("not-wave.wav", &aiff)));
        assert!(!is_wave(&dir.join("missing.wav")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
