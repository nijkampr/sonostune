//! What the now-playing strip in the window shows and which buttons it has.
//! Pure: the window only draws what this decides.

use std::time::{Duration, Instant};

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
    crate::i18n::msg!("source-headline", source = n.source.key())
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

/// What identifies the track that plays: its address and its title. A drag on
/// the bar belongs to one of these and ends when it changes. The two are kept
/// apart, so no title can make two tracks look alike.
pub fn track_key(n: &NowPlaying) -> (String, String) {
    (n.uri.clone(), n.title.clone())
}

/// The source a speaker refused a sleep timer for, kept only while that source
/// still plays: the sleep button stays hidden until the source changes, then
/// comes back (and the speaker is asked again).
pub fn still_refused(refused: Option<Source>, now: &Source) -> Option<Source> {
    refused.filter(|s| s == now)
}

/// What the strip shows right after a seek, before the speaker confirms it:
/// the track at that time, never past its end.
pub fn after_seek(n: &NowPlaying, to: Duration) -> NowPlaying {
    let at = n.duration.map_or(to, |len| to.min(len));
    NowPlaying { position: Some(at), ..n.clone() }
}

/// How long to wait before asking again for album art that didn't arrive.
pub const ART_RETRY_AFTER: Duration = Duration::from_secs(10);

/// Album art that failed to load is asked for once more after a while, for the
/// same address. A new address starts over.
#[derive(Debug, Default)]
pub struct ArtRetry {
    failed_at: Option<Instant>,
    retried: bool,
}

impl ArtRetry {
    /// The address changed: the new one gets its own try and its own retry.
    pub fn reset(&mut self) {
        *self = ArtRetry::default();
    }

    /// The fetch for the current address failed. Only the first failure counts;
    /// the one after the retry is final.
    pub fn failed(&mut self, now: Instant) {
        if !self.retried && self.failed_at.is_none() {
            self.failed_at = Some(now);
        }
    }

    /// True once, when it is time to ask again.
    pub fn due(&mut self, now: Instant) -> bool {
        match self.failed_at {
            Some(t) if now.saturating_duration_since(t) >= ART_RETRY_AFTER => {
                self.failed_at = None;
                self.retried = true;
                true
            }
            _ => false,
        }
    }
}

/// Where a line in the window's status area came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Something a person did: a button, a setting, a dropped file, a measurement.
    Action,
    /// The strip could not read the speaker.
    StripRead,
    /// A profile was applied. The phone's Playing says it in its own notice and leaves this line out; everywhere else it is a line like any other.
    ProfileApplied,
}

/// A line under the controls: what happened, and where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub result: Result<String, String>,
    pub origin: Origin,
}

impl Status {
    pub fn action(result: Result<String, String>) -> Status {
        Status { result, origin: Origin::Action }
    }

    pub fn profile_applied(said: String) -> Status {
        Status { result: Ok(said), origin: Origin::ProfileApplied }
    }

    pub fn read_problem(text: &str) -> Status {
        Status { result: Err(text.to_string()), origin: Origin::StripRead }
    }
}

