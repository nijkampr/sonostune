//! Finding speakers: an SSDP search, then the room layout from the first
//! speaker that answers. Sonos lists every room's main unit there and marks
//! satellites (a sub, surrounds, the second half of a stereo pair) as
//! invisible, so we never end up controlling a sub by accident.
//!
//! Whatever comes in from the network is checked: only IP numbers on this
//! network are tried, only a few of them, and the whole search has a time limit.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use super::http::{get_within, is_local_address, soap_within, PORT, TOPOLOGY};
use super::xml::{attr, elements, tag};
use crate::app::ports::Network;
use crate::app::upnp_off::{is_off, UpnpOff};
use crate::domain::channels::Channels;
use crate::domain::check::Pairing;
use crate::domain::dropoff::Link;
use crate::domain::now::clean_text;
use crate::domain::tuning::Role;
use crate::domain::Player;
use crate::i18n::msg;
use crate::R;

/// How many speakers we ask about the rooms: a real home has a handful.
const MAX_CANDIDATES: usize = 8;
/// The most time finding rooms may take after the search itself.
const ASK_BUDGET: Duration = Duration::from_secs(10);
/// The most time one speaker gets to answer while we look around.
const ASK_ONE: Duration = Duration::from_secs(3);
/// Where an SSDP search goes.
const SSDP_GROUP: &str = "239.255.255.250:1900";

pub struct UpnpNetwork;

impl Network for UpnpNetwork {
    fn find(&self) -> R<Vec<Player>> {
        // on a phone: with the multicast lock held, and the speakers' own announcements as a second way (app/find.rs)
        crate::app::find::search(crate::app::find::platform(), search_rooms, house)
    }

    fn resolve(&self, address: &str) -> R<Player> {
        let own = describe(address)?;
        let rooms = match rooms(address) {
            Err(e) if is_off(&*e) => return Err(e),
            other => other.unwrap_or_default(),
        };
        let main = rooms.iter().find(|p| p.uuid == own.uuid).or_else(|| rooms.iter().find(|p| p.room == own.room));
        Ok(main.cloned().unwrap_or(own))
    }

    fn house(&self, address: &str) -> R<Vec<Player>> {
        self.house_within(address, ASK_ONE)
    }

    fn house_within(&self, address: &str, within: Duration) -> R<Vec<Player>> {
        // the room layout only: no layout, or an empty one, is an error and never a house of one room
        match house_within(address, within.min(ASK_ONE)) {
            Ok(rooms) if rooms.is_empty() => Err(msg!("upnp-no-layout").into()),
            other => other,
        }
    }
}

/// How long the first search goes on after the first speaker answered: one answer gives the layout of its whole
/// household, so there is no need to wait the full time for the rest.
const FIRST_ANSWER_GRACE: Duration = Duration::from_millis(250);

/// Every room's main player: an SSDP search, then the room layout from the first speaker that answers.
fn search_rooms() -> R<Vec<Player>> {
    let wait = Duration::from_secs(2);
    search_with(|| ssdp_early(wait, FIRST_ANSWER_GRACE), || ssdp(wait), rooms_within, describe_within)
}

/// `search_rooms`, with the two searches and the two questions to a speaker passed in. `first` ends soon after the
/// first speaker answered. `full` waits for every speaker, and only runs when a speaker did answer `first` and none
/// of those gave a room layout. No speaker is asked for the layout twice.
fn search_with(
    first: impl FnOnce() -> R<Vec<String>>,
    full: impl FnOnce() -> R<Vec<String>>,
    rooms: impl Fn(&str, Duration) -> R<Vec<Player>>,
    describe: impl Fn(&str, Duration) -> R<Player>,
) -> R<Vec<Player>> {
    let mut answered = first()?;
    // nobody answered in the whole time, so there is nothing a second search would add but more waiting
    if answered.is_empty() {
        return Ok(Vec::new());
    }
    let mut off = false;
    let mut layout = |addrs: &[String], end: Instant| -> Option<Vec<Player>> {
        for addr in addrs {
            let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
            match rooms(addr, left.min(ASK_ONE)) {
                Ok(rooms) if !rooms.is_empty() => return Some(rooms),
                Err(e) => off |= is_off(&*e),
                Ok(_) => {}
            }
        }
        None
    };
    if let Some(rooms) = layout(&answered, Instant::now() + ASK_BUDGET) {
        return Ok(rooms);
    }
    let more: Vec<String> = full()?.into_iter().filter(|a| !answered.contains(a)).collect();
    let end = Instant::now() + ASK_BUDGET;
    if let Some(rooms) = layout(&more, end) {
        return Ok(rooms);
    }
    // found, and it won't take a control call: not "no speaker", and not a room we could list
    if off {
        return Err(Box::new(UpnpOff));
    }
    // no room layout to go on: every speaker that answered, as itself
    answered.extend(more);
    let mut alone = Vec::new();
    for addr in &answered {
        let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else { break };
        if let Ok(p) = describe(addr, left.min(ASK_ONE)) {
            alone.push(p);
        }
    }
    Ok(alone)
}

/// Every room of the house from the speaker at `address`, from the room layout alone: a speaker that is not a room's
/// main unit (a sub, a surround) is never listed as one. Only an address on this network is asked.
pub fn house(address: &str) -> R<Vec<Player>> {
    house_within(address, ASK_ONE)
}

