//! The little XML Sonos speaks, read and written by hand: no parser needed
//! for flat SOAP replies, and no dependency.

/// Escape a value we send.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// The text inside the first `<name>...</name>` (attributes tolerated), unescaped.
pub fn tag(xml: &str, name: &str) -> Option<String> {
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
    Some(unescape(&rest[..end]))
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
    format!(
        "<DIDL-Lite xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\" \
xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\">\
<item id=\"sonostune\" parentID=\"-1\" restricted=\"1\">\
<dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class>\
</item></DIDL-Lite>",
        escape(title)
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
}
