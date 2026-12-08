//! What another app shared with sonostune (#41): an audio file or a link, from the phone's share menu.
//!
//! Nothing here plays anything by itself. What arrives waits in the [Inbox] until the person has picked a room and said
//! yes (the window asks, naming the room); only then is it played, with the same checks as a link typed in the window.
//! What is shared is untrusted: any app can send anything, so the text is cut to a safe size, the first web link is
//! picked out of it, and a file must be a "content://" address the phone gave us. The address of a shared link or
//! file is held in memory until it is played or dropped. It is never written to disk and never put in a log or in
//! debug output (see the manual Debug of [Thing]).

use std::io::Read;
use std::sync::{Arc, Mutex, OnceLock};

use super::ports::{MediaHost, Served, Speaker, Web};
use super::web;
use crate::domain::link;
use crate::domain::tracklist::AUDIO_EXTENSIONS;
use crate::i18n::msg;
use crate::R;

/// How much of a shared text is looked at. A share from another app is a title and a link, not a book.
pub const MAX_TEXT: usize = 2000;
/// The biggest file we take. It is held in memory while it plays, so it has to stay small enough for a phone.
pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Addresses of the app's own content providers start like this (the package id).
const OWN_AUTHORITY: &str = "nl.itsrene.tune";
/// The longest name of a file we show and hand to the speaker.
const MAX_NAME: usize = 80;

/// One thing that was shared, checked, and waiting for a room.
#[derive(Clone, PartialEq, Eq)]
pub enum Thing {
    /// A file the phone lets us read, with the name to show and play it under (cleaned).
    File { uri: String, name: String },
    /// A web link, as it was found in the text, and the site it is on.
    Link { text: String, site: String },
}

/// The address is private: debug output says what kind of thing it is and nothing more.
impl std::fmt::Debug for Thing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Thing::File { .. } => "Thing::File(..)",
            Thing::Link { .. } => "Thing::Link(..)",
        })
    }
}

impl Thing {
    /// What to call it for the person: the name of the file, or the site of the link.
    pub fn label(&self) -> &str {
        match self {
            Thing::File { name, .. } => name,
            Thing::Link { site, .. } => site,
        }
    }
}

/// Look at what arrived. `kind` is "file" (`value` is the address the phone gave, `name` the name the other app gave it,
/// `mime` its type) or "text" (`value` is the shared text). Anything else, and anything unsafe, is an error that says what to share instead.
pub fn accept(kind: &str, value: &str, name: &str, mime: &str) -> R<Thing> {
    match kind {
        "file" => file(value, name, mime),
        "text" => text(value),
        _ => Err(msg!("incoming-nothing").into()),
    }
}

fn file(uri: &str, name: &str, mime: &str) -> R<Thing> {
    let uri = uri.trim();
    // only an address the phone gave us for a shared file: no file:// path of someone's app folder, no web address
    if uri.len() > 2048 || !uri.get(..10).is_some_and(|s| s.eq_ignore_ascii_case("content://")) || uri.chars().any(char::is_control) {
        return Err(msg!("incoming-nothing").into());
    }
    // never a file of our own app's providers: nothing of ours is for sharing
    if uri[10..].to_ascii_lowercase().starts_with(OWN_AUTHORITY) {
        return Err(msg!("incoming-nothing").into());
    }
    let mime = mime.trim().to_ascii_lowercase();
    if !mime.is_empty() && !mime.starts_with("audio/") && mime != "application/ogg" && mime != "application/octet-stream" {
        return Err(msg!("incoming-nothing").into());
    }
    Ok(Thing::File { uri: uri.to_string(), name: file_name(name, &mime) })
}

