//! The switch "Start the small remote when I sign in" on More. What is shown is what the system really has: the login item is looked
//! at (and made or taken away) on a thread of its own, never on the window's drawing thread, because its tools (`launchctl`,
//! `systemctl`, `schtasks`) can take a moment. The demo, and a test, use an item in memory: they never touch the computer's own.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use super::phone_widgets::{note, switch, text_action};
use crate::adapters::login_item;
use crate::app::service::{Installed, LoginItem};
use crate::app::tray_login::{self, Seen, Voice};
use crate::domain::service::TRAY;
use crate::i18n::msg;
use crate::R;

/// How long a look at the item is good for. When it is older and the switch is in view, it is looked at again, so an item that was
/// taken away by hand, or an app that was moved, shows within a moment.
const FRESH: Duration = Duration::from_secs(30);

/// Where the login item and the program it should start come from. Called on the thread that works, never on the drawing thread.
pub type Source = Arc<dyn Fn() -> R<(Box<dyn LoginItem>, PathBuf)> + Send + Sync>;

/// What the window shows of the item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Not looked at yet, or being looked at.
    Reading,
    Is(Seen),
    /// The system's tools did not answer: the reason.
    Unknown(String),
}

enum Reply {
    Is(Result<Seen, String>),
    Said(Result<String, String>),
}

pub struct LoginSwitch {
    shown: Shown,
    /// When the last look was started.
    asked: Option<Instant>,
    /// A look or a change is on its way.
    busy: bool,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    source: Source,
    /// What a change says, for the window's status line.
    say: Sender<Result<String, String>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

/// An item that lives in memory: for the demo and for tests.
struct Memory(Arc<Mutex<Installed>>);

impl LoginItem for Memory {
    fn check(&self, _: &std::path::Path) -> R<Installed> {
        Ok(*self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn install(&self, _: &std::path::Path) -> R<()> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Installed::Yes;
        Ok(())
    }

    fn remove(&self) -> R<()> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Installed::No;
        Ok(())
    }
}

/// The computer's own login item for the small remote.
fn real() -> Source {
    Arc::new(|| Ok((login_item::for_this_system(&TRAY)?, std::env::current_exe()?)))
}

/// An item in memory, starting as `was`, and the way to reach it.
pub fn in_memory(was: Installed) -> (Source, Arc<Mutex<Installed>>) {
    let state = Arc::new(Mutex::new(was));
    let kept = state.clone();
    (Arc::new(move || Ok((Box::new(Memory(kept.clone())) as Box<dyn LoginItem>, PathBuf::from("/demo/sonostune")))), state)
}

impl LoginSwitch {
    /// `demo`: the switch works on an item in memory and changes nothing on this computer.
    pub fn new(demo: bool, say: Sender<Result<String, String>>, repaint: Arc<dyn Fn() + Send + Sync>) -> LoginSwitch {
        let source = if demo || cfg!(test) { in_memory(Installed::No).0 } else { real() };
        LoginSwitch::with(source, say, repaint)
    }

    pub fn with(source: Source, say: Sender<Result<String, String>>, repaint: Arc<dyn Fn() + Send + Sync>) -> LoginSwitch {
        let (tx, rx) = channel();
        LoginSwitch { shown: Shown::Reading, asked: None, busy: false, tx, rx, source, say, repaint }
    }

