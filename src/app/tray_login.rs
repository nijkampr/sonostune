//! Starting the small remote at sign-in: a login item of its own, made, looked at and taken away through the same `LoginItem`
//! the background service uses (`adapters::login_item`), with the names of the icon's job (`domain::service::TRAY`).
//!
//! The item starts the icon at the next sign-in. Making it starts nothing now and taking it away stops nothing: an icon that is
//! on stays on.

use std::path::Path;

use super::service::{safe_path, unsteady_place, Installed, LoginItem};
use crate::i18n::msg;
use crate::R;

/// The command that makes the item.
pub const ON: &str = "sonostune tray login on";

/// The command that says how the item is.
pub const STATUS: &str = "sonostune tray login";

/// The command that takes the item away.
pub const OFF: &str = "sonostune tray login off";

/// What the person sees of the item: the switch, and a line when something is wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// There is no item: the icon does not start at sign-in.
    Off,
    /// There is one, it starts this copy, and the system has it.
    On,
    /// There is one, but it starts another copy of sonostune (the app was moved) or one that is gone.
    Moved,
    /// There is one for this copy, but the system does not have it switched on.
    Idle,
}

impl Seen {
    /// Is there an item, working or not? The switch shows it as on, so what is really there is what shows.
    pub fn there(self) -> bool {
        self != Seen::Off
    }

    /// Does it need to be made again?
    pub fn broken(self) -> bool {
        matches!(self, Seen::Moved | Seen::Idle)
    }
}

/// Look at the item.
pub fn seen(item: &dyn LoginItem, exe: &Path) -> R<Seen> {
    Ok(match item.check(exe)? {
        Installed::No => Seen::Off,
        Installed::Yes => Seen::On,
        Installed::Stale => Seen::Moved,
        Installed::Unloaded => Seen::Idle,
    })
}

/// Who is told. A person at a terminal is told what to type. A person at the window is told which switch or button to use: the
/// window has no command to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Terminal,
    Window,
}

/// Make the item, or point the one that is there at this copy. Twice gives the same.
pub fn login_on(item: &dyn LoginItem, exe: &Path, voice: Voice) -> R<String> {
    safe_path(exe)?;
    let said = match seen(item, exe)? {
        Seen::On => return Ok(msg!("tray-login-on-already")),
        Seen::Off => {
            item.install(exe)?;
            match voice {
                Voice::Terminal => msg!("tray-login-on-done", command = super::tray::RUN),
                Voice::Window => msg!("window-more-login-on-done", button = msg!("window-more-remote-start")),
            }
        }
        Seen::Moved => {
            item.install(exe)?;
            msg!("tray-login-on-moved")
        }
        Seen::Idle => {
            item.install(exe)?;
            msg!("tray-login-on-repaired")
        }
    };
    // an app in a place that goes away leaves an item that points at nothing one day
    Ok(match unsteady_place(exe) {
        Some(_) => {
            let advice = match voice {
                Voice::Terminal => msg!("tray-login-unsteady", command = ON),
                Voice::Window => msg!("window-more-login-unsteady"),
            };
            format!("{} {}", crate::i18n::sentence(&said), advice)
        }
        None => said,
    })
}

/// Take the item away. A running icon stays. Taking away what is not there says so and is not an error.
pub fn login_off(item: &dyn LoginItem, exe: &Path, voice: Voice) -> R<String> {
    if seen(item, exe)? == Seen::Off {
        return Ok(msg!("tray-login-off-none"));
    }
    item.remove()?;
    Ok(match voice {
        Voice::Terminal => msg!("tray-login-off-done", command = ON),
        Voice::Window => msg!("window-more-login-off-done"),
    })
}

