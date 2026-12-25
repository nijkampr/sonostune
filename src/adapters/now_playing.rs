//! The system's own "now playing" place, through souvlaki: Now Playing on the Mac, MPRIS on Linux, the system media transport
//! controls on Windows. The logic is in `app::media_keys`; this only hands texts over and turns the system's keys into `Press`.
//!
//! Kept tiny on purpose: the Windows and Linux halves can't be built on a Mac, so they are only a few lines each.

use std::ffi::c_void;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};

use crate::app::media_keys::{Display, Place, Press, Shown};
use crate::i18n::msg;

/// A text for the system, or nothing for an empty one (an empty artist would show as a blank line).
fn some(s: &str) -> Option<&str> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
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

    fn show(&mut self, d: &Display) -> Result<(), String> {
        let Some(controls) = self.controls.as_mut() else { return Ok(()) };
        controls.set_metadata(MediaMetadata { title: some(&d.title), artist: some(&d.artist), album: some(&d.album), cover_url: None, duration: None }).map_err(why)?;
        controls
            .set_playback(match d.shown {
                Shown::Playing => MediaPlayback::Playing { progress: None },
                Shown::Paused => MediaPlayback::Paused { progress: None },
                Shown::Stopped => MediaPlayback::Stopped,
            })
            .map_err(why)
    }

    fn give_back(&mut self) {
        // the Mac keeps the last title and state when the handlers go, so say first that nothing plays here and show no title: a
        // place that says "stopped" is what lets another player have the keys
        let _ = self.show(&Display { title: String::new(), artist: String::new(), album: String::new(), shown: Shown::Stopped });
        // dropping detaches the handlers and, on Linux, ends the player on the bus
        self.controls = None;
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
}
