//! "Stats for nerds" in Check my system: what each speaker of a room counts about its own network link, looked at twice a
//! few seconds apart, so that totals become rates.
//!
//! The pages of a speaker are read for a few named numbers only. Nothing else on them is kept, shown or put in an error: no
//! hardware address, no network name, no IPv6 address, no raw text. Counters can wrap or start again, so a second value that
//! is lower than the first is "restarted counting" and never a negative rate.
//!
//! What the speakers count is not proof that the sound never drops. The report says so.

use std::time::Duration;

use super::tuning::Role;
use crate::i18n::{list_and, msg};

/// How long the two looks are apart.
pub const WINDOW: Duration = Duration::from_secs(10);
/// How many times a speaker is asked to answer while we wait, to time its answers.
pub const ASKS: u32 = 5;

/// The totals of one look at the network interfaces of a speaker: the radio ones (`ath*` and `ap*`, or `ra*` and `apcli*` on
/// speakers with another make of radio) and the cable (`eth*`). The loopback is left out. The bridge (`br0`) is used only for
/// the traffic of a speaker whose own links count nothing at all (a Sub Mini), and never for errors: it counts every
/// broadcast frame that all speakers ignore as "dropped", which is not loss on the radio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Bytes and packets that came in and went out over the radio or cable that carries the music (`ath*`, `ra*`, `apcli*`
    /// and `eth*`), or over the bridge when `bridge_only`.
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_packets: u64,
    pub tx_packets: u64,
    /// Errors and drops on every radio and cable interface.
    pub errors: u64,
    pub dropped: u64,
    /// The links of the speaker count no traffic at all, so the traffic is that of the bridge. Zero errors and drops then
    /// mean nothing: they come from links that do not count.
    pub bridge_only: bool,
}

impl Counters {
    /// The errors and drops are those of links that count nothing, and there are none: that is no proof of none.
    pub fn losses_unknown(&self) -> bool {
        self.bridge_only && self.errors == 0 && self.dropped == 0
    }
}

/// How a speaker is joined to the network, in the speaker's own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A client of the Wi-Fi network at home.
    Station,
    /// Linked to the main speaker of a home theatre, which has its own link.
    Satellite,
    Other,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Station => "station",
            Mode::Satellite => "satellite",
            Mode::Other => "other",
        }
    }
}

/// What the radio of a speaker says about itself in one look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Radio {
    pub mode: Option<Mode>,
    /// The Wi-Fi channel it is on (the first the speaker names).
    pub channel: Option<u32>,
    /// The channel of a link of its own, when it names a second one that differs (a soundbar to its sub and rears).
    pub own_channel: Option<u32>,
    /// The background noise in dBm, the worst of the chains that report one.
    pub noise_dbm: Option<i32>,
    /// The radio errors the speaker has counted, as it says "since the last reading".
    pub phy_errors: Option<u64>,
}

/// One look at one speaker. Either part is None when the speaker does not give it (another model, an older version).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub counters: Option<Counters>,
    pub radio: Option<Radio>,
}

fn number_after(line: &str, key: &str) -> Option<Option<u64>> {
    let at = line.find(key)? + key.len();
    let digits: String = line[at..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    Some(digits.parse().ok())
}

/// What an interface of a speaker is to us.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Interface {
    /// Carries the music: its traffic, errors and drops count.
    Link,
    /// A radio whose traffic is not the music (`ap0`): its errors and drops count.
    ErrorsOnly,
    Bridge,
}

impl Interface {
    fn of(name: &str) -> Option<Interface> {
        let numbered = |kind: &str| name.strip_prefix(kind).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
        if name.starts_with("ath") || name.starts_with("eth") || numbered("ra") || numbered("apcli") {
            Some(Interface::Link)
        } else if name.starts_with("ap") {
            Some(Interface::ErrorsOnly)
        } else if name == "br0" {
            Some(Interface::Bridge)
        } else {
            None
        }
    }
}

/// The counters in the text of `ifconfig`, which the speaker gives on its support page. Only the numbers named here are read.
/// None when no interface of interest is there with its numbers, or when one of its numbers is not a number (the page is
/// not what we expect, so nothing is made up).
pub fn parse_ifconfig(page: &str) -> Option<Counters> {
    // the text sits inside a command element: leave the markup out, and the text before and after it
    let text = match page.find("<Command") {
        Some(at) => {
            let rest = &page[at..];
            let inner = rest.find('>').map_or("", |g| &rest[g + 1..]);
            inner.split("</Command").next().unwrap_or("")
        }
        None => page,
    };
    let text = text.trim_start_matches("<![CDATA[");
    let mut c = Counters::default();
    let mut bridge = Counters { bridge_only: true, ..Counters::default() };
    let mut seen = false;
    // what the current block is
    let mut kind: Option<Interface> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(char::is_whitespace) {
            let name = line.split_whitespace().next().unwrap_or("").trim_end_matches(':');
            kind = Interface::of(name);
            continue;
        }
        let Some(kind) = kind else { continue };
        // where the traffic of this block goes
        let traffic = match kind {
            Interface::Link => Some(&mut c),
            Interface::Bridge => Some(&mut bridge),
            Interface::ErrorsOnly => None,
        };
        let line = line.trim();
        let side = |key: &str| number_after(line, key);
        if line.starts_with("RX packets:") || line.starts_with("TX packets:") {
            let rx = line.starts_with("RX");
            let (p, e, d) = (side("packets:")?, side("errors:")?, side("dropped:")?);
            let (p, e, d) = (p?, e?, d?);
            if let Some(t) = traffic {
                if rx { t.rx_packets = t.rx_packets.checked_add(p)? } else { t.tx_packets = t.tx_packets.checked_add(p)? }
            }
            if kind != Interface::Bridge {
                seen = true;
                c.errors = c.errors.checked_add(e)?;
                c.dropped = c.dropped.checked_add(d)?;
            }
        } else if line.starts_with("RX bytes:") {
            if let Some(t) = traffic {
                let (rx, tx) = (side("RX bytes:")?, side("TX bytes:")?);
                t.rx_bytes = t.rx_bytes.checked_add(rx?)?;
                t.tx_bytes = t.tx_bytes.checked_add(tx?)?;
            }
        }
    }
    let carried = |x: &Counters| x.rx_packets > 0 || x.tx_packets > 0;
    if !carried(&c) && carried(&bridge) {
        c = Counters { errors: c.errors, dropped: c.dropped, ..bridge };
    }
    seen.then_some(c)
}

