//! The speaker's queue as the speaker words it: what to ask to read it and to
//! change it, and how to read its answer. Pure text in, pure text out, so every
//! body we send is tested without a speaker.
//!
//! Tracks are counted from 1, the way the speaker counts them and the way a
//! person sees them. The speaker's "update id" says which state of the queue a
//! read was about; an edit carries it back so a queue that changed in between
//! is turned down instead of the wrong track going.

use super::library::{blocks, decode};
use super::xml::{attr, elements, escape, tag, tag_raw};
use crate::app::ports::QueuePage;
use crate::domain::now::parse_clock;
use crate::domain::tracklist::TrackInfo;
use crate::i18n::msg;
use crate::R;

/// The arguments to read `count` tracks from track `start` (counted from 1).
/// The filter is "*": the speaker leaves out the length unless asked for everything.
pub fn browse_args(start: usize, count: usize) -> String {
    format!(
        "<ObjectID>Q:0</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><Filter>*</Filter><StartingIndex>{}</StartingIndex><RequestedCount>{count}</RequestedCount><SortCriteria></SortCriteria>",
        start.saturating_sub(1)
    )
}

/// One page of the queue. Every item counts, even one we can't make much of,
/// so the numbers after it stay right.
pub fn page(body: &str) -> R<QueuePage> {
    let didl = tag(body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
    let tracks: Vec<TrackInfo> = blocks(&didl).into_iter().map(track).collect();
    let number = |name: &str| tag(body, name).and_then(|v| v.trim().parse::<u64>().ok());
    let update_id = number("UpdateID").ok_or_else(|| msg!("upnp-reply-missing", tag = "UpdateID", action = "Browse"))?;
    Ok(QueuePage { total: number("TotalMatches").map_or(tracks.len(), |n| n as usize), tracks, update_id })
}

fn track(block: &str) -> TrackInfo {
    let text = |name: &str| tag_raw(block, name).map(|t| decode(t).trim().to_string()).unwrap_or_default();
    let artist = Some(text("dc:creator")).filter(|a| !a.is_empty()).unwrap_or_else(|| text("upnp:artist"));
    let duration = elements(block, "res").first().and_then(|r| attr(r, "duration")).and_then(|d| parse_clock(&d));
    TrackInfo { title: text("dc:title"), artist, album: text("upnp:album"), duration }
}

/// The action and arguments that take `count` tracks out from track `first`:
/// one track by its id, a block as a range.
pub fn remove_action(first: usize, count: usize, update_id: u64) -> (&'static str, String) {
    if count == 1 {
        return ("RemoveTrackFromQueue", format!("<InstanceID>0</InstanceID><ObjectID>Q:0/{first}</ObjectID><UpdateID>{update_id}</UpdateID>"));
    }
    ("RemoveTrackRangeFromQueue", format!("<InstanceID>0</InstanceID><UpdateID>{update_id}</UpdateID><StartingIndex>{first}</StartingIndex><NumberOfTracks>{count}</NumberOfTracks>"))
}

pub fn move_args(first: usize, count: usize, before: usize, update_id: u64) -> String {
    format!("<InstanceID>0</InstanceID><StartingIndex>{first}</StartingIndex><NumberOfTracks>{count}</NumberOfTracks><InsertBefore>{before}</InsertBefore><UpdateID>{update_id}</UpdateID>")
}

pub fn seek_args(number: usize) -> String {
    format!("<InstanceID>0</InstanceID><Unit>TRACK_NR</Unit><Target>{number}</Target>")
}

/// An empty ObjectID makes a new playlist.
pub fn save_args(name: &str) -> String {
    format!("<InstanceID>0</InstanceID><Title>{}</Title><ObjectID></ObjectID>", escape(name))
}

/// The track number in a GetPositionInfo reply: 0 means none.
pub fn position_track(body: &str) -> Option<usize> {
    tag(body, "Track").and_then(|v| v.trim().parse().ok()).filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const NS: &str = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"";

    fn item(n: usize, title: &str, artist: &str, secs: Option<&str>) -> String {
        let dur = secs.map(|s| format!(" duration=\"{s}\"")).unwrap_or_default();
        format!(
            "<item id=\"Q:0/{n}\" parentID=\"Q:0\" restricted=\"true\"><res protocolInfo=\"x-file-cifs:*:audio/mpeg:*\"{dur}>x-file-cifs://nas/{n}.mp3</res>\
<upnp:albumArtURI>/getaa?u=x</upnp:albumArtURI><dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class><dc:creator>{}</dc:creator><upnp:album>Album {n}</upnp:album></item>",
            escape(title),
            escape(artist)
        )
    }

    fn reply(items: &str, total: usize, update: &str) -> String {
        format!(
            "<Result>{}</Result><NumberReturned>1</NumberReturned><TotalMatches>{total}</TotalMatches><UpdateID>{update}</UpdateID>",
            escape(&format!("<DIDL-Lite {NS}>{items}</DIDL-Lite>"))
        )
    }

    #[test]
    fn the_queue_is_read_with_titles_artists_albums_lengths_and_the_update_id() {
        let items = format!("{}{}", item(1, "So What & more", "Miles Davis", Some("0:09:22")), item(2, "Blue in Green", "Miles Davis", Some("0:05:37.500")));
        let p = page(&reply(&items, 12, "41")).unwrap();
        assert_eq!((p.total, p.update_id, p.tracks.len()), (12, 41, 2));
        assert_eq!(p.tracks[0].title, "So What & more");
        assert_eq!((p.tracks[0].artist.as_str(), p.tracks[0].album.as_str()), ("Miles Davis", "Album 1"));
        assert_eq!(p.tracks[0].duration, Some(Duration::from_secs(562)));
        assert_eq!(p.tracks[1].duration, Some(Duration::from_secs(337)));
    }

    #[test]
    fn an_item_we_cant_make_much_of_still_takes_its_place_in_the_numbering() {
        let odd = "<item id=\"Q:0/2\" parentID=\"Q:0\"><upnp:class>object.item</upnp:class></item>";
        let items = format!("{}{odd}{}", item(1, "A", "X", None), item(3, "C", "X", None));
        let p = page(&reply(&items, 3, "1")).unwrap();
        assert_eq!(p.tracks.len(), 3, "the odd one is kept, or every number after it would be off by one");
        assert_eq!((p.tracks[1].title.as_str(), p.tracks[2].title.as_str()), ("", "C"));
        assert_eq!(p.tracks[0].duration, None);
    }

    #[test]
    fn an_artist_comes_from_creator_or_from_the_artist_tag() {
        let one = "<item id=\"Q:0/1\"><res>x://a</res><dc:title>T</dc:title><upnp:artist>Only Artist</upnp:artist></item>";
        assert_eq!(page(&reply(one, 1, "1")).unwrap().tracks[0].artist, "Only Artist");
    }

    #[test]
    fn a_reply_without_an_update_id_or_result_is_an_error_not_an_empty_queue() {
        assert!(page("<NumberReturned>0</NumberReturned><TotalMatches>0</TotalMatches>").unwrap_err().to_string().contains("Result"));
        let no_id = format!("<Result>{}</Result><TotalMatches>0</TotalMatches>", escape(&format!("<DIDL-Lite {NS}></DIDL-Lite>")));
        assert!(page(&no_id).unwrap_err().to_string().contains("UpdateID"));
        assert_eq!(page(&reply("", 0, "9")).unwrap(), QueuePage { tracks: vec![], total: 0, update_id: 9 });
    }

    #[test]
    fn reading_asks_for_everything_from_a_zero_based_index() {
        let a = browse_args(1, 100);
        assert_eq!(tag(&a, "ObjectID").as_deref(), Some("Q:0"));
        assert_eq!(tag(&a, "Filter").as_deref(), Some("*"));
        assert_eq!((tag(&a, "StartingIndex").as_deref(), tag(&a, "RequestedCount").as_deref()), (Some("0"), Some("100")));
        assert_eq!(tag(&browse_args(101, 100), "StartingIndex").as_deref(), Some("100"));
    }

    #[test]
    fn one_track_goes_by_its_id_and_a_block_as_a_range_both_with_the_update_id() {
        let (action, args) = remove_action(3, 1, 41);
        assert_eq!(action, "RemoveTrackFromQueue");
        assert_eq!(tag(&args, "ObjectID").as_deref(), Some("Q:0/3"));
        assert_eq!(tag(&args, "UpdateID").as_deref(), Some("41"));
        let (action, args) = remove_action(3, 4, 41);
        assert_eq!(action, "RemoveTrackRangeFromQueue");
        assert_eq!((tag(&args, "StartingIndex").as_deref(), tag(&args, "NumberOfTracks").as_deref(), tag(&args, "UpdateID").as_deref()), (Some("3"), Some("4"), Some("41")));
        assert!(!args.contains("<UpdateID>0<") && !remove_action(1, 1, 5).1.contains("<UpdateID>0<"), "0 would mean 'whatever it is now': the check is the point");
    }

    #[test]
    fn a_move_names_the_block_where_it_goes_and_the_update_id() {
        let a = move_args(5, 1, 2, 7);
        assert_eq!(a, "<InstanceID>0</InstanceID><StartingIndex>5</StartingIndex><NumberOfTracks>1</NumberOfTracks><InsertBefore>2</InsertBefore><UpdateID>7</UpdateID>");
    }

    #[test]
    fn saving_escapes_the_name_and_leaves_the_object_id_empty() {
        let a = save_args("Jazz & <Blues> \"live\"");
        assert!(a.contains("<Title>Jazz &amp; &lt;Blues&gt; &quot;live&quot;</Title><ObjectID></ObjectID>"), "{a}");
        assert_eq!(tag(&a, "Title").as_deref(), Some("Jazz & <Blues> \"live\""));
    }

    #[test]
    fn playing_a_track_seeks_by_track_number() {
        assert_eq!(seek_args(4), "<InstanceID>0</InstanceID><Unit>TRACK_NR</Unit><Target>4</Target>");
    }

    #[test]
    fn the_current_track_is_the_number_in_the_position_reply_and_zero_is_none() {
        assert_eq!(position_track("<Track>7</Track><TrackDuration>0:03:00</TrackDuration>"), Some(7));
        assert_eq!(position_track("<Track>0</Track>"), None);
        assert_eq!(position_track("<Track>NOT_IMPLEMENTED</Track>"), None);
        assert_eq!(position_track("nothing"), None);
    }
}
