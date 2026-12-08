//! A closed pipe ends the program quietly. `sonostune status | head -1` closes the pipe after one line, and the next
//! `println!` then fails. That is not an error to tell anyone about: the reader has what it wanted.
//!
//! Rust's own `println!` panics when it can't write. We let it unwind, so everything that has to be put back on the
//! way out (a speaker's sound, a half-written file) still is, and then end without a word. A panic for any other reason is
//! left alone.

use std::panic::{self, UnwindSafe};

/// Whether a panic message is std's "failed printing to stdout" for a reader that went away (the numbers are the
/// system's own codes: 32 is a broken pipe on Unix, 109 and 232 are the same on Windows, where the words depend on the language).
fn is_closed_pipe(message: &str) -> bool {
    message.starts_with("failed printing to std") && ["Broken pipe", "(os error 32)", "(os error 109)", "(os error 232)"].iter().any(|m| message.contains(m))
}

fn message_of(payload: &(dyn std::any::Any + Send)) -> &str {
    payload.downcast_ref::<String>().map(String::as_str).or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("")
}

/// Run `main`. If it stops because the output pipe is closed, end with success and print nothing.
pub fn quietly(main: impl FnOnce() + UnwindSafe) {
    let others = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if !is_closed_pipe(message_of(info.payload())) {
            others(info);
        }
    }));
    if let Err(payload) = panic::catch_unwind(main) {
        if !is_closed_pipe(message_of(&*payload)) {
            panic::resume_unwind(payload);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_reader_is_quiet() {
        assert!(is_closed_pipe("failed printing to stdout: Broken pipe (os error 32)"));
        assert!(is_closed_pipe("failed printing to stdout: The pipe is being closed. (os error 232)"));
        assert!(is_closed_pipe("failed printing to stdout: De pijp wordt gesloten. (os error 232)"));
        assert!(!is_closed_pipe("failed printing to stdout: No space left on device (os error 28)"), "a full disk is a real problem");
        assert!(!is_closed_pipe("index out of bounds: Broken pipe"));
        assert!(!is_closed_pipe(""));
    }

    #[test]
    fn a_closed_pipe_ends_without_a_panic_and_anything_else_still_panics() {
        quietly(|| panic!("failed printing to stdout: Broken pipe (os error 32)"));
        quietly(|| {});
        let other = panic::catch_unwind(|| quietly(|| panic!("something else broke")));
        assert!(other.is_err(), "another panic goes on up");
    }

    #[test]
    fn what_has_to_be_put_back_is_put_back_on_the_way_out() {
        struct PutBack(std::sync::Arc<std::sync::atomic::AtomicBool>);
        impl Drop for PutBack {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let guard = PutBack(done.clone());
        quietly(move || {
            let _guard = guard;
            panic!("failed printing to stdout: Broken pipe (os error 32)");
        });
        assert!(done.load(std::sync::atomic::Ordering::SeqCst));
    }
}
