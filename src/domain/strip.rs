//! What the now-playing strip in the window shows and which buttons it has.
//! Pure: the window only draws what this decides.

use std::time::Duration;

use super::now::{clock, NowPlaying, Play, Source};

/// The strip is for something that plays or is paused. Nothing, a stopped
/// speaker and a room that is only following another room get no strip.
pub fn visible(n: &NowPlaying) -> bool {
    n.source != Source::Nothing && matches!(n.state, Play::Playing | Play::Paused | Play::Busy)
}

/// The buttons the source supports, and what the middle one does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    /// A play/pause button at all.
    pub play_pause: bool,
    /// The speaker is playing, so the button says pause.
    pub playing: bool,
}

pub fn buttons(n: &NowPlaying) -> Buttons {
    let c = n.controls;
    Buttons { previous: c.previous, next: c.next, seek: c.seek && n.duration.is_some(), play_pause: c.pause, playing: n.state == Play::Playing }
}

/// The first line: the title, or what the source is when the speaker gave none.
pub fn headline(n: &NowPlaying) -> String {
    if !n.title.is_empty() {
        return n.title.clone();
    }
    match &n.source {
        Source::Tv => "TV".into(),
        Source::LineIn => "Line-in".into(),
        other => {
            let w = other.word();
            let mut cs = w.chars();
            cs.next().map(|f| f.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default()
        }
    }
}

/// The second line: artist and album, whichever the speaker gave.
pub fn byline(n: &NowPlaying) -> String {
    match (n.artist.is_empty(), n.album.is_empty()) {
        (false, false) => format!("{} - {}", n.artist, n.album),
        (false, true) => n.artist.clone(),
        (true, false) => n.album.clone(),
        (true, true) => String::new(),
    }
}

/// Where the track is now. The speaker only says it when asked, so between two
/// reads it moves on by the time that has passed, while playing. Never past the end.
pub fn position_now(n: &NowPlaying, since_read: Duration) -> Option<Duration> {
    let at = n.position?;
    let moved = if n.state == Play::Playing { at.saturating_add(since_read) } else { at };
    Some(match n.duration {
        Some(len) => moved.min(len),
        None => moved,
    })
}

/// How far along, 0 to 1. None unless both times are known and the track has a length.
pub fn fraction(position: Option<Duration>, duration: Option<Duration>) -> Option<f32> {
    let (p, d) = (position?, duration?);
    if d.is_zero() {
        return None;
    }
    Some((p.as_secs_f32() / d.as_secs_f32()).clamp(0.0, 1.0))
}

/// The time a click or a drag at `fraction` of the bar means.
pub fn seek_target(fraction: f32, duration: Duration) -> Duration {
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    Duration::from_secs_f32(duration.as_secs_f32() * f)
}

/// "1:23 / 4:56".
pub fn times(position: Duration, duration: Duration) -> String {
    format!("{} / {}", clock(position), clock(duration))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn track(source: Source, state: Play) -> NowPlaying {
        NowPlaying { title: "Song".into(), position: Some(s(83)), duration: Some(s(296)), state, ..Default::default() }.with_source(source)
    }

    #[test]
    fn the_strip_shows_for_playing_and_paused_only() {
        assert!(visible(&track(Source::Queue, Play::Playing)));
        assert!(visible(&track(Source::Queue, Play::Paused)));
        assert!(visible(&track(Source::Tv, Play::Playing)));
        assert!(!visible(&track(Source::Queue, Play::Stopped)));
        assert!(!visible(&track(Source::Nothing, Play::Playing)));
    }

    #[test]
    fn only_the_buttons_the_source_has() {
        let b = buttons(&track(Source::Queue, Play::Playing));
        assert_eq!(b, Buttons { previous: true, next: true, seek: true, play_pause: true, playing: true });
        let b = buttons(&track(Source::Radio, Play::Paused));
        assert_eq!(b, Buttons { previous: false, next: false, seek: false, play_pause: true, playing: false });
        let b = buttons(&track(Source::Tv, Play::Playing));
        assert!(!b.play_pause && !b.next && !b.previous && !b.seek);
        assert!(!buttons(&track(Source::File, Play::Playing)).next);
    }

    #[test]
    fn no_seeking_without_a_length() {
        let mut n = track(Source::Queue, Play::Playing);
        n.duration = None;
        assert!(!buttons(&n).seek);
    }

    #[test]
    fn the_headline_falls_back_to_the_source() {
        let mut n = track(Source::Radio, Play::Playing);
        assert_eq!(headline(&n), "Song");
        n.title.clear();
        assert_eq!(headline(&n), "Radio");
        assert_eq!(headline(&track(Source::Tv, Play::Playing).with_source(Source::Tv).tap_title("")), "TV");
        assert_eq!(headline(&track(Source::File, Play::Playing).tap_title("")), "A file from this computer");
    }

    #[test]
    fn the_byline_joins_what_there_is() {
        let mut n = track(Source::Queue, Play::Playing);
        assert_eq!(byline(&n), "");
        n.artist = "Band".into();
        assert_eq!(byline(&n), "Band");
        n.album = "Record".into();
        assert_eq!(byline(&n), "Band - Record");
        n.artist.clear();
        assert_eq!(byline(&n), "Record");
    }

    #[test]
    fn the_position_moves_on_while_playing_and_stops_at_the_end() {
        let n = track(Source::Queue, Play::Playing);
        assert_eq!(position_now(&n, s(0)), Some(s(83)));
        assert_eq!(position_now(&n, s(2)), Some(s(85)));
        assert_eq!(position_now(&n, s(10_000)), Some(s(296)));
        let paused = track(Source::Queue, Play::Paused);
        assert_eq!(position_now(&paused, s(5)), Some(s(83)), "a paused track stays put");
        let mut none = track(Source::Queue, Play::Playing);
        none.position = None;
        assert_eq!(position_now(&none, s(5)), None);
        none.position = Some(s(10));
        none.duration = None;
        assert_eq!(position_now(&none, s(5)), Some(s(15)), "no length, no limit");
    }

    #[test]
    fn the_bar_needs_both_times() {
        assert_eq!(fraction(Some(s(50)), Some(s(100))), Some(0.5));
        assert_eq!(fraction(Some(s(500)), Some(s(100))), Some(1.0));
        assert_eq!(fraction(None, Some(s(100))), None);
        assert_eq!(fraction(Some(s(5)), None), None);
        assert_eq!(fraction(Some(s(5)), Some(s(0))), None, "a zero length never divides");
    }

    #[test]
    fn a_click_on_the_bar_is_a_time_inside_the_track() {
        assert_eq!(seek_target(0.5, s(200)), s(100));
        assert_eq!(seek_target(0.0, s(200)), s(0));
        assert_eq!(seek_target(1.0, s(200)), s(200));
        assert_eq!(seek_target(7.0, s(200)), s(200));
        assert_eq!(seek_target(-1.0, s(200)), s(0));
        assert_eq!(seek_target(f32::NAN, s(200)), s(0));
    }

    #[test]
    fn times_read_like_a_player() {
        assert_eq!(times(s(83), s(296)), "1:23 / 4:56");
        assert_eq!(times(s(3723), s(7200)), "1:02:03 / 2:00:00");
    }

    trait TapTitle {
        fn tap_title(self, t: &str) -> NowPlaying;
    }
    impl TapTitle for NowPlaying {
        fn tap_title(mut self, t: &str) -> NowPlaying {
            self.title = t.into();
            self
        }
    }
}
