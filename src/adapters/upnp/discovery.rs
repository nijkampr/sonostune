//! Finding speakers: an SSDP search, then the room layout from the first
//! speaker that answers. Sonos lists every room's main unit there and marks
//! satellites (a sub, surrounds, the second half of a stereo pair) as
//! invisible, so we never end up controlling a sub by accident.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use super::http::{get, soap, PORT, TOPOLOGY};
use super::xml::{attr, elements, tag};
use crate::app::ports::Network;
use crate::domain::Player;
use crate::R;

pub struct UpnpNetwork;

impl Network for UpnpNetwork {
    fn find(&self) -> R<Vec<Player>> {
        let answered = ssdp(Duration::from_secs(2))?;
        for addr in &answered {
            if let Ok(rooms) = rooms(addr) {
                if !rooms.is_empty() {
                    return Ok(rooms);
                }
            }
        }
        // no room layout to go on: every speaker that answered, as itself
        Ok(answered.iter().filter_map(|a| describe(a).ok()).collect())
    }

    fn resolve(&self, address: &str) -> R<Player> {
        let own = describe(address)?;
        let rooms = rooms(address).unwrap_or_default();
        let main = rooms.iter().find(|p| p.uuid == own.uuid).or_else(|| rooms.iter().find(|p| p.room == own.room));
        Ok(main.cloned().unwrap_or(own))
    }
}

/// One answer to an SSDP search.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    /// The address it came from.
    pub from: String,
    /// What it said, as text.
    pub text: String,
    /// The address of its description, when it gave one.
    pub location: Option<String>,
}

/// An answer to a search: the text and its Location header.
pub fn answer(text: &str, from: &str) -> Answer {
    let location = text
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("location")).map(|(_, v)| v.trim().to_string()))
        .filter(|l| !l.is_empty());
    Answer { from: from.to_string(), text: text.to_string(), location }
}

/// Search the network for devices of type `st` and collect what answers for `wait`.
/// Nothing is trusted here: the caller checks each answer. At most 256 answers are kept.
pub fn msearch(st: &str, wait: Duration) -> R<Vec<Answer>> {
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.set_read_timeout(Some(Duration::from_millis(300)))?;
    let msg = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {st}\r\n\r\n");
    for _ in 0..2 {
        let _ = sock.send_to(msg.as_bytes(), "239.255.255.250:1900");
    }
    let mut found = Vec::new();
    let mut buf = [0u8; 2048];
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline && found.len() < 256 {
        if let Ok((n, src)) = sock.recv_from(&mut buf) {
            found.push(answer(&String::from_utf8_lossy(&buf[..n]), &src.ip().to_string()));
        }
    }
    Ok(found)
}

/// Addresses of the Sonos speakers that answer a search. Other UPnP devices
/// (a TV, a light bridge) answer too and are left out.
fn ssdp(wait: Duration) -> R<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    for a in msearch("urn:schemas-upnp-org:device:ZonePlayer:1", wait)? {
        if !a.text.to_lowercase().contains("sonos") {
            continue;
        }
        let addr = a
            .location
            .as_deref()
            .and_then(address_of)
            // only trust a Location that points back at the device that answered
            .filter(|l| crate::adapters::upnp::http::endpoint(l).0 == a.from)
            .unwrap_or_else(|| a.from.clone());
        if !found.contains(&addr) {
            found.push(addr);
        }
    }
    Ok(found)
}

/// `http://192.168.1.20:1400/xml/...` to `192.168.1.20`; another port is kept.
pub fn address_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let hostport = rest.split('/').next()?;
    if hostport.is_empty() {
        return None;
    }
    Some(match hostport.rsplit_once(':') {
        Some((h, p)) if p == PORT.to_string() && !h.contains(':') => h.to_string(),
        _ => hostport.to_string(),
    })
}

/// A speaker's own identity, from its device description.
pub fn describe(address: &str) -> R<Player> {
    let body = get(address, "/xml/device_description.xml", Duration::from_millis(1500))?;
    let uuid = tag(&body, "UDN").unwrap_or_default().replace("uuid:", "");
    if uuid.is_empty() {
        return Err(format!("{address} doesn't look like a Sonos speaker").into());
    }
    let room = tag(&body, "roomName")
        .filter(|s| !s.is_empty())
        .or_else(|| tag(&body, "friendlyName"))
        .unwrap_or_else(|| address.to_string());
    Ok(Player { address: address.to_string(), uuid, room })
}

