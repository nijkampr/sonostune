//! Which rooms "pause everywhere" paused, so "resume everywhere" starts only those, and only the ones nobody
//! touched since. A room is remembered by its unit id, with a short fingerprint of what it was playing.
//! The fingerprint is made from the words the speaker showed (source, title, artist, album) and never from
//! the address of the music, which can hold account details. Only the fingerprint is kept, not the words.

use super::now::{clean_text, NowPlaying, Source};

/// Rooms kept at most. A house has a handful; this only stops a broken file from growing.
pub const MAX_KEPT: usize = 64;
/// A pause older than this is not resumed: music coming back a day later would be a surprise.
pub const MAX_AGE_SECS: u64 = 24 * 60 * 60;

/// One room that was paused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paused {
    /// The unit id of the room's main player (the leader, for a group).
    pub uuid: String,
    /// The room's name when it was paused, for messages only.
    pub room: String,
    /// Seconds since 1970 when it was paused.
    pub at: u64,
    /// What `fingerprint` said about what it was playing.
    pub seen: u64,
}

/// A number that is the same for the same song from the same source and differs for another. FNV-1a, so it
/// does not change between runs or versions of Rust. Nothing is read from the address of the music.
pub fn fingerprint(n: &NowPlaying) -> u64 {
    let source = match n.source {
        Source::Tv => "tv",
        Source::LineIn => "line-in",
        Source::Queue => "queue",
        Source::Spotify => "spotify",
        Source::Radio => "radio",
        Source::File => "file",
        Source::Stream => "stream",
        Source::Following(_) => "following",
        Source::Nothing => "nothing",
    };
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in [source, &n.title, &n.artist, &n.album] {
        for b in part.bytes().chain(std::iter::once(0)) {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

/// Is this pause too old to resume?
pub fn expired(p: &Paused, now: u64) -> bool {
    now.saturating_sub(p.at) > MAX_AGE_SECS
}

/// The kept list with `fresh` added: a room that was paused again replaces its old entry, a pause that
/// is too old is dropped, and a list that grew too long loses its oldest.
pub fn merged(kept: &[Paused], fresh: Vec<Paused>, now: u64) -> Vec<Paused> {
    let mut list: Vec<Paused> = kept.iter().filter(|k| !expired(k, now) && !fresh.iter().any(|f| f.uuid == k.uuid)).cloned().collect();
    list.extend(fresh);
    if list.len() > MAX_KEPT {
        list.drain(..list.len() - MAX_KEPT);
    }
    list
}

/// One room per line: unit id, time, fingerprint (in hex), room name, with tabs between.
pub fn to_text(list: &[Paused]) -> String {
    list.iter().map(|p| format!("{}\t{}\t{:x}\t{}\n", clean_text(&p.uuid), p.at, p.seen, clean_text(&p.room))).collect()
}

/// Read it back. A line that doesn't make sense is left out, so any text reads as some list.
pub fn from_text(text: &str) -> Vec<Paused> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut list: Vec<Paused> = Vec::new();
    for line in text.lines() {
        let mut f = line.splitn(4, '\t');
        let (Some(uuid), Some(at), Some(seen), Some(room)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
        let (Ok(at), Ok(seen)) = (at.parse::<u64>(), u64::from_str_radix(seen, 16)) else { continue };
        let uuid = clean_text(uuid);
        if uuid.is_empty() || uuid.len() > 64 || list.iter().any(|p| p.uuid == uuid) {
            continue;
        }
        let room: String = clean_text(room).chars().take(80).collect();
        list.push(Paused { uuid, room, at, seen });
        if list.len() == MAX_KEPT {
            break;
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(title: &str, source: Source) -> NowPlaying {
        NowPlaying { title: title.into(), artist: "Band".into(), source, ..Default::default() }
    }

    fn kept(uuid: &str, at: u64) -> Paused {
        Paused { uuid: uuid.into(), room: "Den".into(), at, seen: 7 }
    }

    #[test]
    fn the_fingerprint_follows_the_song_and_the_source_and_ignores_the_address() {
        let a = now("Song", Source::Queue);
        assert_eq!(fingerprint(&a), fingerprint(&now("Song", Source::Queue)));
        assert_ne!(fingerprint(&a), fingerprint(&now("Other", Source::Queue)));
        assert_ne!(fingerprint(&a), fingerprint(&now("Song", Source::Spotify)));
        let with_address = NowPlaying { uri: "x-sonos-spotify:account-bound-secret".into(), ..a.clone() };
        assert_eq!(fingerprint(&a), fingerprint(&with_address), "the address of the music is never part of it");
        // the parts are kept apart: moving a word from the title to the artist is another song
        let moved = NowPlaying { title: "SongBand".into(), artist: String::new(), ..a.clone() };
        assert_ne!(fingerprint(&a), fingerprint(&moved));
    }

    #[test]
    fn text_round_trips() {
        let list = vec![Paused { uuid: "RINCON_1".into(), room: "Living Room".into(), at: 1_700_000_000, seen: 0xdead_beef }, kept("RINCON_2", 5)];
        let text = to_text(&list);
        assert_eq!(from_text(&text), list);
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn a_broken_file_reads_as_what_can_be_read() {
        let text = "\u{feff}RINCON_1\t10\tff\tDen\nnot a line\nRINCON_2\tx\tff\tBad time\nRINCON_3\t10\tzz\tBad hash\n\t10\tff\tNo id\nRINCON_1\t11\tff\tTwice\nRINCON_4\t10\tff\tKit\tchen\n";
        let got = from_text(text);
        assert_eq!(got.iter().map(|p| p.uuid.as_str()).collect::<Vec<_>>(), ["RINCON_1", "RINCON_4"]);
        assert_eq!(got[0].room, "Den", "the first entry for a room wins");
        assert_eq!(from_text("").len(), 0);
    }

    #[test]
    fn a_huge_file_reads_as_at_most_the_limit() {
        let text: String = (0..MAX_KEPT + 20).map(|i| format!("R{i}\t1\t1\tRoom\n")).collect();
        assert_eq!(from_text(&text).len(), MAX_KEPT);
    }

    #[test]
    fn a_pause_expires_after_a_day_and_not_before() {
        let p = kept("A", 1000);
        assert!(!expired(&p, 1000 + MAX_AGE_SECS));
        assert!(expired(&p, 1000 + MAX_AGE_SECS + 1));
        assert!(!expired(&p, 500), "a clock that went back is not an old pause");
    }

    #[test]
    fn merging_replaces_the_same_room_drops_old_pauses_and_keeps_the_rest() {
        let now = 10 * MAX_AGE_SECS;
        let old = kept("OLD", now - MAX_AGE_SECS - 5);
        let other = kept("OTHER", now - 100);
        let again = Paused { seen: 99, ..kept("AGAIN", now - 50) };
        let list = merged(&[old, other.clone(), kept("AGAIN", now - 60)], vec![Paused { at: now, ..again.clone() }], now);
        assert_eq!(list.iter().map(|p| p.uuid.as_str()).collect::<Vec<_>>(), ["OTHER", "AGAIN"]);
        assert_eq!(list[0], other);
        assert_eq!(list[1].seen, 99);
    }

    #[test]
    fn merging_keeps_the_newest_when_the_list_is_too_long() {
        let many: Vec<Paused> = (0..MAX_KEPT + 5).map(|i| kept(&format!("R{i}"), 100)).collect();
        let list = merged(&many, vec![kept("NEW", 100)], 100);
        assert_eq!(list.len(), MAX_KEPT);
        assert_eq!(list.last().unwrap().uuid, "NEW");
    }
}
