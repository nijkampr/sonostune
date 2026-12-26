//! Reading what the speaker's ContentDirectory lists: favourites ("FV:2"),
//! Sonos playlists ("SQ:") and the queue ("Q:0"). The answer is DIDL-Lite
//! (a small XML document) escaped inside the SOAP reply. We read it by hand
//! and keep each entry's address and metadata exactly as the speaker wrote
//! them, because the speaker wants them back as they were to play it.

use super::http::SoapError;
use super::xml::{attr, tag, tag_raw};
use crate::app::ports::SaidNo;
use crate::domain::library::{classify, Entry, Page};
use crate::i18n::msg;
use crate::R;

/// What we ask the speaker to include for each entry.
pub const FILTER: &str = "dc:title,res,dc:creator,upnp:artist,upnp:album,upnp:albumArtURI";

/// The opening tag the speaker would use for a DIDL-Lite document, for when
/// it left it out.
const HEADER: &str = "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">";

/// What a person is told when the speaker answers no to listing its music.
pub fn cant_list() -> String {
    msg!("speaker-cant-list")
}
/// What a person is told when the speaker answers no to playing one.
pub fn cant_play() -> String {
    msg!("speaker-cant-play")
}

/// A listing the speaker turned down: it answered, so it is a no with a next step.
/// Not being able to reach it stays as it is.
pub fn plain_list(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    say(e, &cant_list())
}

/// The same for starting something or changing the queue.
pub fn plain_play(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    say(e, &cant_play())
}

fn say(e: Box<dyn std::error::Error + Send + Sync>, words: &str) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(SaidNo(words.into()))
}

/// What DestroyObject is sent: the speaker's own id of the object to delete (`SQ:5`), the only argument it takes.
pub fn destroy_args(id: &str) -> String {
    format!("<ObjectID>{}</ObjectID>", super::xml::escape(id))
}

/// A delete the speaker turned down: it answered, so it is a no with a next step. Not being able to reach it stays as it is.
pub fn plain_delete(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SoapError>().is_none() {
        return e;
    }
    Box::new(SaidNo(msg!("speaker-playlist-delete-no", command = "sonostune playlists")))
}

/// The body of a Browse answer as a page of entries.
pub fn page(body: &str) -> R<Page> {
    let didl = tag(body, "Result").ok_or_else(|| msg!("upnp-reply-missing", tag = "Result", action = "Browse"))?;
    let entries = entries(&didl);
    let number = |name: &str| tag(body, name).and_then(|v| v.trim().parse::<usize>().ok());
    Ok(Page { returned: number("NumberReturned").unwrap_or(entries.len()), total: number("TotalMatches").unwrap_or(entries.len()), entries })
}

/// Every playable entry in a DIDL-Lite document. One we can't make sense of
/// (no address) is left out; the rest still show.
pub fn entries(didl: &str) -> Vec<Entry> {
    let header = didl.find("<DIDL-Lite").and_then(|i| didl[i..].find('>').map(|j| &didl[i..=i + j])).unwrap_or(HEADER);
    blocks(didl).into_iter().filter_map(|b| entry(header, b)).collect()
}

/// The <item> and <container> elements, whole, in order.
pub(super) fn blocks(didl: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    loop {
        let rest = &didl[from..];
        let next = ["item", "container"]
            .into_iter()
            .flat_map(|n| [format!("<{n} "), format!("<{n}>")].into_iter().filter_map(move |p| rest.find(&p).map(|i| (i, n))))
            .min_by_key(|&(i, _)| i);
        let Some((i, name)) = next else { break };
        // <container id="x"/> is a whole element on its own
        if let Some(gt) = rest[i..].find('>').filter(|&gt| rest[i..i + gt].ends_with('/')) {
            out.push(&rest[i..=i + gt]);
            from += i + gt + 1;
            continue;
        }
        let close = format!("</{name}>");
        let Some(len) = rest[i..].find(&close) else { break };
        let stop = i + len + close.len();
        out.push(&rest[i..stop]);
        from += stop;
    }
    out
}

