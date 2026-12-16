//! The voice of this computer, to turn a message into a sound file: the Mac's `say`, Windows' own speech (through
//! PowerShell) and, on Linux, espeak-ng, espeak or flite. The text goes to the program in a file and never inside
//! a command line or a script, so nothing a person types can run as a command.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::app::phone_voice::{is_wave, PhoneVoice, Progress};
use crate::app::ports::Voice;
use crate::i18n::msg;
use crate::R;

/// The computers we know a voice for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
    Other,
}

impl Os {
    pub fn here() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            Os::Other
        }
    }
}

/// One way to make a sound file: a program, its arguments, and the file it writes.
#[derive(Debug, PartialEq, Eq)]
pub struct Way {
    pub program: &'static str,
    pub args: Vec<OsString>,
    pub env: Vec<(&'static str, OsString)>,
    pub out: PathBuf,
}

/// What Windows runs. The text and the file come in through the environment, so the script never changes.
const WINDOWS_SCRIPT: &str = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; try { $s.SetOutputToWaveFile($env:SONOSTUNE_VOICE_OUT); $s.Speak([System.IO.File]::ReadAllText($env:SONOSTUNE_VOICE_TEXT)) } finally { $s.Dispose() }";

/// The programs to try on `os`, best first, for the text in `text` and a file made in `folder`.
pub fn ways(os: Os, text: &Path, folder: &Path) -> Vec<Way> {
    let (wav, aiff) = (folder.join("speech.wav"), folder.join("speech.aiff"));
    let args = |a: &[&OsString]| a.iter().map(|s| (*s).clone()).collect::<Vec<OsString>>();
    let (t, w, a) = (text.as_os_str().to_owned(), wav.as_os_str().to_owned(), aiff.as_os_str().to_owned());
    let flag = |s: &str| OsString::from(s);
    match os {
        Os::Mac => vec![Way { program: "say", args: args(&[&flag("-o"), &a, &flag("-f"), &t]), env: Vec::new(), out: aiff }],
        Os::Windows => vec![Way {
            program: "powershell",
            args: ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT].iter().map(OsString::from).collect(),
            env: vec![("SONOSTUNE_VOICE_OUT", w), ("SONOSTUNE_VOICE_TEXT", t)],
            out: wav,
        }],
        Os::Linux => vec![
            Way { program: "espeak-ng", args: args(&[&flag("-f"), &t, &flag("-w"), &w]), env: Vec::new(), out: wav.clone() },
            Way { program: "espeak", args: args(&[&flag("-f"), &t, &flag("-w"), &w]), env: Vec::new(), out: wav.clone() },
            Way { program: "flite", args: args(&[&flag("-f"), &t, &flag("-o"), &w]), env: Vec::new(), out: wav },
        ],
        Os::Other => Vec::new(),
    }
}

/// How trying the ways went.
#[derive(Debug, PartialEq, Eq)]
pub enum Tried {
    Made(PathBuf),
    /// A program started and failed, wrote nothing, or took too long.
    Failed,
    /// Ctrl-C came while it worked.
    Stopped,
    /// No program started: there is no voice here.
    Missing,
}

/// The longest a voice program may work on a message.
pub const LONGEST_VOICE: Duration = Duration::from_secs(30);

/// Run the ways in order until one makes a file. A program that works longer than `longest` is ended.
pub fn try_ways(ways: &[Way], longest: Duration, stop: &AtomicBool) -> Tried {
    let mut started = false;
    for w in ways {
        let _ = std::fs::remove_file(&w.out);
        let Ok(mut child) = Command::new(w.program).args(&w.args).envs(w.env.iter().map(|(k, v)| (*k, v))).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
        started = true;
        let end = Instant::now() + longest;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if stop.load(Ordering::SeqCst) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Tried::Stopped;
                }
                Ok(None) if Instant::now() >= end => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break None,
            }
        };
        if status.is_some_and(|s| s.success()) && std::fs::metadata(&w.out).is_ok_and(|m| m.len() > 0) {
            return Tried::Made(w.out.clone());
        }
    }
    if started {
        Tried::Failed
    } else {
        Tried::Missing
    }
}

