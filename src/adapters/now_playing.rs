//! The system's own "now playing" place, through souvlaki: Now Playing on the Mac, MPRIS on Linux, the system media transport
//! controls on Windows. The logic is in `app::media_keys`; this only hands texts over and turns the system's keys into `Press`.
//!
//! Kept tiny on purpose: the Windows and Linux halves can't be built on a Mac, so they are only a few lines each.

use std::ffi::c_void;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};

use crate::app::media_keys::{Display, Place, Press, Shown, ShowFailed};
use crate::i18n::msg;

/// A text for the system, or nothing for an empty one (an empty artist would show as a blank line). Windows is the exception: souvlaki
/// leaves a field alone when it gets nothing, so a track with no artist would keep the name of the one before. An empty text clears it.
fn some(s: &str) -> Option<&str> {
    some_for(s, cfg!(windows))
}

fn some_for(s: &str, keeps_old_when_none: bool) -> Option<&str> {
    if s.is_empty() && !keeps_old_when_none {
        None
    } else {
        Some(s)
    }
}

/// Is there a session bus to be found? The same places the D-Bus library looks: the address in the environment, or the socket the
/// session makes in the person's runtime folder. Linux only uses it (a plain SSH login has neither), but it is plain logic.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn session_bus_there(address: Option<&str>, runtime_dir: Option<&std::path::Path>, exists: impl Fn(&std::path::Path) -> bool) -> bool {
    address.is_some_and(|a| !a.trim().is_empty()) || runtime_dir.is_some_and(|d| exists(&d.join("bus")))
}

/// What a failed write means. On Linux the service thread that holds the name ends when there is no bus or the name is taken, and
/// every write after that fails with one of these two: the place is gone. Anything else may pass.
#[cfg(target_os = "linux")]
fn failed(e: souvlaki::Error) -> ShowFailed {
    match e {
        souvlaki::Error::ThreadPanicked | souvlaki::Error::ThreadNotRunning => ShowFailed::Gone(msg!("media-keys-gone")),
        _ => ShowFailed::Passing,
    }
}

#[cfg(not(target_os = "linux"))]
fn failed(_: souvlaki::Error) -> ShowFailed {
    ShowFailed::Passing
}

/// Say that nothing plays, then let go. The Mac keeps the last title and state when the handlers go, so the saying comes first; a
/// place that says "stopped" is what lets another player have the keys. Generic so that the order can be tested.
fn let_go<T>(mut controls: T, say: impl FnOnce(&mut T, &Display), release: impl FnOnce(T)) {
    say(&mut controls, &nothing());
    release(controls);
}

fn nothing() -> Display {
    Display { title: String::new(), artist: String::new(), album: String::new(), shown: Shown::Stopped }
}

fn write(controls: &mut MediaControls, d: &Display) -> Result<(), souvlaki::Error> {
    controls.set_metadata(MediaMetadata { title: some(&d.title), artist: some(&d.artist), album: some(&d.album), cover_url: None, duration: None })?;
    controls.set_playback(match d.shown {
        Shown::Playing => MediaPlayback::Playing { progress: None },
        Shown::Paused => MediaPlayback::Paused { progress: None },
        Shown::Stopped => MediaPlayback::Stopped,
    })
}

/// The name the system shows next to the title, and (on Linux) the D-Bus name `org.mpris.MediaPlayer2.sonostune`.
const NAME: &str = "sonostune";

/// The real place. Created at once, takes nothing until `take`.
#[derive(Default)]
pub struct System {
    controls: Option<MediaControls>,
}

/// A key from the system as ours. Volume, seeking, "open this", "raise" and "quit" are not ours: the small remote has no volume keys
/// and is never closed from outside.
fn press_of(e: MediaControlEvent) -> Option<Press> {
    Some(match e {
        MediaControlEvent::Play => Press::Play,
        MediaControlEvent::Pause => Press::Pause,
        MediaControlEvent::Toggle => Press::Toggle,
        MediaControlEvent::Next => Press::Next,
        MediaControlEvent::Previous => Press::Previous,
        MediaControlEvent::Stop => Press::Stop,
        _ => return None,
    })
}