/// The radio status page of a speaker. Only the named fields are read. None when none of them is there.
pub fn parse_radio(page: &str) -> Option<Radio> {
    let mut radio = Radio::default();
    let mut channels: Vec<u32> = Vec::new();
    for line in page.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("Mode:") {
            if rest.contains("INFRA") {
                radio.mode = Some(if rest.contains("(station)") {
                    Mode::Station
                } else if rest.contains("(satellite)") {
                    Mode::Satellite
                } else {
                    Mode::Other
                });
            }
        } else if let Some(at) = line.find("IEEE channel:") {
            if let Some(Some(n)) = number_after(&line[at..], "IEEE channel:").map(|n| n.and_then(|n| u32::try_from(n).ok())) {
                // a speaker without a second channel can say 0 for it, and no channel is 0
                if n != 0 {
                    channels.push(n);
                }
            }
        } else if let Some(rest) = line.strip_prefix("Noise Floor:") {
            // unused chains say 0, and 0 dBm is not a noise floor
            let word = rest.split_whitespace().next().unwrap_or("");
            if let Ok(n) = word.parse::<i32>() {
                if n != 0 && (-200..0).contains(&n) {
                    radio.noise_dbm = Some(radio.noise_dbm.map_or(n, |old| old.max(n)));
                }
            }
        } else if let Some(rest) = line.strip_prefix("PHY errors since last reading/reset:") {
            radio.phy_errors = rest.split_whitespace().next().and_then(|w| w.parse().ok());
        }
    }
    radio.channel = channels.first().copied();
    radio.own_channel = channels.iter().copied().find(|c| Some(*c) != radio.channel);
    (radio != Radio::default()).then_some(radio)
}

/// A figure that was worked out, or why not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Counted<T> {
    /// The speaker does not give it, or a look failed.
    Unknown,
    /// A second value below the first: the speaker started counting again, so there is no rate.
    Restarted,
    Value(T),
}

impl<T> Counted<T> {
    pub fn value(&self) -> Option<&T> {
        match self {
            Counted::Value(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traffic {
    pub in_mbit: f64,
    pub out_mbit: f64,
    pub in_packets: f64,
    pub out_packets: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Losses {
    pub errors: u64,
    pub dropped: u64,
}

/// How the speaker answered when asked a few times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    pub asked: u32,
    pub missed: u32,
    /// The times of the answers that came, in milliseconds. None when none came.
    pub lowest_ms: Option<u64>,
    pub middle_ms: Option<u64>,
    pub highest_ms: Option<u64>,
}

impl Answers {
    pub fn of(asked: u32, times: &[Option<Duration>]) -> Answers {
        let mut got: Vec<u64> = times.iter().flatten().map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64).collect();
        got.sort_unstable();
        Answers { asked, missed: asked.saturating_sub(got.len() as u32), lowest_ms: got.first().copied(), middle_ms: got.get(got.len() / 2).copied(), highest_ms: got.last().copied() }
    }
}

/// Whether a speaker has a Trueplay tuning, and whether it is on: the speaker's own word `sonarState` (Sonar is its name
/// for Trueplay), read from its status and kept as nothing more than this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tuned {
    /// Has a tuning and it is on.
    On,
    /// Has a tuning and it is off.
    Off,
    /// Says there is none it can use. Mostly that is a speaker without a tuning, but not always: a bar that had taken one kept
    /// saying this until every speaker of its set had one (#271). So it is never called "has no tuning".
    Unavailable,
}

impl Tuned {
    /// The fixed word for a script (`--json`).
    pub fn key(self) -> &'static str {
        match self {
            Tuned::On => "on",
            Tuned::Off => "off",
            Tuned::Unavailable => "unavailable",
        }
    }

    /// Does the speaker say it has a tuning, on or off?
    pub fn has_tuning(self) -> bool {
        self != Tuned::Unavailable
    }
}

/// The most of a status answer we look at. The real answer is under 100 bytes.
pub const MOST_STATUS: usize = 4 * 1024;

/// The tuning state in the answer of a speaker's Trueplay status: only the field `sonarState` is read, and only the three
/// values seen on real speakers count. Any other value, a missing field, or text that is not that answer gives None: it is
/// not known, and nothing is made up. Nothing else of the answer is looked at.
pub fn parse_tuning(answer: &str) -> Option<Tuned> {
    if answer.len() > MOST_STATUS {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(answer).ok()?;
    match v.get("sonarState")?.as_str()? {
        "ENABLED_AVAILABLE" => Some(Tuned::On),
        "DISABLED_AVAILABLE" => Some(Tuned::Off),
        "DISABLED_UNAVAILABLE" => Some(Tuned::Unavailable),
        _ => None,
    }
}

/// The numbers of one physical speaker.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub room: String,
    pub role: Role,
    pub model: String,
    /// The radio as it was at the second look (or the first, when the second gave nothing).
    pub radio: Option<Radio>,
    pub traffic: Counted<Traffic>,
    pub losses: Counted<Losses>,
    /// The counters as they stood at the last look that gave them: everything since the speaker started counting.
    pub totals: Option<Counters>,
    pub phy_errors: Counted<u64>,
    pub answers: Answers,
    /// Its Trueplay tuning. None when the speaker did not say (an older one, or no answer): never "no tuning".
    pub tuning: Option<Tuned>,
}

impl Stats {
    /// Did the speaker give any number at all?
    pub fn read(&self) -> bool {
        self.radio.is_some() || self.totals.is_some() || self.traffic != Counted::Unknown || self.losses != Counted::Unknown
    }