    #[cfg(test)]
    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Take in what the thread said since the last call.
    pub fn poll(&mut self) {
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Is(seen) => {
                    self.shown = match seen {
                        Ok(s) => Shown::Is(s),
                        Err(why) => Shown::Unknown(why),
                    };
                    self.busy = false;
                }
                Reply::Said(said) => {
                    let _ = self.say.send(said);
                }
            }
        }
    }

    /// Look at the item again when the last look is old, or when there has been none. Returns at once.
    pub fn look_if_old(&mut self, now: Instant) {
        if !self.busy && self.asked.is_none_or(|at| now.saturating_duration_since(at) >= FRESH) {
            self.asked = Some(now);
            self.busy = true;
            let (source, tx, repaint) = (self.source.clone(), self.tx.clone(), self.repaint.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Reply::Is(look(&source)));
                repaint();
            });
        }
    }

    /// Make the item (`on`) or take it away, then look again. Returns at once; ignored while another is on its way.
    pub fn change(&mut self, on: bool, now: Instant) {
        if self.busy {
            return;
        }
        self.asked = Some(now);
        self.busy = true;
        let (source, tx, repaint) = (self.source.clone(), self.tx.clone(), self.repaint.clone());
        std::thread::spawn(move || {
            let said = match source() {
                Ok((item, exe)) => if on { tray_login::login_on(&*item, &exe, Voice::Window) } else { tray_login::login_off(&*item, &exe, Voice::Window) },
                Err(e) => Err(e),
            };
            let _ = tx.send(Reply::Said(said.map_err(|e| e.to_string())));
            let _ = tx.send(Reply::Is(look(&source)));
            repaint();
        });
    }

    /// Draw the switch and, when the item is not right, what is wrong with it and the button that repairs it.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.poll();
        let now = Instant::now();
        self.look_if_old(now);
        let on = matches!(&self.shown, Shown::Is(s) if s.there());
        let ready = !self.busy && matches!(self.shown, Shown::Is(_));
        let clicked = ui.add_enabled_ui(ready, |ui| switch(ui, &msg!("window-more-login"), on).clicked()).inner;
        if clicked {
            self.change(!on, now);
        }
        match &self.shown {
            Shown::Is(Seen::Moved) => note(ui, &msg!("window-more-login-moved")),
            Shown::Is(Seen::Idle) => note(ui, &msg!("window-more-login-idle")),
            Shown::Unknown(why) => note(ui, &msg!("window-more-login-unknown", why = why.as_str(), command = tray_login::STATUS)),
            _ => {}
        }
        if matches!(&self.shown, Shown::Is(s) if s.broken()) && ready && text_action(ui, &msg!("window-more-login-repair")).clicked() {
            self.change(true, now);
        }
    }
}

