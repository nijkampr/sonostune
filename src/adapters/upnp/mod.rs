//! Talking to real Sonos speakers: SSDP to find them, UPnP/SOAP on port 1400
//! to control them. Pure `std`: no async runtime, no crates.

pub mod alarms;
pub mod calibration;
pub mod discovery;
pub mod events;
pub mod http;
pub mod library;
pub mod mediaserver;
pub mod now;
pub mod playmode;
pub mod queue;
pub mod roaming;
pub mod speaker;
pub mod speakerlib;
pub mod survey;
pub mod trueplay_status;
pub mod tuning_line;
pub mod wire;
pub mod xml;

pub use discovery::UpnpNetwork;
pub use events::UpnpEvents;
pub use mediaserver::UpnpServers;
pub use roaming::Roaming;
pub use speaker::{leading, UpnpSpeaker};
pub use survey::UpnpSurvey;
pub use tuning_line::UpnpTuningLine;
pub use wire::UpnpWire;
