//! "Check my system": what we see of the speakers on this network, in a form that is safe to show and to paste
//! into a question for help.
//!
//! The report only ever holds masked text. Addresses are cut down to their network part when a value is made
//! (`mask_address`), names and versions are cleaned of anything that looks like an address or a hardware
//! id (`scrub`), and what a speaker answered is kept as a fact (a flag or a kind), never as the answer's own
//! text. So the text, the JSON and a debug print are all safe by the way they are built. The speaker's unit id is
//! never kept at all: it contains the speaker's hardware address. Only a fingerprint of it (`unit_key`) is held, to tell
//! rooms apart in the setup note, and it is not shown.

use std::net::Ipv4Addr;

use super::channels::{self, Compared, Layout};
use super::dropoff::Link;
use super::now::clean_text;
use super::setup::{self, SetupReport};
use crate::i18n::{list_and, list_comma, msg};

/// An address with its last part hidden: `192.168.1.49` and `192.168.1.49:1400` both give `192.168.1.x`. Anything that
/// is not a plain IPv4 address (a name, an IPv6 address, nothing) is hidden whole.
pub fn mask_address(address: &str) -> String {
    let host = address.trim();
    let host = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') && !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    match host.parse::<Ipv4Addr>() {
        Ok(ip) => {
            let o = ip.octets();
            format!("{}.{}.{}.x", o[0], o[1], o[2])
        }
        Err(_) => msg!("check-address-hidden"),
    }
}

/// The last number of a plain IPv4 address (`192.168.1.49:1400` gives `49`), or nothing for any other address.
fn last_number(address: &str) -> String {
    let host = address.trim();
    let host = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') && !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    host.parse::<Ipv4Addr>().map(|ip| ip.octets()[3].to_string()).unwrap_or_default()
}

