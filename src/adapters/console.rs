//! The terminal: can it show colours?

/// Turn on colour codes for this terminal, or say it can't. Mac and Linux
/// terminals always read them. The Windows console only does once it is
/// asked to (older ones can't at all, and would print the codes as text).
pub fn colours_work() -> bool {
    imp::colours_work()
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE};

    pub fn colours_work() -> bool {
        // SAFETY: plain calls on the process's own output handle; a handle that isn't a console just makes them fail.
        unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode = 0;
            if handle.is_null() || GetConsoleMode(handle, &mut mode) == 0 {
                return false;
            }
            mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0 || SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn colours_work() -> bool {
        true
    }
}
