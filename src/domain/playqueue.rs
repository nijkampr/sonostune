//! Editing the speaker's queue: which track numbers a person means, and where
//! a track goes when it is moved. Numbers are the ones shown, counting from 1.
//! No I/O in here.

use std::time::Duration;

use super::now::clock;
use crate::i18n::msg;
use super::tracklist::TrackInfo;

/// A block of tracks, first to last, both counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub first: usize,
    pub last: usize,
}

impl Block {
    pub fn count(&self) -> usize {
        self.last - self.first + 1
    }
}

fn number(text: &str) -> Result<usize, String> {
    let n: usize = text.trim().parse().map_err(|_| msg!("track-unreadable", text = text.trim()))?;
    if n == 0 {
        return Err(msg!("track-zero"));
    }
    Ok(n)
}

/// One track number, like "3".
pub fn parse_number(text: &str) -> Result<usize, String> {
    number(text)
}

/// "3" or "3-5". A range runs from the smaller number to the larger one.
pub fn parse_block(text: &str) -> Result<Block, String> {
    let Some((a, b)) = text.split_once('-').filter(|(a, _)| !a.trim().is_empty()) else {
        let n = number(text)?;
        return Ok(Block { first: n, last: n });
    };
    let (first, last) = (number(a)?, number(b)?);
    if last < first {
        return Err(msg!("track-range-order", last = (last as i64), first = (first as i64)));
    }
    Ok(Block { first, last })
}

/// "move 3 to 1" or "move 3 1": the two numbers, from and to.
pub fn parse_move(words: &[String]) -> Result<(usize, usize), String> {
    let (from, to) = match words {
        [a, b] => (a, b),
        [a, w, b] if w.eq_ignore_ascii_case("to") => (a, b),
        _ => return Err(msg!("track-move-how")),
    };
    Ok((number(from)?, number(to)?))
}

/// What the speaker's ReorderTracksInQueue wants as "insert before" to put
/// track `from` in place `to`. The place is counted in the queue as it is
/// before the move, so going down passes the track that is in `to` now.
/// None when the track is already there.
pub fn insert_before(from: usize, to: usize) -> Option<usize> {
    match to.cmp(&from) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some(to),
        std::cmp::Ordering::Greater => Some(to + 1),
    }
}

/// How a track shows in a list: "Artist - Title", or the title alone.
/// A title or an artist of only spaces counts as none: the row would look empty.
pub fn label(t: &TrackInfo) -> String {
    let (artist, title) = (t.artist.trim(), t.title.trim());
    match (artist.is_empty(), title.is_empty()) {
        (_, true) => msg!("track-no-title"),
        (true, false) => title.to_string(),
        (false, false) => format!("{artist} - {title}"),
    }
}

/// The length of a track as shown, empty when the speaker didn't say.
pub fn length(t: &TrackInfo) -> String {
    t.duration.filter(|d| *d > Duration::ZERO).map(clock).unwrap_or_default()
}

/// "3 tracks", "1 track".
pub fn tracks(n: usize) -> String {
    msg!("track-count", count = (n as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_title_or_artist_of_only_spaces_counts_as_none() {
        let track = |artist: &str, title: &str| TrackInfo { artist: artist.into(), title: title.into(), ..Default::default() };
        assert_eq!(label(&track("Band", "  \t ")), msg!("track-no-title"), "spaces are no title");
        assert_eq!(label(&track("", "   ")), msg!("track-no-title"));
        assert_eq!(label(&track("   ", "Song")), "Song", "spaces are no artist");
        assert_eq!(label(&track(" Band ", " Song ")), "Band - Song", "the spaces around are not shown");
        assert_eq!(label(&track("", "Song")), "Song");
    }

    #[test]
    fn one_number_or_a_range_is_read() {
        assert_eq!(parse_block("3").unwrap(), Block { first: 3, last: 3 });
        assert_eq!(parse_block(" 3-5 ").unwrap(), Block { first: 3, last: 5 });
        assert_eq!(parse_block("3 - 5").unwrap().count(), 3);
        assert_eq!(parse_block("4-4").unwrap().count(), 1);
    }

    #[test]
    fn numbers_that_cant_be_tracks_say_what_to_type_instead() {
        for bad in ["0", "", "x", "-2", "3-", "-", "1.5", "0-2", "3-0"] {
            let e = parse_block(bad).unwrap_err();
            assert!(e.contains("sonostune queue") || e.contains("range"), "{bad:?}: {e}");
        }
        assert!(parse_block("5-3").unwrap_err().contains("like 3-5"));
        assert!(parse_block("0").unwrap_err().starts_with("Track numbers start at 1"));
        assert!(parse_number("-1").unwrap_err().contains("Couldn't read \"-1\""));
    }

    #[test]
    fn move_takes_two_numbers_with_or_without_the_word_to() {
        assert_eq!(parse_move(&w(&["5", "to", "2"])).unwrap(), (5, 2));
        assert_eq!(parse_move(&w(&["5", "TO", "2"])).unwrap(), (5, 2));
        assert_eq!(parse_move(&w(&["5", "2"])).unwrap(), (5, 2));
        for bad in [&["5"][..], &["5", "into", "2"], &[], &["1", "to", "2", "3"]] {
            assert!(parse_move(&w(bad)).unwrap_err().contains("queue move 5 to 2"), "{bad:?}");
        }
        assert!(parse_move(&w(&["5", "to"])).is_err());
        assert!(parse_move(&w(&["0", "to", "2"])).is_err());
        assert!(parse_move(&w(&["5", "to", "x"])).is_err());
    }

    #[test]
    fn insert_before_is_counted_before_the_move() {
        assert_eq!(insert_before(5, 2), Some(2), "up: in front of what is in 2 now");
        assert_eq!(insert_before(2, 5), Some(6), "down: in front of what is in 6 now");
        assert_eq!(insert_before(1, 2), Some(3));
        assert_eq!(insert_before(2, 1), Some(1));
        assert_eq!(insert_before(3, 3), None);
    }

    #[test]
    fn a_track_shows_with_its_artist_and_length() {
        let t = TrackInfo { title: "So What".into(), artist: "Miles Davis".into(), duration: Some(Duration::from_secs(562)), ..Default::default() };
        assert_eq!((label(&t).as_str(), length(&t).as_str()), ("Miles Davis - So What", "9:22"));
        let t = TrackInfo { title: "So What".into(), ..Default::default() };
        assert_eq!((label(&t).as_str(), length(&t).as_str()), ("So What", ""));
        assert_eq!(label(&TrackInfo::default()), "(no title)");
        assert_eq!(tracks(1), "1 track");
        assert_eq!(tracks(0), "0 tracks");
    }
}