/// What `tray login` says.
pub fn login_status(item: &dyn LoginItem, exe: &Path) -> R<String> {
    Ok(match seen(item, exe)? {
        Seen::Off => msg!("tray-login-status-off", command = ON),
        Seen::On => msg!("tray-login-status-on", command = OFF),
        Seen::Moved => msg!("tray-login-status-moved", command = ON),
        Seen::Idle => msg!("tray-login-status-idle", command = ON),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A login item in memory: what it holds, and what was asked of it.
    struct Item {
        state: Mutex<Installed>,
        calls: Mutex<Vec<&'static str>>,
        fail: bool,
    }

    impl Item {
        fn new(state: Installed) -> Item {
            Item { state: Mutex::new(state), calls: Mutex::default(), fail: false }
        }
        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl LoginItem for Item {
        fn check(&self, _: &Path) -> R<Installed> {
            Ok(*self.state.lock().unwrap())
        }
        fn install(&self, _: &Path) -> R<()> {
            self.calls.lock().unwrap().push("install");
            if self.fail {
                return Err("no".into());
            }
            *self.state.lock().unwrap() = Installed::Yes;
            Ok(())
        }
        fn remove(&self) -> R<()> {
            self.calls.lock().unwrap().push("remove");
            *self.state.lock().unwrap() = Installed::No;
            Ok(())
        }
    }

    const EXE: &str = "/Applications/sonostune.app/Contents/MacOS/sonostune";

    #[test]
    fn what_is_there_is_what_shows() {
        for (was, shows, there, broken) in [
            (Installed::No, Seen::Off, false, false),
            (Installed::Yes, Seen::On, true, false),
            (Installed::Stale, Seen::Moved, true, true),
            (Installed::Unloaded, Seen::Idle, true, true),
        ] {
            let got = seen(&Item::new(was), Path::new(EXE)).unwrap();
            assert_eq!((got, got.there(), got.broken()), (shows, there, broken), "{was:?}");
        }
    }

    #[test]
    fn turning_it_on_makes_the_item_and_twice_changes_nothing() {
        let item = Item::new(Installed::No);
        let said = login_on(&item, Path::new(EXE), Voice::Terminal).unwrap();
        assert_eq!(said, msg!("tray-login-on-done", command = "sonostune tray"));
        assert_eq!(item.calls(), ["install"]);
        let again = login_on(&item, Path::new(EXE), Voice::Terminal).unwrap();
        assert_eq!(again, msg!("tray-login-on-already"));
        assert_eq!(item.calls(), ["install"], "nothing was made a second time");
    }

    #[test]
    fn an_item_that_points_elsewhere_or_is_not_switched_on_is_repaired_and_says_so() {
        let moved = Item::new(Installed::Stale);
        assert_eq!(login_on(&moved, Path::new(EXE), Voice::Terminal).unwrap(), msg!("tray-login-on-moved"));
        assert_eq!(moved.calls(), ["install"]);
        let idle = Item::new(Installed::Unloaded);
        assert_eq!(login_on(&idle, Path::new(EXE), Voice::Terminal).unwrap(), msg!("tray-login-on-repaired"));
        assert_eq!(idle.calls(), ["install"]);
    }

    #[test]
    fn turning_it_off_removes_the_item_only_when_there_is_one() {
        for was in [Installed::Yes, Installed::Stale, Installed::Unloaded] {
            let item = Item::new(was);
            assert_eq!(login_off(&item, Path::new(EXE), Voice::Terminal).unwrap(), msg!("tray-login-off-done", command = ON), "{was:?}");
            assert_eq!(item.calls(), ["remove"]);
            assert_eq!(seen(&item, Path::new(EXE)).unwrap(), Seen::Off);
        }
        let none = Item::new(Installed::No);
        assert_eq!(login_off(&none, Path::new(EXE), Voice::Terminal).unwrap(), msg!("tray-login-off-none"));
        assert!(none.calls().is_empty(), "nothing to take away: {:?}", none.calls());
    }

    #[test]
    fn a_path_with_a_line_break_is_refused_before_anything_is_made() {
        let item = Item::new(Installed::No);
        assert!(login_on(&item, Path::new("/a/b\nc"), Voice::Terminal).is_err());
        assert!(item.calls().is_empty());
    }

    #[test]
    fn an_item_that_could_not_be_made_says_why_and_is_not_shown_as_made() {
        let mut item = Item::new(Installed::No);
        item.fail = true;
        assert!(login_on(&item, Path::new(EXE), Voice::Terminal).is_err());
        assert_eq!(seen(&item, Path::new(EXE)).unwrap(), Seen::Off);
    }

    #[test]
    fn an_app_in_a_place_that_goes_away_gets_a_warning_with_the_command() {
        let said = login_on(&Item::new(Installed::No), Path::new("/Users/me/Downloads/sonostune"), Voice::Terminal).unwrap();
        assert!(said.contains(&msg!("tray-login-unsteady", command = ON)), "{said}");
        let steady = login_on(&Item::new(Installed::No), Path::new(EXE), Voice::Terminal).unwrap();
        assert!(!steady.contains(&msg!("tray-login-unsteady", command = ON)), "{steady}");
    }

    #[test]
    fn the_status_line_says_what_to_type_for_each_state() {
        let line = |was| login_status(&Item::new(was), Path::new(EXE)).unwrap();
        assert!(line(Installed::No).contains(ON));
        assert!(line(Installed::Yes).contains(OFF));
        assert!(line(Installed::Stale).contains(ON));
        assert!(line(Installed::Unloaded).contains(ON));
        let all = [Installed::No, Installed::Yes, Installed::Stale, Installed::Unloaded].map(line);
        for (i, a) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|b| a != b), "each state has its own words");
        }
    }

    #[test]
    fn the_window_is_told_which_button_to_press_and_not_a_command() {
        let button = msg!("window-more-remote-start");
        let said = login_on(&Item::new(Installed::No), Path::new(EXE), Voice::Window).unwrap();
        assert_eq!(said, msg!("window-more-login-on-done", button = button.as_str()));
        assert!(said.contains(&button) && !said.contains("sonostune tray"), "{said}");
        let off = login_off(&Item::new(Installed::Yes), Path::new(EXE), Voice::Window).unwrap();
        assert_eq!(off, msg!("window-more-login-off-done"));
        assert!(!off.contains("sonostune tray"), "{off}");
        let unsteady = login_on(&Item::new(Installed::No), Path::new("/Users/me/Downloads/sonostune"), Voice::Window).unwrap();
        assert!(unsteady.contains(&msg!("window-more-login-unsteady")) && !unsteady.contains("sonostune tray"), "{unsteady}");
    }
}