fn look(source: &Source) -> Result<Seen, String> {
    let (item, exe) = source().map_err(|e| e.to_string())?;
    tray_login::seen(&*item, &exe).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn switch_over(was: Installed) -> (LoginSwitch, Arc<Mutex<Installed>>, Receiver<Result<String, String>>) {
        let (source, state) = in_memory(was);
        let (say, said) = channel();
        (LoginSwitch::with(source, say, Arc::new(|| {})), state, said)
    }

    /// Poll until the switch is not busy any more.
    fn settle(s: &mut LoginSwitch) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            s.poll();
            if !s.busy() {
                return;
            }
            assert!(Instant::now() < end, "the thread never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn it_starts_unread_and_shows_what_the_system_has_after_a_look_on_another_thread() {
        let (mut s, _, _) = switch_over(Installed::Yes);
        assert_eq!(s.shown(), &Shown::Reading);
        s.look_if_old(Instant::now());
        assert!(s.busy());
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Is(Seen::On));
    }

    #[test]
    fn the_look_never_holds_up_the_caller() {
        let gate = Arc::new(AtomicBool::new(false));
        let open = gate.clone();
        let (inner, _) = in_memory(Installed::No);
        // a system tool that answers slowly
        let source: Source = Arc::new(move || {
            while !open.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            inner()
        });
        let (say, _said) = channel();
        let mut s = LoginSwitch::with(source, say, Arc::new(|| {}));
        let t = Instant::now();
        s.look_if_old(t);
        s.change(true, t);
        s.poll();
        assert!(t.elapsed() < Duration::from_millis(500), "returned at once: {:?}", t.elapsed());
        assert_eq!(s.shown(), &Shown::Reading, "nothing is known while the tool is slow");
        gate.store(true, Ordering::SeqCst);
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Is(Seen::Off));
    }

    #[test]
    fn turning_it_on_and_off_makes_and_takes_away_the_item_and_says_what_was_done() {
        let (mut s, state, said) = switch_over(Installed::No);
        s.look_if_old(Instant::now());
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Is(Seen::Off));
        s.change(true, Instant::now());
        settle(&mut s);
        assert_eq!(*state.lock().unwrap(), Installed::Yes);
        assert_eq!(s.shown(), &Shown::Is(Seen::On));
        assert_eq!(said.try_recv().unwrap(), Ok(msg!("window-more-login-on-done", button = msg!("window-more-remote-start"))));
        s.change(false, Instant::now());
        settle(&mut s);
        assert_eq!(*state.lock().unwrap(), Installed::No);
        assert_eq!(s.shown(), &Shown::Is(Seen::Off));
        assert_eq!(said.try_recv().unwrap(), Ok(msg!("window-more-login-off-done")));
    }

    #[test]
    fn what_was_taken_away_by_hand_shows_after_a_while_and_not_before() {
        let (mut s, state, _) = switch_over(Installed::Yes);
        let t0 = Instant::now();
        s.look_if_old(t0);
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Is(Seen::On));
        *state.lock().unwrap() = Installed::No;
        s.look_if_old(t0 + FRESH - Duration::from_secs(1));
        assert!(!s.busy(), "not looked at again so soon");
        assert_eq!(s.shown(), &Shown::Is(Seen::On));
        s.look_if_old(t0 + FRESH);
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Is(Seen::Off), "what is really there");
    }

    #[test]
    fn an_item_for_another_place_or_switched_off_shows_as_there_but_broken_and_a_repair_points_it_right() {
        for was in [Installed::Stale, Installed::Unloaded] {
            let (mut s, state, said) = switch_over(was);
            s.look_if_old(Instant::now());
            settle(&mut s);
            let Shown::Is(seen) = s.shown().clone() else { panic!("{:?}", s.shown()) };
            assert!(seen.there() && seen.broken(), "{was:?}");
            s.change(true, Instant::now());
            settle(&mut s);
            assert_eq!((*state.lock().unwrap(), s.shown()), (Installed::Yes, &Shown::Is(Seen::On)), "{was:?}");
            assert!(said.try_recv().unwrap().is_ok());
        }
    }

    #[test]
    fn a_click_while_something_is_on_its_way_is_ignored() {
        let (mut s, state, said) = switch_over(Installed::No);
        s.change(true, Instant::now());
        s.change(false, Instant::now());
        settle(&mut s);
        assert_eq!(*state.lock().unwrap(), Installed::Yes, "only the first click counted");
        assert!(said.try_recv().is_ok() && said.try_recv().is_err());
    }

    #[test]
    fn a_system_that_cannot_be_asked_says_so_and_changes_nothing() {
        let source: Source = Arc::new(|| Err("launchctl is not here".into()));
        let (say, said) = channel();
        let mut s = LoginSwitch::with(source, say, Arc::new(|| {}));
        s.look_if_old(Instant::now());
        settle(&mut s);
        assert_eq!(s.shown(), &Shown::Unknown("launchctl is not here".into()));
        s.change(true, Instant::now());
        settle(&mut s);
        assert_eq!(said.try_recv().unwrap(), Err("launchctl is not here".to_string()), "the reason is said");
        assert!(matches!(s.shown(), Shown::Unknown(_)));
    }

    #[test]
    fn the_demo_and_tests_never_reach_the_computers_own_login_item() {
        let (say, _) = channel();
        let s = LoginSwitch::new(true, say, Arc::new(|| {}));
        // the item of a demo is in memory: it can be read and changed with nothing behind it
        let (item, exe) = (s.source)().unwrap();
        assert_eq!(exe, PathBuf::from("/demo/sonostune"));
        assert_eq!(item.check(&exe).unwrap(), Installed::No);
    }
}