/// The name of a shared file, safe to show and to put in an address: one line, no folder, a sensible length, and an
/// ending the speaker can tell the sound from (taken from the type when the name has none).
fn file_name(name: &str, mime: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last.chars().filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '?' | '#' | '%' | '*' | ':' | '|')).collect();
    let cleaned = cleaned.trim().trim_start_matches('.');
    let mut cleaned: String = cleaned.chars().take(MAX_NAME).collect();
    if cleaned.is_empty() {
        cleaned = msg!("incoming-file-name");
    }
    let known = cleaned.rsplit_once('.').is_some_and(|(_, e)| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    if known {
        return cleaned;
    }
    let ending = match mime {
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/mp4" | "audio/aac" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/ogg" | "application/ogg" | "audio/opus" => "ogg",
        "audio/aiff" | "audio/x-aiff" => "aiff",
        _ => return cleaned,
    };
    format!("{cleaned}.{ending}")
}

/// Sites whose links open a page or an app, never a sound we can fetch. The speaker can't play them from here.
const SERVICES: [&str; 14] = ["spotify.com", "youtube.com", "youtu.be", "music.apple.com", "soundcloud.com", "deezer.com", "tidal.com", "bandcamp.com", "amazon.com", "music.amazon.com", "facebook.com", "instagram.com", "tiktok.com", "x.com"];
/// Endings of a link that open a web page.
const PAGES: [&str; 6] = ["html", "htm", "php", "asp", "aspx", "jsp"];

fn text(text: &str) -> R<Thing> {
    let found = first_link(text).ok_or_else(|| msg!("incoming-no-link"))?;
    let parsed = link::parse(&found)?;
    let host = parsed.host.to_ascii_lowercase();
    if SERVICES.iter().any(|s| host == *s || host.ends_with(&format!(".{s}"))) {
        return Err(msg!("incoming-service", site = host.as_str()).into());
    }
    let path = parsed.path.split(['?', '#']).next().unwrap_or("");
    let ending = path.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if PAGES.contains(&ending.as_str()) {
        return Err(msg!("link-web-page").into());
    }
    Ok(Thing::Link { text: found, site: parsed.host })
}

/// The first web link in a shared text (a share usually reads "Title" then a link), cut from what is around it.
fn first_link(text: &str) -> Option<String> {
    let text: String = text.chars().take(MAX_TEXT).collect();
    text.split_whitespace().find_map(|word| {
        let word = word.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | '[' | ']' | '"' | '\'' | ',' | ';'));
        let start = word.get(..8).filter(|s| s.eq_ignore_ascii_case("https://")).or_else(|| word.get(..7).filter(|s| s.eq_ignore_ascii_case("http://")));
        // the end of a sentence, or a bracket the link sits in, is not part of the link
        start.map(|_| word.trim_end_matches(['.', '!', '?', ')', ']', '>', '"', '\'', ',', ';']).to_string())
    })
}

/// What has arrived and is waiting, and the sentence about a share that couldn't be used.
#[derive(Default)]
pub struct Inbox {
    pending: Option<Thing>,
    notice: Option<String>,
}

impl Inbox {
    /// Take in what the phone passed on. A newer share replaces an older one that was never answered, and a
    /// share that can't be used says why instead. Nothing is played.
    pub fn receive(&mut self, kind: &str, value: &str, name: &str, mime: &str) {
        match accept(kind, value, name, mime) {
            Ok(thing) => {
                self.pending = Some(thing);
                self.notice = None;
            }
            Err(e) => {
                self.pending = None;
                self.notice = Some(e.to_string());
            }
        }
    }

    pub fn pending(&self) -> Option<Thing> {
        self.pending.clone()
    }

    /// The person said no, or it was played: forget it.
    pub fn drop_pending(&mut self) {
        self.pending = None;
    }

    /// The sentence about the last share that couldn't be used, once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// A play that failed (a file that could not be read, a network blip): the share waits again for another try, unless
    /// a newer share came in meanwhile.
    pub fn give_back(&mut self, thing: Thing) {
        if self.pending.is_none() {
            self.pending = Some(thing);
        }
    }