/// Text from a speaker, with control characters taken out and anything that looks like an address or a hardware id
/// hidden wherever it sits in the text, also when it is joined to other characters (`Den-192.168.1.77`, `ip=10.0.0.2`,
/// `a,b`): a network address (IPv4 masked as above, IPv6 hidden whole), a unit id such as `RINCON_...` and a hardware
/// address (six pairs of hex digits, with : or - between them).
pub fn scrub(text: &str) -> String {
    let mut c: Vec<char> = clean_text(text).chars().take(MOST + 1).collect();
    // a name this long is not a name: the rest is cut, never shown and never scanned
    let cut = c.len() > MOST;
    c.truncate(MOST);
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if let Some((len, shown)) = hidden_at(&c, i) {
            out.push_str(&shown);
            i += len;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    if cut {
        out.push('\u{2026}');
    }
    out
}

/// The most characters of a name, model or version that go into a report.
const MOST: usize = 200;

/// What starts at `i` and is to be hidden: how many characters it takes, and what to show instead.
fn hidden_at(c: &[char], i: usize) -> Option<(usize, String)> {
    if let Some(len) = unit_id_len(c, i) {
        return Some((len, msg!("check-id-hidden")));
    }
    if is_hardware_address_at(c, i) && !is_date_and_time_at(c, i) {
        return Some((17, msg!("check-id-hidden")));
    }
    if is_dotted_hardware_address_at(c, i) {
        return Some((14, msg!("check-id-hidden")));
    }
    if let Some((len, ip)) = ipv4_at(c, i) {
        let shown = ip.map_or_else(|| msg!("check-id-hidden"), |ip| mask_address(&ip));
        return Some((len, shown));
    }
    if let Some((len, ip)) = dashed_ipv4_at(c, i) {
        return Some((len, mask_address(&ip)));
    }
    if let Some(len) = long_hex_len(c, i) {
        return Some((len, msg!("check-id-hidden")));
    }
    ipv6_len(c, i).map(|len| (len, msg!("check-address-hidden")))
}

/// `RINCON_` (any case) and the letters, digits and underscores after it.
fn unit_id_len(c: &[char], i: usize) -> Option<usize> {
    let head: String = c.get(i..i + 7)?.iter().collect();
    if !head.eq_ignore_ascii_case("RINCON_") {
        return None;
    }
    Some(7 + c[i + 7..].iter().take_while(|ch| ch.is_ascii_alphanumeric() || **ch == '_').count())
}

/// Six pairs of hex digits with the same : or - between them.
fn is_hardware_address_at(c: &[char], i: usize) -> bool {
    let Some(w) = c.get(i..i + 17) else { return false };
    let sep = w[2];
    (sep == ':' || sep == '-') && (0..6).all(|k| w[k * 3].is_ascii_hexdigit() && w[k * 3 + 1].is_ascii_hexdigit() && (k == 5 || w[k * 3 + 2] == sep))
}

/// Six dashed pairs of plain digits that are the end of a date and time in a file name (`2026-12-24-10-30-45`): the pair before
/// them is the rest of a four digit year (19 or 20, not stuck to more digits), and month, day, hour, minute and second are
/// possible. Anything else that looks like a hardware address is one, and is hidden.
fn is_date_and_time_at(c: &[char], i: usize) -> bool {
    let num = |at: usize| -> Option<u32> {
        let (a, b) = (c.get(at)?.to_digit(10)?, c.get(at + 1)?.to_digit(10)?);
        Some(a * 10 + b)
    };
    let year_before = i >= 2 && matches!(num(i - 2), Some(19) | Some(20)) && !(i >= 3 && c[i - 3].is_ascii_digit());
    if !year_before || c.get(i + 2) != Some(&'-') {
        return false;
    }
    let part = |k: usize| num(i + k * 3);
    let ok = |k: usize, lo: u32, hi: u32| part(k).is_some_and(|n| (lo..=hi).contains(&n));
    part(0).is_some() && ok(1, 1, 12) && ok(2, 1, 31) && ok(3, 0, 23) && ok(4, 0, 59) && ok(5, 0, 59)
}

/// A run of numbers with dots between them that holds an address: four numbers up to 255 are a network address
/// (then an optional `:port`), and anything else that has three such numbers and more digits after them, or a longer
/// run that holds four such numbers anywhere in it (`Room 2.192.168.1.77`) is
/// hidden whole, because it cannot be told from an address with something stuck on the front or the back. It may start
/// in the middle of a word or of a number, so `Kitchen2192.168.1.77` is found at the second 2.
fn ipv4_at(c: &[char], i: usize) -> Option<(usize, Option<String>)> {
    if !c[i].is_ascii_digit() {
        return None;
    }
    let mut groups: Vec<String> = Vec::new();
    let mut at = i;
    loop {
        let digits = c[at..].iter().take_while(|ch| ch.is_ascii_digit()).count();
        groups.push(c[at..at + digits].iter().collect());
        at += digits;
        if c.get(at) == Some(&'.') && c.get(at + 1).is_some_and(|ch| ch.is_ascii_digit()) {
            at += 1;
        } else {
            break;
        }
    }
    let number = |g: &String| g.len() <= 3 && g.parse::<u16>().is_ok_and(|n| n <= 255);
    // three numbers and then more digits (`192.168.1.771`) is an address with something stuck on it
    let holds_address = groups.windows(4).any(|w| w[..3].iter().all(number));
    if !holds_address {
        return None;
    }
    if groups.len() > 4 || !groups.iter().all(number) {
        return Some((at - i, None));
    }
    let port = c.get(at..).filter(|r| r.first() == Some(&':')).map_or(0, |r| 1 + r[1..].iter().take_while(|ch| ch.is_ascii_digit()).count());
    Some((at - i + if port > 1 { port } else { 0 }, Some(groups.join("."))))
}

/// An address written with dashes (`192-168-1-49`, as a file or a room can be named): four numbers up to 255 with a dash
/// between them that start like a home network (192-168, or 172-16 to 172-31), and that are not part of a longer run of digits
/// and dashes. A date or a time (`2026-12-24-10-30`) is never taken for one. Returns how many characters it takes and the
/// address with dots.
fn dashed_ipv4_at(c: &[char], i: usize) -> Option<(usize, String)> {
    if !c[i].is_ascii_digit() || (i > 0 && c[i - 1].is_ascii_digit()) {
        return None;
    }
    // after a dash that follows a digit it is part of a longer run (`5-192-168-1-49`), unless that digit ends a unit id, which
    // is hidden on its own (`RINCON_..01400-192-168-1-49.txt`)
    if i > 1 && c[i - 1] == '-' && c[i - 2].is_ascii_digit() {
        let start = (0..i - 1).rev().find(|k| !(c[*k].is_ascii_alphanumeric() || c[*k] == '_')).map_or(0, |k| k + 1);
        if unit_id_len(c, start).is_none_or(|len| start + len != i - 1) {
            return None;
        }
    }
    let mut at = i;
    let mut numbers: Vec<String> = Vec::new();
    for k in 0..4 {
        let digits = c[at..].iter().take_while(|ch| ch.is_ascii_digit()).count();
        if digits == 0 || digits > 3 || c[at..at + digits].iter().collect::<String>().parse::<u16>().map_or(true, |n| n > 255) {
            return None;
        }
        numbers.push(c[at..at + digits].iter().collect());
        at += digits;
        if k < 3 {
            if c.get(at) != Some(&'-') {
                return None;
            }
            at += 1;
        }
    }
    // a fifth number or more digits after it is not an address
    if c.get(at).is_some_and(|ch| ch.is_ascii_digit()) || (c.get(at) == Some(&'-') && c.get(at + 1).is_some_and(|ch| ch.is_ascii_digit())) {
        return None;
    }
    let n = |k: usize| numbers[k].parse::<u16>().unwrap_or(0);
    if !((n(0) == 192 && n(1) == 168) || (n(0) == 172 && (16..=31).contains(&n(1)))) {
        return None;
    }
    Some((at - i, numbers.join(".")))
}

/// Twelve hex digits or more in a row: a hardware address without separators (`5caafd1a2b3c`), or a longer id.
fn long_hex_len(c: &[char], i: usize) -> Option<usize> {
    let n = c[i..].iter().take_while(|ch| ch.is_ascii_hexdigit()).count();
    (n >= 12).then_some(n)
}

/// A hardware address in three groups of four, with dots (`5caa.fd1a.2b3c`).
fn is_dotted_hardware_address_at(c: &[char], i: usize) -> bool {
    let Some(w) = c.get(i..i + 14) else { return false };
    w.iter().enumerate().all(|(k, ch)| if k == 4 || k == 9 { *ch == '.' } else { ch.is_ascii_hexdigit() })
}

/// A run of hex digits, colons and dots that is an IPv6 address (`fe80::1`, `::1`, `2001:db8::2:1`), found wherever it starts.
fn ipv6_len(c: &[char], i: usize) -> Option<usize> {
    let part = |ch: char| ch.is_ascii_hexdigit() || ch == ':' || ch == '.';
    // from any place in the text, so an address stuck to a word (`Deadfe80::1`) is found too
    if !part(c[i]) {
        return None;
    }
    let mut run: String = c[i..].iter().take_while(|ch| part(**ch)).collect();
    while !run.is_empty() {
        if run.contains(':') && run.parse::<std::net::Ipv6Addr>().is_ok() {
            return Some(run.chars().count());
        }
        run.pop();
    }
    None
}

/// Does the speaker take control calls? A speaker with its UPnP switch off still describes itself but answers
/// every control call with a 403.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Answers,
    UpnpOff,
    NoAnswer,
}