/// Show the strip's read problem in the status line, and take it back once the
/// strip can read again. `said` is what was shown last. Only a line that came
/// from the strip is taken back; anything else stays, whatever it says.
pub fn show_read_problem(status: &mut Option<Status>, said: &mut Option<String>, now: Option<&str>) {
    if now == said.as_deref() {
        return;
    }
    if status.as_ref().is_some_and(|s| s.origin == Origin::StripRead) {
        *status = None;
    }
    if let Some(e) = now {
        *status = Some(Status::read_problem(e));
    }
    *said = now.map(str::to_string);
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

    #[test]
    fn a_track_is_told_apart_by_address_and_title() {
        let n = |uri: &str, title: &str| NowPlaying { uri: uri.into(), title: title.into(), ..Default::default() };
        assert_eq!(track_key(&n("a", "b")), track_key(&n("a", "b")));
        assert_ne!(track_key(&n("a", "b")), track_key(&n("a", "c")));
        assert_ne!(track_key(&n("a", "b")), track_key(&n("x", "b")));
        assert_ne!(track_key(&n("a\nb", "c")), track_key(&n("a", "b\nc")), "the newline in a title can't join the two");
    }

    #[test]
    fn a_seek_shows_at_once_and_stays_inside_the_track() {
        let n = track(Source::Queue, Play::Playing);
        assert_eq!(after_seek(&n, s(30)).position, Some(s(30)));
        assert_eq!(after_seek(&n, s(0)).position, Some(s(0)));
        assert_eq!(after_seek(&n, s(9999)).position, Some(s(296)), "never past the end");
        assert_eq!(after_seek(&n, s(30)).title, "Song", "nothing else changes");
        let mut open = n.clone();
        open.duration = None;
        assert_eq!(after_seek(&open, s(9999)).position, Some(s(9999)), "no length, no limit");
        assert_eq!(n.position, Some(s(83)), "the original is untouched");
    }

    #[test]
    fn failed_art_is_asked_for_once_more_after_ten_seconds() {
        let t = Instant::now();
        let at = |secs| t + Duration::from_secs(secs);
        let mut r = ArtRetry::default();
        assert!(!r.due(at(100)), "nothing failed, nothing to retry");
        r.failed(at(0));
        assert!(!r.due(at(9)), "too soon");
        assert!(r.due(at(10)));
        assert!(!r.due(at(30)), "only once");
        r.failed(at(31));
        assert!(!r.due(at(100)), "a failed retry is final");
    }

    #[test]
    fn a_new_art_address_gets_its_own_retry() {
        let t = Instant::now();
        let mut r = ArtRetry::default();
        r.failed(t);
        r.reset();
        assert!(!r.due(t + Duration::from_secs(60)), "the old failure doesn't carry over");
        r.failed(t);
        assert!(r.due(t + ART_RETRY_AFTER));
        r.reset();
        r.failed(t);
        assert!(r.due(t + ART_RETRY_AFTER), "and the new address can retry too");
        // a clock that runs backwards never fires early or panics
        let mut r = ArtRetry::default();
        r.failed(t + Duration::from_secs(5));
        assert!(!r.due(t));
    }

    #[test]
    fn the_read_problem_comes_and_goes_without_touching_other_lines() {
        let (mut status, mut said) = (None, None);
        show_read_problem(&mut status, &mut said, Some("can't reach"));
        assert_eq!(status, Some(Status::read_problem("can't reach")));
        show_read_problem(&mut status, &mut said, None);
        assert_eq!(status, None, "taken back once it reads again");
        assert_eq!(said, None);

        // someone's own message, with the very same words, is not taken back
        let (mut status, mut said) = (None, None);
        show_read_problem(&mut status, &mut said, Some("can't reach"));
        status = Some(Status::action(Err("can't reach".into())));
        show_read_problem(&mut status, &mut said, None);
        assert_eq!(status, Some(Status::action(Err("can't reach".into()))), "same words, different origin");

        // an action's line replaces the problem and the problem does not come back by itself
        let (mut status, mut said) = (None, None);
        show_read_problem(&mut status, &mut said, Some("can't reach"));
        status = Some(Status::action(Ok("playing x".into())));
        show_read_problem(&mut status, &mut said, Some("can't reach"));
        assert_eq!(status, Some(Status::action(Ok("playing x".into()))));
        // a different problem replaces the old one
        show_read_problem(&mut status, &mut said, Some("still can't"));
        assert_eq!(status, Some(Status::read_problem("still can't")));
    }

    #[test]
    fn a_refused_sleep_timer_hides_the_button_until_the_source_changes() {
        // nothing refused: the button shows
        assert_eq!(still_refused(None, &Source::Tv), None);
        // refused for the TV: still hidden while the TV plays
        assert_eq!(still_refused(Some(Source::Tv), &Source::Tv), Some(Source::Tv));
        // the source changed: it is back, and stays back if the TV returns
        let back = still_refused(Some(Source::Tv), &Source::Spotify);
        assert_eq!(back, None);
        assert_eq!(still_refused(back, &Source::Tv), None);
        // a room following another is its own source per room
        let kitchen = Source::Following("RINCON_K".into());
        assert_eq!(still_refused(Some(kitchen.clone()), &Source::Following("RINCON_O".into())), None);
        assert_eq!(still_refused(Some(kitchen.clone()), &kitchen), Some(kitchen));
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
