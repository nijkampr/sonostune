//! "Check my system" over UPnP: search, describe and read the room layout. All reads. The search goes out from every
//! network connection, like the one in discovery, and the speakers it finds are only asked what they would tell anyone.

use std::time::Duration;

use super::discovery::{interfaces, local_ipv4s, msearch_to, sonos_addresses, topology_within, vpn_looks_on, pairing_in, link_in, channels_in, address_of_unit};
use super::http::get_within;
use super::xml::tag;
use crate::app::ports::{Described, Mapped, NotASpeaker, Searched, Survey};
use crate::domain::battery::{model_may_have_battery, parse_status, Reading};
use crate::domain::channels::Channels;
use crate::domain::check::Pairing;
use crate::domain::dropoff::Link;
use crate::R;

/// How long to listen for answers to the search.
const SEARCH_FOR: Duration = Duration::from_secs(3);
/// One speaker's turn to answer, for the description and for the layout.
const ASK_ONE: Duration = Duration::from_secs(3);
const ST: &str = "urn:schemas-upnp-org:device:ZonePlayer:1";
const GROUP: &str = "239.255.255.250:1900";

pub struct UpnpSurvey;

impl Survey for UpnpSurvey {
    fn search(&self) -> Searched {
        let sources = local_ipv4s();
        let vpn_may_be_on = vpn_looks_on(&interfaces(false));
        let found = GROUP.parse().map_err(|_| ()).and_then(|dest| msearch_to(ST, SEARCH_FOR, &sources, dest).map_err(|_| ()));
        let sources: Vec<String> = sources.iter().map(|a| a.to_string()).collect();
        match found {
            Ok(answers) => Searched { addresses: sonos_addresses(&answers), sources, sources_known: cfg!(unix), vpn_may_be_on, failed: false },
            Err(()) => Searched { addresses: Vec::new(), sources, sources_known: cfg!(unix), vpn_may_be_on, failed: true },
        }
    }

    fn describe(&self, address: &str) -> R<Described> {
        let body = get_within(address, "/xml/device_description.xml", Duration::from_millis(1500), ASK_ONE)?;
        let text = |name: &str| tag(&body, name).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let unit = text("UDN").unwrap_or_default().replace("uuid:", "");
        if unit.is_empty() {
            return Err(NotASpeaker(address.to_string()).into());
        }
        let software = match (text("softwareVersion"), text("displayVersion")) {
            (Some(s), Some(d)) if s != d => format!("{s} ({d})"),
            (Some(s), _) | (None, Some(s)) => s,
            (None, None) => String::new(),
        };
        Ok(Described { unit, room: text("roomName").or_else(|| text("friendlyName")).unwrap_or_default(), model: text("modelName").unwrap_or_default(), software })
    }

    fn pairing(&self, address: &str, unit: &str) -> R<Pairing> {
        Ok(pairing_in(&topology_within(address, ASK_ONE)?, unit))
    }

    fn mapped(&self, address: &str, unit: &str) -> Mapped {
        match topology_within(address, ASK_ONE) {
            Ok(layout) => {
                let channels = channels_in(&layout, unit);
                let listed = channels.seats().iter().filter(|s| s.unit != unit).filter_map(|s| address_of_unit(&layout, &s.unit).map(|a| (s.unit.clone(), a))).collect();
                Mapped { channels, listed }
            }
            Err(_) => Mapped { channels: Channels::NotRead, listed: Vec::new() },
        }
    }

    /// From the room layout, which any speaker of the house gives. Unknown when the speaker doesn't answer or doesn't say.
    fn link(&self, address: &str) -> Link {
        topology_within(address, ASK_ONE).map_or(Link::Unknown, |layout| link_in(&layout, address))
    }

    /// A read of the speaker's own status page, only for a model that can have a battery.
    fn battery(&self, address: &str, model: &str) -> Reading {
        if !model_may_have_battery(model) {
            return Reading::Absent;
        }
        get_within(address, "/status/batterystatus", Duration::from_millis(1500), ASK_ONE).map_or(Reading::Unreadable, |body| parse_status(&body))
    }

    // The Wi-Fi signal is not in the room layout, and we do not know a read of the speaker that gives it. Until one is
    // confirmed on a real speaker nothing is shown, rather than a guess (#209).
}
