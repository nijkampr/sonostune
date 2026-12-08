//! The commands the phone side can call without the window: what is playing, pause, play, next, previous, and
//! the volume keys. They are the same use cases the command line and the window run (`now`, `pause`, `resume`,
//! `next`, `previous` and the key volume of the window) and they answer with the same JSON as
//! `sonostune now --json` and the rest (src/ui/json.rs). Nothing new is decided here.
//!
//! This file has no Android parts on purpose: the test in tests/fake_device.rs includes it and runs it
//! against the fake speaker, on any computer. `lib.rs` wraps it for Java.
//!
//! The speaker is named by its address (the spike does not search the network, that needs the multicast lock, #35).
//!
//! The clock rules (#88) are the other calls: the alarm's job asks for the minutes when a rule starts or ends, and to
//! make the speaker match the rules at one minute. They name the settings folder (the service's process never ran
//! `android_main`, which is where the window's process sets it) and use the speaker the window remembered.

use sonostune::adapters::store::FileStore;
use sonostune::adapters::upnp::{UpnpNetwork, UpnpSpeaker};
use sonostune::app::clock::{self, Outcome};
use sonostune::app::coded::code_of;
use sonostune::app::fast_volume;
use sonostune::app::player_guard::Pins;
use std::sync::LazyLock;
use sonostune::app::playback::{self, Action};
use sonostune::app::ports::{Network, Speaker, Store};
use sonostune::app::recover::unix_now;
use sonostune::domain::clock::edges;
use sonostune::ui::json;
use sonostune::R;

/// Which speaker (unit id) belongs to which address in this process: the window names it, and every press checks it.
static PINS: LazyLock<Pins> = LazyLock::new(Pins::new);

/// The window picked this speaker: this address means this unit from now on, so a button or a key never acts on another
/// speaker that got the address later. Without it, the first speaker seen at an address is the one.
pub fn expect(address: &str, unit: &str) {
    PINS.expect(address, unit);
}

/// What is playing on the speaker at `address`, as the JSON of `sonostune now --json`.
pub fn now(address: &str) -> String {
    on_speaker(address, |sp| Ok(json::now(sp.player(), &playback::now(sp, None)?)))
}

/// Pause the speaker at `address` (the person pressed Pause), as the JSON of `sonostune pause --json`.
pub fn pause(address: &str) -> String {
    on_speaker(address, |sp| Ok(json::ok(&playback::act(sp, None, Action::Pause)?)))
}

/// Play again, after a pause (the person pressed Play), as the JSON of `sonostune resume --json`.
pub fn resume(address: &str) -> String {
    press(address, Action::Resume)
}

/// The next track (the person pressed Next), as the JSON of `sonostune next --json`.
pub fn next(address: &str) -> String {
    press(address, Action::Next)
}

/// The track before (the person pressed Previous), as the JSON of `sonostune previous --json`.
pub fn previous(address: &str) -> String {
    press(address, Action::Previous)
}

fn press(address: &str, action: Action) -> String {
    on_speaker(address, |sp| Ok(json::ok(&playback::act(sp, None, action)?)))
}

/// A burst of the phone's volume keys, with the screen off or outside the app: `presses` is up minus down, held to
/// a few. `config` is the settings folder (the window's process knows it from the environment, this one does not):
/// the limit for the keys is read from it each time, since the window can change it while this runs. A limit that
/// cannot be read changes nothing (it is not "no limit"). A press up at or over the limit answers with the error object
/// that says so, and changes nothing. The same use case as the window's keys. With `recheck` the speaker is asked first whether
/// it plays, and a speaker that does not refuses the keys (the phone's read of it was old).
pub fn volume_keys(address: &str, presses: i64, config: &str, recheck: bool) -> String {
    let store = if config.trim().is_empty() { FileStore::open() } else { FileStore::at(config.trim()) };
    on_speaker(address, |sp| {
        // the phone's last read of the speaker is old: someone may have paused it from another app since
        if recheck {
            fast_volume::require_playing(sp)?;
        }
        let limit = store.key_limit_checked()?;
        let said = fast_volume::keys(sp, &store, presses, limit)?;
        Ok(json::ok(&said))
    })
}

/// Find the speaker, run one use case on it, and turn a failure into the JSON error the command line gives.
fn on_speaker(address: &str, run: impl FnOnce(&UpnpSpeaker) -> R<String>) -> String {
    let result = UpnpNetwork.resolve(address.trim()).and_then(|player| {
        // the address must still be the speaker the window picked: another one is refused before anything is sent
        PINS.check(address, &player.uuid)?;
        run(&UpnpSpeaker::new(player))
    });
    result.unwrap_or_else(|e| json::error_from(code_of(&*e), &e.to_string()))
}

/// The minutes of the day (after midnight, local time) when a clock rule starts or ends, as `{"edges":[420,1260],"retry":false}`,
/// and whether to try again soon (`minute` is now). No edges and no retry: the alarm is cancelled.
pub fn clock_edges(dir: &str, minute: i32) -> String {
    let store = FileStore::at(dir);
    match store.load_auto() {
        Ok(file) => {
            let retry = u16::try_from(minute).ok().filter(|m| *m < 24 * 60).is_some_and(|m| clock::retry_wanted(&store, m, unix_now()));
            json::clock_edges(&edges(&file.rules), retry)
        }
        Err(e) => json::error_from(code_of(&*e), &e.to_string()),
    }
}

/// Make the speaker match the clock rules at `minute` (local time, minutes after midnight), once. The answer is
/// `{"result": "...", "message": "..."}` (see `Outcome::word`). The speaker is the one the window remembered:
/// when it is not there at that address, or another speaker answers, the rule is a miss for the person to see.
pub fn clock_apply(dir: &str, minute: i32) -> String {
    let store = FileStore::at(dir);
    let Some(minute) = u16::try_from(minute).ok().filter(|m| *m < 24 * 60) else { return json::clock_result("problem", "That is not a time of day.") };
    let now = unix_now();
    let outcome = match store.remembered() {
        None => clock::away(&store, minute, now),
        Some(known) => match UpnpNetwork.resolve(known.address.trim()) {
            // the address must still be the same speaker: a router that handed it to something else is no reason to write
            Ok(found) if found.uuid == known.uuid => clock::apply_due(&UpnpSpeaker::new(found), &store, minute, now),
            _ => clock::away(&store, minute, now),
        },
    };
    json::clock_result(Outcome::word(&outcome), &outcome.message())
}