fn entry(header: &str, block: &str) -> Option<Entry> {
    let uri = res(block)?;
    let id = attr(block.split('>').next().unwrap_or(""), "id").unwrap_or_default();
    let class = tag(block, "upnp:class").unwrap_or_default();
    // a favourite carries a description of what it points at; a Sonos playlist is its own description
    let inner = tag(block, "r:resMD").filter(|m| !m.trim().is_empty());
    let (meta, what) = match &inner {
        Some(m) => (m.clone(), tag(m, "upnp:class").unwrap_or_default()),
        None if class.contains("sonos-favorite") || id.starts_with("FV:") => (String::new(), String::new()),
        None => (format!("{header}{block}</DIDL-Lite>"), class.clone()),
    };
    let text = |name: &str| tag_raw(block, name).map(|t| decode(t).trim().to_string()).unwrap_or_default();
    let artist = Some(text("dc:creator")).filter(|a| !a.is_empty()).unwrap_or_else(|| text("upnp:artist"));
    Some(Entry {
        id,
        title: text("dc:title"),
        artist,
        album: text("upnp:album"),
        art: Some(text("upnp:albumArtURI")).filter(|a| !a.is_empty()),
        service: text("r:description"),
        kind: classify(&uri, &what),
        uri,
        meta,
    })
}

/// The address in the first <res>, unescaped. None when there is none or it is empty.
pub(super) fn res(block: &str) -> Option<String> {
    let open = block.find("<res ").or_else(|| block.find("<res>"))?;
    let tag_end = open + block[open..].find('>')?;
    if block[..tag_end].ends_with('/') {
        return None;
    }
    let end = block[tag_end..].find("</res>")? + tag_end;
    let uri = super::xml::unescape(block[tag_end + 1..end].trim());
    (!uri.is_empty()).then_some(uri)
}