fn house_within(address: &str, total: Duration) -> R<Vec<Player>> {
    if !is_local_address(address) {
        return Err(crate::app::ports::NotASpeaker(address.to_string()).into());
    }
    rooms_within(address, total)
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

/// Search the network for devices of type `st` and collect what answers for `wait`, in all, on every network
/// connection of this computer (a VPN, Hyper-V or WSL adapter can be the one the speakers are on). On Mac and Linux
/// the connections are listed; Windows has no list here, so it goes by the addresses the system picks toward a few
/// destinations, and a connection none of those routes touch is not searched.
/// Nothing is trusted here: the caller checks each answer. At most 256 answers are kept.
pub fn msearch(st: &str, wait: Duration) -> R<Vec<Answer>> {
    crate::adapters::demo::refuse()?;
    let dest: SocketAddr = SSDP_GROUP.parse()?;
    crate::adapters::demo::refuse_off_computer(&dest.ip().to_string())?;
    msearch_to(st, wait, &local_ipv4s(), dest)
}

/// `msearch`, from each of `sources` (none: wherever the system sends it from) to `dest`. All the searches go out
/// first and all the answers are collected in the one `wait`.
pub fn msearch_to(st: &str, wait: Duration, sources: &[Ipv4Addr], dest: SocketAddr) -> R<Vec<Answer>> {
    msearch_until(st, wait, sources, dest, None)
}

/// `msearch_to`, but with `early`: once the answers so far hold a speaker, the search goes on for that long
/// (so the other speakers on the first answers' heels are in) and then ends, before `wait` is over.
pub fn msearch_until(st: &str, wait: Duration, sources: &[Ipv4Addr], dest: SocketAddr, early: Option<Duration>) -> R<Vec<Answer>> {
    crate::adapters::demo::refuse()?;
    crate::adapters::demo::refuse_off_computer(&dest.ip().to_string())?;
    let msg = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {st}\r\n\r\n");
    let unbound = [Ipv4Addr::UNSPECIFIED];
    let mut socks = Vec::new();
    let mut last_error = None;
    for src in if sources.is_empty() { &unbound[..] } else { sources } {
        match UdpSocket::bind((*src, 0)).and_then(|s| s.set_nonblocking(true).map(|_| s)) {
            Ok(s) => {
                leave_by(&s, *src);
                for _ in 0..2 {
                    let _ = s.send_to(msg.as_bytes(), dest);
                }
                socks.push(s);
            }
            Err(e) => last_error = Some(e),
        }
    }
    if socks.is_empty() {
        return Err(match last_error {
            Some(e) => msg!("discovery-cant-start", why = crate::i18n::io_reason(&e)).into(),
            None => msg!("discovery-cant-start-bare").into(),
        });
    }
    let mut found = Vec::new();
    let mut buf = [0u8; 2048];
    let mut deadline = Instant::now() + wait;
    let mut shortened = false;
    while Instant::now() < deadline && found.len() < 256 {
        let mut any = false;
        for s in &socks {
            while found.len() < 256 && Instant::now() < deadline {
                let Ok((n, src)) = s.recv_from(&mut buf) else { break };
                any = true;
                found.push(answer(&String::from_utf8_lossy(&buf[..n]), &src.ip().to_string()));
            }
        }
        if let (Some(grace), false) = (early, shortened) {
            if !sonos_addresses(&found).is_empty() {
                shortened = true;
                deadline = deadline.min(Instant::now() + grace);
            }
        }
        if !any {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    Ok(found)
}

/// Make a search from `sock` leave by the network connection that has `src`, not by the one the system prefers.
#[cfg(unix)]
fn leave_by(sock: &UdpSocket, src: Ipv4Addr) {
    use std::os::fd::AsRawFd;
    let addr = libc::in_addr { s_addr: u32::from(src).to_be() };
    // SAFETY: the descriptor is open for as long as `sock` is, and the option value is an in_addr of the size we pass.
    let set = unsafe {
        libc::setsockopt(
            sock.as_raw_fd(),
            libc::IPPROTO_IP,
            libc::IP_MULTICAST_IF,
            &addr as *const libc::in_addr as *const libc::c_void,
            std::mem::size_of::<libc::in_addr>() as libc::socklen_t,
        )
    };
    if set != 0 && cfg!(debug_assertions) {
        eprintln!("sonostune: couldn't make the search leave by {src}: {}", std::io::Error::last_os_error());
    }
}

/// Elsewhere the socket is bound to `src`, which is what the system goes by.
#[cfg(not(unix))]
fn leave_by(_sock: &UdpSocket, _src: Ipv4Addr) {}

/// This computer's IPv4 addresses on the networks it is connected to: one per connection, no loopback.
pub fn local_ipv4s() -> Vec<Ipv4Addr> {
    // what the system would pick for a few destinations: finds the connections where the list can't be read.
    // These come first, so the cap never cuts one of them off.
    let mut all = Vec::new();
    for to in ["239.255.255.250:1900", "8.8.8.8:80", "192.168.0.1:80", "192.168.1.1:80", "10.0.0.1:80", "172.16.0.1:80"] {
        if let Some(a) = UdpSocket::bind("0.0.0.0:0").ok().and_then(|s| s.connect(to).ok().and_then(|_| s.local_addr().ok())) {
            if let std::net::IpAddr::V4(v4) = a.ip() {
                all.push(v4);
            }
        }
    }
    all.extend(interface_addresses());
    sources_of(all)
}

/// The addresses worth searching from: no repeats, nothing that isn't a real connection, at most 16.
pub fn sources_of(all: Vec<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = Vec::new();
    for a in all {
        if !a.is_unspecified() && !a.is_loopback() && !a.is_multicast() && !a.is_broadcast() && !out.contains(&a) && out.len() < 16 {
            out.push(a);
        }
    }
    out
}

#[cfg(unix)]
fn interface_addresses() -> Vec<Ipv4Addr> {
    interfaces(true).into_iter().map(|(_, a)| a).collect()
}

/// The IPv4 connections that are up, with their names (`en0`, `utun3`). `multicast_only` leaves out the ones that
/// can't take a search, which is what a search wants; a look for a VPN wants them all.
#[cfg(unix)]
pub fn interfaces(multicast_only: bool) -> Vec<(String, Ipv4Addr)> {
    let mut out = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list` with a chain we only read, then give back with freeifaddrs.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return out;
        }
        let mut at = list;
        while !at.is_null() {
            let i = &*at;
            let flags = i.ifa_flags;
            let wanted = flags & libc::IFF_UP as u32 != 0 && flags & libc::IFF_RUNNING as u32 != 0 && (!multicast_only || flags & libc::IFF_MULTICAST as u32 != 0) && flags & libc::IFF_LOOPBACK as u32 == 0;
            if wanted && !i.ifa_addr.is_null() && (*i.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sin = &*(i.ifa_addr as *const libc::sockaddr_in);
                let name = std::ffi::CStr::from_ptr(i.ifa_name).to_string_lossy().into_owned();
                out.push((name, Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr))));
            }
            at = i.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    out
}

#[cfg(not(unix))]
fn interface_addresses() -> Vec<Ipv4Addr> {
    Vec::new()
}

/// Windows has no list here.
#[cfg(not(unix))]
pub fn interfaces(_multicast_only: bool) -> Vec<(String, Ipv4Addr)> {
    Vec::new()
}

/// Does one of these connections look like a VPN? By the name the system gives it (`utun`, `tun`, `tap`, `wg`, `ppp`,
/// `ipsec`, `tailscale`, `zt`), or an address in the range VPNs hand out (100.64.0.0 to 100.127.255.255). A guess:
/// the report says "may be".
pub fn vpn_looks_on(connections: &[(String, Ipv4Addr)]) -> bool {
    connections.iter().any(|(name, a)| {
        let n = name.to_ascii_lowercase();
        ["utun", "tun", "tap", "wg", "ppp", "ipsec", "tailscale", "zt"].iter().any(|p| n.starts_with(p)) || (a.octets()[0] == 100 && (64..128).contains(&a.octets()[1]))
    })
}

/// `ssdp`, ending `grace` after the first speaker answered.
fn ssdp_early(wait: Duration, grace: Duration) -> R<Vec<String>> {
    crate::adapters::demo::refuse()?;
    let dest: SocketAddr = SSDP_GROUP.parse()?;
    crate::adapters::demo::refuse_off_computer(&dest.ip().to_string())?;
    Ok(sonos_addresses(&msearch_until("urn:schemas-upnp-org:device:ZonePlayer:1", wait, &local_ipv4s(), dest, Some(grace))?))
}

/// Addresses of the Sonos speakers that answer a search. Other UPnP devices
/// (a TV, a light bridge) answer too and are left out.
fn ssdp(wait: Duration) -> R<Vec<String>> {
    Ok(sonos_addresses(&msearch("urn:schemas-upnp-org:device:ZonePlayer:1", wait)?))
}

/// The Sonos speakers among some answers, as addresses we may talk to: from an IP number on this network, at most
/// `MAX_CANDIDATES`, none twice. Anything else (a name, an address on the internet) is left out.
pub fn sonos_addresses(answers: &[Answer]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for a in answers {
        if found.len() >= MAX_CANDIDATES {
            break;
        }
        if !a.text.to_lowercase().contains("sonos") || !is_local_address(&a.from) {
            continue;
        }
        let addr = a
            .location
            .as_deref()
            .and_then(address_of)
            // only trust a Location that points back at the device that answered
            .filter(|l| crate::adapters::upnp::http::endpoint(l).0 == a.from)
            .unwrap_or_else(|| a.from.clone());
        if is_local_address(&addr) && !found.contains(&addr) {
            found.push(addr);
        }
    }
    found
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
    describe_within(address, Duration::from_secs(10))
}

/// `describe`, in no more than `total`.
fn describe_within(address: &str, total: Duration) -> R<Player> {
    let body = get_within(address, "/xml/device_description.xml", Duration::from_millis(1500), total)?;
    let uuid = tag(&body, "UDN").unwrap_or_default().replace("uuid:", "");
    if uuid.is_empty() {
        return Err(crate::app::ports::NotASpeaker(address.to_string()).into());
    }
    // a name that is nothing but hidden characters is no name: the next one, then the address
    let named = |t: &str| tag(&body, t).filter(|s| !clean_text(s).is_empty());
    let room = named("roomName").or_else(|| named("friendlyName")).unwrap_or_else(|| address.to_string());
    Ok(Player::new(address, &uuid, &room))
}

/// The room layout as one speaker reports it.
pub fn topology(address: &str) -> R<String> {
    topology_within(address, Duration::from_secs(10))
}

pub fn topology_within(address: &str, total: Duration) -> R<String> {
    let b = soap_within(address, TOPOLOGY, "GetZoneGroupState", "", total)?;
    tag(&b, "ZoneGroupState").ok_or_else(|| msg!("upnp-no-layout").into())
}

/// Every room's main unit, from the room layout.
pub fn rooms(address: &str) -> R<Vec<Player>> {
    Ok(rooms_in(&topology(address)?))
}

/// Every room's main unit and the unit that leads the room's group (one reading of the layout, within `total`).
pub fn layout_within(address: &str, total: Duration) -> R<(Vec<Player>, Vec<Option<String>>)> {
    let layout = topology_within(address, total)?;
    let rooms = rooms_in(&layout);
    let leads = rooms.iter().map(|p| coordinator_of(&layout, &p.uuid)).collect();
    Ok((rooms, leads))
}

fn rooms_within(address: &str, total: Duration) -> R<Vec<Player>> {
    Ok(rooms_in(&topology_within(address, total)?))
}

pub fn rooms_in(layout: &str) -> Vec<Player> {
    elements(layout, "ZoneGroupMember")
        .into_iter()
        .filter(|m| attr(m, "Invisible").as_deref() != Some("1"))
        // a Boost or Bridge has no sound: never a room to join
        .filter(|m| attr(m, "IsZoneBridge").as_deref() != Some("1"))
        .filter_map(|m| {
            // the layout comes from a device on the network: only addresses on this network are rooms
            let address = address_of(&attr(m, "Location")?).filter(|a| is_local_address(a))?;
            Some(Player::new(&address, &attr(m, "UUID")?, &attr(m, "ZoneName").unwrap_or_default()))
        })
        .collect()
}

/// Which satellites a room's main unit has: (a sub, surround speakers).
/// None when the layout doesn't list that speaker.
pub fn satellites(layout: &str, uuid: &str) -> Option<(bool, bool)> {
    let me = elements(layout, "ZoneGroupMember").into_iter().find(|m| attr(m, "UUID").as_deref() == Some(uuid))?;
    // "RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR,LTR;RINCON_D:RR,RTR". This is a plain "which channels occur" and not the
    // strict reading of `Channels`: whether a control is shown never depends on a map being tidy.
    let map = channel_map(me).unwrap_or_default();
    let chans: Vec<&str> = map.split(';').filter_map(|e| e.split_once(':')).flat_map(|(_, c)| c.split(',')).collect();
    Some((chans.contains(&"SW"), chans.contains(&"LR") || chans.contains(&"RR")))
}

/// The map of who plays which channel, as the room's main unit gives it: "RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR;RINCON_D:RR".
fn channel_map(member: &str) -> Option<String> {
    attr(member, "HTSatChanMapSet").or_else(|| attr(member, "ChannelMapSet"))
}

/// Which speaker does which job in the room whose main unit has `uuid`, from the room layout. Nothing when the layout does not
/// list that speaker or it gives no map; a map that cannot be read says so.
pub fn channels_in(layout: &str, uuid: &str) -> Channels {
    let me = elements(layout, "ZoneGroupMember").into_iter().find(|m| attr(m, "UUID").as_deref() == Some(uuid));
    me.map_or(Channels::None, |m| Channels::read(channel_map(m).as_deref()))
}

/// Where the unit `uuid` is, by the room layout (a main unit, a hidden member or a satellite). None when the layout does
/// not list it or gives an address that is not on this network.
pub fn address_of_unit(layout: &str, uuid: &str) -> Option<String> {
    elements(layout, "ZoneGroupMember").into_iter().chain(elements(layout, "Satellite")).find(|u| attr(u, "UUID").as_deref() == Some(uuid)).and_then(|u| attr(u, "Location")).and_then(|l| address_of(&l)).filter(|a| is_local_address(a))
}

/// A speaker bonded to a room (a sub, a surround, the other half of a pair): its role in the room and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bonded {
    pub role: Role,
    pub address: String,
    /// The unit's id, to find it again if its address changes. Never shown or saved.
    pub uuid: String,
}

/// The speakers bonded to the room whose main unit has `uuid`, in the order the room's own map lists them. The map
/// ("RINCON_A:LF,RF;RINCON_B:SW;RINCON_C:LR;RINCON_D:RR") says which channels each unit has; the unit itself is found
/// among the layout's hidden members and satellites. A unit with no address on this network is left out (the layout
/// comes from a device on the network), and one whose channels we don't know is still listed, as another speaker.
pub fn bonded_in(layout: &str, uuid: &str) -> Vec<Bonded> {
    let members = elements(layout, "ZoneGroupMember");
    let Some(me) = members.iter().copied().find(|m| attr(m, "UUID").as_deref() == Some(uuid)) else { return Vec::new() };
    let map = channel_map(me).unwrap_or_default();
    let units: Vec<&str> = members.iter().copied().chain(elements(layout, "Satellite")).collect();
    let (mut out, mut used, mut others): (Vec<Bonded>, Vec<Role>, u8) = (Vec::new(), vec![Role::Main], 0);
    for (unit, channels) in map.split(';').filter_map(|e| e.split_once(':')) {
        if unit == uuid {
            continue;
        }
        let Some(address) = units.iter().find(|u| attr(u, "UUID").as_deref() == Some(unit)).and_then(|u| attr(u, "Location")).and_then(|l| address_of(&l)).filter(|a| is_local_address(a)) else { continue };
        if out.iter().any(|b| b.address == address) {
            continue;
        }
        let role = Role::of_channels(channels).filter(|r| !used.contains(r)).unwrap_or_else(|| {
            others += 1;
            Role::Other(others)
        });
        used.push(role);
        out.push(Bonded { role, address, uuid: unit.to_string() });
    }
    out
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
        let mine = clean_text(&attr(me, "ZoneName").unwrap_or_default());
        let mut mates: Vec<String> = Vec::new();
        for m in &members {
            let name = clean_text(&attr(m, "ZoneName").unwrap_or_default());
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

/// How the speaker `uuid` is set up with others, from the room layout: a stereo pair, a sub, surrounds, the rooms
/// it plays together with, and whether it is itself only part of a room (a sub, a surround, the second half of a pair).
/// A speaker the layout doesn't list reads as alone and a room of its own.
pub fn pairing_in(layout: &str, uuid: &str) -> Pairing {
    let members = elements(layout, "ZoneGroupMember");
    let member = members.iter().find(|m| attr(m, "UUID").as_deref() == Some(uuid));
    let hidden_member = member.is_some_and(|m| attr(m, "Invisible").as_deref() == Some("1"));
    let satellite = hidden_member || elements(layout, "Satellite").iter().any(|s| attr(s, "UUID").as_deref() == Some(uuid));
    let (sub, surrounds) = satellites(layout, uuid).unwrap_or((false, false));
    // "RINCON_A:LF,LF;RINCON_B:RF,RF": two units share the room's two channels
    let stereo_pair = member.and_then(|m| attr(m, "ChannelMapSet")).is_some_and(|map| pair_units(&map).len() >= 2);
    // the second half of a pair is a hidden unit that holds a channel of a pair, in the map of whichever unit carries it
    // the second half of a pair is a hidden unit that holds the right channel in the map of a pair (a sub in the same map is not a half)
    let pair_half = satellite && members.iter().filter_map(|m| attr(m, "ChannelMapSet")).any(|map| pair_units(&map).len() >= 2 && pair_units(&map).contains(&uuid));
    let pair_partner = member.and_then(|m| attr(m, "ChannelMapSet")).filter(|_| stereo_pair).and_then(|map| pair_units(&map).into_iter().find(|u| *u != uuid).map(str::to_string));
    Pairing { satellite, stereo_pair, sub, surrounds, group: group_mates(layout, uuid).unwrap_or_default(), pair_half, pair_partner }
}

/// The units of a map like "RINCON_A:LF,LF;RINCON_B:RF,RF;RINCON_S:SW" that hold the left or the right channel of a
/// pair. A sub (or anything else) in the same map is left out.
fn pair_units(map: &str) -> Vec<&str> {
    map.split(';').filter_map(|e| e.split_once(':')).filter(|(_, roles)| matches!(*roles, "LF,LF" | "RF,RF")).map(|(u, _)| u).collect()
}

/// How the speaker at `address` is connected, from the room layout: a cable when the layout says the network cable
/// has a link, Wi-Fi when it says Wi-Fi is on, and unknown when it says neither or doesn't list the speaker. Only
/// these two flags are read; a network name is never looked at.
pub fn link_in(layout: &str, address: &str) -> Link {
    let host = address.strip_suffix(&format!(":{PORT}")).unwrap_or(address);
    let ours = |e: &&str| attr(e, "Location").and_then(|l| address_of(&l)).is_some_and(|a| a == host);
    let members = elements(layout, "ZoneGroupMember");
    let satellites = elements(layout, "Satellite");
    let Some(unit) = members.iter().chain(satellites.iter()).copied().find(ours) else { return Link::Unknown };
    if attr(unit, "EthLink").as_deref() == Some("1") {
        Link::Cable
    } else if attr(unit, "WifiEnabled").as_deref() == Some("1") {
        Link::Wifi
    } else {
        Link::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_that_cannot_start_says_why_in_the_language_of_the_run() {
        // an address from the range for examples: this computer never has it, so nothing is sent
        crate::i18n::tests::in_language("nl", || {
            let e = msearch_to("x", Duration::from_millis(10), &[Ipv4Addr::new(192, 0, 2, 1)], "127.0.0.1:9".parse().unwrap()).unwrap_err();
            assert_eq!(e.to_string(), msg!("discovery-cant-start", why = "deze computer zit niet op dat netwerk"));
        });
    }

    const LAYOUT: &str = r#"<ZoneGroupState><ZoneGroups>
<ZoneGroup Coordinator="RINCON_BAR01400" ID="RINCON_BAR01400:1">
<ZoneGroupMember UUID="RINCON_BAR01400" Location="http://192.168.1.49:1400/xml/device_description.xml" ZoneName="Living Room" HTSatChanMapSet="RINCON_BAR01400:LF,RF;RINCON_SUB01400:SW">
<Satellite UUID="RINCON_SUB01400" Location="http://192.168.1.50:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1"/>
</ZoneGroupMember></ZoneGroup>
<ZoneGroup Coordinator="RINCON_L01400" ID="RINCON_L01400:2">
<ZoneGroupMember UUID="RINCON_L01400" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen &amp; Dining" ChannelMapSet="RINCON_L01400:LF,LF;RINCON_R01400:RF,RF"/>
<ZoneGroupMember UUID="RINCON_R01400" Location="http://192.168.1.61:1400/xml/device_description.xml" ZoneName="Kitchen &amp; Dining" Invisible="1"/>
</ZoneGroup></ZoneGroups></ZoneGroupState>"#;

    fn addrs(list: &[&str]) -> R<Vec<String>> {
        Ok(list.iter().map(|a| a.to_string()).collect())
    }

    fn no_describe(_: &str, _: Duration) -> R<Player> {
        panic!("a speaker was asked for its own description")
    }

    #[test]
    fn a_search_that_nobody_answers_is_not_done_twice() {
        let found = search_with(|| addrs(&[]), || panic!("a second search"), |_, _| panic!("nobody to ask"), no_describe).unwrap();
        assert!(found.is_empty());
    }

    #[test]
    fn the_layout_of_a_speaker_that_answered_first_ends_the_search() {
        let found = search_with(|| addrs(&["192.0.2.1"]), || panic!("a second search"), |a, _| Ok(vec![Player::new(a, "RINCON_1", "Kitchen")]), no_describe).unwrap();
        assert_eq!(found[0].room, "Kitchen");
    }

    #[test]
    fn a_first_speaker_without_a_layout_leads_to_the_full_search_and_is_not_asked_again() {
        let asked = std::cell::RefCell::new(Vec::new());
        let rooms = |a: &str, _: Duration| {
            asked.borrow_mut().push(a.to_string());
            Ok(if a == "192.0.2.2" { vec![Player::new(a, "RINCON_2", "Office")] } else { Vec::new() })
        };
        let found = search_with(|| addrs(&["192.0.2.1"]), || addrs(&["192.0.2.1", "192.0.2.2"]), rooms, no_describe).unwrap();
        assert_eq!(found[0].room, "Office");
        assert_eq!(*asked.borrow(), ["192.0.2.1", "192.0.2.2"]);
    }

    #[test]
    fn without_any_layout_every_speaker_that_answered_is_listed_as_itself() {
        let found = search_with(|| addrs(&["192.0.2.1"]), || addrs(&["192.0.2.2", "192.0.2.1"]), |_, _| Err("no".into()), |a, _| Ok(Player::new(a, a, a))).unwrap();
        assert_eq!(found.iter().map(|p| p.address.as_str()).collect::<Vec<_>>(), ["192.0.2.1", "192.0.2.2"]);
    }

    #[test]
    fn a_speaker_that_takes_no_control_calls_is_said_even_when_only_the_first_search_found_it() {
        let e = search_with(|| addrs(&["192.0.2.1"]), || addrs(&[]), |_, _| Err(Box::new(UpnpOff)), no_describe).unwrap_err();
        assert!(is_off(&*e));
    }

    #[test]
    fn pairing_is_read_from_the_layout() {
        // a bar with a sub: the sub is hidden, the bar is the room
        let bar = pairing_in(LAYOUT, "RINCON_BAR01400");
        assert_eq!(bar, Pairing { satellite: false, stereo_pair: false, sub: true, surrounds: false, group: vec![], pair_half: false, pair_partner: None });
        let sub = pairing_in(LAYOUT, "RINCON_SUB01400");
        assert!(sub.satellite && !sub.sub, "the sub is part of the room, not a room");
        // a stereo pair: the left one is the room, the right one is hidden
        let left = pairing_in(LAYOUT, "RINCON_L01400");
        assert!(left.stereo_pair && !left.satellite && !left.sub && !left.surrounds);
        assert_eq!(left.pair_partner.as_deref(), Some("RINCON_R01400"), "the other half, by its unit id");
        let right = pairing_in(LAYOUT, "RINCON_R01400");
        assert!(right.satellite && right.pair_half, "the second half of a pair");
        assert!(!left.pair_half && !sub.pair_half, "a sub is not half of a pair");
        // not listed: alone, a room of its own
        assert_eq!(pairing_in(LAYOUT, "RINCON_NOPE"), Pairing::default());
        // surrounds and a group
        let g = r#"<ZoneGroups><ZoneGroup Coordinator="A" ID="A:1"><ZoneGroupMember UUID="A" ZoneName="Den" HTSatChanMapSet="A:LF,RF;L:LR;R:RR"/><ZoneGroupMember UUID="K" ZoneName="Kitchen"/></ZoneGroup></ZoneGroups>"#;
        let den = pairing_in(g, "A");
        assert!(den.surrounds && !den.sub && !den.stereo_pair);
        assert_eq!(den.group, ["Kitchen"]);
    }

    /// MADE UP ids, REAL shape: the room layout the way an Arc Ultra with a Sub 4 and two Era 300 rears reports itself. The
    /// rears have an upward channel each (LTR and RTR), and each satellite carries a map of its own.
    const ARC_ROOM: &str = r#"<ZoneGroupState><ZoneGroups>
<ZoneGroup Coordinator="RINCON_ARC01400" ID="RINCON_ARC01400:1">
<ZoneGroupMember UUID="RINCON_ARC01400" Location="http://192.168.1.49:1400/xml/device_description.xml" ZoneName="Living Room" HTSatChanMapSet="RINCON_ARC01400:LF,RF;RINCON_SUB01400:SW;RINCON_ERAL01400:LR,LTR;RINCON_ERAR01400:RR,RTR">
<Satellite UUID="RINCON_SUB01400" Location="http://192.168.1.50:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" HTSatChanMapSet="RINCON_ARC01400:LF,RF;RINCON_SUB01400:SW"/>
<Satellite UUID="RINCON_ERAL01400" Location="http://192.168.1.51:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" HTSatChanMapSet="RINCON_ARC01400:LF,RF;RINCON_ERAL01400:LR,LTR"/>
<Satellite UUID="RINCON_ERAR01400" Location="http://192.168.1.52:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" HTSatChanMapSet="RINCON_ARC01400:LF,RF;RINCON_ERAR01400:RR,RTR"/>
</ZoneGroupMember></ZoneGroup>
<ZoneGroup Coordinator="RINCON_K01400" ID="RINCON_K01400:2"><ZoneGroupMember UUID="RINCON_K01400" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/></ZoneGroup>
</ZoneGroups></ZoneGroupState>"#;

    #[test]
    fn the_layout_gives_each_unit_of_a_room_its_job_and_never_changes_anything() {
        let seats = |layout: &str, uuid: &str| channels_in(layout, uuid).seats().iter().map(|s| (s.unit.clone(), s.job.key())).collect::<Vec<_>>();
        assert_eq!(seats(ARC_ROOM, "RINCON_ARC01400"), [("RINCON_ARC01400".to_string(), "front"), ("RINCON_SUB01400".to_string(), "sub"), ("RINCON_ERAL01400".to_string(), "left-rear"), ("RINCON_ERAR01400".to_string(), "right-rear")]);
        // a room with no map, a unit the layout does not list
        assert_eq!(channels_in(ARC_ROOM, "RINCON_K01400"), Channels::None);
        assert_eq!(channels_in(ARC_ROOM, "RINCON_NOPE"), Channels::None);
        // a stereo pair with a sub keeps its map in the other attribute
        let pair = r#"<ZoneGroups><ZoneGroup Coordinator="A"><ZoneGroupMember UUID="A" ZoneName="Den" ChannelMapSet="A:LF,LF;B:RF,RF;S:SW"/></ZoneGroup></ZoneGroups>"#;
        assert_eq!(seats(pair, "A").iter().map(|(_, j)| *j).collect::<Vec<_>>(), ["pair-left", "pair-right", "sub"]);
        // a map that makes no sense is said to be unreadable, and the old readers see no sub and no surrounds in it
        let bad = r#"<ZoneGroups><ZoneGroup Coordinator="A"><ZoneGroupMember UUID="A" ZoneName="Den" HTSatChanMapSet="A:LF,RF;nonsense"/></ZoneGroup></ZoneGroups>"#;
        assert_eq!(channels_in(bad, "A"), Channels::Unreadable);
        assert_eq!(satellites(bad, "A"), Some((false, false)));
        assert_eq!(satellites(ARC_ROOM, "RINCON_ARC01400"), Some((true, true)));
    }

    /// Whether a control is shown (a sub, surrounds, a pair, a bonded speaker's role) must never depend on the new, strict reading
    /// of a map. This keeps the answers main gave before the layout existed, and checks every one of them against the
    /// current code over maps of every shape, among them the real one.
    #[test]
    fn what_decides_the_controls_answers_what_it_answered_before_the_layout_existed() {
        fn old_satellites(map: &str) -> (bool, bool) {
            let chans: Vec<&str> = map.split(';').filter_map(|e| e.split_once(':')).flat_map(|(_, c)| c.split(',')).collect();
            (chans.contains(&"SW"), chans.contains(&"LR") || chans.contains(&"RR"))
        }
        fn old_role(channels: &str) -> Option<Role> {
            let has = |c: &str| channels.split(',').any(|x| x.trim() == c);
            if has("SW") { Some(Role::Sub) } else if has("LR") { Some(Role::LeftRear) } else if has("RR") { Some(Role::RightRear) } else if has("LF") && has("RF") { Some(Role::Main) } else if has("LF") { Some(Role::Left) } else if has("RF") { Some(Role::Right) } else { None }
        }
        fn old_pair_units(map: &str) -> Vec<&str> {
            map.split(';').filter_map(|e| e.split_once(':')).filter(|(_, roles)| matches!(*roles, "LF,LF" | "RF,RF")).map(|(u, _)| u).collect()
        }
        let maps = [
            // the real one, and what each satellite of it carries
            "A:LF,RF;B:SW;C:LR,LTR;D:RR,RTR",
            "A:LF,RF;B:SW",
            "A:LF,RF;C:LR,LTR",
            "A:LF,RF;D:RR,RTR",
            // an Amp driving both rears, bare rears, a pair, a pair with a sub, a bar with a sub
            "A:LF,RF;C:LR,RR",
            "A:LF,RF;C:LR;D:RR",
            "A:LF,LF;B:RF,RF",
            "A:LF,LF;B:RF,RF;S:SW",
            "A:LF,LF;B:RF,RF;S:SW,SW",
            "A:LF,RF,SW",
            "A:LF,RF;S:SW",
            // channels we have no name for, a lone top channel, spaces
            "A:LF,RF;B:XYZ",
            "A:LF,RF;C:LR,XYZ;D:RR",
            "A:LF,RF;C:LTR;D:RTR",
            "A: LF , RF ;B: SW",
            // an entry that cannot be read, a unit twice, a lower case name, an empty entry, an empty map
            "A:LF,RF;nonsense;B:SW",
            "A:LF,RF;B:SW;B:SW",
            "A:LF,RF;B:SW;B:LR",
            "A:lf,rf;B:sw",
            "A:LF,RF;;B:",
            ":",
            "",
        ];
        for map in maps {
            for attribute in ["HTSatChanMapSet", "ChannelMapSet"] {
                let layout = format!(r#"<ZoneGroups><ZoneGroup Coordinator="A"><ZoneGroupMember UUID="A" ZoneName="Den" Location="http://192.168.1.49:1400/x" {attribute}="{map}"/></ZoneGroup></ZoneGroups>"#);
                assert_eq!(satellites(&layout, "A"), Some(old_satellites(map)), "{attribute} {map:?}");
                assert_eq!(satellites(&layout, "NOPE"), None);
            }
            assert_eq!(pair_units(map), old_pair_units(map), "{map:?}");
            for (_, channels) in map.split(';').filter_map(|e| e.split_once(':')) {
                assert_eq!(Role::of_channels(channels), old_role(channels), "{channels:?}");
            }
        }
        // the roles of the bonded speakers, from the real layout and the same map with the rears as one unit
        let roles = |layout: &str| bonded_in(layout, "RINCON_ARC01400").iter().map(|b| b.role).collect::<Vec<_>>();
        assert_eq!(roles(ARC_ROOM), [Role::Sub, Role::LeftRear, Role::RightRear]);
        let amp = ARC_ROOM.replace("RINCON_ERAL01400:LR,LTR;RINCON_ERAR01400:RR,RTR", "RINCON_ERAL01400:LR,RR");
        assert_eq!(roles(&amp), [Role::Sub, Role::LeftRear]);
        assert_eq!(satellites(&amp, "RINCON_ARC01400"), Some((true, true)));
    }

    #[test]
    fn the_speakers_bonded_to_a_room_are_listed_with_their_role_and_address() {
        let b = bonded_in(ARC_ROOM, "RINCON_ARC01400");
        assert_eq!(
            b,
            [
                Bonded { role: Role::Sub, address: "192.168.1.50".into(), uuid: "RINCON_SUB01400".into() },
                Bonded { role: Role::LeftRear, address: "192.168.1.51".into(), uuid: "RINCON_ERAL01400".into() },
                Bonded { role: Role::RightRear, address: "192.168.1.52".into(), uuid: "RINCON_ERAR01400".into() },
            ]
        );
        // a room with nothing bonded, a speaker the layout doesn't list, and a bonded unit asked for itself
        assert!(bonded_in(ARC_ROOM, "RINCON_K01400").is_empty());
        assert!(bonded_in(ARC_ROOM, "RINCON_NOPE").is_empty());
        assert!(bonded_in(ARC_ROOM, "RINCON_SUB01400").is_empty());
    }

    #[test]
    fn a_unit_is_found_by_its_id_wherever_the_layout_lists_it() {
        assert_eq!(address_of_unit(ARC_ROOM, "RINCON_ARC01400").as_deref(), Some("192.168.1.49"));
        assert_eq!(address_of_unit(ARC_ROOM, "RINCON_ERAR01400").as_deref(), Some("192.168.1.52"), "a satellite");
        assert_eq!(address_of_unit(ARC_ROOM, "RINCON_K01400").as_deref(), Some("192.168.1.60"), "a member of another room");
        assert_eq!(address_of_unit(ARC_ROOM, "RINCON_NOPE"), None);
        let off = r#"<ZoneGroups><ZoneGroupMember UUID="A" Location="http://203.0.113.9:1400/x"/></ZoneGroups>"#;
        assert_eq!(address_of_unit(off, "A"), None, "an address off this network is never used");
    }

    #[test]
    fn a_bonded_unit_with_no_known_channel_or_an_address_off_the_network_is_dealt_with() {
        let layout = r#"<ZoneGroups><ZoneGroup Coordinator="A" ID="A:1">
<ZoneGroupMember UUID="A" Location="http://192.168.1.49:1400/x" ZoneName="Den" HTSatChanMapSet="A:LF,RF;B:XX;C:XY;D:SW;E:LR">
<Satellite UUID="B" Location="http://192.168.1.51:1400/x"/><Satellite UUID="C" Location="http://192.168.1.52:1400/x"/>
<Satellite UUID="D" Location="http://203.0.113.9:1400/x"/><Satellite UUID="E" Location="http://192.168.1.53:1400/x"/>
</ZoneGroupMember></ZoneGroup></ZoneGroups>"#;
        let b = bonded_in(layout, "A");
        assert_eq!(b.iter().map(|b| b.role).collect::<Vec<_>>(), [Role::Other(1), Role::Other(2), Role::LeftRear], "unknown channels are still listened to, numbered; the unit off the network is not");
        assert!(b.iter().all(|b| b.address.starts_with("192.168.1.")));
        // a stereo pair with a sub: the other half is a hidden member
        let pair = r#"<ZoneGroups><ZoneGroup Coordinator="L" ID="L:1">
<ZoneGroupMember UUID="L" Location="http://192.168.1.60:1400/x" ZoneName="Den" ChannelMapSet="L:LF,LF;R:RF,RF;S:SW,SW"/>
<ZoneGroupMember UUID="R" Location="http://192.168.1.61:1400/x" Invisible="1"/><ZoneGroupMember UUID="S" Location="http://192.168.1.62:1400/x" Invisible="1"/>
</ZoneGroup></ZoneGroups>"#;
        assert_eq!(bonded_in(pair, "L").iter().map(|b| (b.role, b.address.as_str())).collect::<Vec<_>>(), [(Role::Right, "192.168.1.61"), (Role::Sub, "192.168.1.62")]);
    }

    #[test]
    fn a_sub_in_the_map_of_a_pair_is_not_a_half_of_the_pair() {
        let layout = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_L" ID="RINCON_L:1">
<ZoneGroupMember UUID="RINCON_L" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Den" ChannelMapSet="RINCON_L:LF,LF;RINCON_R:RF,RF;RINCON_S:SW,SW"/>
<ZoneGroupMember UUID="RINCON_R" Location="http://192.168.1.61:1400/xml/device_description.xml" ZoneName="Den" Invisible="1"/>
<ZoneGroupMember UUID="RINCON_S" Location="http://192.168.1.62:1400/xml/device_description.xml" ZoneName="Den" Invisible="1"/>
</ZoneGroup></ZoneGroups></ZoneGroupState>"#;
        let left = pairing_in(layout, "RINCON_L");
        assert!(left.stereo_pair && !left.pair_half);
        assert_eq!(left.pair_partner.as_deref(), Some("RINCON_R"));
        let right = pairing_in(layout, "RINCON_R");
        assert!(right.satellite && right.pair_half && right.pair_partner.is_none());
        let sub = pairing_in(layout, "RINCON_S");
        assert!(sub.satellite && !sub.pair_half, "the sub holds neither channel of the pair");
        // two units with one room name: the partner is named by id, not by the room
        assert_eq!(pair_units("A:LF,LF;B:RF,RF;S:SW,SW"), ["A", "B"]);
        assert!(pair_units("S:SW").is_empty() && pair_units("").is_empty());
    }

    #[test]
    fn a_pair_needs_two_units_that_each_play_a_side_and_a_sub_never_counts() {
        let layout = |map: &str| format!(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="A" ID="A:1"><ZoneGroupMember UUID="A" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Den" ChannelMapSet="{map}"/><ZoneGroupMember UUID="S" Location="http://192.168.1.62:1400/xml/device_description.xml" ZoneName="Den" Invisible="1"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#);
        // one speaker with a sub (MADE UP, in both spellings of the sub): not a pair
        for map in ["A:LF,RF;S:SW", "A:LF,RF;S:SW,SW"] {
            let one = pairing_in(&layout(map), "A");
            assert!(!one.stereo_pair && one.pair_partner.is_none() && one.sub, "{map}: {one:?}");
            assert!(!pairing_in(&layout(map), "S").pair_half, "{map}");
        }
        // a pair, and a pair with a sub
        for map in ["A:LF,LF;B:RF,RF", "A:LF,LF;B:RF,RF;S:SW,SW"] {
            let pair = pairing_in(&layout(map), "A");
            assert!(pair.stereo_pair && pair.pair_partner.as_deref() == Some("B"), "{map}: {pair:?}");
        }
        // two entries that are not two sides
        assert!(!pairing_in(&layout("A:LF,LF;S:SW,SW"), "A").stereo_pair);
    }

    #[test]
    fn the_connection_comes_from_the_unit_s_own_tag_and_not_from_what_is_inside_it() {
        // MADE UP: the main unit says nothing, the sub inside it is on a cable
        let layout = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="A" ID="A:1"><ZoneGroupMember UUID="A" Location="http://192.168.1.49:1400/xml/device_description.xml" ZoneName="Den"><Satellite UUID="S" Location="http://192.168.1.50:1400/xml/device_description.xml" Invisible="1" EthLink="1"/></ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#;
        assert_eq!(link_in(layout, "192.168.1.49"), Link::Unknown, "the sub's cable is not the main unit's");
        assert_eq!(link_in(layout, "192.168.1.50"), Link::Cable);
    }

    #[test]
    fn the_connection_is_read_from_two_flags_and_nothing_else() {
        // MADE UP: a bar on a cable, a one on Wi-Fi (with a network name that must never be read), a pair with a half on each
        let layout = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="A" ID="A:1">
<ZoneGroupMember UUID="A" Location="http://192.168.1.49:1400/xml/device_description.xml" ZoneName="Den" WifiEnabled="0" EthLink="1"><Satellite UUID="S" Location="http://192.168.1.50:1400/xml/device_description.xml" Invisible="1" WifiEnabled="1" EthLink="0"/></ZoneGroupMember>
<ZoneGroupMember UUID="B" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen" WifiEnabled="1" EthLink="0" SSID="HomeNet"/>
<ZoneGroupMember UUID="C" Location="http://192.168.1.61:1400/xml/device_description.xml" ZoneName="Attic"/>
<ZoneGroupMember UUID="D" Location="http://192.168.1.62:1400/xml/device_description.xml" ZoneName="Loft" WifiEnabled="1" EthLink="1"/>
</ZoneGroup></ZoneGroups></ZoneGroupState>"#;
        assert_eq!(link_in(layout, "192.168.1.49"), Link::Cable);
        assert_eq!(link_in(layout, "192.168.1.49:1400"), Link::Cable, "with or without the port");
        assert_eq!(link_in(layout, "192.168.1.50"), Link::Wifi, "a sub inside a room is found too");
        assert_eq!(link_in(layout, "192.168.1.60"), Link::Wifi);
        assert_eq!(link_in(layout, "192.168.1.61"), Link::Unknown, "it says neither");
        assert_eq!(link_in(layout, "192.168.1.62"), Link::Cable, "a cable that has a link wins over Wi-Fi that is still switched on");
        assert_eq!(link_in(layout, "192.168.1.99"), Link::Unknown, "not listed");
        assert_eq!(link_in("", "192.168.1.49"), Link::Unknown);
    }

    #[test]
    fn a_vpn_is_guessed_from_the_name_or_the_address() {
        let a = |n: &str, ip: [u8; 4]| (n.to_string(), Ipv4Addr::from(ip));
        assert!(vpn_looks_on(&[a("en0", [192, 168, 1, 5]), a("utun3", [10, 8, 0, 2])]));
        assert!(vpn_looks_on(&[a("wg0", [10, 0, 0, 2])]));
        assert!(vpn_looks_on(&[a("en0", [100, 64, 0, 9])]), "the range VPNs hand out");
        assert!(vpn_looks_on(&[a("en0", [100, 127, 255, 1])]));
        assert!(!vpn_looks_on(&[a("en0", [100, 128, 0, 1])]));
        assert!(!vpn_looks_on(&[a("en0", [192, 168, 1, 5]), a("eth0", [10, 0, 0, 2]), a("wlan0", [172, 16, 0, 3])]));
        assert!(!vpn_looks_on(&[]));
    }

    fn heard(text: &str, from: &str) -> Answer {
        answer(text, from)
    }

    const SONOS: &str = "HTTP/1.1 200 OK\r\nSERVER: Linux UPnP/1.0 Sonos/80.1 (ZPS9)\r\n";

    #[test]
    fn only_sonos_speakers_at_addresses_on_this_network_are_tried() {
        let at = |from: &str, loc: &str| heard(&format!("{SONOS}LOCATION: {loc}\r\n\r\n"), from);
        let good = at("192.168.1.9", "http://192.168.1.9:1400/xml/device_description.xml");
        let public = at("8.8.8.8", "http://8.8.8.8:1400/xml/device_description.xml");
        let elsewhere = at("192.168.1.10", "http://192.168.1.99:1400/xml/device_description.xml");
        let name = at("192.168.1.11", "http://evil.example.com:1400/x.xml");
        let tv = heard("HTTP/1.1 200 OK\r\nSERVER: Samsung UPnP\r\nLOCATION: http://192.168.1.12:1400/x\r\n\r\n", "192.168.1.12");
        let again = at("192.168.1.9", "http://192.168.1.9:1400/xml/device_description.xml");
        let all = [public, good, elsewhere, name, tv, again];
        // the public sender and the name are out, a location that points elsewhere falls back to the sender, a TV is out, no repeats
        assert_eq!(sonos_addresses(&all), ["192.168.1.9", "192.168.1.10", "192.168.1.11"]);
    }

    #[test]
    fn only_a_few_answers_are_tried() {
        let many: Vec<Answer> = (1..=50).map(|i| heard(SONOS, &format!("192.168.1.{i}"))).collect();
        let tried = sonos_addresses(&many);
        assert_eq!(tried.len(), 8);
        assert_eq!(tried[0], "192.168.1.1");
    }

    #[test]
    fn rooms_at_addresses_off_this_network_are_not_rooms() {
        let g = r#"<ZoneGroups><ZoneGroup Coordinator="A" ID="A:1">
<ZoneGroupMember UUID="A" Location="http://192.168.1.5:1400/xml/d.xml" ZoneName="Den"/>
<ZoneGroupMember UUID="B" Location="http://8.8.8.8:1400/xml/d.xml" ZoneName="Public"/>
<ZoneGroupMember UUID="C" Location="http://evil.example.com:1400/xml/d.xml" ZoneName="Named"/>
</ZoneGroup></ZoneGroups>"#;
        assert_eq!(rooms_in(g).iter().map(|p| p.room.as_str()).collect::<Vec<_>>(), ["Den"]);
    }

    #[test]
    fn room_names_are_cleaned_where_players_are_made() {
        let g = "<ZoneGroups><ZoneGroup Coordinator=\"A\" ID=\"A:1\"><ZoneGroupMember UUID=\"A\" Location=\"http://192.168.1.5:1400/x\" ZoneName=\"Kit&#27;[2Jchen\u{202E}\"/><ZoneGroupMember UUID=\"B\" Location=\"http://192.168.1.6:1400/x\" ZoneName=\"Ba\u{7}r\"/></ZoneGroup></ZoneGroups>";
        let names: Vec<String> = rooms_in(g).into_iter().map(|p| p.room).collect();
        assert!(names.iter().all(|n| !n.chars().any(|c| c.is_control() || c == '\u{202E}')), "{names:?}");
        assert_eq!(names[1], "Bar");
        assert_eq!(group_mates(g, "B"), Some(vec![names[0].clone()]), "the names of mates are clean too");
    }

    #[test]
    fn local_addresses_for_searching_have_no_repeats_and_no_loopback() {
        let a = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let all = vec![a("192.168.1.5"), a("127.0.0.1"), a("0.0.0.0"), a("10.0.0.7"), a("192.168.1.5"), a("224.0.0.1"), a("255.255.255.255")];
        assert_eq!(sources_of(all), [a("192.168.1.5"), a("10.0.0.7")]);
        let lots: Vec<Ipv4Addr> = (1..=60).map(|i| a(&format!("10.0.0.{i}"))).collect();
        assert_eq!(sources_of(lots).len(), 16);
    }

    /// A speaker on this computer that answers every search it gets, and says how many it heard.
    fn answers_searches(reply: &'static str) -> (SocketAddr, std::sync::mpsc::Receiver<String>) {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = sock.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 1024];
            sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            while let Ok((n, from)) = sock.recv_from(&mut buf) {
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = sock.send_to(reply.as_bytes(), from);
            }
        });
        (addr, rx)
    }

    #[test]
    fn a_search_goes_out_from_each_connection_and_the_answers_come_back_within_one_wait() {
        let (to, heard_by_speaker) = answers_searches("HTTP/1.1 200 OK\r\nSERVER: Sonos\r\nLOCATION: http://127.0.0.1:1400/x\r\n\r\n");
        let t = Instant::now();
        // two sources on this computer (both loopback here): the search goes out from each
        let found = msearch_to("urn:test", Duration::from_millis(600), &[Ipv4Addr::LOCALHOST, Ipv4Addr::new(127, 0, 0, 2)], to).unwrap();
        assert!(t.elapsed() < Duration::from_millis(1500), "one wait for all, not one each: {:?}", t.elapsed());
        assert!(found.len() >= 2, "an answer for each source: {}", found.len());
        assert!(found.iter().all(|a| a.from == "127.0.0.1" && a.location.is_some()));
        let first = heard_by_speaker.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(first.starts_with("M-SEARCH") && first.contains("ST: urn:test"), "{first}");
    }

    #[test]
    fn a_device_that_floods_us_with_answers_gets_no_more_than_the_cap_and_no_more_time() {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = sock.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 1024];
            sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            if let Ok((_, from)) = sock.recv_from(&mut buf) {
                for _ in 0..2000 {
                    let _ = sock.send_to(b"HTTP/1.1 200 OK\r\nLOCATION: http://127.0.0.1:1400/x\r\n\r\n", from);
                }
            }
        });
        let t = Instant::now();
        let found = msearch_to("urn:test", Duration::from_millis(500), &[Ipv4Addr::LOCALHOST], to).unwrap();
        assert!(found.len() <= 256, "{} answers kept", found.len());
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    }

    #[test]
    fn a_search_with_an_early_end_stops_soon_after_the_first_speaker_answered() {
        let (to, _heard) = answers_searches("HTTP/1.1 200 OK\r\nSERVER: Sonos\r\nLOCATION: http://127.0.0.1:1400/x\r\n\r\n");
        let t = Instant::now();
        let found = msearch_until("urn:test", Duration::from_secs(2), &[Ipv4Addr::LOCALHOST], to, Some(Duration::from_millis(100))).unwrap();
        assert!(!found.is_empty());
        assert!(t.elapsed() < Duration::from_millis(1000), "{:?}", t.elapsed());
        // something that is not a speaker does not end it early
        let (to, _heard) = answers_searches("HTTP/1.1 200 OK\r\nSERVER: A printer\r\n\r\n");
        let t = Instant::now();
        let found = msearch_until("urn:test", Duration::from_millis(600), &[Ipv4Addr::LOCALHOST], to, Some(Duration::from_millis(50))).unwrap();
        assert!(!found.is_empty());
        assert!(t.elapsed() >= Duration::from_millis(550), "{:?}", t.elapsed());
    }

    #[test]
    fn a_search_nobody_answers_ends_with_nothing_at_the_deadline() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let t = Instant::now();
        let found = msearch_to("urn:test", Duration::from_millis(300), &[Ipv4Addr::LOCALHOST], silent.local_addr().unwrap()).unwrap();
        assert!(found.is_empty());
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_search_that_cannot_start_anywhere_says_so() {
        // an address that isn't ours can't be bound
        let e = msearch_to("urn:test", Duration::from_millis(100), &[Ipv4Addr::new(192, 0, 2, 200)], "127.0.0.1:9".parse().unwrap()).unwrap_err().to_string();
        assert!(e.contains("couldn't start looking"), "{e}");
    }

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
        let bridge = r#"<ZoneGroup Coordinator="RINCON_BR" ID="RINCON_BR:1"><ZoneGroupMember UUID="RINCON_BR" Location="http://192.168.1.70:1400/xml/device_description.xml" ZoneName="Boost" IsZoneBridge="1"/></ZoneGroup>"#;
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
        assert_eq!(names, [("Living Room", "192.168.1.49"), ("Kitchen & Dining", "192.168.1.60")]);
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
        let text = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLocation: http://192.168.1.5:8200/rootDesc.xml\r\nST: x\r\n\r\n";
        assert_eq!(answer(text, "192.168.1.5").location.as_deref(), Some("http://192.168.1.5:8200/rootDesc.xml"));
        assert_eq!(answer("HTTP/1.1 200 OK\r\nlocation:\r\n\r\n", "192.168.1.5").location, None);
        assert_eq!(answer("", "192.168.1.5").location, None);
    }

    #[test]
    fn addresses_from_locations() {
        assert_eq!(address_of("http://192.168.1.49:1400/xml/device_description.xml").as_deref(), Some("192.168.1.49"));
        assert_eq!(address_of("http://127.0.0.1:5555/xml/d.xml").as_deref(), Some("127.0.0.1:5555"));
        assert_eq!(address_of("ftp://x/"), None);
        assert_eq!(address_of("http:///x"), None);
    }

    /// An Arc Ultra with a Sub 4 and two Era 300 rears, the way a speaker lists them: the sub and the rears are
    /// `Satellite` elements nested in the main unit, and the main unit's map says which one holds which channel.
    const WITH_REARS: &str = r#"<ZoneGroupState><ZoneGroups>
<ZoneGroup Coordinator="RINCON_ARC01400" ID="RINCON_ARC01400:7"><ZoneGroupMember UUID="RINCON_ARC01400" Location="http://192.168.1.49:1400/xml/device_description.xml" ZoneName="Living Room" Icon="" Configuration="1" HTSatChanMapSet="RINCON_ARC01400:LF,RF;RINCON_SUB01400:SW;RINCON_ERAL01400:LR;RINCON_ERAR01400:RR" IsZoneBridge="0" WifiEnabled="0" EthLink="1">
<Satellite UUID="RINCON_SUB01400" Location="http://192.168.1.50:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" IsZoneBridge="0" WifiEnabled="1"/>
<Satellite UUID="RINCON_ERAL01400" Location="http://192.168.1.51:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" IsZoneBridge="0" WifiEnabled="1"/>
<Satellite UUID="RINCON_ERAR01400" Location="http://192.168.1.52:1400/xml/device_description.xml" ZoneName="Living Room" Invisible="1" IsZoneBridge="0" WifiEnabled="1"/>
</ZoneGroupMember></ZoneGroup>
<ZoneGroup Coordinator="RINCON_K01400" ID="RINCON_K01400:3"><ZoneGroupMember UUID="RINCON_K01400" Location="http://192.168.1.60:1400/xml/device_description.xml" ZoneName="Kitchen"/></ZoneGroup>
</ZoneGroups></ZoneGroupState>"#;

    #[test]
    fn a_sub_and_rears_nested_in_the_main_unit_are_one_room_and_never_rooms_of_their_own() {
        let rooms = rooms_in(WITH_REARS);
        assert_eq!(rooms.iter().map(|p| (p.room.as_str(), p.uuid.as_str())).collect::<Vec<_>>(), [("Living Room", "RINCON_ARC01400"), ("Kitchen", "RINCON_K01400")]);
        assert!(rooms.iter().all(|p| !["192.168.1.50", "192.168.1.51", "192.168.1.52"].contains(&p.address.as_str())));
        assert_eq!(satellites(WITH_REARS, "RINCON_ARC01400"), Some((true, true)));
        // the rears and the sub are not main units: the layout does not list them as speakers of their own
        for unit in ["RINCON_SUB01400", "RINCON_ERAL01400", "RINCON_ERAR01400"] {
            assert_eq!(satellites(WITH_REARS, unit), None, "{unit}");
            let p = pairing_in(WITH_REARS, unit);
            assert!(p.satellite && !p.sub && !p.surrounds && !p.stereo_pair && p.group.is_empty(), "{unit}: {p:?}");
        }
        let main = pairing_in(WITH_REARS, "RINCON_ARC01400");
        assert!(!main.satellite && main.sub && main.surrounds && !main.stereo_pair && !main.pair_half && main.group.is_empty(), "{main:?}");
        // the rear is not a room to group with, either: its name is the room's
        assert_eq!(group_mates(WITH_REARS, "RINCON_ARC01400"), Some(vec![]));
        assert_eq!(coordinator_of(WITH_REARS, "RINCON_ARC01400").as_deref(), Some("RINCON_ARC01400"));
        // the connection of a rear is read from its own element
        assert_eq!(link_in(WITH_REARS, "192.168.1.51"), Link::Wifi);
        assert_eq!(link_in(WITH_REARS, "192.168.1.49"), Link::Cable);
    }

    #[test]
    fn rears_without_a_sub_and_a_sub_without_rears_are_told_apart() {
        let only_rears = WITH_REARS.replace(";RINCON_SUB01400:SW", "");
        assert_eq!(satellites(&only_rears, "RINCON_ARC01400"), Some((false, true)));
        let only_sub = WITH_REARS.replace(";RINCON_ERAL01400:LR;RINCON_ERAR01400:RR", "");
        assert_eq!(satellites(&only_sub, "RINCON_ARC01400"), Some((true, false)));
        let one_rear = WITH_REARS.replace(";RINCON_ERAL01400:LR", "");
        assert_eq!(satellites(&one_rear, "RINCON_ARC01400"), Some((true, true)), "any rear counts");
    }

    #[test]
    fn two_era_300_as_a_stereo_pair_are_one_room_with_a_hidden_half() {
        let pair = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_ERA_A01400" ID="RINCON_ERA_A01400:1"><ZoneGroupMember UUID="RINCON_ERA_A01400" Location="http://192.168.1.70:1400/xml/device_description.xml" ZoneName="Bedroom" ChannelMapSet="RINCON_ERA_A01400:LF,LF;RINCON_ERA_B01400:RF,RF"/><ZoneGroupMember UUID="RINCON_ERA_B01400" Location="http://192.168.1.71:1400/xml/device_description.xml" ZoneName="Bedroom" Invisible="1"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#;
        assert_eq!(rooms_in(pair).len(), 1);
        let left = pairing_in(pair, "RINCON_ERA_A01400");
        assert!(left.stereo_pair && !left.satellite && !left.pair_half && !left.sub && !left.surrounds, "{left:?}");
        assert_eq!(left.pair_partner.as_deref(), Some("RINCON_ERA_B01400"));
        let right = pairing_in(pair, "RINCON_ERA_B01400");
        assert!(right.satellite && right.pair_half && !right.stereo_pair, "{right:?}");
        assert_eq!(satellites(pair, "RINCON_ERA_A01400"), Some((false, false)), "a pair is not surrounds");
    }
}
