//! "Check my system": what we see of the speakers on this network, in a form that is safe to show and to paste
//! into a question for help.
//!
//! The report only ever holds masked text. Addresses are cut down to their network part when a value is made
//! (`mask_address`), names and versions are cleaned of anything that looks like an address or a hardware
//! id (`scrub`), and what a speaker answered is kept as a fact (a flag or a kind), never as the answer's own
//! text. So the text, the JSON and a debug print are all safe by the way they are built. The speaker's unit id is
//! never kept at all: it contains the speaker's hardware address.

use std::net::Ipv4Addr;

use super::now::clean_text;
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

/// Text from a speaker, with control characters taken out and anything that looks like an address or a hardware id
/// hidden: a network address (masked as above), a unit id such as `RINCON_...` and a hardware address (six pairs of hex
/// digits, with : or - between them).
pub fn scrub(text: &str) -> String {
    clean_text(text)
        .split(' ')
        .map(|word| {
            let core = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if core.is_empty() {
                return word.to_string();
            }
            let hidden = if looks_like_address(core) {
                mask_address(core)
            } else if is_unit_id(core) || is_hardware_address(core) {
                msg!("check-id-hidden")
            } else {
                return word.to_string();
            };
            word.replacen(core, &hidden, 1)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn looks_like_address(word: &str) -> bool {
    let host = word.rsplit_once(':').filter(|(h, p)| !h.contains(':') && !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).map_or(word, |(h, _)| h);
    host.parse::<Ipv4Addr>().is_ok()
}

fn is_unit_id(word: &str) -> bool {
    word.len() >= 7 && word[..7].eq_ignore_ascii_case("RINCON_")
}

fn is_hardware_address(word: &str) -> bool {
    let parts: Vec<&str> = word.split([':', '-']).collect();
    parts.len() == 6 && parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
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
            pairing: Pairing { group: pairing.group.iter().map(|n| scrub(n)).collect(), ..pairing.clone() },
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The version of sonostune.
    pub version: String,
    /// The operating system, as Rust names it ("macos", "windows", "linux").
    pub system: String,
    pub speakers: Vec<SpeakerLine>,
    /// Only when no speaker was found.
    pub tried: Option<Tried>,
}

impl Report {
    /// The report as plain text, for the screen and for pasting.
    pub fn text(&self) -> String {
        let mut out = vec![msg!("check-intro", version = self.version.as_str(), system = self.system.as_str()), String::new()];
        if self.speakers.is_empty() {
            out.push(msg!("check-none-seen"));
        } else {
            out.push(msg!("check-count", count = (self.speakers.len() as i64)));
            for s in &self.speakers {
                out.push(String::new());
                out.extend(speaker_lines(s));
            }
        }
        out.push(String::new());
        out.push(msg!("check-file-server"));
        if let Some(t) = &self.tried {
            out.push(String::new());
            out.extend(tried_lines(t));
        }
        out.join("\n")
    }
}

fn speaker_lines(s: &SpeakerLine) -> Vec<String> {
    let name = if s.room.is_empty() { msg!("check-room-unknown") } else { s.room.clone() };
    let mut out = vec![format!("  {name}")];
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
        Control::NoAnswer => msg!("check-control-no"),
    });
    add(match s.reach {
        Reach::Yes => msg!("check-reach-yes"),
        Reach::No => msg!("check-reach-no"),
        Reach::Failed => msg!("check-reach-failed"),
        Reach::NotChecked => msg!("check-reach-not-checked"),
    });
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
    out
}

fn tried_lines(t: &Tried) -> Vec<String> {
    let mut out = vec![msg!("check-tried-heading"), msg!("check-tried-search")];
    if t.search_failed {
        out.push(msg!("check-tried-failed"));
    } else if !t.sources_known {
        out.push(msg!("check-tried-sources-unknown"));
    } else if !t.sources.is_empty() {
        out.push(msg!("check-tried-sources", count = (t.sources.len() as i64), sources = list_comma(&t.sources)));
    }
    if !t.search_failed {
        out.push(if t.answered == 0 { msg!("check-tried-nothing-answered") } else { msg!("check-tried-answered", count = (t.answered as i64)) });
    }
    if t.vpn_may_be_on {
        out.push(msg!("check-vpn"));
    }
    out.push(String::new());
    out.push(msg!("check-hints-heading"));
    for hint in [msg!("check-hint-on"), msg!("check-hint-network"), msg!("check-hint-mac"), msg!("check-hint-firewall"), msg!("check-hint-address")] {
        out.push(hint);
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
}
