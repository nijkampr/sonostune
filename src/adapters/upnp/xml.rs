//! The little XML Sonos speaks, read and written by hand: no parser needed
//! for flat SOAP replies, and no dependency.

use crate::domain::tracklist::QueueEntry;

/// Escape a value we send.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// The text inside the first `<name>...</name>` (attributes tolerated), unescaped.
pub fn tag(xml: &str, name: &str) -> Option<String> {
    tag_raw(xml, name).map(unescape)
}

/// Like `tag`, but the text as written, not unescaped.
pub fn tag_raw<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let plain = format!("<{name}>");
    let attr = format!("<{name} ");
    let (si, off) = match xml.find(&plain) {
        Some(i) => (i, plain.len()),
        None => {
            let i = xml.find(&attr)?;
            (i, xml[i..].find('>')? + 1)
        }
    };
    let rest = &xml[si + off..];
    let end = rest.find(&format!("</{name}>"))?;
    Some(&rest[..end])
}

/// Every opening `<name ...>` tag, attributes and all.
pub fn elements<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name} ");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open) {
        let start = from + i;
        let Some(len) = xml[start..].find('>') else { break };
        out.push(&xml[start..start + len + 1]);
        from = start + len + 1;
    }
    out
}

/// An attribute's value in an opening tag, unescaped.
pub fn attr(element: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let a = element.find(&key)? + key.len();
    let b = element[a..].find('"')? + a;
    Some(unescape(&element[a..b]))
}

/// Minimal DIDL-Lite metadata, so the Sonos app shows a title.
pub fn didl(title: &str) -> String {
    didl_class(title, "object.item.audioItem.musicTrack")
}

/// The same for a radio stream, which the app shows as a station.
pub fn didl_stream(title: &str) -> String {
    didl_class(title, "object.item.audioItem.audioBroadcast")
}

fn didl_class(title: &str, class: &str) -> String {
    format!(
        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">\
<item id=\"sonostune\" parentID=\"-1\" restricted=\"1\">\
<dc:title>{}</dc:title><upnp:class>{}</upnp:class>\
</item></DIDL-Lite>",
        escape(title),
        class
    )
}

/// A time as DIDL writes it: H:MM:SS.
fn clock(d: std::time::Duration) -> String {
    crate::domain::now::clock_for_speaker(d)
}

/// The metadata for one song in the speaker's queue: the names the Sonos app
/// shows, and the address and type the speaker fetches it by. Every text is
/// escaped, so a title can't add elements of its own.
pub fn didl_track(entry: &QueueEntry, mime: &str, number: usize) -> String {
    let i = &entry.info;
    let creator = if i.artist.is_empty() { String::new() } else { format!("<dc:creator>{}</dc:creator>", escape(&i.artist)) };
    let album = if i.album.is_empty() { String::new() } else { format!("<upnp:album>{}</upnp:album>", escape(&i.album)) };
    let length = i.duration.map(|d| format!(" duration=\"{}\"", clock(d))).unwrap_or_default();
    format!(
        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">\
<item id=\"sonostune-{number}\" parentID=\"-1\" restricted=\"1\">\
<dc:title>{}</dc:title>{creator}{album}<upnp:class>object.item.audioItem.musicTrack</upnp:class>\
<res protocolInfo=\"http-get:*:{}:*\"{length}>{}</res>\
</item></DIDL-Lite>",
        escape(&i.title),
        escape(mime),
        escape(&entry.uri)
    )
}

