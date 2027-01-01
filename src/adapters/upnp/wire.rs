//! "Stats for nerds" over the speaker's own status pages: plain GETs, read only. A page is read for a few named numbers
//! (`domain::nerds`) and dropped. A page that is not there (a speaker answers 200 with a short body, not 404), too big, too
//! slow or not what we expect gives nothing for that part. No error here holds an address or the text of a page.

use std::time::{Duration, Instant};

use super::discovery::{bonded_in, topology_within};
use super::http::get_small;
use crate::app::ports::{Member, Survey, Wire};
use crate::domain::nerds::{parse_ifconfig, parse_radio, Counters, Look, Mode, Radio, Tuned};
use crate::domain::tuning::Role;
use crate::R;

/// The most of one status page we read.
const MOST: u64 = 256 * 1024;
/// How long one page may take.
const PAGE_WITHIN: Duration = Duration::from_secs(3);
/// How long a timed answer may take before it counts as none.
const ANSWER_WITHIN: Duration = Duration::from_secs(2);
const CONNECT: Duration = Duration::from_millis(1500);

pub struct UpnpWire;

fn page(address: &str, path: &str) -> Option<String> {
    get_small(address, path, CONNECT, PAGE_WITHIN, MOST).ok()
}

impl Wire for UpnpWire {
    fn members(&self, address: &str) -> R<Vec<Member>> {
        if crate::adapters::demo::active() {
            return Ok(demo_members());
        }
        crate::adapters::demo::refuse()?;
        let main = super::survey::UpnpSurvey.describe(address)?;
        let layout = topology_within(address, PAGE_WITHIN)?;
        let mut out = vec![Member { room: main.room.clone(), role: Role::Main, model: main.model.clone(), address: address.to_string() }];
        for b in bonded_in(&layout, &main.unit) {
            // a unit that does not describe itself is still looked at: it just has no model
            let model = super::survey::UpnpSurvey.describe(&b.address).map(|d| d.model).unwrap_or_default();
            out.push(Member { room: main.room.clone(), role: b.role, model, address: b.address });
        }
        Ok(out)
    }

    fn look(&self, address: &str) -> Look {
        if crate::adapters::demo::active() {
            return demo_look(address);
        }
        Look { counters: page(address, "/status/ifconfig").and_then(|p| parse_ifconfig(&p)), radio: page(address, "/status/proc/ath_rincon/status").and_then(|p| parse_radio(&p)) }
    }

    fn ask(&self, address: &str) -> Option<Duration> {
        if crate::adapters::demo::active() {
            return Some(Duration::from_millis(3 + (address.len() as u64 % 5)));
        }
        let started = Instant::now();
        get_small(address, "/xml/device_description.xml", CONNECT, ANSWER_WITHIN, MOST).ok().map(|_| started.elapsed())
    }

    fn tuning(&self, address: &str) -> Option<Tuned> {
        if crate::adapters::demo::active() {
            return Some(Tuned::On);
        }
        super::trueplay_status::read(address)
    }
}

/// Made-up speakers for the demo: a soundbar and its sub, at addresses from the range set aside for examples.
fn demo_members() -> Vec<Member> {
    let room = crate::i18n::msg!("demo-room-name");
    vec![
        Member { room: room.clone(), role: Role::Main, model: "Sonos Arc Ultra".into(), address: "192.0.2.10".into() },
        Member { room, role: Role::Sub, model: "Sonos Sub 4".into(), address: "192.0.2.11".into() },
    ]
}

/// Made-up numbers that grow with the time since the first look, so two looks give rates.
fn demo_look(address: &str) -> Look {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let bar = address.ends_with(".10");
    // per second: bytes in, bytes out, packets
    let (rx, tx, packets) = if bar { (125_000u64, 987_500u64, 1_060u64) } else { (10_000, 106_000, 150) };
    let c = Counters { rx_bytes: 1_000_000 + rx * ms / 1000, tx_bytes: 1_000_000 + tx * ms / 1000, rx_packets: 1_000 + packets * ms / 2000, tx_packets: 1_000 + packets * ms / 1000, errors: 0, dropped: 0, bridge_only: false };
    let radio = Radio { mode: Some(if bar { Mode::Station } else { Mode::Satellite }), channel: Some(if bar { 36 } else { 136 }), own_channel: bar.then_some(136), noise_dbm: Some(-98), phy_errors: Some(0) };
    Look { counters: Some(c), radio: Some(radio) }
}
