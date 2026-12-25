//! The outside world: the speaker over UPnP, the settings folder, the local
//! file server and the microphone. Each one implements a port from `app`.

pub mod art;
pub mod clock;
pub mod console;
pub mod demo;
pub mod fileserver;
#[cfg(feature = "tray")]
pub mod launch;
pub mod lock;
#[cfg(feature = "tray")]
pub mod now_playing;
pub mod login_item;
pub mod releases;
pub mod speakerlib;
#[cfg(feature = "measure")]
pub mod mic;
pub mod store;
pub mod tags;
pub mod upnp;
pub mod voice;
pub mod web;