/// The system's reason, or a sentence for the systems that give none (the Mac's error says only "Error").
fn why(e: impl std::fmt::Display) -> String {
    let said = e.to_string();
    if said.trim().is_empty() || said == "Error" {
        msg!("media-keys-no-reason")
    } else {
        said
    }
}

impl Place for System {
    fn take(&mut self, on_press: Box<dyn Fn(Press) + Send>, window: Option<isize>) -> Result<(), String> {
        // souvlaki connects to the bus on a thread of its own and cannot tell us when that fails, so look first where we can
        #[cfg(target_os = "linux")]
        {
            let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
            let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
            if !session_bus_there(address.as_deref(), runtime.as_deref(), |p| p.exists()) {
                return Err(msg!("media-keys-no-bus"));
            }
        }
        let mut controls = MediaControls::new(PlatformConfig { display_name: NAME, dbus_name: NAME, hwnd: window.map(|h| h as *mut c_void) }).map_err(why)?;
        controls
            .attach(move |e| {
                if let Some(p) = press_of(e) {
                    on_press(p);
                }
            })
            .map_err(why)?;
        self.controls = Some(controls);
        Ok(())
    }

    fn show(&mut self, d: &Display) -> Result<(), ShowFailed> {
        let Some(controls) = self.controls.as_mut() else { return Ok(()) };
        write(controls, d).map_err(failed)
    }

    fn give_back(&mut self) {
        // dropping detaches the handlers and, on Linux, ends the player on the bus
        if let Some(controls) = self.controls.take() {
            let_go(controls, |c, d| { let _ = write(c, d); }, drop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_keys_we_use_become_a_press() {
        assert_eq!(press_of(MediaControlEvent::Toggle), Some(Press::Toggle));
        assert_eq!(press_of(MediaControlEvent::Stop), Some(Press::Stop));
        assert_eq!(press_of(MediaControlEvent::Next), Some(Press::Next));
        assert_eq!(press_of(MediaControlEvent::SetVolume(0.5)), None, "no volume keys");
        assert_eq!(press_of(MediaControlEvent::Quit), None, "the icon is never closed from outside");
        assert_eq!(press_of(MediaControlEvent::Raise), None);
        assert_eq!(press_of(MediaControlEvent::OpenUri("file:///x".into())), None);
    }

    #[test]
    fn a_reason_that_says_nothing_is_replaced_by_a_sentence() {
        assert_eq!(why("Error"), msg!("media-keys-no-reason"));
        assert_eq!(why(""), msg!("media-keys-no-reason"));
        assert_eq!(why("no session bus"), "no session bus");
    }

    #[test]
    fn giving_back_says_that_nothing_plays_before_it_lets_go() {
        let mut seen: Vec<String> = Vec::new();
        let log = std::cell::RefCell::new(&mut seen);
        let_go(
            "controls",
            |_, d| log.borrow_mut().push(format!("say {:?} {:?} {:?}", d.title, d.artist, d.shown)),
            |_| log.borrow_mut().push("release".into()),
        );
        assert_eq!(seen, ["say \"\" \"\" Stopped", "release"]);
    }

    #[test]
    fn a_track_with_no_artist_clears_the_old_name_where_the_system_would_keep_it() {
        assert_eq!(some_for("", true), Some(""), "Windows keeps a field it gets nothing for");
        assert_eq!(some_for("", false), None);
        assert_eq!(some_for("Band", true), Some("Band"));
        assert_eq!(some_for("Band", false), Some("Band"));
        assert_eq!(some(""), if cfg!(windows) { Some("") } else { None });
    }

    #[test]
    fn a_session_bus_is_there_when_the_address_is_set_or_the_socket_exists() {
        use std::path::Path;
        let no = |_: &Path| false;
        assert!(session_bus_there(Some("unix:path=/run/user/1000/bus"), None, no));
        assert!(!session_bus_there(Some("  "), None, no), "an empty address is none");
        assert!(!session_bus_there(None, None, no));
        assert!(!session_bus_there(None, Some(Path::new("/run/user/1000")), no));
        assert!(session_bus_there(None, Some(Path::new("/run/user/1000")), |p| p == Path::new("/run/user/1000/bus")));
    }
}