    /// Errors, drops or answers that did not come. Not the signals the radio could not make out (`phy_errors`): a healthy
    /// speaker counts hundreds of those in ten seconds with other Wi-Fi nearby, while it loses nothing.
    pub fn trouble(&self) -> bool {
        self.has_losses() || self.answers.missed > 0
    }

    /// Did the speaker start counting again, so that a figure is left out?
    pub fn restarted(&self) -> bool {
        self.traffic == Counted::Restarted || self.losses == Counted::Restarted || self.phy_errors == Counted::Restarted
    }

    /// Errors or drops between the two looks.
    pub fn has_losses(&self) -> bool {
        self.losses.value().is_some_and(|l| l.errors > 0 || l.dropped > 0)
    }

    pub fn label(&self) -> String {
        let room = crate::domain::check::scrub(&self.room);
        let role = self.role.name();
        if self.model.is_empty() {
            msg!("nerds-label-no-model", room = room, role = role)
        } else {
            msg!("nerds-label", room = room, role = role, model = crate::domain::check::scrub(&self.model))
        }
    }
}

/// The whole look.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub speakers: Vec<Stats>,
    /// How long the two looks were apart, in seconds (what the speakers' own clocks would call the window is not used).
    pub seconds: u64,
    /// The person stopped it before the second look.
    pub stopped: bool,
    /// How many rooms were asked for and could not be read at all. They are not in `speakers`.
    pub unread_rooms: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Stopped,
    NoNumbers,
    /// `losses`: speakers with errors or drops. `missed`: speakers with answers that did not come. At least one is not empty.
    Errors { losses: Vec<String>, missed: Vec<String> },
    /// No errors seen, but these speakers gave no count of errors to go by, or some rooms could not be read at all
    /// (`Report::unread_rooms`). The list may be empty then.
    Partly(Vec<String>),
    Clean,
}

impl Verdict {
    /// The speakers behind an "errors" verdict, once each, in the order of the report: errors or drops, or answers that did not come.
    pub fn errors_on(&self, all: &[Stats]) -> Vec<String> {
        match self {
            Verdict::Errors { .. } => all.iter().filter(|s| s.trouble()).map(Stats::label).collect(),
            _ => Vec::new(),
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Verdict::Stopped => "stopped",
            Verdict::NoNumbers => "no_numbers",
            Verdict::Errors { .. } => "errors",
            Verdict::Partly(_) => "partly",
            Verdict::Clean => "clean",
        }
    }
}

/// Mbit/s and packets/s from two looks, or why not. `seconds` is how far apart they were.
pub fn traffic_between(a: &Counters, b: &Counters, seconds: f64) -> Counted<Traffic> {
    if counting_restarted(a, b) {
        return Counted::Restarted;
    }
    // too short a time gives rates that mean nothing
    // the links began to count between the looks: the two totals are of different things
    if seconds.is_nan() || seconds < 1.0 || a.bridge_only != b.bridge_only {
        return Counted::Unknown;
    }
    let mbit = |n: u64| n as f64 * 8.0 / seconds / 1_000_000.0;
    Counted::Value(Traffic { in_mbit: mbit(b.rx_bytes - a.rx_bytes), out_mbit: mbit(b.tx_bytes - a.tx_bytes), in_packets: (b.rx_packets - a.rx_packets) as f64 / seconds, out_packets: (b.tx_packets - a.tx_packets) as f64 / seconds })
}

/// Did the speaker start counting again between two looks? It is a fact about its whole counter page: if any of the
/// counters went down, none of the differences between the two looks can be trusted, so traffic and losses both leave them out.
pub fn counting_restarted(a: &Counters, b: &Counters) -> bool {
    if a.bridge_only != b.bridge_only {
        // links that had counted and now stand at zero started again; the totals of a bridge and of links can't be compared
        let had_counted = a.rx_packets > 0 || a.tx_packets > 0;
        return (b.bridge_only && had_counted) || b.errors < a.errors || b.dropped < a.dropped;
    }
    b.rx_bytes < a.rx_bytes || b.tx_bytes < a.tx_bytes || b.rx_packets < a.rx_packets || b.tx_packets < a.tx_packets || b.errors < a.errors || b.dropped < a.dropped
}

