//! `sonostune tray login`: start the small remote at sign-in, stop that, and say how it is.

use super::*;
use crate::adapters::login_item;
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
