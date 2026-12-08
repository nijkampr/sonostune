//! Playing a web link: a radio stream, a direct audio link, or a playlist
//! that holds one. The link is checked before the speaker is asked anything.
//! Nothing on the speaker changes except what it plays.

use std::time::{Duration, Instant};

use super::ports::{Speaker, Web, SLOW};
use crate::domain::link::{self, Content, Link, Shape};
use crate::R;

/// A link that passed the checks, ready to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub uri: String,
    pub title: String,
    pub live: bool,
}

/// The longest the checks of one link take in all, a playlist and the stream inside it together.
pub const DEADLINE: Duration = Duration::from_secs(8);

/// Check what was typed or pasted: the scheme, then what the server says it is (a web page is refused),
/// and for a playlist the first stream inside it. Asks the speaker nothing, and is done within `DEADLINE`.
pub fn prepare(web: &dyn Web, input: &str) -> R<Ready> {
    prepare_within(web, input, DEADLINE)
}

/// What is left of the time; none left is the same answer as a server that is too slow.
fn left(end: Instant) -> R<Duration> {
    let left = end.saturating_duration_since(Instant::now());
    if left < Duration::from_millis(50) {
        return Err(SLOW.into());
    }
    Ok(left)
}

fn prepare_within(web: &dyn Web, input: &str, total: Duration) -> R<Ready> {
    let end = Instant::now() + total;
    let mut link = link::parse(input)?;
    // a playlist can be named by its end or by what the server says, and holds one stream, not another list
    for hop in 0..2 {
        if link.shape() == Shape::Playlist {
            link = inside(web, &link, end)?;
            continue;
        }
        let probe = web.probe(&link, left(end)?)?;
        match probe.content_type.as_deref().map(link::content_of).transpose()? {
            Some(Content::Playlist) if hop == 0 => link = inside(web, &link, end)?,
            Some(Content::Playlist) => return Err("That playlist points to another playlist. Open it and look for a link that ends in .mp3 or .aac, or the station's stream link.".into()),
            _ => return Ok(Ready { uri: link.speaker_uri(), title: link.title(probe.station.as_deref()), live: link.is_live() }),
        }
    }
    Err("That playlist points to another playlist. Open it and look for a link that ends in .mp3 or .aac, or the station's stream link.".into())
}

/// The stream in a playlist. A "playlist" the server says is a web page (or a picture) is not read as one.
fn inside(web: &dyn Web, playlist: &Link, end: Instant) -> R<Link> {
    let page = web.read_playlist(playlist, left(end)?)?;
    if let Some(kind) = &page.content_type {
        link::content_of(kind)?;
    }
    Ok(link::first_stream(playlist, &page.text)?)
}

/// Send a checked link to the speaker (the room that leads its group) and start it.
pub fn start(sp: &dyn Speaker, ready: &Ready) -> R<()> {
    sp.play_web(&ready.uri, &ready.title, ready.live)
}