impl Control {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Control::Answers => "answers",
            Control::UpnpOff => "upnp_off",
            Control::NoAnswer => "no_answer",
        }
    }
}

/// Can the speaker reach this computer? We ask it to send us a notice and see whether one arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Yes,
    /// It took our request and sent nothing we could receive: usually a firewall on this computer.
    No,
    /// The check itself could not be made.
    Failed,
    /// Not asked, because the speaker does not take control calls.
    NotChecked,
}

impl Reach {
    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Reach::Yes => "yes",
            Reach::No => "no",
            Reach::Failed => "failed",
            Reach::NotChecked => "not_checked",
        }
    }
}

/// How a speaker is set up with others. Only what is there is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pairing {
    /// This unit is a sub, a surround or the second half of a stereo pair: it is not a room of its own.
    pub satellite: bool,
    pub stereo_pair: bool,
    pub sub: bool,
    pub surrounds: bool,
    /// The names of the other rooms it plays together with.
    pub group: Vec<String>,
    /// This unit is the second half of a stereo pair (a satellite that holds a channel of a pair, not a sub or a surround).
    pub pair_half: bool,
    /// For the main unit of a stereo pair: the unit id of the other half. Used to match the two and then dropped:
    /// it is never kept in a speaker line, because a unit id holds the speaker's hardware address.
    pub pair_partner: Option<String>,
}

/// What a speaker reports about the signal of its Wi-Fi, in three steps. Never a network name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Good,
    Fair,
    Weak,
}

impl Signal {
    /// A signal as a percentage (0 to 100, more is better).
    pub fn from_percent(percent: u8) -> Signal {
        match percent {
            67.. => Signal::Good,
            34..=66 => Signal::Fair,
            _ => Signal::Weak,
        }
    }

    /// The word in the JSON. Fixed, never translated.
    pub fn key(self) -> &'static str {
        match self {
            Signal::Good => "good",
            Signal::Fair => "fair",
            Signal::Weak => "weak",
        }
    }
}

/// One speaker, with everything already masked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeakerLine {
    pub room: String,
    pub model: String,
    pub software: String,
    pub address: String,
    pub control: Control,
    pub reach: Reach,
    pub pairing: Pairing,
    /// How it is connected. Unknown when the speaker doesn't say, and then nothing is shown.
    pub link: Link,
    /// The Wi-Fi signal, only when the speaker reports one.
    pub signal: Option<Signal>,
    /// The battery of a Move or a Roam, when it is one. Only a low battery that is not charging is said in the report.
    pub battery: super::battery::Reading,
    /// The other half of its stereo pair, when that half is connected in another way than this one.
    pub pair_link: Option<Link>,
    /// What each speaker of its room does, with models only (no unit ids). Nothing when the speaker gives no map.
    pub layout: Layout,
    /// How that compares with a backup, when one was given and it has this room's layout.
    pub compared: Option<Compared>,
    /// Set when a backup was compared with other rooms and this speaker was left out because it takes no commands.
    pub not_compared: Option<channels::NotCompared>,
    /// A fingerprint of the unit id (`setup::unit_key`), to tell two rooms with one name apart in the setup note. Never
    /// shown, not in the debug print either, and the unit id itself is not kept.
    pub unit_key: super::setup::UnitKey,
    /// The last number of the address, kept for the setup note to tell two rooms with one name apart. With the masked address it
    /// is the whole local address, so it is left out of the debug print. The report shows it in one place only: a line of the setup
    /// check that has to tell two rooms with one name apart (`setup::compare`), as the troubleshooting page says.
    pub address_end: super::setup::AddressEnd,
}

impl SpeakerLine {
    pub fn new(room: &str, model: &str, software: &str, address: &str, control: Control, reach: Reach, pairing: &Pairing) -> Self {
        SpeakerLine {
            room: scrub(room),
            model: scrub(model),
            software: scrub(software),
            address: mask_address(address),
            control,
            reach,
            pairing: Pairing { group: pairing.group.iter().map(|n| scrub(n)).collect(), pair_partner: None, ..pairing.clone() },
            link: Link::Unknown,
            signal: None,
            battery: Default::default(),
            pair_link: None,
            layout: Layout::default(),
            compared: None,
            not_compared: None,
            unit_key: Default::default(),
            address_end: super::setup::AddressEnd(last_number(address)),
        }
    }
}