/// Errors and drops that came between two looks, or that the counting started again. None seen on links that count
/// nothing is not known, and never "none".
pub fn losses_between(a: &Counters, b: &Counters) -> Counted<Losses> {
    if counting_restarted(a, b) {
        return Counted::Restarted;
    }
    let l = Losses { errors: b.errors - a.errors, dropped: b.dropped - a.dropped };
    if b.bridge_only && l == (Losses { errors: 0, dropped: 0 }) { Counted::Unknown } else { Counted::Value(l) }
}

/// Radio errors that came between two looks. The speaker sets this number to zero every time the page is read ("since last
/// reading/reset"), so the second number already is the count since the first look, and never a difference. Without a first
/// look nobody knows since when it counts. `counters_restarted`: the speaker's counters went down, so it did not count
/// all the time between the looks.
pub fn phy_between(a: Option<u64>, b: Option<u64>, counters_restarted: bool) -> Counted<u64> {
    match (a, b) {
        (Some(_), Some(_)) if counters_restarted => Counted::Restarted,
        (Some(_), Some(b)) => Counted::Value(b),
        _ => Counted::Unknown,
    }
}

impl Report {
    pub fn verdict(&self) -> Verdict {
        if self.stopped {
            return Verdict::Stopped;
        }
        if !self.speakers.iter().any(Stats::read) {
            return Verdict::NoNumbers;
        }
        let losses: Vec<String> = self.speakers.iter().filter(|s| s.has_losses()).map(Stats::label).collect();
        let missed: Vec<String> = self.speakers.iter().filter(|s| s.answers.missed > 0).map(Stats::label).collect();
        if !losses.is_empty() || !missed.is_empty() {
            return Verdict::Errors { losses, missed };
        }
        let open = self.not_checked();
        if open.is_empty() && self.unread_rooms == 0 { Verdict::Clean } else { Verdict::Partly(open) }
    }

    /// The speakers with no count of errors between the two looks: they gave none, a look failed, or they started counting again.
    pub fn not_checked(&self) -> Vec<String> {
        self.speakers.iter().filter(|s| s.losses.value().is_none()).map(Stats::label).collect()
    }

    /// The rooms where some speakers have a Trueplay tuning and others say there is none they can use, each with those others. One
    /// set was seen whose bar only switched a tuning on when every speaker had one. A speaker that did not say counts for
    /// neither side, and a room is not named unless one speaker is known to have a tuning and another to say it has none to use.
    pub fn partly_tuned(&self) -> Vec<(String, Vec<&Stats>)> {
        let mut rooms: Vec<&str> = Vec::new();
        for s in &self.speakers {
            if !rooms.contains(&s.room.as_str()) {
                rooms.push(&s.room);
            }
        }
        rooms
            .into_iter()
            .filter_map(|room| {
                let here: Vec<&Stats> = self.speakers.iter().filter(|s| s.room == room).collect();
                let without: Vec<&Stats> = here.iter().copied().filter(|s| s.tuning == Some(Tuned::Unavailable)).collect();
                let has_one = here.iter().any(|s| s.tuning.is_some_and(Tuned::has_tuning));
                (has_one && !without.is_empty()).then(|| (room.to_string(), without))
            })
            .collect()
    }

    pub fn text(&self) -> String {
        let mut out = vec![msg!("nerds-title")];
        let verdict = self.verdict();
        let unchecked = self.not_checked();
        out.push(match verdict.clone() {
            Verdict::Stopped => msg!("nerds-verdict-stopped"),
            Verdict::NoNumbers => msg!("nerds-verdict-none"),
            Verdict::Errors { losses, missed } if missed.is_empty() => msg!("nerds-verdict-errors", list = list_and(&losses)),
            Verdict::Errors { losses, missed } if losses.is_empty() => msg!("nerds-verdict-missed", list = list_and(&missed)),
            Verdict::Errors { losses, missed } => msg!("nerds-verdict-errors-and-missed", errors = list_and(&losses), missed = list_and(&missed)),
            Verdict::Partly(list) if list.is_empty() => msg!("nerds-verdict-partly-rooms"),
            Verdict::Partly(list) => {
                let others = if list.len() < self.speakers.len() { "some" } else { "none" };
                msg!("nerds-verdict-partly", others = others, list = list_and(&list))
            }
            Verdict::Clean => msg!("nerds-verdict-clean"),
        });
        // errors come first in the first line, and it does not say that another speaker could not be checked
        if matches!(verdict, Verdict::Errors { .. }) && !unchecked.is_empty() {
            out.push(msg!("nerds-also-not-checked", list = list_and(&unchecked)));
        }
        if self.unread_rooms > 0 && !self.stopped {
            out.push(msg!("nerds-rooms-unread", rooms = n(self.unread_rooms as u64)));
        }
        if !self.stopped {
            out.push(msg!("nerds-window", seconds = n(self.seconds)));
        }
        out.push(msg!("nerds-note"));
        for (room, without) in self.partly_tuned() {
            let list: Vec<String> = without.iter().map(|s| s.label()).collect();
            out.push(msg!("nerds-tuning-mixed", room = crate::domain::check::scrub(&room), list = list_and(&list), count = n(list.len() as u64)));
        }
        for s in &self.speakers {
            out.push(String::new());
            out.push(s.label());
            for line in s.lines() {
                out.push(format!("  {line}"));
            }
        }
        if self.speakers.iter().any(Stats::read) {
            out.push(String::new());
            out.push(msg!("nerds-legend-title"));
            for line in [msg!("nerds-legend-channel"), msg!("nerds-legend-noise"), msg!("nerds-legend-losses"), msg!("nerds-legend-phy"), msg!("nerds-legend-answers")] {
                out.push(format!("  {line}"));
            }
        }
        out.join("\n")
    }
}