/// What to say when a computer has no voice, for `os`. The commands are passed in, never part of the words.
pub fn missing_text(os: Os) -> String {
    let play = "sonostune announce message.mp3";
    match os {
        Os::Mac => msg!("voice-missing-mac", command = play),
        Os::Windows => msg!("voice-missing-windows", command = play),
        Os::Linux => msg!("voice-missing-linux", command = "sudo apt install espeak-ng", play = play),
        Os::Other => msg!("voice-missing-other", command = play),
    }
}

/// The voice this computer has.
pub struct SystemVoice;

impl Voice for SystemVoice {
    fn speak(&self, text: &str, folder: &Path, stop: &AtomicBool) -> R<PathBuf> {
        let file = folder.join("text.txt");
        std::fs::write(&file, text)?;
        let os = Os::here();
        match try_ways(&ways(os, &file, folder), LONGEST_VOICE, stop) {
            Tried::Made(out) => Ok(out),
            Tried::Stopped => Err(msg!("voice-stopped").into()),
            Tried::Failed => Err(msg!("cli-say-failed", command = "sonostune announce message.mp3").into()),
            Tried::Missing => Err(missing_text(os).into()),
        }
    }
}

/// The phone's voice: Android's text to speech writes the message into a sound file in `folder`. The phone is asked for
/// the language of the app first, then its own and its engine's default (Java does that part).
pub struct PhoneSpeech<'a> {
    pub phone: &'a dyn PhoneVoice,
    /// The app's language, a tag such as `nl`.
    pub language: String,
    /// The longest the engine may take. Starting an engine for the first time can take a few seconds.
    pub longest: Duration,
}