/// Check and play in one go. Returns the title it plays.
pub fn play_link(sp: &dyn Speaker, web: &dyn Web, input: &str) -> R<String> {
    let ready = prepare(web, input)?;
    start(sp, &ready)?;
    Ok(ready.title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, FakeWeb};
    use crate::app::ports::Probe;

    fn audio() -> Probe {
        Probe { content_type: Some("audio/mpeg".into()), station: Some("Jazz FM".into()) }
    }

    #[test]
    fn a_playlist_and_the_stream_in_it_share_one_deadline() {
        // the playlist takes 300 ms and the stream 400 ms, but the whole check is allowed 500 ms
        let web = FakeWeb::default()
            .text("http://s.example/jazz.pls", "[playlist]\nFile1=http://s.example:9000/jazz\n")
            .slow("http://s.example/jazz.pls", Duration::from_millis(300))
            .probing("http://s.example:9000/jazz", audio())
            .slow("http://s.example:9000/jazz", Duration::from_millis(400));
        let t = Instant::now();
        let e = prepare_within(&web, "http://s.example/jazz.pls", Duration::from_millis(500)).unwrap_err().to_string();
        assert_eq!(e, SLOW);
        assert!(t.elapsed() < Duration::from_millis(700), "{:?}", t.elapsed());
        // each call was given only what was left, never the whole time again
        let given = web.given();
        assert_eq!(given.len(), 2);
        assert!(given[0] <= Duration::from_millis(500) && given[1] < Duration::from_millis(250), "{given:?}");
        // with enough time the same links pass
        assert!(prepare_within(&web, "http://s.example/jazz.pls", Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn a_check_with_no_time_left_asks_nothing_more() {
        let web = FakeWeb::default()
            .probing("http://s.example/listen", Probe { content_type: Some("audio/x-mpegurl".into()), station: None })
            .slow("http://s.example/listen", Duration::from_millis(120))
            .text("http://s.example/listen", "http://s.example/jazz\n")
            .probing("http://s.example/jazz", audio());
        let e = prepare_within(&web, "http://s.example/listen", Duration::from_millis(100)).unwrap_err().to_string();
        assert_eq!(e, SLOW);
        assert_eq!(web.asked(), ["probe http://s.example/listen"], "the playlist was not read: no time was left");
    }

    #[test]
    fn a_stream_is_checked_then_played_as_radio_with_the_station_name() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default().probing("http://s.example:8000/jazz", audio()));
        assert_eq!(play_link(&sp, &web, " http://s.example:8000/jazz ").unwrap(), "Jazz FM");
        let m = sp.media().unwrap();
        assert_eq!((m.uri.as_str(), m.meta.as_str()), ("x-rincon-mp3radio://s.example:8000/jazz", "Jazz FM"));
        assert_eq!(sp.transport().unwrap(), "PLAYING");
    }

    #[test]
    fn the_speaker_is_told_whether_it_is_a_stream_or_a_file() {
        let web = FakeWeb::default().probing("https://s.example/jazz", audio()).probing("https://s.example/a.mp3", Probe::default());
        let sp = FakeSpeaker::new();
        play_link(&sp, &web, "https://s.example/jazz").unwrap();
        play_link(&sp, &web, "https://s.example/a.mp3").unwrap();
        assert_eq!(sp.actions().into_iter().filter(|a| a.starts_with("web ")).collect::<Vec<_>>(), ["web stream", "web file"]);
        assert_eq!(sp.media().unwrap().uri, "https://s.example/a.mp3");
    }

    #[test]
    fn a_playlist_link_that_is_really_a_web_page_is_refused_not_parsed() {
        let web = FakeWeb::default().page("http://s.example/a.m3u", Some("text/html; charset=utf-8"), "<html>http://s.example/live</html>");
        let e = prepare(&web, "http://s.example/a.m3u").unwrap_err().to_string();
        assert!(e.contains("web page, not a sound stream"), "{e}");
    }

    #[test]
    fn a_song_link_keeps_its_address_and_is_named_by_its_file() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default().probing("https://s.example/a/so_what.mp3", Probe::default()));
        assert_eq!(play_link(&sp, &web, "https://s.example/a/so_what.mp3").unwrap(), "so what");
        assert_eq!(sp.media().unwrap().uri, "https://s.example/a/so_what.mp3");
    }

    #[test]
    fn a_web_page_is_refused_and_the_speaker_is_left_alone() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default().probing("http://s.example/", Probe { content_type: Some("text/html".into()), station: None }));
        let before = sp.media().unwrap();
        let e = play_link(&sp, &web, "http://s.example/").unwrap_err().to_string();
        assert!(e.contains("web page, not a sound stream") && e.contains(".mp3"), "{e}");
        assert_eq!(sp.media().unwrap(), before);
        assert!(sp.actions().is_empty(), "{:?}", sp.actions());
    }

    #[test]
    fn a_link_that_is_not_http_never_reaches_the_network_or_the_speaker() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default());
        for bad in ["ftp://s.example/a.mp3", "", "no scheme.example"] {
            assert!(play_link(&sp, &web, bad).is_err(), "{bad}");
        }
        assert!(web.asked().is_empty());
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_link_that_cannot_be_reached_says_why_and_plays_nothing() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default());
        let e = play_link(&sp, &web, "http://gone.example/live").unwrap_err().to_string();
        assert!(e.contains("gone.example") && e.contains("try again"), "{e}");
        assert!(sp.actions().is_empty());
    }

    #[test]
    fn a_playlist_by_name_gives_its_first_stream_which_is_checked_too() {
        let web = FakeWeb::default()
            .text("http://s.example/jazz.pls", "[playlist]\nFile1=http://s.example:9000/jazz\nFile2=http://s.example:9000/other\n")
            .probing("http://s.example:9000/jazz", audio());
        let sp = FakeSpeaker::new();
        play_link(&sp, &web, "http://s.example/jazz.pls").unwrap();
        assert_eq!(sp.media().unwrap().uri, "x-rincon-mp3radio://s.example:9000/jazz");
        assert_eq!(web.asked(), ["text http://s.example/jazz.pls", "probe http://s.example:9000/jazz"]);
    }

    #[test]
    fn a_playlist_by_content_type_is_read_even_without_an_extension() {
        let web = FakeWeb::default()
            .probing("http://s.example/listen", Probe { content_type: Some("audio/x-mpegurl".into()), station: None })
            .text("http://s.example/listen", "#EXTM3U\nhttp://s.example:9000/jazz\n")
            .probing("http://s.example:9000/jazz", audio());
        assert_eq!(prepare(&web, "http://s.example/listen").unwrap().uri, "x-rincon-mp3radio://s.example:9000/jazz");
    }

    #[test]
    fn a_playlist_chain_stops_after_one_hop() {
        let web = FakeWeb::default()
            .probing("http://s.example/listen", Probe { content_type: Some("audio/x-mpegurl".into()), station: None })
            .text("http://s.example/listen", "http://s.example/two\n")
            .probing("http://s.example/two", Probe { content_type: Some("audio/x-mpegurl".into()), station: None });
        let e = prepare(&web, "http://s.example/listen").unwrap_err().to_string();
        assert!(e.contains("another playlist"), "{e}");
        let web = FakeWeb::default().text("http://s.example/a.m3u", "http://s.example/b.m3u\n");
        assert!(prepare(&web, "http://s.example/a.m3u").unwrap_err().to_string().contains("another playlist"));
    }

    #[test]
    fn an_empty_playlist_is_refused() {
        let web = FakeWeb::default().text("http://s.example/a.m3u", "#EXTM3U\n");
        assert!(prepare(&web, "http://s.example/a.m3u").unwrap_err().to_string().contains("Couldn't find a stream link"));
    }

    #[test]
    fn a_speaker_that_refuses_is_reported() {
        let (sp, web) = (FakeSpeaker::new(), FakeWeb::default().probing("http://s.example/x", audio()));
        sp.fail_buttons(true);
        assert!(play_link(&sp, &web, "http://s.example/x").is_err());
    }
}