/// The description of one song from a music server, built from what we read of it (never copied from
/// the server): every text is escaped, so a title can't add elements of its own.
pub fn didl_music(t: &crate::domain::musicserver::Track) -> String {
    let creator = if t.artist.is_empty() { String::new() } else { format!("<dc:creator>{}</dc:creator>", escape(&t.artist)) };
    let album = if t.album.is_empty() { String::new() } else { format!("<upnp:album>{}</upnp:album>", escape(&t.album)) };
    let length = t.duration.map(|d| format!(" duration=\"{}\"", clock(d))).unwrap_or_default();
    format!(
        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">\
<item id=\"{}\" parentID=\"-1\" restricted=\"1\">\
<dc:title>{}</dc:title>{creator}{album}<upnp:class>object.item.audioItem.musicTrack</upnp:class>\
<res protocolInfo=\"{}\"{length}>{}</res>\
</item></DIDL-Lite>",
        escape(&t.id),
        escape(&t.title),
        escape(&t.protocol),
        escape(&t.uri)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_reads_plain_attr_and_prefixed_elements() {
        let x = r#"<a><CurrentValue>7</CurrentValue><r:x foo="1">hi &amp; bye</r:x><dc:title>T</dc:title></a>"#;
        assert_eq!(tag(x, "CurrentValue").as_deref(), Some("7"));
        assert_eq!(tag(x, "r:x").as_deref(), Some("hi & bye"));
        assert_eq!(tag(x, "dc:title").as_deref(), Some("T"));
        assert_eq!(tag(x, "missing"), None);
        assert_eq!(tag("<a>unterminated", "a"), None);
    }

    #[test]
    fn escape_unescape_round_trip() {
        let s = r#"Tom & "Jerry" <it's>"#;
        assert_eq!(unescape(&escape(s)), s);
        assert!(!escape(s).contains('<'));
    }

    #[test]
    fn elements_and_attributes() {
        let x = r#"<G><ZoneGroupMember UUID="A" ZoneName="Tom &amp; Jerry" OtherZoneName="no"/><Satellite UUID="S"/><ZoneGroupMember UUID="B" Invisible="1"></ZoneGroupMember></G>"#;
        let m = elements(x, "ZoneGroupMember");
        assert_eq!(m.len(), 2);
        assert_eq!(attr(m[0], "ZoneName").as_deref(), Some("Tom & Jerry"));
        assert_eq!(attr(m[0], "UUID").as_deref(), Some("A"));
        assert_eq!(attr(m[0], "Invisible"), None);
        assert_eq!(attr(m[1], "Invisible").as_deref(), Some("1"));
    }

    #[test]
    fn titles_with_markup_stay_inside_their_element() {
        let d = didl("a</dc:title><evil/>");
        assert_eq!(tag(&d, "dc:title").as_deref(), Some("a</dc:title><evil/>"));
        assert!(!d.contains("<evil/>"));
    }
    fn entry(title: &str, artist: &str, album: &str, secs: Option<u64>) -> QueueEntry {
        use crate::domain::tracklist::TrackInfo;
        let info = TrackInfo { title: title.into(), artist: artist.into(), album: album.into(), duration: secs.map(std::time::Duration::from_secs) };
        QueueEntry { uri: "http://192.0.2.9:5000/abc/0.flac".into(), info }
    }

    #[test]
    fn a_queue_item_carries_its_names_address_type_and_length() {
        let d = didl_track(&entry("Song", "The Band", "Live", Some(201)), "audio/flac", 7);
        assert_eq!(tag(&d, "dc:title").as_deref(), Some("Song"));
        assert_eq!(tag(&d, "dc:creator").as_deref(), Some("The Band"));
        assert_eq!(tag(&d, "upnp:album").as_deref(), Some("Live"));
        assert_eq!(tag(&d, "upnp:class").as_deref(), Some("object.item.audioItem.musicTrack"));
        assert_eq!(tag(&d, "res").as_deref(), Some("http://192.0.2.9:5000/abc/0.flac"));
        assert!(d.contains("protocolInfo=\"http-get:*:audio/flac:*\" duration=\"0:03:21\""), "{d}");
        assert!(d.contains("id=\"sonostune-7\""));
    }

    #[test]
    fn a_queue_item_leaves_out_what_it_does_not_know() {
        let d = didl_track(&entry("Song", "", "", None), "audio/mpeg", 1);
        assert!(!d.contains("dc:creator") && !d.contains("upnp:album") && !d.contains("duration="), "{d}");
    }

    #[test]
    fn markup_in_tags_cannot_add_elements_to_a_queue_item() {
        let d = didl_track(&entry("a</dc:title><evil/>", "R&B <x>", "\"q\" 'y'", None), "audio/x\"><evil/>", 1);
        assert!(!d.contains("<evil/>") && !d.contains("<x>"), "{d}");
        assert_eq!(tag(&d, "dc:title").as_deref(), Some("a</dc:title><evil/>"));
        assert_eq!(tag(&d, "dc:creator").as_deref(), Some("R&B <x>"));
        assert_eq!(tag(&d, "upnp:album").as_deref(), Some("\"q\" 'y'"));
    }
}