    /// What the person tapped in the question about the open room. Yes hands the share over (it is given back if the play fails);
    /// another room keeps it waiting; no forgets it. While a measurement runs there is no yes: the share waits.
    pub fn answer(&mut self, tap: Option<Tap>, busy: bool) -> Answer {
        match (tap, self.pending.clone()) {
            (Some(Tap::Play), Some(thing)) if !busy => {
                self.pending = None;
                Answer::Play(thing)
            }
            (Some(Tap::OtherRoom), Some(_)) => Answer::OtherRoom,
            (Some(Tap::No), _) => {
                self.pending = None;
                Answer::Wait
            }
            _ => Answer::Wait,
        }
    }
}

/// A button of the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Play,
    OtherRoom,
    No,
}

/// What the window does after a tap.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// Nothing waits, nothing was tapped, or it is no time for sound.
    Wait,
    /// Yes: play it in the open room.
    Play(Thing),
    /// Pick another room first: the share stays waiting.
    OtherRoom,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox { pending: None, notice: None });

fn inbox() -> std::sync::MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(|e| e.into_inner())
}

/// The phone passed on a share (the activity calls this when another app sends something to sonostune).
pub fn receive(kind: &str, value: &str, name: &str, mime: &str) {
    inbox().receive(kind, value, name, mime);
}

pub fn pending() -> Option<Thing> {
    inbox().pending()
}

pub fn drop_pending() {
    inbox().drop_pending();
}

pub fn take_notice() -> Option<String> {
    inbox().take_notice()
}

pub fn answer(tap: Option<Tap>, busy: bool) -> Answer {
    inbox().answer(tap, busy)
}

/// Play what was shared, and keep it waiting when that fails, so a read that failed or a network blip doesn't lose it.
/// The inbox is not locked while this runs.
pub fn play_or_keep(sp: &dyn Speaker, host: &dyn MediaHost, web_checks: &dyn Web, files: Option<&dyn Files>, thing: Thing) -> R<Played> {
    let played = play(sp, host, web_checks, files, &thing);
    if played.is_err() {
        inbox().give_back(thing);
    }
    played
}

/// The phone's side of a shared file: it opens the address it gave us.
pub trait Files: Send + Sync {
    /// The file, or None when the phone no longer lets us read it.
    fn open(&self, uri: &str) -> Option<Opened>;
}

/// A shared file that is open.
pub struct Opened {
    pub reader: Box<dyn Read + Send>,
    /// Its size in bytes, asked of the open file. None when it has no size (not a plain file): it is refused.
    pub size: Option<u64>,
}

static FILES: OnceLock<Arc<dyn Files>> = OnceLock::new();

/// Hand over the phone's way of opening a shared file. Without it (a computer) no file can be shared.
pub fn install(files: Arc<dyn Files>) {
    let _ = FILES.set(files);
}

pub fn files() -> Option<Arc<dyn Files>> {
    FILES.get().cloned()
}

