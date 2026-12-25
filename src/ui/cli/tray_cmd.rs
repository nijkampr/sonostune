//! `sonostune tray login`: start the small remote at sign-in, stop that, and say how it is.

use super::*;
use crate::adapters::login_item;
use crate::app::media_keys;
use crate::app::tray_login::{self, Voice};
use crate::domain::service::TRAY;

pub(super) fn tray_login_cmd(cmd: LoginCmd) -> R<()> {
    // it changes or asks the computer's login items: not in a demo, and not in a test that runs the program
    crate::adapters::demo::refuse()?;
    let item = login_item::for_this_system(&TRAY)?;
    let exe = std::env::current_exe().map_err(|_| msg!("service-cant-find-program"))?;
    println!(
        "{}",
        match cmd {
            LoginCmd::On => tray_login::login_on(&*item, &exe, Voice::Terminal)?,
            LoginCmd::Off => tray_login::login_off(&*item, &exe, Voice::Terminal)?,
            LoginCmd::Status => tray_login::login_status(&*item, &exe)?,
        }
    );
    Ok(())
}

/// `sonostune tray keys`: switch the keyboard's media keys on or off, and say how it is. It only writes the switch in the settings
/// folder: the running icon picks it up, and no icon is started or stopped. It touches no network and no login item, so it works with
/// `SONOSTUNE_NO_NETWORK` too. The demo keeps it in its own memory, like everything else it keeps.
pub(super) fn tray_keys_cmd(cmd: KeysCmd) -> R<()> {
    let store: std::sync::Arc<dyn crate::app::ports::Store> = if crate::adapters::demo::active() { crate::adapters::demo::shared_store() } else { std::sync::Arc::new(crate::adapters::store::FileStore::open()) };
    let store = &*store;
    println!(
        "{}",
        match cmd {
            KeysCmd::On => {
                let said = media_keys::keys_on(store)?;
                // the person should know the keys do nothing until the icon runs
                if crate::app::tray::running(store) { said } else { format!("{said}\n{}", msg!("media-keys-icon-off", command = crate::app::tray::RUN)) }
            }
            KeysCmd::Off => media_keys::keys_off(store)?,
            KeysCmd::Status => media_keys::keys_status(store, crate::app::tray::running(store)),
        }
    );
    Ok(())
}
