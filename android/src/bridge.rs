//! The two commands the phone side can call without the window: what is playing, and pause.
//! They are the same use cases the command line runs (`now` and `pause`) and they answer with the same
//! JSON as `sonostune now --json` and `sonostune pause --json` (src/ui/json.rs). Nothing new is decided here.
//!
//! This file has no Android parts on purpose: the test in tests/fake_device.rs includes it and runs it
//! against the fake speaker, on any computer. `lib.rs` wraps it for Java.
//!
//! The speaker is named by its address (the spike does not search the network, that needs the multicast lock, #35).

use sonostune::adapters::upnp::{UpnpNetwork, UpnpSpeaker};
use sonostune::app::coded::code_of;
use sonostune::app::playback::{self, Action};
use sonostune::app::ports::{Network, Speaker};
use sonostune::ui::json;
use sonostune::R;

/// What is playing on the speaker at `address`, as the JSON of `sonostune now --json`.
pub fn now(address: &str) -> String {
    on_speaker(address, |sp| Ok(json::now(sp.player(), &playback::now(sp, None)?)))
}

/// Pause the speaker at `address` (the person pressed Pause), as the JSON of `sonostune pause --json`.
pub fn pause(address: &str) -> String {
    on_speaker(address, |sp| Ok(json::ok(&playback::act(sp, None, Action::Pause)?)))
}

/// Find the speaker, run one use case on it, and turn a failure into the JSON error the command line gives.
fn on_speaker(address: &str, run: impl FnOnce(&UpnpSpeaker) -> R<String>) -> String {
    let result = UpnpNetwork.resolve(address.trim()).and_then(|player| run(&UpnpSpeaker::new(player)));
    result.unwrap_or_else(|e| json::error_from(code_of(&*e), &e.to_string()))
}