/// Read a shared file into memory, up to `max` bytes. The size comes from the open file: a file over the limit is refused
/// before a byte is read, and memory is set aside once, for exactly the size, so nothing grows while reading.
pub fn read_file(files: &dyn Files, uri: &str, max: u64) -> R<Vec<u8>> {
    let Opened { reader, size } = files.open(uri).ok_or_else(|| msg!("incoming-file-gone"))?;
    let size = size.ok_or_else(|| msg!("incoming-file-gone"))?;
    if size > max {
        let mb = max / (1024 * 1024);
        return Err(msg!("incoming-too-big", mb = mb).into());
    }
    if size == 0 {
        return Err(msg!("incoming-file-gone").into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // one byte more than the size tells a file that grew while we read it
    reader.take(size + 1).read_to_end(&mut bytes).map_err(|_| msg!("incoming-file-gone"))?;
    if bytes.len() as u64 != size {
        return Err(msg!("incoming-file-gone").into());
    }
    Ok(bytes)
}

/// What started to play.
pub enum Played {
    /// A file, served from here for as long as this is held.
    File { served: Box<dyn Served>, title: String },
    /// A link: the speaker takes it from the internet, nothing of ours is served.
    Link { title: String },
}

/// The person picked a room and said yes: play it there. A link gets the checks of a link typed in the window
/// (a web page is refused, and says what can be played); a file is read, served from here, and started.
pub fn play(sp: &dyn Speaker, host: &dyn MediaHost, web_checks: &dyn Web, files: Option<&dyn Files>, thing: &Thing) -> R<Played> {
    match thing {
        Thing::Link { text, .. } => {
            let ready = web::prepare(web_checks, text)?;
            web::start(sp, &ready)?;
            Ok(Played::Link { title: ready.title })
        }
        Thing::File { uri, name } => {
            let bytes = read_file(files.ok_or_else(|| msg!("incoming-file-gone"))?, uri, MAX_FILE_BYTES)?;
            let served = host.serve_bytes(name, bytes, &sp.player().address)?;
            let title = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_string();
            sp.play_url(served.url(), &title)?;
            Ok(Played::File { served, title })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeHost, FakeSpeaker, FakeWeb};
    use crate::app::ports::Probe;

    struct Phone(Option<Vec<u8>>);
    impl Files for Phone {
        fn open(&self, _uri: &str) -> Option<Opened> {
            self.0.clone().map(|b| Opened { size: Some(b.len() as u64), reader: Box::new(std::io::Cursor::new(b)) })
        }
    }

    /// A file that says its size and then must not be read (too big), or that has no size.
    struct Claim(Option<u64>);
    struct NeverRead;
    impl Read for NeverRead {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("a file that is over the limit must not be read");
        }
    }
    impl Files for Claim {
        fn open(&self, _uri: &str) -> Option<Opened> {
            Some(Opened { size: self.0, reader: Box::new(NeverRead) })
        }
    }

    const URI: &str = "content://media.example/audio/42";

    /// Everything the speaker was asked, and what it plays now.
    fn snapshot(sp: &FakeSpeaker) -> (Vec<String>, String, String) {
        (sp.actions(), sp.media().map(|m| m.uri).unwrap_or_default(), sp.transport().unwrap_or_default())
    }

    fn link_of(text: &str) -> String {
        match text_of(text) {
            Thing::Link { text, .. } => text,
            other => panic!("not a link: {other:?}"),
        }
    }

    fn text_of(text: &str) -> Thing {
        accept("text", text, "", "").unwrap()
    }

    #[test]
    fn a_link_is_picked_out_of_the_text_around_it() {
        assert_eq!(link_of("Jazz FM\nhttps://s.example/jazz"), "https://s.example/jazz");
        assert_eq!(link_of("Listen: (http://s.example:8000/live)."), "http://s.example:8000/live");
        assert_eq!(link_of("see <HTTPS://S.example/a.mp3>, it is good!"), "HTTPS://S.example/a.mp3");
        assert_eq!(text_of("a https://radio.example/x").label(), "radio.example");
    }

    #[test]
    fn text_with_no_link_says_what_can_be_shared() {
        for text in ["", "   ", "just some words", "ftp://s.example/a.mp3", "www.s.example/a.mp3", "javascript:alert(1)"] {
            let e = accept("text", text, "", "").unwrap_err().to_string();
            assert!(e.contains("audio") && e.contains("link"), "{text:?}: {e}");
        }
    }

    #[test]
    fn a_link_to_a_web_page_or_a_music_site_is_refused_with_what_works() {
        let page = accept("text", "https://news.example/story/1.html", "", "").unwrap_err().to_string();
        assert!(page.contains("web page") && page.contains(".mp3"), "{page}");
        let site = accept("text", "Hear it https://open.spotify.com/track/abc?si=1", "", "").unwrap_err().to_string();
        assert!(site.contains("open.spotify.com") && site.contains("radio") && site.contains("audio file"), "{site}");
        assert!(accept("text", "https://m.youtube.com/watch?v=1", "", "").is_err());
        // a look-alike host is not the service
        assert!(accept("text", "https://notspotify.com/live", "", "").is_ok());
    }

    #[test]
    fn a_link_with_a_login_or_no_host_is_refused() {
        assert!(accept("text", "https://user:pw@s.example/live", "", "").unwrap_err().to_string().contains("password"));
        assert!(accept("text", "https:// ", "", "").is_err());
        assert!(accept("text", "http://:80/x", "", "").is_err());
    }

    #[test]
    fn a_huge_text_is_cut_and_a_link_past_the_cut_is_not_found() {
        let long = format!("{} https://s.example/jazz", "word ".repeat(MAX_TEXT));
        assert!(accept("text", &long, "", "").is_err());
        let near = format!("https://s.example/{}", "a".repeat(5000));
        // a cut link is still only a link: it is checked like any other when played, nothing runs
        assert!(accept("text", &near, "", "").is_ok());
        let noise = "\u{0}\u{202e}\u{1b}[31m ".repeat(500);
        assert!(accept("text", &noise, "", "").is_err());
    }

    #[test]
    fn only_a_content_address_for_audio_is_a_file() {
        assert!(accept("file", URI, "Song.mp3", "audio/mpeg").is_ok());
        assert!(accept("file", "CONTENT://media.example/1", "Song.mp3", "").is_ok());
        for bad in ["file:///data/data/nl.itsrene.tune/files/sonostune/speaker", "/sdcard/a.mp3", "https://s.example/a.mp3", "content:/x", "", "content://x\n/y", &format!("content://{}", "a".repeat(3000))] {
            assert!(accept("file", bad, "a.mp3", "audio/mpeg").is_err(), "{bad:?}");
        }
        for mime in ["image/png", "video/mp4", "text/plain", "application/pdf"] {
            assert!(accept("file", URI, "a.mp3", mime).is_err(), "{mime}");
        }
        assert!(accept("video", URI, "a", "audio/mpeg").is_err());
        assert!(accept("", "x", "", "").is_err());
    }

    #[test]
    fn the_name_of_a_file_is_clean_short_and_has_an_ending() {
        let name = |n: &str, m: &str| match accept("file", URI, n, m).unwrap() {
            Thing::File { name, .. } => name,
            other => panic!("{other:?}"),
        };
        assert_eq!(name("../../etc/Song One.mp3", "audio/mpeg"), "Song One.mp3");
        assert_eq!(name("C:\\music\\a.flac", ""), "a.flac");
        assert_eq!(name("bad\nname?#%.mp3", ""), "badname.mp3");
        assert_eq!(name("Track", "audio/flac"), "Track.flac");
        assert_eq!(name("Track", "audio/x-wav"), "Track.wav");
        assert_eq!(name("Track", "audio/unknown"), "Track");
        assert_eq!(name(".hidden", "audio/mpeg"), "hidden.mp3");
        assert!(name(&"n".repeat(500), "audio/mpeg").chars().count() <= MAX_NAME + 4);
        let empty = name("", "audio/mpeg");
        assert!(!empty.is_empty() && empty.ends_with(".mp3"), "{empty}");
    }

    #[test]
    fn debug_output_never_shows_the_address() {
        let link = text_of("https://secret-host.example/token=abc123/live");
        let file = accept("file", "content://secret.provider/42", "Private Song.mp3", "").unwrap();
        for shown in [format!("{link:?}"), format!("{file:?}"), format!("{:?}", Some(&link))] {
            assert!(!shown.contains("secret") && !shown.contains("abc123") && !shown.contains("Private"), "{shown}");
        }
    }

    #[test]
    fn a_share_waits_and_plays_nothing_until_it_is_played() {
        let mut inbox = Inbox::default();
        inbox.receive("text", "https://s.example:8000/jazz", "", "");
        inbox.receive("file", URI, "Song.mp3", "audio/mpeg");
        // a newer one replaces the older one that was never answered
        assert_eq!(inbox.pending().unwrap().label(), "Song.mp3");
        assert_eq!(inbox.take_notice(), None);
        // saying no forgets it
        inbox.drop_pending();
        assert!(inbox.pending().is_none());
    }

    #[test]
    fn the_question_hands_over_on_yes_keeps_on_other_room_and_forgets_on_no() {
        let mut inbox = Inbox::default();
        inbox.receive("file", URI, "Song.mp3", "audio/mpeg");
        let thing = inbox.pending().unwrap();
        // nothing tapped: nothing happens, it waits
        assert_eq!(inbox.answer(None, false), Answer::Wait);
        assert!(inbox.pending().is_some());
        // another room: it stays waiting for the next room's question
        assert_eq!(inbox.answer(Some(Tap::OtherRoom), false), Answer::OtherRoom);
        assert!(inbox.pending().is_some());
        // a measurement runs: no yes is taken, it waits
        assert_eq!(inbox.answer(Some(Tap::Play), true), Answer::Wait);
        assert!(inbox.pending().is_some());
        // yes: it is handed over, once
        assert_eq!(inbox.answer(Some(Tap::Play), false), Answer::Play(thing.clone()));
        assert_eq!(inbox.answer(Some(Tap::Play), false), Answer::Wait, "a second tap plays nothing");
        // no: forgotten
        inbox.give_back(thing);
        assert_eq!(inbox.answer(Some(Tap::No), false), Answer::Wait);
        assert!(inbox.pending().is_none());
        // no share waiting: no tap plays anything
        for tap in [Tap::Play, Tap::OtherRoom, Tap::No] {
            assert_eq!(inbox.answer(Some(tap), false), Answer::Wait);
        }
    }

    #[test]
    fn a_failed_play_gives_the_share_back_but_never_over_a_newer_one() {
        let mut inbox = Inbox::default();
        inbox.receive("text", "https://s.example/jazz", "", "");
        let Answer::Play(old) = inbox.answer(Some(Tap::Play), false) else { panic!("yes") };
        inbox.give_back(old.clone());
        assert_eq!(inbox.pending(), Some(old.clone()));
        let Answer::Play(_) = inbox.answer(Some(Tap::Play), false) else { panic!("yes") };
        inbox.receive("file", URI, "New.mp3", "audio/mpeg");
        inbox.give_back(old);
        assert_eq!(inbox.pending().unwrap().label(), "New.mp3");
    }

    #[test]
    fn a_play_that_fails_keeps_the_share_and_one_that_works_does_not() {
        // the only test that uses the shared inbox
        let thing = text_of("http://s.example:8000/jazz");
        let sp = FakeSpeaker::new();
        let web = FakeWeb::default();
        assert!(play_or_keep(&sp, &FakeHost::default(), &web, None, thing.clone()).is_err());
        assert_eq!(pending(), Some(thing.clone()), "the failed play kept it");
        drop_pending();
        let web = FakeWeb::default().probing("http://s.example:8000/jazz", Probe { content_type: Some("audio/mpeg".into()), station: None });
        assert!(play_or_keep(&sp, &FakeHost::default(), &web, None, thing).is_ok());
        assert_eq!(pending(), None);
    }

    #[test]
    fn a_file_of_the_apps_own_providers_is_refused() {
        for own in ["content://nl.itsrene.tune.debug.files/x", "content://nl.itsrene.tune/x", "content://NL.ITSRENE.TUNE.files/x"] {
            assert!(accept("file", own, "a.mp3", "audio/mpeg").is_err(), "{own}");
        }
        assert!(accept("file", "content://nl.itsrene.other/x", "a.mp3", "audio/mpeg").is_ok());
    }

    #[test]
    fn a_file_over_the_limit_or_with_no_size_is_refused_before_it_is_read() {
        assert!(read_file(&Claim(Some(11)), URI, 10).unwrap_err().to_string().contains("too big"));
        assert!(read_file(&Claim(None), URI, 10).unwrap_err().to_string().contains("again"));
        assert!(read_file(&Claim(Some(0)), URI, 10).is_err());
        assert!(accept("file", URI, "a.mp3", "").is_ok());
        assert_eq!(MAX_FILE_BYTES, 100 * 1024 * 1024);
        let said = read_file(&Claim(Some(MAX_FILE_BYTES + 1)), URI, MAX_FILE_BYTES).unwrap_err().to_string();
        assert!(said.contains("100 MB"), "{said}");
    }

    #[test]
    fn a_file_that_is_shorter_or_longer_than_it_said_is_refused() {
        struct Fib(u64, Vec<u8>);
        impl Files for Fib {
            fn open(&self, _uri: &str) -> Option<Opened> {
                Some(Opened { size: Some(self.0), reader: Box::new(std::io::Cursor::new(self.1.clone())) })
            }
        }
        assert!(read_file(&Fib(10, vec![1; 5]), URI, 100).is_err());
        assert!(read_file(&Fib(5, vec![1; 10]), URI, 100).is_err());
        assert_eq!(read_file(&Fib(5, vec![1; 5]), URI, 100).unwrap().len(), 5);
    }

    #[test]
    fn a_share_that_cannot_be_used_says_why_once_and_leaves_no_old_one_behind() {
        let mut inbox = Inbox::default();
        inbox.receive("text", "https://s.example/jazz", "", "");
        inbox.receive("text", "nothing here", "", "");
        assert!(inbox.pending().is_none(), "an unusable share must not leave the earlier one to be played");
        let said = inbox.take_notice().unwrap();
        assert!(said.contains("audio"), "{said}");
        assert_eq!(inbox.take_notice(), None);
    }

    #[test]
    fn a_confirmed_file_is_read_served_and_played() {
        let (sp, host) = (FakeSpeaker::new(), FakeHost::default());
        let thing = accept("file", URI, "Song One.mp3", "audio/mpeg").unwrap();
        let Played::File { served, title } = play(&sp, &host, &FakeWeb::default(), Some(&Phone(Some(b"ID3data".to_vec()))), &thing).unwrap() else { panic!("a file") };
        assert_eq!(title, "Song One");
        assert_eq!(sp.media().unwrap().uri, served.url());
        assert!(!served.url().contains("content") && !served.url().contains("media.example"), "the phone's address is not in ours: {}", served.url());
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn a_file_the_phone_no_longer_gives_or_that_is_too_big_or_empty_is_not_played() {
        let thing = accept("file", URI, "a.mp3", "").unwrap();
        for (files, word) in [(Some(Phone(None)), "again"), (Some(Phone(Some(Vec::new()))), "again"), (None, "again")] {
            let sp = FakeSpeaker::new();
            let before = snapshot(&sp);
            let e = play(&sp, &FakeHost::default(), &FakeWeb::default(), files.as_ref().map(|f| f as &dyn Files), &thing).err().expect("must fail").to_string();
            assert!(e.contains(word), "{e}");
            assert_eq!(snapshot(&sp), before, "nothing was started");
        }
        let big = read_file(&Phone(Some(vec![1; 11])), URI, 10).unwrap_err().to_string();
        assert!(big.contains("too big"), "{big}");
        assert_eq!(read_file(&Phone(Some(vec![1; 10])), URI, 10).unwrap().len(), 10, "a file that just fits is fine");
    }

    #[test]
    fn a_confirmed_link_gets_the_checks_and_plays_as_radio() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default().probing("http://s.example:8000/jazz", Probe { content_type: Some("audio/mpeg".into()), station: Some("Jazz FM".into()) }));
        let Played::Link { title } = play(&sp, &FakeHost::default(), &web, None, &text_of("Jazz http://s.example:8000/jazz")).unwrap() else { panic!("a link") };
        assert_eq!(title, "Jazz FM");
        assert_eq!(sp.media().unwrap().uri, "x-rincon-mp3radio://s.example:8000/jazz");
    }

    #[test]
    fn a_link_that_turns_out_to_be_a_page_is_refused_and_the_speaker_is_left_alone() {
        let sp = FakeSpeaker::new();
        let before = snapshot(&sp);
        let web = FakeWeb::default().probing("https://s.example/listen", Probe { content_type: Some("text/html; charset=utf-8".into()), station: None });
        let e = play(&sp, &FakeHost::default(), &web, None, &text_of("https://s.example/listen")).err().expect("a page").to_string();
        assert!(e.contains("web page") && e.contains(".mp3"), "{e}");
        assert_eq!(snapshot(&sp), before);
    }
}