fn n(v: u64) -> i64 {
    v.min(i64::MAX as u64) as i64
}

/// Two decimals: a sub sends 0.03 Mbit/s, and "0.0" would read as nothing at all.
fn two(v: f64) -> String {
    format!("{v:.2}")
}

impl Stats {
    fn lines(&self) -> Vec<String> {
        let tuning = self.tuning.map(|t| msg!("nerds-tuning", state = match t { Tuned::On => "is-on", Tuned::Off => "is-off", Tuned::Unavailable => "is-unavailable" }));
        if !self.read() {
            return tuning.into_iter().chain([msg!("nerds-no-numbers"), self.answer_line()]).collect();
        }
        let mut out: Vec<String> = tuning.into_iter().collect();
        if let Some(r) = &self.radio {
            if let Some(ch) = r.channel {
                out.push(match r.mode {
                    Some(Mode::Station) => msg!("nerds-link-station", channel = i64::from(ch)),
                    Some(Mode::Satellite) => msg!("nerds-link-satellite", channel = i64::from(ch)),
                    _ => msg!("nerds-link-other", channel = i64::from(ch)),
                });
            }
            if let Some(ch) = r.own_channel {
                out.push(msg!("nerds-link-own", channel = i64::from(ch)));
            }
            if let Some(n) = r.noise_dbm {
                out.push(msg!("nerds-noise", level = i64::from(n)));
            }
        }
        if let Counted::Value(t) = &self.traffic {
            out.push(msg!("nerds-traffic", inbound = two(t.in_mbit), outbound = two(t.out_mbit), pin = format!("{:.0}", t.in_packets), pout = format!("{:.0}", t.out_packets)));
        }
        match &self.losses {
            Counted::Value(l) if l.errors == 0 && l.dropped == 0 => out.push(msg!("nerds-losses-none")),
            Counted::Value(l) => out.push(msg!("nerds-losses", errors = n(l.errors), dropped = n(l.dropped))),
            Counted::Unknown if self.totals.is_some_and(|t| t.bridge_only) => out.push(msg!("nerds-losses-not-counted")),
            _ => {}
        }
        if let Counted::Value(p) = &self.phy_errors {
            out.push(msg!("nerds-phy", count = n(*p)));
        }
        if let Some(t) = &self.totals {
            let gb = |bytes: u64| format!("{:.1}", bytes as f64 / 1e9);
            out.push(if t.losses_unknown() {
                msg!("nerds-totals-traffic", inbound = gb(t.rx_bytes), outbound = gb(t.tx_bytes))
            } else {
                msg!("nerds-totals", inbound = gb(t.rx_bytes), outbound = gb(t.tx_bytes), errors = n(t.errors), dropped = n(t.dropped))
            });
        }
        if self.restarted() {
            out.push(msg!("nerds-restarted"));
        }
        out.push(self.answer_line());
        out
    }

