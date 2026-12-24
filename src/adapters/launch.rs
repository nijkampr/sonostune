//! Starting another sonostune on its own: the window from the icon, and the icon from the window. The new program is this
//! program again, with a command, so it is the same version and finds the same settings folder (the environment goes with it).

use std::process::{Child, Command, Stdio};

use crate::i18n::msg;
use crate::R;

/// Start `sonostune <args>` and let it run on its own: it reads nothing, says nothing, and has no console window on Windows.
/// The returned handle only says whether it still runs; dropping it does not stop the program.
pub fn start(args: &[&str]) -> R<Child> {
    let exe = std::env::current_exe().map_err(|e| msg!("launch-cant-find-program", why = e.to_string()))?;
    let mut command = Command::new(exe);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the program is a console program, and a console window must not flash up beside the icon
        command.creation_flags(0x0800_0000);
    }
    Ok(command.spawn().map_err(|e| msg!("launch-cant-start", why = e.to_string()))?)
}
