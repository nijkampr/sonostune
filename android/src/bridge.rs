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
//! `favourite` is for the home screen widget and the quick settings tile (#40). They have no window and no address
//! of their own: the favourite room is the room last used, the one the window kept in the settings folder
//! (`speaker`, see `Store::remembered`). This code only reads that file. The window's process is the only one that writes it.
//! `profile` and `tag` (#145) apply a profile from the app icon's shortcuts and from an NFC tag, the same way, with no window.
//! The clock rules (#88) are the other calls: the alarm's job asks for the minutes when a rule starts or ends, and to
//! make the speaker match the rules at one minute. They name the settings folder (the service's process never ran
//! `android_main`, which is where the window's process sets it) and use the speaker the window remembered.

use sonostune::adapters::store::FileStore;
use sonostune::adapters::upnp::{UpnpNetwork, UpnpSpeaker};
use sonostune::app::clock::{self, Outcome};
use sonostune::app::coded::code_of;
use sonostune::app::control;
use sonostune::app::fast_volume;
use sonostune::app::player_guard::Pins;
use std::sync::LazyLock;
use sonostune::app::favourite::{self, Answer, Command};
use sonostune::app::playback::{self, Action};
use sonostune::app::tag as tags;
use sonostune::app::ports::{Network, Speaker, Store};
use sonostune::domain::Player;
use sonostune::app::recover::unix_now;
use sonostune::domain::clock::edges;
use sonostune::ui::json;
use sonostune::R;

/// Which speaker (unit id) belongs to which address in this process: the window names it, and every press checks it.
static PINS: LazyLock<Pins> = LazyLock::new(Pins::new);

/// The window picked this speaker: this address means this unit from now on, so a button or a key never acts on another
/// speaker that got the address later. Without it, nothing acts on that address until the window has named the speaker (see `player_guard.rs`).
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

/// The window is no longer on the screen (`MainActivity.onStop`, #38): any measurement is told to stop and puts the
/// speaker back on its own thread. This waits a moment for that, so the put back is more likely to be finished before
/// Android freezes or ends the app (a put back that is cut short is finished at the next start, from the note on disk).
/// Called on the phone's main thread: it returns within `LEAVE_WAIT`. The answer is `{"version":1,"stopped":N,"back":true}`.
pub fn window_stopped() -> String {
    // the readers that poll on a timer pause until the window is back
    sonostune::app::screen::set_on_screen(false);
    let left = sonostune::app::leave::leave(LEAVE_WAIT);
    format!(r#"{{"version":1,"stopped":{},"back":{}}}"#, left.stopped, left.back)
}

/// How long `onStop` may wait for the speaker to be put back. Android allows a few seconds on the main thread.
pub const LEAVE_WAIT: std::time::Duration = std::time::Duration::from_millis(2500);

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

/// One command for the favourite room, as the JSON of the matching command line command. `folder` is the settings folder
/// (the app's files folder, `sonostune` in it). The commands are the words of `favourite::Command`: `now` (`now --json`),
/// `status` (`status --json`), and the changes `play`, `pause`, `louder`, `quieter`, `night_on`, `night_off`, `speech_on`, `speech_off`, which answer with
/// `{"ok":true,"message":...}` like every change on the command line.
pub fn favourite(folder: &str, command: &str) -> String {
    favourite_in(&store_at(folder), command)
}

/// `favourite`, with the settings folder given as a store.
pub fn favourite_in(store: &dyn Store, command: &str) -> String {
    let result = Command::parse(command).ok_or_else(favourite::unknown).and_then(|command| {
        let sp = UpnpSpeaker::new(favourite::kept(store, &UpnpNetwork)?);
        // a room that plays together with another gets its play and pause on the leader, as the command line does
        let open = |p: Player| -> Box<dyn Speaker> { Box::new(UpnpSpeaker::new(p)) };
        Ok(match favourite::run(&sp, store, &open, command)? {
            Answer::Now(n) => json::now(sp.player(), &n),
            Answer::Status(st) => json::status(sp.player(), &st),
            Answer::Done(said) => json::ok(&said),
        })
    });
    result.unwrap_or_else(|e| json::error_from(code_of(&*e), &e.to_string()))
}

/// A profile from the phone's app icon (a long-press shortcut, #145), applied to the favourite room: the JSON of `sonostune profile --json`.
/// `folder` is the settings folder, as for `favourite`. A name that is not a profile here is refused before any speaker is asked.
pub fn profile(folder: &str, name: &str) -> String {
    profile_in(&store_at(folder), name)
}

/// `profile`, with the settings folder given as a store.
pub fn profile_in(store: &dyn Store, name: &str) -> String {
    answered(tags::apply_shortcut(store, &UpnpNetwork, &open_upnp, name.trim()))
}

/// An NFC tag was tapped (#145): `link` is the text on it. It is checked in full before anything else, and applies the profile it names
/// to the room it names, when the app knows that room. The same JSON as `profile`.
pub fn tag(folder: &str, link: &str) -> String {
    tag_in(&store_at(folder), link)
}

/// `tag`, with the settings folder given as a store.
pub fn tag_in(store: &dyn Store, link: &str) -> String {
    answered(tags::apply_tag(store, &UpnpNetwork, &open_upnp, link))
}

/// The profiles a shortcut can be made for, one name per line: the built-in ones, then the saved ones. Reads files only.
pub fn profile_names(folder: &str) -> String {
    tags::shortcut_names(&store_at(folder)).join("\n")
}

fn store_at(folder: &str) -> FileStore {
    let folder = folder.trim();
    // no folder is no kept room: the store would look in the current folder
    FileStore::at(if folder.is_empty() { "/nonexistent-sonostune-folder" } else { folder })
}

fn open_upnp(p: Player) -> Box<dyn Speaker> {
    Box::new(UpnpSpeaker::new(p))
}

fn answered(result: R<String>) -> String {
    match result {
        Ok(said) => json::ok(&said),
        // the phone has no command line: a damaged own sound is said with the button, not with a command and a path
        Err(e) => json::error_from(code_of(&*e), &control::window_text(&*e)),
    }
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
    let Some(minute) = u16::try_from(minute).ok().filter(|m| *m < 24 * 60) else { return json::clock_result("problem", &clock::bad_minute()) };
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