    fn answer_line(&self) -> String {
        let a = &self.answers;
        match (a.lowest_ms, a.middle_ms, a.highest_ms) {
            (Some(l), Some(m), Some(h)) => msg!("nerds-answers", heard = i64::from(a.asked - a.missed), asked = i64::from(a.asked), low = n(l), mid = n(m), high = n(h)),
            _ => msg!("nerds-answers-none", asked = i64::from(a.asked)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // made-up addresses from the ranges set aside for documentation
    const IFCONFIG: &str = "<ZPSupportInfo><Command>ap0       Link encap:Ethernet  HWaddr 00:00:5E:00:53:01
          UP BROADCAST RUNNING MULTICAST  MTU:1500  Metric:1
          RX packets:10 errors:1 dropped:2 overruns:0 frame:0
          TX packets:20 errors:3 dropped:4 overruns:0 carrier:0
          RX bytes:1000 (1000.0 B)  TX bytes:2000 (2.0 KiB)

ath0      Link encap:Ethernet  HWaddr 00:00:5E:00:53:02
          inet6 addr: 2001:db8::1/64 Scope:Link
          RX packets:1000 errors:0 dropped:0 overruns:0 frame:0
          TX packets:2000 errors:0 dropped:0 overruns:0 carrier:0
          RX bytes:100000 (97.6 KiB)  TX bytes:200000 (195.3 KiB)

ath1      Link encap:Ethernet  HWaddr 00:00:5E:00:53:03
          RX packets:5000 errors:0 dropped:0 overruns:0 frame:0
          TX packets:6000 errors:0 dropped:0 overruns:0 carrier:0
          RX bytes:500000 (488.2 KiB)  TX bytes:600000 (585.9 KiB)

br0       Link encap:Ethernet  HWaddr 00:00:5E:00:53:04
          inet addr:192.0.2.9  Bcast:192.0.2.255  Mask:255.255.255.0
          RX packets:77 errors:0 dropped:43 overruns:0 frame:0
          TX packets:88 errors:0 dropped:0 overruns:0 carrier:0
          RX bytes:7700 (7.5 KiB)  TX bytes:8800 (8.5 KiB)

eth0      Link encap:Ethernet  HWaddr 00:00:5E:00:53:05
          RX packets:300 errors:0 dropped:0 overruns:0 frame:0
          TX packets:400 errors:0 dropped:0 overruns:0 carrier:0
          RX bytes:30000 (29.3 KiB)  TX bytes:40000 (39.0 KiB)

lo        Link encap:Local Loopback
          RX packets:9999 errors:9 dropped:9 overruns:0 frame:0
          TX packets:9999 errors:9 dropped:9 overruns:0 carrier:0
          RX bytes:99990 (97.6 KiB)  TX bytes:99990 (97.6 KiB)
</Command></ZPSupportInfo>";

    const RADIO: &str = "Mode: INFRA (station)\nOperating on channel 5180\nIEEE channel: 36\nHT Channel is 5680\nIEEE channel: 136\nNoise Floor:  -98 dBm (chain 0 ctl)\nNoise Floor:  0 dBm (chain 1 ctl)\nNoise Floor:  -95 dBm (chain 2 ctl)\nPHY errors since last reading/reset: 7\nRX Stats RSSI AVG 0\n";

    #[test]
    fn the_counters_are_the_radio_and_cable_and_not_the_bridge_or_loopback() {
        let c = parse_ifconfig(IFCONFIG).expect("counters");
        // traffic: ath0 + ath1 + eth0, not ap0, br0 or lo
        assert_eq!((c.rx_bytes, c.tx_bytes), (100000 + 500000 + 30000, 200000 + 600000 + 40000));
        assert_eq!((c.rx_packets, c.tx_packets), (1000 + 5000 + 300, 2000 + 6000 + 400));
        // errors and drops: ap0 too, but not br0 (its drops are broadcasts everyone ignores) or lo
        assert_eq!((c.errors, c.dropped), (1 + 3, 2 + 4));
    }

    #[test]
    fn a_page_that_is_not_there_or_not_ours_gives_no_counters() {
        assert_eq!(parse_ifconfig(""), None);
        // the 111 byte answer a missing page gives
        assert_eq!(parse_ifconfig("<?xml version=\"1.0\" ?><ZPSupportInfo></ZPSupportInfo>"), None);
        // only interfaces we leave out
        assert_eq!(parse_ifconfig("br0  Link encap:Ethernet\n  RX packets:1 errors:0 dropped:43 overruns:0 frame:0\n"), None);
        // a number that is not a number: nothing is made up
        assert_eq!(parse_ifconfig("ath0  Link\n  RX packets:x errors:0 dropped:0 overruns:0 frame:0\n"), None);
        // a number too big for the counter does not wrap into a small one
        assert_eq!(parse_ifconfig("ath0  Link\n  RX packets:99999999999999999999999 errors:0 dropped:0\n"), None);
    }

    #[test]
    fn what_is_read_never_holds_an_address_or_text_of_the_page() {
        let c = parse_ifconfig(IFCONFIG).unwrap();
        let shown = format!("{c:?}");
        for hidden in ["00:00:5E", "2001:db8", "192.0.2", "Link encap"] {
            assert!(!shown.contains(hidden), "{shown}");
        }
        let r = format!("{:?}", parse_radio(RADIO).unwrap());
        assert!(!r.contains("RSSI"), "{r}");
    }

    #[test]
    fn the_radio_page_gives_channel_mode_noise_and_radio_errors() {
        let r = parse_radio(RADIO).expect("radio");
        assert_eq!((r.mode, r.channel, r.own_channel), (Some(Mode::Station), Some(36), Some(136)));
        // the worst of the chains that report one, and a chain that says 0 is not one
        assert_eq!(r.noise_dbm, Some(-95));
        assert_eq!(r.phy_errors, Some(7));
        let sat = parse_radio("Mode: INFRA (satellite)\nIEEE channel: 136\nIEEE channel: 136\nNoise Floor:  0 dBm\n").unwrap();
        assert_eq!((sat.mode, sat.channel, sat.own_channel, sat.noise_dbm), (Some(Mode::Satellite), Some(136), None, None));
        // an Arc of the first generation has no second channel and says 0 for it: 0 is not a channel
        let arc = parse_radio("Mode: INFRA (station)\nOperating on channel 2412\n   IEEE channel: 1\nHome channel is 2412\n   IEEE channel: 1\nHT Channel is 0\n   IEEE channel: 0\nHT AP mode: on\n").unwrap();
        assert_eq!((arc.mode, arc.channel, arc.own_channel), (Some(Mode::Station), Some(1), None));
        // a 0 is passed over wherever it stands, and never hides a real channel
        let zero_first = parse_radio("IEEE channel: 0\nIEEE channel: 36\nIEEE channel: 0\nIEEE channel: 136\n").unwrap();
        assert_eq!((zero_first.channel, zero_first.own_channel), (Some(36), Some(136)));
        assert_eq!(parse_radio("IEEE channel: 0\n"), None);
        assert_eq!(parse_radio("nothing we know\nRX Stats RSSI AVG 0\n"), None);
        assert_eq!(parse_radio(""), None);
    }

    fn c(rx: u64, tx: u64, rp: u64, tp: u64, e: u64, d: u64) -> Counters {
        Counters { rx_bytes: rx, tx_bytes: tx, rx_packets: rp, tx_packets: tp, errors: e, dropped: d, bridge_only: false }
    }

    /// One block of the page, with the same number of packets and bytes in and out.
    fn block(name: &str, count: u64, errors: u64, dropped: u64) -> String {
        format!("{name}  Link encap:Ethernet\n  RX packets:{count} errors:{errors} dropped:{dropped} overruns:0 frame:0\n  TX packets:{count} errors:0 dropped:0 overruns:0 carrier:0\n  RX bytes:{count} (x)  TX bytes:{count} (x)\n\n")
    }

    #[test]
    fn a_soundbar_with_another_make_of_radio_counts_its_own_links_and_not_the_bridge() {
        // an Arc of the first generation: everything comes in over apcli0
        let page = [block("apcli0", 64, 0, 1), block("ath0", 0, 0, 0), block("br0", 74, 0, 900), block("eth0", 0, 0, 0), block("ra0", 5, 313, 0), block("ra1", 7, 0, 2)].concat();
        assert_eq!(parse_ifconfig(&page), Some(c(76, 76, 76, 76, 313, 3)));
        // names that only look like those are not links
        assert_eq!(parse_ifconfig(&block("radio", 9, 9, 9)), None);
        assert_eq!(parse_ifconfig(&[block("ath0", 1, 0, 0), block("apclix", 9, 4, 0)].concat()), Some(c(1, 1, 1, 1, 4, 0)));
    }

    #[test]
    fn a_speaker_whose_links_count_nothing_gives_the_traffic_of_the_bridge_and_no_word_on_errors() {
        // a Sub Mini
        let page = |count, errors| [block("ath0", 0, 0, 0), block("br0", count, 0, 900), block("eth0", 0, 0, 0), block("ra0", 0, errors, 0)].concat();
        let a = parse_ifconfig(&page(100, 0)).unwrap();
        let b = parse_ifconfig(&page(136, 0)).unwrap();
        assert_eq!(a, Counters { bridge_only: true, ..c(100, 100, 100, 100, 0, 0) }, "and not the drops of the bridge");
        assert_eq!(traffic_between(&a, &b, 10.0).value().map(|t| t.in_packets), Some(3.6));
        assert_eq!(losses_between(&a, &b), Counted::Unknown);
        assert!(b.losses_unknown());
        // an error that a link does count is said
        let hurt = parse_ifconfig(&page(136, 2)).unwrap();
        assert_eq!(losses_between(&a, &hurt), Counted::Value(Losses { errors: 2, dropped: 0 }));
        assert!(!hurt.losses_unknown());
        // a restart is still one
        assert_eq!((losses_between(&b, &a), traffic_between(&b, &a, 10.0)), (Counted::Restarted, Counted::Restarted));
    }

    #[test]
    fn the_bridge_and_the_links_are_never_compared_with_each_other() {
        let bridge = Counters { bridge_only: true, ..c(1000, 1000, 100, 100, 0, 0) };
        // the links began to count: no rate from two different things, and what they counted is of this window
        let links = c(10, 10, 1, 1, 0, 0);
        assert!(!counting_restarted(&bridge, &links));
        assert_eq!(traffic_between(&bridge, &links, 10.0), Counted::Unknown);
        assert_eq!(losses_between(&bridge, &links), Counted::Value(Losses { errors: 0, dropped: 0 }));
        assert!(counting_restarted(&Counters { errors: 3, ..bridge }, &links));
        assert!(counting_restarted(&Counters { dropped: 3, ..bridge }, &links));
        // links that had counted and now stand at zero started again, also when the bridge has the higher number
        assert_eq!((traffic_between(&links, &bridge, 10.0), losses_between(&links, &bridge)), (Counted::Restarted, Counted::Restarted));
        // nothing had counted yet at the first look: no restart, and no rate
        let idle = c(0, 0, 0, 0, 0, 0);
        assert!(!counting_restarted(&idle, &bridge));
        assert_eq!((traffic_between(&idle, &bridge, 10.0), losses_between(&idle, &bridge)), (Counted::Unknown, Counted::Unknown));
    }

    #[test]
    fn a_bridge_or_a_link_that_only_sends_or_only_receives_has_traffic() {
        let one_way = |name: &str, rx: u64, tx: u64| format!("{name}  Link\n  RX packets:{rx} errors:0 dropped:0\n  TX packets:{tx} errors:0 dropped:0\n  RX bytes:{rx} (x)  TX bytes:{tx} (x)\n");
        for (rx, tx) in [(5, 0), (0, 5)] {
            let bridge = parse_ifconfig(&(one_way("ath0", 0, 0) + &one_way("br0", rx, tx))).unwrap();
            assert_eq!(bridge, Counters { bridge_only: true, ..c(rx, tx, rx, tx, 0, 0) });
            let link = parse_ifconfig(&(one_way("ath0", rx, tx) + &one_way("br0", 9, 9))).unwrap();
            assert_eq!(link, c(rx, tx, rx, tx, 0, 0));
        }
    }

    #[test]
    fn rates_come_from_the_difference_over_the_time_between() {
        // 7.9 Mbit/s out for 10 s is 9_875_000 bytes; 1060 packets a second is 10600
        let t = traffic_between(&c(0, 0, 0, 0, 0, 0), &c(1_000_000, 9_875_000, 500, 10_600, 0, 0), 10.0);
        let Counted::Value(t) = t else { panic!("{t:?}") };
        assert!((t.out_mbit - 7.9).abs() < 1e-9 && (t.in_mbit - 0.8).abs() < 1e-9 && (t.out_packets - 1060.0).abs() < 1e-9 && (t.in_packets - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_lower_second_value_is_a_restart_and_never_a_negative_rate() {
        let a = c(1000, 1000, 10, 10, 5, 5);
        for b in [c(999, 1000, 10, 10, 5, 5), c(1000, 999, 10, 10, 5, 5), c(1000, 1000, 9, 10, 5, 5), c(1000, 1000, 10, 9, 5, 5)] {
            assert_eq!(traffic_between(&a, &b, 10.0), Counted::Restarted, "{b:?}");
        }
        assert_eq!(losses_between(&a, &c(1000, 1000, 10, 10, 4, 5)), Counted::Restarted);
        assert_eq!(losses_between(&a, &c(1000, 1000, 10, 10, 5, 4)), Counted::Restarted);
        assert_eq!(losses_between(&a, &c(1000, 1000, 10, 10, 7, 5)), Counted::Value(Losses { errors: 2, dropped: 0 }));
        // the radio number starts from zero at every read: the second one is the count, higher or lower than the first
        assert_eq!(phy_between(Some(252), Some(3), false), Counted::Value(3));
        assert_eq!(phy_between(Some(3), Some(9), false), Counted::Value(9));
        assert_eq!(phy_between(Some(252), Some(0), false), Counted::Value(0));
        assert_eq!(phy_between(None, Some(9), false), Counted::Unknown);
        assert_eq!(phy_between(Some(9), None, false), Counted::Unknown);
        // when the counters restarted, it did not count the whole time
        assert_eq!(phy_between(Some(3), Some(9), true), Counted::Restarted);
        assert_eq!(phy_between(None, Some(9), true), Counted::Unknown);
    }

    #[test]
    fn a_restart_is_one_fact_about_every_counter_and_leaves_out_traffic_and_losses_together() {
        let a = c(1000, 1000, 10, 10, 5, 5);
        // each counter going down on its own is a restart for both groups
        for b in [c(0, 1000, 10, 10, 5, 5), c(1000, 0, 10, 10, 5, 5), c(1000, 1000, 0, 10, 5, 5), c(1000, 1000, 10, 0, 5, 5), c(1000, 1000, 10, 10, 0, 5), c(1000, 1000, 10, 10, 5, 0), c(10, 10, 1, 1, 0, 0), c(10, 10, 1, 1, 9, 9)] {
            assert!(counting_restarted(&a, &b), "{b:?}");
            assert_eq!(traffic_between(&a, &b, 10.0), Counted::Restarted, "{b:?}");
            assert_eq!(losses_between(&a, &b), Counted::Restarted, "{b:?}");
            // also over less than a second: a restart is not "no rate yet"
            assert_eq!(traffic_between(&a, &b, 0.1), Counted::Restarted, "{b:?}");
        }
        assert!(!counting_restarted(&a, &a));
    }

    #[test]
    fn no_rate_over_less_than_a_second() {
        let a = c(0, 0, 0, 0, 0, 0);
        let b = c(10, 10, 1, 1, 0, 0);
        assert_eq!(traffic_between(&a, &b, 0.0), Counted::Unknown);
        assert_eq!(traffic_between(&a, &b, 0.5), Counted::Unknown);
        assert_eq!(traffic_between(&a, &b, f64::NAN), Counted::Unknown);
    }

    #[test]
    fn answers_say_lowest_middle_highest_and_how_many_did_not_come() {
        let ms = |n| Some(Duration::from_millis(n));
        let a = Answers::of(5, &[ms(30), None, ms(10), ms(20), ms(100)]);
        assert_eq!((a.asked, a.missed, a.lowest_ms, a.middle_ms, a.highest_ms), (5, 1, Some(10), Some(30), Some(100)));
        let none = Answers::of(5, &[None; 5]);
        assert_eq!((none.missed, none.lowest_ms, none.highest_ms), (5, None, None));
    }

    #[test]
    fn the_tuning_is_only_the_word_sonar_state_and_only_the_three_values_seen() {
        let word = |w: &str| format!(r#"{{"_objectType":"trueplayStatus","orientation":"HORIZONTAL","sonarState":"{w}"}}"#);
        assert_eq!(parse_tuning(&word("ENABLED_AVAILABLE")), Some(Tuned::On));
        assert_eq!(parse_tuning(&word("DISABLED_AVAILABLE")), Some(Tuned::Off));
        assert_eq!(parse_tuning(&word("DISABLED_UNAVAILABLE")), Some(Tuned::Unavailable));
        // anything else is not known, and never "unavailable"
        for odd in ["ENABLED_UNAVAILABLE", "UNKNOWN", "", "enabled_available", " ENABLED_AVAILABLE"] {
            assert_eq!(parse_tuning(&word(odd)), None, "{odd:?}");
        }
        for odd in ["", "{}", "null", "[\"ENABLED_AVAILABLE\"]", "ENABLED_AVAILABLE", r#"{"sonarState":true}"#, r#"{"sonarState":["ENABLED_AVAILABLE"]}"#, r#"{"sonarstate":"ENABLED_AVAILABLE"}"#, r#"{"sonarState":"ENABLED_AVAILABLE""#] {
            assert_eq!(parse_tuning(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn an_answer_over_the_limit_is_not_looked_at() {
        let fits = format!(r#"{{"sonarState":"ENABLED_AVAILABLE","x":"{}"}}"#, "a".repeat(MOST_STATUS - 100));
        assert_eq!(parse_tuning(&fits), Some(Tuned::On));
        let too_long = format!(r#"{{"sonarState":"ENABLED_AVAILABLE","x":"{}"}}"#, "a".repeat(MOST_STATUS));
        assert_eq!(parse_tuning(&too_long), None);
    }
}
