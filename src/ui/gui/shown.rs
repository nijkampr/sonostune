//! Is anyone looking? The workers that re-read something on a timer (the strip, the alarms, the history) skip the
//! timed read while the window is off the screen (the Android stop callback) or, for the alarms and the history,
//! while their part is not drawn, and read once as soon as it is shown again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use crate::app::screen::{on_screen as window_shown, returns};

/// What a worker asks before a timed read.
#[derive(Clone)]
pub struct Gate {
    /// Set by the window each frame; None for a worker that only cares about the window.
    part: Option<Arc<AtomicBool>>,
}

impl Gate {
    /// Open while the window is on the screen.
    pub fn window() -> Gate {
        Gate { part: None }
    }

    pub fn is_open(&self) -> bool {
        window_shown() && self.part.as_ref().is_none_or(|p| p.load(Ordering::SeqCst))
    }
}

/// Counts the window's returns from off the screen, for something that draws frames (none are drawn while it is off).
pub struct Seen(usize);

impl Seen {
    pub fn new() -> Seen {
        Seen(returns())
    }

    /// True once for each return since the last call.
    pub fn back(&mut self) -> bool {
        let now = returns();
        std::mem::replace(&mut self.0, now) != now
    }
}

/// The window's side of a [Gate] for one part of the panel: each frame it says whether the part was drawn.
pub struct Part {
    flag: Arc<AtomicBool>,
    drew: bool,
    /// What the last frame found, to tell when the part comes back.
    was: bool,
    seen: Seen,
}

impl Part {
    /// Starts as shown, so the first timed read is not skipped.
    pub fn new() -> (Part, Gate) {
        let flag = Arc::new(AtomicBool::new(true));
        (Part { flag: flag.clone(), drew: false, was: true, seen: Seen::new() }, Gate { part: Some(flag) })
    }

    /// The part is being drawn this frame.
    pub fn drawn(&mut self) {
        self.drew = true;
    }

    /// Once per frame, before the part is drawn. True when the part is visible now and was not at the last frame
    /// (it was opened, or the window came back): the worker should read now.
    pub fn frame(&mut self) -> bool {
        let drew = std::mem::take(&mut self.drew);
        self.flag.store(drew, Ordering::SeqCst);
        let now = drew && window_shown();
        // the window was off the screen since the last frame: no frame saw that
        let back = self.seen.back();
        (!std::mem::replace(&mut self.was, now) || back) && now
    }
}

/// Wait for a message. `Ok(None)` means a timed read is due: `every` has passed and the gate is open. While it is
/// closed the timeouts pass silently (no read), and the first one after it opens is due. `Err` when the sender is gone.
pub fn wait<T>(rx: &Receiver<T>, gate: &Gate, every: Duration) -> Result<Option<T>, ()> {
    wait_slow(rx, gate, every, None)
}

/// Like `wait`, but a closed gate does not stop the timed reads, it slows them to `slow` (for a reader whose work
/// must go on with the window hidden, such as keeping the history).
pub fn wait_slow<T>(rx: &Receiver<T>, gate: &Gate, every: Duration, slow: Option<Duration>) -> Result<Option<T>, ()> {
    loop {
        let open = gate.is_open();
        match rx.recv_timeout(if open { every } else { slow.unwrap_or(every) }) {
            Ok(m) => return Ok(Some(m)),
            Err(RecvTimeoutError::Timeout) if open || slow.is_some() => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::screen::set_on_screen as set_window_shown;
    use std::sync::mpsc::channel;
    use std::sync::Mutex;
    use std::thread;
    use std::time::Instant;

    /// The window flag is shared by the whole process: tests that move it take turns.
    static TURN: Mutex<()> = Mutex::new(());

    const TICK: Duration = Duration::from_millis(20);

    #[test]
    fn an_open_gate_reads_on_every_timeout() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (_tx, rx) = channel::<u8>();
        assert_eq!(wait(&rx, &Gate::window(), TICK), Ok(None));
    }

    #[test]
    fn a_closed_gate_skips_timed_reads_until_it_opens() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (_tx, rx) = channel::<u8>();
        let (mut part, gate) = Part::new();
        part.frame(); // nothing drawn: closed
        assert!(!gate.is_open());
        let opener = thread::spawn(move || {
            thread::sleep(TICK * 6);
            part.drawn();
            part.frame();
            part
        });
        let t = Instant::now();
        assert_eq!(wait(&rx, &gate, TICK), Ok(None));
        assert!(t.elapsed() >= TICK * 5, "it read while closed: {:?}", t.elapsed());
        drop(opener.join().unwrap());
    }

    #[test]
    fn a_slow_reader_keeps_reading_while_closed() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (_tx, rx) = channel::<u8>();
        let (mut part, gate) = Part::new();
        part.frame();
        assert!(!gate.is_open());
        let t = Instant::now();
        // the fast time is long: only the slow one can end this wait
        assert_eq!(wait_slow(&rx, &gate, Duration::from_secs(30), Some(TICK)), Ok(None));
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn seen_counts_each_return_once() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_window_shown(true);
        let mut s = Seen::new();
        assert!(!s.back());
        set_window_shown(true); // already on: not a return
        assert!(!s.back());
        set_window_shown(false);
        assert!(!s.back(), "leaving is not a return");
        set_window_shown(true);
        assert!(s.back());
        assert!(!s.back(), "once");
    }

    #[test]
    fn a_message_comes_through_a_closed_gate() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = channel::<u8>();
        let (mut part, gate) = Part::new();
        part.frame();
        tx.send(7).unwrap();
        assert_eq!(wait(&rx, &gate, TICK), Ok(Some(7)));
    }

    #[test]
    fn a_gone_sender_ends_the_wait_even_when_closed() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = channel::<u8>();
        let (mut part, gate) = Part::new();
        part.frame();
        drop(tx);
        assert_eq!(wait(&rx, &gate, TICK), Err(()));
    }

    #[test]
    fn the_part_says_when_it_comes_back() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_window_shown(true);
        let (mut part, gate) = Part::new();
        part.drawn();
        assert!(!part.frame(), "still shown: nothing new");
        assert!(gate.is_open());
        assert!(!part.frame(), "not drawn: closed");
        assert!(!gate.is_open());
        part.drawn();
        assert!(part.frame(), "drawn again: read now");
        assert!(gate.is_open());
    }

    #[test]
    fn a_window_that_was_off_between_two_frames_wakes_the_part() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_window_shown(true);
        let (mut part, _) = Part::new();
        part.drawn();
        assert!(!part.frame());
        // off and on again with no frame in between (none is drawn while off)
        set_window_shown(false);
        set_window_shown(true);
        part.drawn();
        assert!(part.frame(), "back: read now");
        part.drawn();
        assert!(!part.frame(), "once");
    }

    #[test]
    fn a_window_off_the_screen_closes_every_gate_and_its_return_wakes_the_part() {
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_window_shown(true);
        let (mut part, gate) = Part::new();
        part.drawn();
        part.frame();
        set_window_shown(false);
        assert!(!gate.is_open() && !Gate::window().is_open());
        part.drawn();
        assert!(!part.frame(), "off the screen: nothing to read for");
        set_window_shown(true);
        part.drawn();
        assert!(part.frame(), "back: read now");
    }
}