impl<'a> PhoneSpeech<'a> {
    pub fn new(phone: &'a dyn PhoneVoice) -> PhoneSpeech<'a> {
        PhoneSpeech { phone, language: crate::i18n::current(), longest: LONGEST_VOICE }
    }
}

impl Voice for PhoneSpeech<'_> {
    fn speak(&self, text: &str, folder: &Path, stop: &AtomicBool) -> R<PathBuf> {
        if !self.phone.engine() {
            return Err(msg!("voice-phone-missing").into());
        }
        let out = folder.join("speech.wav");
        let _ = std::fs::remove_file(&out);
        // whatever way this ends, a half written file is not left behind (the folder goes too, but not at once)
        let cut = |why: Box<dyn std::error::Error + Send + Sync>| {
            self.phone.cancel();
            let _ = std::fs::remove_file(&out);
            why
        };
        if !self.phone.begin(text, &self.language, &out) {
            return Err(cut(msg!("voice-phone-failed").into()));
        }
        let end = Instant::now() + self.longest;
        loop {
            if stop.load(Ordering::SeqCst) {
                return Err(cut(msg!("voice-stopped").into()));
            }
            match self.phone.progress() {
                Progress::Ready => {
                    // let go of the engine, which has done its work
                    self.phone.cancel();
                    return if is_wave(&out) {
                        Ok(out)
                    } else {
                        let _ = std::fs::remove_file(&out);
                        Err(msg!("voice-phone-failed").into())
                    };
                }
                Progress::NoVoiceData => return Err(cut(msg!("voice-phone-no-data", language = crate::i18n::name_of(&self.language)).into())),
                Progress::NoLanguage => return Err(cut(msg!("voice-phone-no-language", language = crate::i18n::name_of(&self.language)).into())),
                Progress::Failed => return Err(cut(msg!("voice-phone-failed").into())),
                Progress::Working if Instant::now() >= end => return Err(cut(msg!("voice-phone-failed").into())),
                Progress::Working => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::phone_voice::fake::FakePhoneVoice;

    fn text() -> PathBuf {
        PathBuf::from("/tmp/x/text.txt")
    }

    #[test]
    fn the_mac_says_the_text_from_a_file_into_an_aiff_file() {
        let w = ways(Os::Mac, &text(), Path::new("/tmp/x"));
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].program, "say");
        // joined the way the computer joins paths, so the test holds on every OS
        let aiff = Path::new("/tmp/x").join("speech.aiff");
        assert_eq!(w[0].args, [OsString::from("-o"), aiff.into_os_string(), OsString::from("-f"), text().into_os_string()]);
        assert_eq!(w[0].out, Path::new("/tmp/x").join("speech.aiff"));
    }

    #[test]
    fn windows_gets_the_text_and_the_file_through_the_environment_not_the_script() {
        let w = ways(Os::Windows, &text(), Path::new("C:\\temp\\x"));
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].program, "powershell");
        let script = w[0].args.last().unwrap().to_string_lossy().to_string();
        assert!(script.contains("SetOutputToWaveFile($env:SONOSTUNE_VOICE_OUT)") && script.contains("ReadAllText($env:SONOSTUNE_VOICE_TEXT)"), "{script}");
        assert!(!script.contains("C:") && !script.contains("text.txt"), "no path or text is part of the script: {script}");
        assert!(w[0].env.iter().any(|(k, v)| *k == "SONOSTUNE_VOICE_TEXT" && *v == text().as_os_str()));
        assert!(w[0].env.iter().any(|(k, v)| *k == "SONOSTUNE_VOICE_OUT" && v.to_string_lossy().ends_with("speech.wav")));
    }

    #[test]
    fn linux_tries_espeak_ng_then_espeak_then_flite_and_reads_the_text_from_a_file() {
        let w = ways(Os::Linux, &text(), Path::new("/tmp/x"));
        assert_eq!(w.iter().map(|w| w.program).collect::<Vec<_>>(), ["espeak-ng", "espeak", "flite"]);
        for way in &w {
            assert!(way.args.contains(&OsString::from("/tmp/x/text.txt")) && way.args.contains(&OsString::from("-f")), "{way:?}");
            assert_eq!(way.out, PathBuf::from("/tmp/x/speech.wav"));
        }
    }

    #[test]
    fn an_unknown_computer_has_no_way() {
        assert!(ways(Os::Other, &text(), Path::new("/tmp/x")).is_empty());
        assert_eq!(try_ways(&[], LONGEST_VOICE, &AtomicBool::new(false)), Tried::Missing);
    }

    #[test]
    fn a_program_that_is_not_there_is_a_missing_voice() {
        let way = Way { program: "sonostune-no-such-voice", args: Vec::new(), env: Vec::new(), out: std::env::temp_dir().join("sonostune-voice-none.wav") };
        assert_eq!(try_ways(&[way], LONGEST_VOICE, &AtomicBool::new(false)), Tried::Missing);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_fails_or_writes_nothing_is_a_failed_voice_and_the_next_one_is_tried() {
        let out = std::env::temp_dir().join(format!("sonostune-voice-{}.wav", std::process::id()));
        let way = |program: &'static str, args: &[&str]| Way { program, args: args.iter().map(OsString::from).collect(), env: Vec::new(), out: out.clone() };
        let no = AtomicBool::new(false);
        assert_eq!(try_ways(&[way("false", &[])], LONGEST_VOICE, &no), Tried::Failed, "it started and said no");
        assert_eq!(try_ways(&[way("true", &[])], LONGEST_VOICE, &no), Tried::Failed, "it said yes and wrote nothing");
        let made = try_ways(&[way("false", &[]), way("sh", &["-c", &format!("echo sound > {}", out.display())])], LONGEST_VOICE, &no);
        assert_eq!(made, Tried::Made(out.clone()));
        let _ = std::fs::remove_file(&out);
    }

    #[cfg(unix)]
    #[test]
    fn a_voice_that_works_too_long_is_ended_and_ctrl_c_cuts_it_off() {
        let out = std::env::temp_dir().join(format!("sonostune-voice-slow-{}.wav", std::process::id()));
        let slow = || Way { program: "sleep", args: vec![OsString::from("30")], env: Vec::new(), out: out.clone() };
        let t0 = Instant::now();
        assert_eq!(try_ways(&[slow()], Duration::from_millis(100), &AtomicBool::new(false)), Tried::Failed);
        assert!(t0.elapsed() < Duration::from_secs(5), "it was ended, not waited for");
        let pressed = AtomicBool::new(true);
        let t0 = Instant::now();
        assert_eq!(try_ways(&[slow()], LONGEST_VOICE, &pressed), Tried::Stopped);
        assert!(t0.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn what_a_missing_voice_says_names_the_way_out_on_every_computer() {
        for os in [Os::Mac, Os::Windows, Os::Linux, Os::Other] {
            let said = missing_text(os);
            assert!(said.contains("sonostune announce message.mp3"), "{said}");
        }
        assert!(missing_text(Os::Linux).contains("sudo apt install espeak-ng"));
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sonostune-phone-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn speech<'a>(phone: &'a FakePhoneVoice) -> PhoneSpeech<'a> {
        PhoneSpeech { phone, language: "nl".into(), longest: Duration::from_secs(5) }
    }

    #[test]
    fn the_phone_writes_a_wave_file_in_the_folder_and_is_asked_in_the_apps_language() {
        let phone = FakePhoneVoice::new(&[Progress::Working, Progress::Working, Progress::Ready]);
        let dir = folder("ok");
        let out = speech(&phone).speak("dinner is ready", &dir, &AtomicBool::new(false)).unwrap();
        assert_eq!(out, dir.join("speech.wav"));
        assert!(is_wave(&out));
        assert_eq!(*phone.begun.lock().unwrap(), [("dinner is ready".to_string(), "nl".to_string())]);
        assert_eq!(crate::adapters::fileserver::mime_for("speech.wav"), "audio/wav", "the file server hands it out as a wave file");
        assert_eq!(*phone.cancelled.lock().unwrap(), 1, "the engine is let go once the file is written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_phone_without_an_engine_says_what_to_install_and_starts_nothing() {
        let phone = FakePhoneVoice { engine: false, ..FakePhoneVoice::new(&[Progress::Ready]) };
        let dir = folder("none");
        let why = speech(&phone).speak("hello", &dir, &AtomicBool::new(false)).unwrap_err().to_string();
        assert!(why.contains("text to speech") && why.contains("app store"), "{why}");
        assert!(phone.begun.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_language_the_engine_has_no_data_for_is_named_and_leaves_no_file() {
        let phone = FakePhoneVoice::new(&[Progress::Working, Progress::NoVoiceData]);
        let dir = folder("nodata");
        let why = speech(&phone).speak("hello", &dir, &AtomicBool::new(false)).unwrap_err().to_string();
        assert!(why.contains("Nederlands") && why.contains("voice data"), "{why}");
        assert_eq!(*phone.cancelled.lock().unwrap(), 1);
        assert!(!dir.join("speech.wav").exists(), "the half written file is removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_voice_that_does_not_speak_the_language_says_so_and_is_not_swapped_for_another() {
        let phone = FakePhoneVoice::new(&[Progress::NoLanguage]);
        let dir = folder("nolang");
        let why = speech(&phone).speak("hello", &dir, &AtomicBool::new(false)).unwrap_err().to_string();
        assert!(why.contains("Nederlands") && why.contains("Nothing was played"), "{why}");
        assert!(!dir.join("speech.wav").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_engine_that_fails_or_cannot_start_or_writes_no_sound_is_a_failed_voice() {
        for (name, phone) in [
            ("fails", FakePhoneVoice::new(&[Progress::Failed])),
            ("cannot", FakePhoneVoice { starts: false, ..FakePhoneVoice::new(&[Progress::Ready]) }),
            ("silent", FakePhoneVoice { writes: Some(Vec::new()), ..FakePhoneVoice::new(&[Progress::Ready]) }),
            ("not-wave", FakePhoneVoice { writes: Some(b"ID3 not a wave file at all, but long enough to have some bytes in it".to_vec()), ..FakePhoneVoice::new(&[Progress::Ready]) }),
        ] {
            let dir = folder(name);
            let why = speech(&phone).speak("hello", &dir, &AtomicBool::new(false)).unwrap_err().to_string();
            assert!(why.contains("couldn't make the message") && why.contains("Nothing was played"), "{name}: {why}");
            assert!(!dir.join("speech.wav").exists(), "{name}: no file is left");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn an_engine_that_never_answers_is_cut_off_after_the_longest_time() {
        let phone = FakePhoneVoice::new(&[Progress::Working]);
        let dir = folder("slow");
        let t0 = Instant::now();
        let said = PhoneSpeech { longest: Duration::from_millis(100), ..speech(&phone) }.speak("hello", &dir, &AtomicBool::new(false));
        assert!(said.is_err() && t0.elapsed() < Duration::from_secs(4), "it is ended, not waited for");
        assert_eq!(*phone.cancelled.lock().unwrap(), 1, "the engine is told to stop");
        assert!(!dir.join("speech.wav").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stop_cuts_the_engine_off_and_removes_what_it_wrote() {
        let phone = FakePhoneVoice::new(&[Progress::Working]);
        let dir = folder("stop");
        let why = speech(&phone).speak("hello", &dir, &AtomicBool::new(true)).unwrap_err().to_string();
        assert!(why.contains("Stopped before the message was ready"), "{why}");
        assert_eq!(*phone.cancelled.lock().unwrap(), 1);
        assert!(!dir.join("speech.wav").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
