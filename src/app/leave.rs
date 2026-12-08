//! A measurement that has to stop because the person left the screen (#38). The phone tells the Rust side when the
//! window stops being seen (`MainActivity.onStop`), which can be while the event loop is not turning, so this does not
//! go through the window: every running measurement registers its stop flag here, and leaving sets them all. Each
//! measurement then puts the speaker back on its own thread, the same way a press on the stop button does.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The stop flags of the measurements that are running.
#[derive(Default)]
pub struct Registry {
    running: Mutex<Vec<(u64, Arc<AtomicBool>)>>,
    changed: Condvar,
    next: Mutex<u64>,
}

/// Registered while a measurement runs; dropping it (the measurement is over and the speaker is back) takes it out.
pub struct Running {
    registry: &'static Registry,
    id: u64,
}

/// What leaving did.
#[derive(Debug, PartialEq, Eq)]
pub struct Left {
    /// How many measurements were told to stop.
    pub stopped: usize,
    /// Whether all of them were over, and had put the speaker back, before the wait ran out.
    pub back: bool,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Tell a measurement's stop flag to the registry. Do it before the measurement's thread starts, so a
    /// leave that comes straight after the press still finds it.
    pub fn register(&'static self, cancel: &Arc<AtomicBool>) -> Running {
        let id = {
            let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
            *next += 1;
            *next
        };
        self.running.lock().unwrap_or_else(|e| e.into_inner()).push((id, cancel.clone()));
        Running { registry: self, id }
    }

    /// Stop every running measurement, and wait up to `wait` for each to put the speaker back. Safe to call from the
    /// phone's main thread: it returns after `wait` at the most.
    pub fn leave(&self, wait: Duration) -> Left {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        for (_, cancel) in running.iter() {
            cancel.store(true, Ordering::SeqCst);
        }
        let stopped = running.len();
        let end = Instant::now() + wait;
        while !running.is_empty() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            running = self.changed.wait_timeout(running, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        Left { stopped, back: running.is_empty() }
    }

    pub fn running(&self) -> usize {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.registry.running.lock().unwrap_or_else(|e| e.into_inner()).retain(|(id, _)| *id != self.id);
        self.registry.changed.notify_all();
    }
}

static GLOBAL: OnceLock<Registry> = OnceLock::new();

/// The registry of this program.
pub fn global() -> &'static Registry {
    GLOBAL.get_or_init(Registry::new)
}

/// The window is no longer on the screen: stop what measures, and wait a little for the speaker to be put back.
/// Does nothing when nothing measures.
pub fn leave(wait: Duration) -> Left {
    global().leave(wait)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> &'static Registry {
        Box::leak(Box::new(Registry::new()))
    }

    #[test]
    fn leaving_with_nothing_running_does_nothing_and_does_not_wait() {
        let t0 = Instant::now();
        assert_eq!(registry().leave(Duration::from_secs(5)), Left { stopped: 0, back: true });
        assert!(t0.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn leaving_sets_the_flag_and_waits_until_the_measurement_is_over() {
        let reg = registry();
        let cancel = Arc::new(AtomicBool::new(false));
        let running = reg.register(&cancel);
        let seen = cancel.clone();
        let worker = std::thread::spawn(move || {
            // the measurement: runs until told, then "puts the speaker back" for a moment
            while !seen.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(100));
            drop(running);
        });
        let left = reg.leave(Duration::from_secs(5));
        assert_eq!(left, Left { stopped: 1, back: true });
        assert_eq!(reg.running(), 0, "it waited until the measurement was over");
        worker.join().unwrap();
    }

    #[test]
    fn a_measurement_that_is_slow_to_put_back_is_not_waited_for_past_the_limit() {
        let reg = registry();
        let cancel = Arc::new(AtomicBool::new(false));
        let running = reg.register(&cancel);
        let t0 = Instant::now();
        let left = reg.leave(Duration::from_millis(150));
        assert_eq!(left, Left { stopped: 1, back: false });
        assert!(cancel.load(Ordering::SeqCst), "it was told to stop all the same");
        assert!(t0.elapsed() < Duration::from_secs(2));
        drop(running);
        assert_eq!(reg.running(), 0);
    }

    #[test]
    fn every_running_measurement_is_stopped_and_a_finished_one_is_forgotten() {
        let reg = registry();
        let (a, b, c) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (ra, rb) = (reg.register(&a), reg.register(&b));
        let rc = reg.register(&c);
        drop(rc);
        assert_eq!(reg.running(), 2);
        drop((ra, rb));
        assert_eq!(reg.leave(Duration::from_millis(10)).stopped, 0);
        assert!(!c.load(Ordering::SeqCst), "a measurement that was over is not told anything");
    }
}