/// The room layout as one speaker reports it.
pub fn topology(address: &str) -> R<String> {
    let b = soap(address, TOPOLOGY, "GetZoneGroupState", "")?;
    tag(&b, "ZoneGroupState").ok_or_else(|| "no room layout in the reply".into())
}

/// Every room's main unit, from the room layout.
pub fn rooms(address: &str) -> R<Vec<Player>> {
    Ok(rooms_in(&topology(address)?))
}

pub fn rooms_in(layout: &str) -> Vec<Player> {
    elements(layout, "ZoneGroupMember")
        .into_iter()
        .filter(|m| attr(m, "Invisible").as_deref() != Some("1"))
        // a Boost or Bridge has no sound: never a room to join
        .filter(|m| attr(m, "IsZoneBridge").as_deref() != Some("1"))
        .filter_map(|m| {
            Some(Player {
                address: address_of(&attr(m, "Location")?)?,
                uuid: attr(m, "UUID")?,
                room: attr(m, "ZoneName").unwrap_or_default(),
            })
        })
        .collect()
}

/// Which satellites a room's main unit has: (a sub, surround speakers).
/// None when the layout doesn't list that speaker.
pub fn satellites(layout: &str, uuid: &str) -> Option<(bool, bool)> {
    let me = elements(layout, "ZoneGroupMember").into_iter().find(|m| attr(m, "UUID").as_deref() == Some(uuid))?;
    // "RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR;RINCON_D:RR"
    let map = attr(me, "HTSatChanMapSet").or_else(|| attr(me, "ChannelMapSet")).unwrap_or_default();
    let chans: Vec<&str> = map.split(';').filter_map(|e| e.split_once(':')).flat_map(|(_, c)| c.split(',')).collect();
    Some((chans.contains(&"SW"), chans.contains(&"LR") || chans.contains(&"RR")))
}

/// The names of the other rooms in the same group as the room whose main
/// unit has `uuid`, in layout order. Hidden units (a sub, surrounds, the
/// second half of a stereo pair) are not rooms of their own. None when the
/// layout doesn't list that speaker.
pub fn group_mates(layout: &str, uuid: &str) -> Option<Vec<String>> {
    // every group starts at "<ZoneGroup " (the trailing space keeps out "<ZoneGroups>" and "<ZoneGroupMember ")
    layout.split("<ZoneGroup ").skip(1).find_map(|group| {
        let members = elements(group, "ZoneGroupMember");
        let me = members.iter().find(|m| attr(m, "UUID").as_deref() == Some(uuid))?;
        let mine = attr(me, "ZoneName").unwrap_or_default();
        let mut mates: Vec<String> = Vec::new();
        for m in &members {
            let name = attr(m, "ZoneName").unwrap_or_default();
            if attr(m, "Invisible").as_deref() == Some("1") || name.is_empty() || name == mine || mates.contains(&name) {
                continue;
            }
            mates.push(name);
        }
        Some(mates)
    })
}