/// A name as the speaker wrote it, with its entities (&amp;, &#39;, &#x27;) read
/// once, in one pass: what an entity turns into is never read again.
pub(super) fn decode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let found = after.find(';').filter(|&j| j <= 8).and_then(|j| {
            let c = match &after[..j] {
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "amp" => '&',
                code => {
                    let digits = code.strip_prefix('#')?;
                    let n = match digits.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => digits.parse().ok()?,
                    };
                    char::from_u32(n)?
                }
            };
            Some((c, j + 1))
        });
        match found {
            Some((c, used)) => {
                out.push(c);
                rest = &after[used..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::upnp::xml::escape;
    use crate::domain::library::{How, Kind};

    const NS: &str = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" xmlns:r=\"urn:schemas-rinconnetworks-com:metadata-1-0/\" xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\"";

    #[test]
    fn a_delete_sends_only_the_object_id_escaped() {
        assert_eq!(destroy_args("SQ:5"), "<ObjectID>SQ:5</ObjectID>");
        // an id never has these in it; if one ever did, it could not break out of its tag
        assert_eq!(destroy_args("SQ:5</ObjectID><x>&"), "<ObjectID>SQ:5&lt;/ObjectID&gt;&lt;x&gt;&amp;</ObjectID>");
    }

    fn doc(items: &str) -> String {
        format!("<DIDL-Lite {NS}>{items}</DIDL-Lite>")
    }

    /// The answer as the speaker sends it: the document escaped once inside <Result>.
    fn browse(items: &str, returned: usize, total: usize) -> String {
        format!(
            "<Result>{}</Result><NumberReturned>{returned}</NumberReturned><TotalMatches>{total}</TotalMatches><UpdateID>7</UpdateID>",
            escape(&doc(items))
        )
    }

    /// A favourite: its own item, with what it points at escaped inside r:resMD.
    fn favourite(id: &str, title: &str, res: &str, kind: &str, md: &str) -> String {
        format!(
            "<item id=\"{id}\" parentID=\"FV:2\" restricted=\"false\"><dc:title>{}</dc:title><upnp:class>object.itemobject.item.sonos-favorite</upnp:class>\
<res protocolInfo=\"x-rincon-playlist:*:*:*\">{}</res><r:type>{kind}</r:type><r:ordinal>1</r:ordinal><r:description>Spotify</r:description>\
<upnp:albumArtURI>/getaa?s=1&amp;u=x-sonos-spotify%3a</upnp:albumArtURI><r:resMD>{}</r:resMD></item>",
            escape(title),
            escape(res),
            escape(md)
        )
    }

    fn inner(id: &str, class: &str, title: &str, desc: &str) -> String {
        format!(
            "<DIDL-Lite {NS}><item id=\"{id}\" parentID=\"-1\" restricted=\"true\"><dc:title>{}</dc:title><upnp:class>{class}</upnp:class>\
<desc id=\"cdudn\" nameSpace=\"urn:schemas-rinconnetworks-com:metadata-1-0/\">{desc}</desc></item></DIDL-Lite>",
            escape(title)
        )
    }

    #[test]
    fn a_radio_favourite_keeps_its_address_and_its_own_description() {
        let md = inner("F00092020s6534", "object.item.audioItem.audioBroadcast", "Radio 2", "SA_RINCON65031_");
        let item = favourite("FV:2/13", "Radio 2", "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0", "instantPlay", &md);
        let p = page(&browse(&item, 1, 1)).unwrap();
        assert_eq!((p.returned, p.total, p.entries.len()), (1, 1, 1));
        let e = &p.entries[0];
        assert_eq!((e.id.as_str(), e.title.as_str()), ("FV:2/13", "Radio 2"));
        assert_eq!(e.uri, "x-sonosapi-stream:s6534?sid=254&flags=8224&sn=0", "the ampersands come back as they were sent");
        assert_eq!(e.meta, md, "the description is handed back byte for byte");
        assert_eq!(e.kind, Kind::Radio);
        assert_eq!(e.how(), How::Direct);
        assert_eq!(e.service, "Spotify");
        assert_eq!(e.art.as_deref(), Some("/getaa?s=1&u=x-sonos-spotify%3a"));
    }

    #[test]
    fn a_spotify_playlist_is_a_container_for_the_queue() {
        let md = inner("1006206cspotify%3aplaylist%3a37i9dQ", "object.container.playlistContainer", "Today's Top Hits", "SA_RINCON2311_X_#Svc2311-0-Token");
        let item = favourite("FV:2/4", "Today's Top Hits", "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a37i9dQ?sid=9&flags=8300&sn=3", "shortcut", &md);
        let e = &page(&browse(&item, 1, 1)).unwrap().entries[0];
        assert_eq!(e.kind, Kind::Playlist);
        assert_eq!(e.how(), How::Queue);
        assert_eq!(e.title, "Today's Top Hits");
        assert!(e.meta.contains("SA_RINCON2311_X_#Svc2311-0-Token"), "the service's sign-in tag survives");
        assert!(e.uri.ends_with("sid=9&flags=8300&sn=3"));
    }

    #[test]
    fn an_album_favourite_and_a_song_favourite() {
        let album = favourite("FV:2/5", "Kind of Blue", "x-rincon-cpcontainer:1004206calbum%3a1", "shortcut", &inner("1004206calbum%3a1", "object.container.album.musicAlbum", "Kind of Blue", "x"));
        let song = favourite("FV:2/6", "So What", "x-sonos-spotify:spotify%3atrack%3a4vLY?sid=9&flags=8224&sn=3", "instantPlay", &inner("00032020spotify%3atrack%3a4vLY", "object.item.audioItem.musicTrack", "So What", "x"));
        let p = page(&browse(&format!("{album}{song}"), 2, 2)).unwrap();
        assert_eq!((p.entries[0].kind, p.entries[0].how()), (Kind::Album, How::Queue));
        assert_eq!((p.entries[1].kind, p.entries[1].how()), (Kind::Song, How::Direct));
    }

    #[test]
    fn a_sonos_playlist_is_its_own_metadata() {
        let item = "<container id=\"SQ:5\" parentID=\"SQ:\" restricted=\"true\"><dc:title>Friday &amp; Saturday</dc:title><upnp:class>object.container.playlistContainer</upnp:class>\
<res protocolInfo=\"file:*:audio/mpegurl:*\">file:///jffs/settings/savedqueues.rsq#5</res></container>";
        let p = page(&browse(item, 1, 1)).unwrap();
        let e = &p.entries[0];
        assert_eq!((e.id.as_str(), e.title.as_str(), e.uri.as_str()), ("SQ:5", "Friday & Saturday", "file:///jffs/settings/savedqueues.rsq#5"));
        assert_eq!((e.kind, e.how()), (Kind::Playlist, How::Queue));
        assert!(e.meta.starts_with("<DIDL-Lite xmlns:dc="), "{}", e.meta);
        assert!(e.meta.contains(item), "the speaker's own entry, untouched");
        assert!(e.meta.ends_with("</DIDL-Lite>"));
    }

    #[test]
    fn odd_escaping_in_names_is_read_the_way_a_person_would() {
        let items = "<item id=\"FV:2/1\" parentID=\"FV:2\"><dc:title>Rock &#38; Roll&#x27;s &quot;Best&quot;</dc:title><upnp:class>object.itemobject.item.sonos-favorite</upnp:class><res>x-sonosapi-stream:s1</res></item>\
<item id=\"FV:2/2\" parentID=\"FV:2\"><dc:title>  &lt;b&gt;Caf&#233; del Mar&lt;/b&gt;  </dc:title><res>x-sonosapi-stream:s2</res></item>";
        let es = page(&browse(items, 2, 2)).unwrap().entries;
        assert_eq!(es[0].title, "Rock & Roll's \"Best\"");
        assert_eq!(es[1].title, "<b>Café del Mar</b>", "markup in a name stays text, trimmed");
        assert_eq!(es[1].meta, "", "a favourite with no description sends none");
        assert_eq!(decode("a &#; b &#x110000; &#12345678; c &#65 &bogus; &"), "a &#; b &#x110000; &#12345678; c &#65 &bogus; &", "what isn't an entity is left alone");
        assert_eq!(decode("&amp;#38; &amp;amp; &#38;amp;"), "&#38; &amp; &amp;", "an entity is read once, never twice");
    }

    #[test]
    fn what_cannot_be_played_is_left_out_and_the_rest_stays() {
        let items = "<item id=\"FV:2/1\"><dc:title>No address</dc:title></item>\
<item id=\"FV:2/2\"><dc:title>Empty address</dc:title><res protocolInfo=\"x\"/></item>\
<item id=\"FV:2/3\"><dc:title>Blank address</dc:title><res protocolInfo=\"x\"> </res></item>\
<item id=\"FV:2/4\"><dc:title>Fine</dc:title><res protocolInfo=\"x\">x-sonosapi-stream:s4</res></item>";
        let p = page(&browse(items, 4, 9)).unwrap();
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.entries[0].title, "Fine");
        assert_eq!((p.returned, p.total), (4, 9), "the speaker's own counts decide the paging");
    }

    #[test]
    fn a_cut_off_document_gives_what_came_before_the_cut() {
        let good = "<item id=\"FV:2/1\"><dc:title>One</dc:title><res>x-sonosapi-stream:s1</res></item>";
        let cut = "<item id=\"FV:2/2\"><dc:title>Two</dc:title><res>x-sonosapi-stream:s2</res>";
        let es = entries(&format!("<DIDL-Lite {NS}>{good}{cut}"));
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].title, "One");
        assert!(entries("").is_empty() && entries("<DIDL-Lite></DIDL-Lite>").is_empty());
    }

    #[test]
    fn an_empty_answer_is_an_empty_page_and_a_missing_result_is_an_error() {
        let p = page("<Result></Result><NumberReturned>0</NumberReturned><TotalMatches>0</TotalMatches>").unwrap();
        assert_eq!((p.entries.len(), p.returned, p.total), (0, 0, 0));
        assert!(page("<NumberReturned>0</NumberReturned>").unwrap_err().to_string().contains("Result"));
        // no counts: what we got is all there is
        let item = "<item id=\"SQ:1\"><dc:title>A</dc:title><res>file:///jffs/settings/savedqueues.rsq#1</res></item>";
        let p = page(&format!("<Result>{}</Result>", escape(&doc(item)))).unwrap();
        assert_eq!((p.returned, p.total), (1, 1));
    }

    #[test]
    fn items_and_containers_come_out_in_the_order_they_were_listed() {
        let items = "<container id=\"SQ:1\"><dc:title>A</dc:title><res>file:///jffs/settings/savedqueues.rsq#1</res></container>\
<item id=\"SQ:2\"><dc:title>B</dc:title><res>x-file-cifs://nas/b.mp3</res></item>\
<container id=\"SQ:3\"><dc:title>C</dc:title><res>file:///jffs/settings/savedqueues.rsq#3</res></container>";
        let titles: Vec<String> = entries(&doc(items)).into_iter().map(|e| e.title).collect();
        assert_eq!(titles, ["A", "B", "C"]);
    }
}
