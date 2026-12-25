//! The switch "Use the media keys with the small remote" on More. It is the same switch as `sonostune tray keys on|off`: a small
//! file in the settings folder, which a running small remote reads again within a second. The file is read again now and then while
//! the switch is in view, so a change made from the command line shows here too.

use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::phone_widgets::{note, switch};
use crate::app::media_keys;
use crate::app::ports::Store;
use crate::i18n::msg;

/// How long a read of the file is good for.
const FRESH: Duration = Duration::from_secs(2);

pub struct KeysSwitch {
    store: Arc<dyn Store>,
    on: bool,
    read_at: Option<Instant>,
    /// What a change says, for the window's status line.
    say: Sender<Result<String, String>>,
}

impl KeysSwitch {
    pub fn new(store: Arc<dyn Store>, say: Sender<Result<String, String>>) -> KeysSwitch {
        KeysSwitch { store, on: false, read_at: None, say }
    }

    #[cfg(test)]
    pub fn on(&self) -> bool {
        self.on
    }

    /// Read the file when the last read is old. The file is a few bytes: this never waits for anything.
    pub fn look_if_old(&mut self, now: Instant) {
        if self.read_at.is_none_or(|at| now.saturating_duration_since(at) >= FRESH) {
            self.read_at = Some(now);
            self.on = self.store.load_media_keys();
        }
    }

    /// Switch on or off, and say what was done (or why not).
    pub fn change(&mut self, on: bool, now: Instant) {
        let said = if on { media_keys::keys_on_window(&*self.store, crate::app::tray::running(&*self.store)) } else { media_keys::keys_off_window(&*self.store) };
        let _ = self.say.send(said.map_err(|e| e.to_string()));
        self.read_at = None;
        self.look_if_old(now);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.look_if_old(Instant::now());
        if switch(ui, &msg!("window-more-keys"), self.on).clicked() {
            self.change(!self.on, Instant::now());
        }
        note(ui, &msg!("window-more-keys-about"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use std::sync::mpsc::channel;

    #[test]
    fn it_is_off_until_switched_on_and_what_it_says_is_what_the_command_says() {
        let store = Arc::new(MemStore::default());
        let (say, said) = channel();
        let mut s = KeysSwitch::new(store.clone(), say);
        s.look_if_old(Instant::now());
        assert!(!s.on());
        s.change(true, Instant::now());
        assert!(s.on() && store.load_media_keys());
        let on = said.try_recv().unwrap().unwrap();
        assert_eq!(on, media_keys::keys_on_window(&*store_with(false), false).unwrap());
        s.change(false, Instant::now());
        assert!(!s.on() && !store.load_media_keys());
        assert_eq!(said.try_recv().unwrap(), Ok(media_keys::keys_off_window(&*store_with(true)).unwrap()));
    }

    fn store_with(on: bool) -> Arc<MemStore> {
        let store = Arc::new(MemStore::default());
        store.save_media_keys(on).unwrap();
        store
    }

    #[test]
    fn what_the_window_says_names_its_buttons_and_no_command_and_says_the_keys_do_nothing_without_the_small_remote() {
        let store = Arc::new(MemStore::default());
        let (say, said) = channel();
        let mut s = KeysSwitch::new(store.clone(), say);
        s.change(true, Instant::now());
        let on = said.try_recv().unwrap().unwrap();
        // no small remote runs in this test: the keys do nothing yet, and the button that starts it is named
        assert!(on.contains(&msg!("window-more-remote-start")) && on.contains(&msg!("window-more-keys")), "{on}");
        assert!(!on.contains("sonostune tray") && !on.contains("type:"), "{on}");
        assert!(on.contains(&msg!("media-keys-icon-off-window", button = msg!("window-more-remote-start"))), "{on}");
        s.change(false, Instant::now());
        let off = said.try_recv().unwrap().unwrap();
        assert!(off.contains(&msg!("window-more-keys")) && !off.contains("sonostune tray") && !off.contains("type:"), "{off}");
        // with the small remote running there is no such line
        let running = media_keys::keys_on_window(&*store_with(false), true).unwrap();
        assert!(!running.contains(&msg!("window-more-remote-start")), "{running}");
        // on already: nothing was changed, said as it is
        let already = media_keys::keys_on_window(&*store_with(true), true).unwrap();
        assert_eq!(already, msg!("media-keys-on-already"));
    }

    #[test]
    fn a_change_made_elsewhere_shows_after_a_moment() {
        let store = Arc::new(MemStore::default());
        let (say, _said) = channel();
        let mut s = KeysSwitch::new(store.clone(), say);
        let t0 = Instant::now();
        s.look_if_old(t0);
        store.save_media_keys(true).unwrap();
        s.look_if_old(t0 + Duration::from_millis(500));
        assert!(!s.on(), "a fresh read is kept");
        s.look_if_old(t0 + FRESH);
        assert!(s.on());
    }
}