/// What we tried when nothing was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    /// The network connections of this computer the search went out from, masked.
    pub sources: Vec<String>,
    /// False where this computer's list of connections can't be read (the search then goes by what the system picks).
    pub sources_known: bool,
    /// A connection that looks like a VPN is up.
    pub vpn_may_be_on: bool,
    /// The search could not even start.
    pub search_failed: bool,
    /// How many Sonos speakers answered the search.
    pub answered: usize,
}

impl Tried {
    pub fn new(sources: &[String], sources_known: bool, vpn_may_be_on: bool, search_failed: bool, answered: usize) -> Self {
        Tried { sources: sources.iter().map(|s| mask_address(s)).collect(), sources_known, vpn_may_be_on, search_failed, answered }
    }
}

/// What kind of device made the report: a computer or a phone. The report's advice is for that device (a phone has no terminal, no
/// Mac privacy settings and no firewall to set). Decided by this type, never by reading text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Computer,
    Phone,
}

impl Device {
    pub fn here() -> Device {
        if cfg!(target_os = "android") {
            Device::Phone
        } else {
            Device::Computer
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The version of sonostune.
    pub version: String,
    /// The operating system, as Rust names it ("macos", "windows", "linux").
    pub system: String,
    /// The kind of device that ran the check: it picks the wording of the advice.
    pub device: Device,
    pub speakers: Vec<SpeakerLine>,
    /// Only when no speaker was found.
    pub tried: Option<Tried>,
    /// Whether the setup (rooms, pairs, subs, surrounds) is still what it was at the last check. None where no
    /// note is kept or no speaker was found.
    pub setup: Option<SetupReport>,
    /// A backup that was given and that nothing was compared with, and why.
    pub not_compared: Option<channels::NotCompared>,
}

impl Report {
    /// The report as plain text, for the screen and for pasting.
    pub fn text(&self) -> String {
        let mut out = vec![msg!("check-intro", version = self.version.as_str(), system = self.system.as_str()), String::new()];
        if self.speakers.is_empty() {
            out.push(msg!("check-none-seen"));
        } else {
            out.extend(seen_lines(&self.speakers));
            for (i, s) in self.speakers.iter().enumerate() {
                out.push(String::new());
                out.extend(speaker_lines(s, i + 1, self.device));
            }
        }
        if let Some(n) = &self.not_compared {
            out.push(String::new());
            out.push(n.text());
        }
        if let Some(setup) = &self.setup {
            // a Sub or a rear that the room's layout line says is gone is not said again by the setup note
            let told: Vec<(setup::Part, bool, setup::UnitKey)> = self.speakers.iter().flat_map(|s| s.compared.iter().flat_map(|c| channels::told_in_the_note(&c.differences)).map(|(p, gone)| (p, gone, setup::Setup::key_of(s)))).collect();
            let lines = setup.lines_except(&told);
            if !lines.is_empty() {
                out.push(String::new());
                out.extend(lines);
            }
        }
        out.push(String::new());
        out.push(match self.device {
            Device::Computer => msg!("check-file-server", command = "sonostune play song.mp3"),
            Device::Phone => msg!("check-file-server-phone"),
        });
        if let Some(t) = &self.tried {
            out.push(String::new());
            out.extend(tried_lines(t, self.device));
        }
        out.join("\n")
    }
}

/// How many rooms we see, how many speakers they have when every room says so, and how many speakers we could not read.
fn seen_lines(speakers: &[SpeakerLine]) -> Vec<String> {
    let rooms: Vec<&SpeakerLine> = speakers.iter().filter(|s| !s.room.is_empty()).collect();
    let unread = (speakers.len() - rooms.len()) as i64;
    let mut out = Vec::new();
    if !rooms.is_empty() {
        out.push(msg!("check-count-rooms", count = (rooms.len() as i64)));
        // (a room of one speaker has no map; only what answers now is counted)
        let units: Option<Vec<usize>> = rooms
            .iter()
            .map(|s| match &s.layout {
                Layout::Places(places) => Some(places.iter().filter(|p| p.presence == channels::Presence::Answers).count().max(1)),
                Layout::Nothing if !(s.pairing.sub || s.pairing.surrounds || s.pairing.stereo_pair) => Some(1),
                _ => None,
            })
            .collect();
        if let Some(units) = units.map(|u| u.iter().sum::<usize>()).filter(|n| *n > rooms.len()) {
            out.push(msg!("check-count-units", rooms = (rooms.len() as i64), units = (units as i64)));
        }
    }
    if unread > 0 {
        out.push(msg!("check-count-unread", count = unread));
    }
    out
}

/// The speaker's place in the list is its label: the last part of its address is hidden, so two rooms with one name
/// (or two speakers we could not read) would otherwise look the same.
fn speaker_lines(s: &SpeakerLine, number: usize, device: Device) -> Vec<String> {
    let (number, phone) = (number as i64, device == Device::Phone);
    let heading = if s.room.is_empty() { msg!("check-speaker-unnamed", number = number) } else { msg!("check-speaker-named", number = number, room = s.room.as_str()) };
    let mut out = vec![format!("  {heading}")];
    let mut add = |line: String| out.push(format!("    {line}"));
    if !s.model.is_empty() {
        add(msg!("check-model", model = s.model.as_str()));
    }
    if !s.software.is_empty() {
        add(msg!("check-software", software = s.software.as_str()));
    }
    add(msg!("check-address", address = s.address.as_str()));
    add(match s.control {
        Control::Answers => msg!("check-control-yes"),
        Control::UpnpOff => msg!("check-control-upnp-off"),
        Control::NoAnswer if phone => msg!("check-control-no-phone"),
        Control::NoAnswer => msg!("check-control-no"),
    });
    add(match s.reach {
        Reach::Yes if phone => msg!("check-reach-yes-phone"),
        Reach::No if phone => msg!("check-reach-no-phone"),
        Reach::Failed if phone => msg!("check-reach-failed-phone"),
        Reach::NotChecked if phone => msg!("check-reach-not-checked-phone"),
        Reach::Yes => msg!("check-reach-yes"),
        Reach::No => msg!("check-reach-no"),
        Reach::Failed => msg!("check-reach-failed"),
        Reach::NotChecked => msg!("check-reach-not-checked"),
    });
    match (s.link, s.signal) {
        (Link::Wifi, Some(signal)) => add(msg!("check-connection-wifi-signal", signal = signal.key())),
        (Link::Wifi, None) => add(msg!("check-connection-wifi")),
        (Link::Cable, _) => add(msg!("check-connection-cable")),
        (Link::Unknown, _) => {}
    }
    if let Some(b) = s.battery.battery().filter(|b| b.is_low()) {
        add(msg!("check-battery-low", percent = i64::from(b.percent)));
    }
    // a pair is best when both halves are connected the same way
    match (s.pairing.stereo_pair, s.link, s.pair_link) {
        (true, Link::Wifi, Some(Link::Cable)) => add(msg!("check-pair-differs", this = "wifi")),
        (true, Link::Cable, Some(Link::Wifi)) => add(msg!("check-pair-differs", this = "cable")),
        _ => {}
    }
    if s.pairing.stereo_pair {
        add(msg!("check-pair-stereo"));
    }
    if s.pairing.sub {
        add(msg!("check-pair-sub"));
    }
    if s.pairing.surrounds {
        add(msg!("check-pair-surrounds"));
    }
    if !s.pairing.group.is_empty() {
        add(msg!("check-pair-group", rooms = list_and(&s.pairing.group)));
    }
    for line in channels::lines(&s.layout, s.compared.as_ref()) {
        add(line);
    }
    if let Some(n) = &s.not_compared {
        add(n.text_for_the_speaker());
    }
    out
}

fn tried_lines(t: &Tried, device: Device) -> Vec<String> {
    let phone = device == Device::Phone;
    let mut out = vec![msg!("check-tried-heading"), msg!("check-tried-search")];
    if t.search_failed {
        out.push(if phone { msg!("check-tried-failed-phone") } else { msg!("check-tried-failed") });
    } else if !t.sources_known {
        out.push(if phone { msg!("check-tried-sources-unknown-phone") } else { msg!("check-tried-sources-unknown") });
    } else if !t.sources.is_empty() {
        let (count, sources) = (t.sources.len() as i64, list_comma(&t.sources));
        out.push(if phone { msg!("check-tried-sources-phone", count = count, sources = sources) } else { msg!("check-tried-sources", count = count, sources = sources) });
    }
    if !t.search_failed {
        out.push(if t.answered == 0 { msg!("check-tried-nothing-answered") } else { msg!("check-tried-answered", count = (t.answered as i64)) });
    }
    if t.vpn_may_be_on {
        out.push(if phone { msg!("check-vpn-phone") } else { msg!("check-vpn") });
    }
    out.push(String::new());
    out.push(msg!("check-hints-heading"));
    if phone {
        // no Mac privacy setting, no firewall and no terminal on a phone
        out.extend([msg!("check-hint-on"), msg!("check-hint-network-phone"), msg!("check-hint-address-phone")]);
    } else {
        out.extend([msg!("check-hint-on"), msg!("check-hint-network"), msg!("check-hint-mac"), msg!("check-hint-firewall"), msg!("check-hint-address", command = "sonostune use 192.168.1.20")]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_loses_its_last_part_and_its_port() {
        assert_eq!(mask_address("192.168.1.49"), "192.168.1.x");
        assert_eq!(mask_address("192.168.1.49:1400"), "192.168.1.x");
        assert_eq!(mask_address("  10.0.0.2 "), "10.0.0.x");
        assert_eq!(mask_address("127.0.0.1:41233"), "127.0.0.x");
    }

    #[test]
    fn what_is_not_a_plain_address_is_hidden_whole() {
        for odd in ["", "   ", "fe80::1", "[fe80::1]:1400", "speaker.local", "speaker.local:1400", "192.168.1", "192.168.1.300", "192.168.1.49:", "192.168.1.49:port", "1.2.3.4.5"] {
            assert_eq!(mask_address(odd), "(hidden)", "{odd:?}");
        }
    }

    #[test]
    fn an_address_written_with_dashes_is_masked_like_one_with_dots() {
        assert_eq!(scrub("192-168-1-49"), "192.168.1.x");
        assert_eq!(scrub("house-192-168-1-49.txt"), "house-192.168.1.x.txt");
        // not stuck to other digits, not above 255, not five numbers, and a date is not an address
        assert_eq!(scrub("2025-12-08"), "2025-12-08");
        assert_eq!(scrub("1-2-3"), "1-2-3");
        assert_eq!(scrub("300-1-1-1"), "300-1-1-1");
        assert_eq!(scrub("sonostune-backup-2.txt"), "sonostune-backup-2.txt");
        // only a home network starts an address: 192-168 and 172-16 to 172-31
        assert_eq!(scrub("172-16-0-9"), "172.16.0.x");
        assert_eq!(scrub("172-31-0-9"), "172.31.0.x");
        assert_eq!(scrub("172-32-0-9"), "172-32-0-9");
        assert_eq!(scrub("10-0-0-9"), "10-0-0-9");
        // and not when it is part of a longer run of digits and dashes
        assert_eq!(scrub("5-192-168-1-49"), "5-192-168-1-49");
        assert_eq!(scrub("192-168-1-49-7"), "192-168-1-49-7");
        // right after a unit id, which is hidden on its own, it is still an address; after other digits and dates it is not
        assert_eq!(scrub("RINCON_000E58FE3AEA01400-192-168-1-49.txt"), "(hidden)-192.168.1.x.txt");
        assert_eq!(scrub("RINCON_000E58FE3AEA01400-2026-12-24-10-30.txt"), "(hidden)-2026-12-24-10-30.txt");
        assert_eq!(scrub("abc123-192-168-1-49"), "abc123-192-168-1-49");
    }

    #[test]
    fn a_backup_named_with_a_date_and_a_time_is_left_alone_and_a_hardware_address_is_not() {
        for name in ["sonostune-backup-2026-12-24.txt", "sonostune-backup-2026-12-24-10-30.txt", "sonostune-backup-2026-12-24-10-30-45.txt", "backup-1999-01-31-23-59-59.txt"] {
            assert_eq!(scrub(name), name, "{name}");
        }
        // a hardware address is hidden, also when its digits are all decimal and could be taken for a time (when in doubt, mask)
        for real in ["5c-aa-fd-1a-2b-3c", "00-12-34-56-78-90", "x-2026-13-24-10-30-45", "2026-12-24-10-30-61", "12-12-24-10-30-45"] {
            assert!(scrub(real).contains("(hidden)"), "{real}: {}", scrub(real));
        }
    }

    #[test]
    fn scrubbing_hides_addresses_unit_ids_and_hardware_addresses_and_keeps_the_rest() {
        assert_eq!(scrub("Living Room"), "Living Room");
        assert_eq!(scrub("Den 192.168.1.77"), "Den 192.168.1.x");
        assert_eq!(scrub("Den (192.168.1.77:1400)"), "Den (192.168.1.x)");
        assert_eq!(scrub("rincon_5caafd1a2b3c01400 here"), "(hidden) here");
        assert_eq!(scrub("5C:AA:FD:1A:2B:3C and 5c-aa-fd-1a-2b-3c"), "(hidden) and (hidden)");
        assert_eq!(scrub("98.1-83231 (16.2)"), "98.1-83231 (16.2)");
        assert_eq!(scrub("Kit\u{1b}[2Jchen\u{202E}"), "Kit[2Jchen");
        // not a hardware address: five pairs, or not hex
        assert_eq!(scrub("5C:AA:FD:1A:2B and ZZ:AA:FD:1A:2B:3C"), "5C:AA:FD:1A:2B and ZZ:AA:FD:1A:2B:3C");
        // not an address: three numbers
        assert_eq!(scrub("1.2.3 and 1.2.3."), "1.2.3 and 1.2.3.");
        // a dotted run of five numbers or more holds an address as far as we can tell, so it is hidden whole
        assert_eq!(scrub("v 1.2.3.4.5"), "v (hidden)");
    }

    #[test]
    fn what_is_joined_to_other_text_is_found_too() {
        for (said, want) in [
            ("Den-192.168.1.77", "Den-192.168.1.x"),
            ("ip=192.168.1.77", "ip=192.168.1.x"),
            ("192.168.1.5,192.168.1.6", "192.168.1.x,192.168.1.x"),
            ("a/192.168.1.5:1400/b", "a/192.168.1.x/b"),
            ("[192.168.1.5]", "[192.168.1.x]"),
            ("Room192.168.1.9", "Room192.168.1.x"),
            ("x_RINCON_5CAAFD1A2B3C01400", "x_(hidden)"),
            ("id=RINCON_ABC01400;next", "id=(hidden);next"),
            ("Den5C:AA:FD:1A:2B:3C", "Den(hidden)"),
            ("mac=5c-aa-fd-1a-2b-3c.", "mac=(hidden)."),
            ("Den fe80::1", "Den (hidden)"),
            ("Den-2001:db8::2:1-x", "Den-(hidden)-x"),
            ("ip=::1", "ip=(hidden)"),
            ("[fe80::1]:1400", "[(hidden)]:1400"),
            ("Deadfe80::1", "Dead(hidden)"),
            ("::ffff:192.168.1.5", "(hidden)"),
            // stuck to a digit, or to a number and a dot
            ("Kitchen2192.168.1.77", "Kitchen2192.168.1.x"),
            ("Room 2.192.168.1.77", "Room (hidden)"),
            ("Room 192.168.1.77.2", "Room (hidden)"),
            ("Loft9999.1.2.3.4", "Loft(hidden)"),
            // an address with more digits stuck to it, or a fourth number that is too big
            ("192.168.1.771", "(hidden)"),
            ("192.168.1.7777", "(hidden)"),
            ("192.168.1.0377", "(hidden)"),
            ("192.168.1.300", "(hidden)"),
            ("Den 192.168.1.7777 x", "Den (hidden) x"),
            // a hardware address without separators, and with dots
            ("5caafd1a2b3c", "(hidden)"),
            ("5CAAFD1A2B3C", "(hidden)"),
            ("Den5caafd1a2b3c!", "Den(hidden)!"),
            ("mac=5caa.fd1a.2b3c;", "mac=(hidden);"),
            ("Den5CAA.FD1A.2B3Cx", "Den(hidden)x"),
            ("id 0123456789abcdef0123", "id (hidden)"),
        ] {
            assert_eq!(scrub(said), want, "{said}");
        }
        // a time or a ratio is not an address
        assert_eq!(scrub("Open 12:30:45 or 3:2"), "Open 12:30:45 or 3:2");
        // eleven hex digits, a short word and a date are left alone
        assert_eq!(scrub("5caafd1a2b3 and Beam and 20261208"), "5caafd1a2b3 and Beam and 20261208");
    }

    #[test]
    fn a_hostile_name_is_cut_and_scrubbed_fast() {
        let start = std::time::Instant::now();
        let long_dots = "1.".repeat(50_000);
        let long_digits = "1".repeat(100_000);
        let long_mixed = "192.168.1.77:".repeat(8_000);
        for hostile in [&long_dots, &long_digits, &long_mixed] {
            let s = scrub(hostile);
            assert!(s.chars().count() <= 201 && s.ends_with('\u{2026}'), "cut, and the cut part is not shown");
            assert!(!s.contains("192.168.1.77"), "{s}");
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(1), "took {:?}", start.elapsed());
        // a name just under the limit is kept whole, and one over it loses only the end
        let fits = "z".repeat(200);
        assert_eq!(scrub(&fits), fits);
        assert_eq!(scrub(&format!("{fits}b")), format!("{fits}\u{2026}"));
        assert_eq!(scrub(&format!("{fits}192.168.1.77")), format!("{fits}\u{2026}"));
    }

    #[test]
    fn a_name_in_a_line_is_scrubbed_in_every_field() {
        let pairing = Pairing { group: vec!["Den-192.168.1.5".into(), "Loft x_RINCON_AB01400".into()], ..Pairing::default() };
        let s = SpeakerLine::new("Kitchen,192.168.1.60", "Sonos One ip=10.0.0.2", "1.0 5C:AA:FD:1A:2B:3C", "192.168.1.60:1400", Control::Answers, Reach::Yes, &pairing);
        let all = format!("{s:?}");
        for secret in ["192.168.1.5", "192.168.1.60", "10.0.0.2", "RINCON", "5C:AA"] {
            assert!(!all.contains(secret), "{secret} in {all}");
        }
    }

    #[test]
    fn a_speaker_line_is_masked_when_it_is_made() {
        let pairing = Pairing { group: vec!["Den 192.168.1.5".into()], ..Pairing::default() };
        let s = SpeakerLine::new("Kitchen 192.168.1.60", "Sonos One", "1.0", "192.168.1.60:1400", Control::Answers, Reach::Yes, &pairing);
        assert_eq!((s.room.as_str(), s.address.as_str()), ("Kitchen 192.168.1.x", "192.168.1.x"));
        assert_eq!(s.pairing.group, ["Den 192.168.1.x"]);
        let t = Tried::new(&["192.168.1.20".to_string(), "fe80::1".to_string()], true, false, false, 0);
        assert_eq!(t.sources, ["192.168.1.x", "(hidden)"]);
    }

    #[test]
    fn the_words_in_the_json_are_fixed() {
        assert_eq!([Control::Answers, Control::UpnpOff, Control::NoAnswer].map(Control::key), ["answers", "upnp_off", "no_answer"]);
        assert_eq!([Reach::Yes, Reach::No, Reach::Failed, Reach::NotChecked].map(Reach::key), ["yes", "no", "failed", "not_checked"]);
    }
    fn nothing_found(device: Device, sources_known: bool, failed: bool) -> String {
        let tried = Tried::new(&["192.168.1.49".to_string()], sources_known, true, failed, 0);
        Report { version: "1".into(), system: "x".into(), device, speakers: Vec::new(), tried: Some(tried), setup: None, not_compared: None }.text()
    }

    #[test]
    fn a_phone_report_speaks_of_the_phone_and_gives_no_advice_for_a_mac_a_firewall_or_a_terminal() {
        for (known, failed) in [(true, false), (false, false), (true, true)] {
            let text = nothing_found(Device::Phone, known, failed);
            for word in ["computer", "Mac", "terminal", "firewall", "Firewall", "Windows", "Linux", "window"] {
                assert!(!text.contains(word), "{word} in the phone's report:\n{text}");
            }
            assert!(text.contains("this phone"), "{text}");
            assert!(text.contains("192.168.1.20"), "the address hint stays: {text}");
        }
        let text = nothing_found(Device::Phone, true, false);
        assert!(text.contains("VPN") && text.contains("Wi-Fi"));
    }

    /// A home theatre as the phone sees it: the bar, a sub and two rears, of which `silent` do not answer.
    fn theatre(room: &str, silent: usize) -> SpeakerLine {
        let mut line = SpeakerLine::new(room, "Sonos Arc", "1", "192.168.1.9", Control::Answers, Reach::Yes, &Pairing { sub: true, surrounds: true, ..Pairing::default() });
        let jobs = [channels::Job::Front(channels::Side::Both), channels::Job::Sub, channels::Job::LeftRear, channels::Job::RightRear];
        let place = |(i, job)| channels::Place { job, model: String::new(), presence: if i >= 4 - silent { channels::Presence::Silent } else { channels::Presence::Answers } };
        line.layout = Layout::Places(jobs.into_iter().enumerate().map(place).collect());
        line
    }

    fn seen(device: Device, speakers: Vec<SpeakerLine>) -> String {
        Report { version: "1".into(), system: "x".into(), device, speakers, tried: None, setup: None, not_compared: None }.text()
    }

    #[test]
    fn a_home_theatre_is_one_room_with_the_speakers_that_answer_counted() {
        let alone = || SpeakerLine::new("Kitchen", "Sonos One", "1", "192.168.1.8", Control::Answers, Reach::Yes, &Pairing::default());
        let has = |speakers: Vec<SpeakerLine>, want: &str| {
            let text = seen(Device::Computer, speakers);
            assert!(text.contains(want), "{want:?} missing:\n{text}");
            text
        };
        has(vec![theatre("Den", 0)], "\nWe see one room.\nIt has 4 speakers.\n\n  Room 1: Den\n");
        has(vec![theatre("Den", 1)], "\nWe see one room.\nIt has 3 speakers.\n");
        has(vec![theatre("Den", 0), alone()], "\nWe see 2 rooms.\nTogether they have 5 speakers.\n");
        // nothing to add when each room is one speaker
        has(vec![alone()], "\nWe see one room.\n\n");
        // a room that has a sub and does not say what is in it: no count that could be wrong
        let mut unsaid = theatre("Den", 0);
        for layout in [Layout::Nothing, Layout::Unreadable, Layout::NotRead] {
            unsaid.layout = layout;
            has(vec![unsaid.clone(), theatre("Loft", 0)], "\nWe see 2 rooms.\n\n");
        }
        // the same for a stereo pair: one of its two is what we talk to
        let pair = || SpeakerLine::new("Study", "Sonos One", "1", "192.168.1.6", Control::Answers, Reach::Yes, &Pairing { stereo_pair: true, ..Pairing::default() });
        has(vec![pair()], "\nWe see one room.\n\n");
        has(vec![pair(), theatre("Den", 0)], "\nWe see 2 rooms.\n\n");
        let nameless = SpeakerLine::new("", "", "", "192.168.1.7", Control::NoAnswer, Reach::NotChecked, &Pairing::default());
        has(vec![theatre("Den", 0), nameless], "\nWe see one room.\nIt has 4 speakers.\nWe could not read one speaker.\n");
    }

    #[test]
    fn a_phone_report_with_speakers_in_it_never_speaks_of_a_computer() {
        for (language, wrong) in [("en", "computer"), ("nl", "computer")] {
            crate::i18n::tests::in_language(language, || {
                for (control, reach) in [(Control::Answers, Reach::Yes), (Control::Answers, Reach::No), (Control::Answers, Reach::Failed), (Control::NoAnswer, Reach::NotChecked)] {
                    let line = SpeakerLine::new("Den", "", "", "192.168.1.9", control, reach, &Pairing::default());
                    let on_phone = seen(Device::Phone, vec![line.clone()]);
                    assert!(!on_phone.contains(wrong), "{on_phone}");
                    assert!(seen(Device::Computer, vec![line]).contains(wrong));
                }
            });
        }
    }

    #[test]
    fn the_computers_report_keeps_its_wording() {
        let text = nothing_found(Device::Computer, true, false);
        for word in ["this computer", "On a Mac", "firewall", "In a terminal"] {
            assert!(text.contains(word), "{word} missing:\n{text}");
        }
        assert!(!text.contains("this phone"));
    }

    #[test]
    fn the_phone_report_is_whole_in_the_other_languages_too() {
        crate::i18n::tests::in_language("nl", || {
            let text = nothing_found(Device::Phone, true, false);
            assert!(text.contains("deze telefoon") && !text.contains("computer") && !text.contains("Mac"), "{text}");
        });
        crate::i18n::tests::in_language("xx", || assert!(nothing_found(Device::Phone, true, false).contains("xx: ")));
    }
}