/// The main unit that leads the group the speaker `uuid` is in. None when the
/// layout doesn't list that speaker.
pub fn coordinator_of(layout: &str, uuid: &str) -> Option<String> {
    layout.split("<ZoneGroup ").skip(1).find_map(|group| {
        let listed = elements(group, "ZoneGroupMember").iter().any(|m| attr(m, "UUID").as_deref() == Some(uuid));
        // the group's own attributes start the text, so the key needs the space an element would give it
        if listed { attr(&format!(" {group}"), "Coordinator") } else { None }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &str = r#"<ZoneGroupState><ZoneGroups>
<ZoneGroup Coordinator="RINCON_BAR01400" ID="RINCON_BAR01400:1">
<ZoneGroupMember UUID="RINCON_BAR01400" Location="http://192.0.2.49:1400/xml/device_description.xml" ZoneName="Living Room" HTSatChanMapSet="RINCON_BAR01400:LF,RF;RINCON_SUB01400:SW">
<Satellite UUID="RINCON_SUB01400" Location="http://192.0.2.50:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1"/>
</ZoneGroupMember></ZoneGroup>
<ZoneGroup Coordinator="RINCON_L01400" ID="RINCON_L01400:2">
<ZoneGroupMember UUID="RINCON_L01400" Location="http://192.0.2.60:1400/xml/device_description.xml" ZoneName="Kitchen &amp; Dining" ChannelMapSet="RINCON_L01400:LF,LF;RINCON_R01400:RF,RF"/>
<ZoneGroupMember UUID="RINCON_R01400" Location="http://192.0.2.61:1400/xml/device_description.xml" ZoneName="Kitchen &amp; Dining" Invisible="1"/>
</ZoneGroup></ZoneGroups></ZoneGroupState>"#;

    #[test]
    fn the_coordinator_is_the_groups_own() {
        let g = r#"<ZoneGroups><ZoneGroup Coordinator="RINCON_B" ID="RINCON_B:3"><ZoneGroupMember UUID="RINCON_A" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_B" ZoneName="Den"/></ZoneGroup><ZoneGroup Coordinator="RINCON_Z" ID="RINCON_Z:1"><ZoneGroupMember UUID="RINCON_Z" ZoneName="Office"/></ZoneGroup></ZoneGroups>"#;
        assert_eq!(coordinator_of(g, "RINCON_A").as_deref(), Some("RINCON_B"), "a member is led by the other room");
        assert_eq!(coordinator_of(g, "RINCON_B").as_deref(), Some("RINCON_B"));
        assert_eq!(coordinator_of(g, "RINCON_Z").as_deref(), Some("RINCON_Z"), "alone: itself");
        assert_eq!(coordinator_of(g, "RINCON_NOPE"), None);
        assert_eq!(coordinator_of("", "RINCON_A"), None);
    }

    #[test]
    fn a_boost_or_bridge_is_not_a_room() {
        let bridge = r#"<ZoneGroup Coordinator="RINCON_BR" ID="RINCON_BR:1"><ZoneGroupMember UUID="RINCON_BR" Location="http://192.0.2.70:1400/xml/device_description.xml" ZoneName="Boost" IsZoneBridge="1"/></ZoneGroup>"#;
        let g = LAYOUT.replace("</ZoneGroups>", &format!("{bridge}</ZoneGroups>"));
        let names: Vec<String> = rooms_in(&g).into_iter().map(|p| p.room).collect();
        assert_eq!(names, ["Living Room", "Kitchen & Dining"]);
    }

    #[test]
    fn the_coordinator_is_found_from_hidden_members_too() {
        assert_eq!(coordinator_of(LAYOUT, "RINCON_BAR01400").as_deref(), Some("RINCON_BAR01400"), "a soundbar with a sub");
        assert_eq!(coordinator_of(LAYOUT, "RINCON_R01400").as_deref(), Some("RINCON_L01400"), "the hidden half of a pair");
        assert_eq!(coordinator_of(LAYOUT, "RINCON_SUB01400"), None, "a satellite is not a room of its own");
    }

    #[test]
    fn rooms_are_main_units_only() {
        let r = rooms_in(LAYOUT);
        let names: Vec<(&str, &str)> = r.iter().map(|p| (p.room.as_str(), p.address.as_str())).collect();
        assert_eq!(names, [("Living Room", "192.0.2.49"), ("Kitchen & Dining", "192.0.2.60")]);
    }

    #[test]
    fn satellites_come_from_the_channel_map() {
        assert_eq!(satellites(LAYOUT, "RINCON_BAR01400"), Some((true, false)));
        assert_eq!(satellites(LAYOUT, "RINCON_L01400"), Some((false, false)), "a stereo pair is not surrounds");
        assert_eq!(satellites(LAYOUT, "RINCON_NOPE"), None);
        let full = r#"<ZoneGroupMember UUID="X" HTSatChanMapSet="X:LF,RF;S:SW;L:LR;R:RR"/>"#;
        assert_eq!(satellites(full, "X"), Some((true, true)));
    }

    fn group(members: &str) -> String {
        format!(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A" ID="RINCON_A:1">{members}</ZoneGroup><ZoneGroup Coordinator="RINCON_Z" ID="RINCON_Z:9"><ZoneGroupMember UUID="RINCON_Z" ZoneName="Elsewhere"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#)
    }

    #[test]
    fn a_room_on_its_own_has_no_mates() {
        assert_eq!(group_mates(LAYOUT, "RINCON_BAR01400"), Some(vec![]));
        assert_eq!(group_mates(LAYOUT, "RINCON_L01400"), Some(vec![]), "the hidden half of a stereo pair is not a mate");
    }

    #[test]
    fn grouped_rooms_are_listed_in_layout_order() {
        let one = group(r#"<ZoneGroupMember UUID="RINCON_A" ZoneName="Living Room"/><ZoneGroupMember UUID="RINCON_B" ZoneName="Kitchen"/>"#);
        assert_eq!(group_mates(&one, "RINCON_A"), Some(vec!["Kitchen".to_string()]));
        assert_eq!(group_mates(&one, "RINCON_B"), Some(vec!["Living Room".to_string()]), "seen from the other room");
        let two = group(r#"<ZoneGroupMember UUID="RINCON_A" ZoneName="Living Room"/><ZoneGroupMember UUID="RINCON_B" ZoneName="Kitchen"/><ZoneGroupMember UUID="RINCON_C" ZoneName="Office"/>"#);
        assert_eq!(group_mates(&two, "RINCON_A"), Some(vec!["Kitchen".to_string(), "Office".to_string()]));
        assert_eq!(group_mates(&two, "RINCON_Z"), Some(vec![]), "another group is not ours");
    }

    #[test]
    fn hidden_units_and_satellites_are_not_mates() {
        let g = group(
            r#"<ZoneGroupMember UUID="RINCON_A" ZoneName="Living Room"><Satellite UUID="RINCON_S" ZoneName="Sub Room"/></ZoneGroupMember><ZoneGroupMember UUID="RINCON_H" ZoneName="Hidden" Invisible="1"/><ZoneGroupMember UUID="RINCON_B" ZoneName="Kitchen"/>"#,
        );
        assert_eq!(group_mates(&g, "RINCON_A"), Some(vec!["Kitchen".to_string()]));
    }

    #[test]
    fn mates_are_unescaped_and_not_repeated() {
        let g = group(
            r#"<ZoneGroupMember UUID="RINCON_A" ZoneName="Living Room"/><ZoneGroupMember UUID="RINCON_B" ZoneName="Kitchen &amp; Dining"/><ZoneGroupMember UUID="RINCON_C" ZoneName="Kitchen &amp; Dining"/><ZoneGroupMember UUID="RINCON_D" ZoneName="Living Room"/>"#,
        );
        assert_eq!(group_mates(&g, "RINCON_A"), Some(vec!["Kitchen & Dining".to_string()]));
    }

    #[test]
    fn an_unknown_speaker_has_no_answer() {
        assert_eq!(group_mates(LAYOUT, "RINCON_NOPE"), None);
        assert_eq!(group_mates("", "RINCON_A"), None);
    }

    #[test]
    fn an_answer_gives_its_location_whatever_the_case_of_the_header() {
        let text = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLocation: http://192.0.2.5:8200/rootDesc.xml\r\nST: x\r\n\r\n";
        assert_eq!(answer(text, "192.0.2.5").location.as_deref(), Some("http://192.0.2.5:8200/rootDesc.xml"));
        assert_eq!(answer("HTTP/1.1 200 OK\r\nlocation:\r\n\r\n", "192.0.2.5").location, None);
        assert_eq!(answer("", "192.0.2.5").location, None);
    }

    #[test]
    fn addresses_from_locations() {
        assert_eq!(address_of("http://192.0.2.49:1400/xml/device_description.xml").as_deref(), Some("192.0.2.49"));
        assert_eq!(address_of("http://127.0.0.1:5555/xml/d.xml").as_deref(), Some("127.0.0.1:5555"));
        assert_eq!(address_of("ftp://x/"), None);
        assert_eq!(address_of("http:///x"), None);
    }
}
