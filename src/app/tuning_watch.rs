//! Watching a tuning while it is made: the person runs Trueplay in the Sonos app, and this listens to what the
//! speakers announce and keeps every RoomCalibration value, as sent, in a file that grows while it runs.
//!
//! It only listens. It asks each speaker for its sound settings notices, renews that for as long as it runs, asks
//! now and then for the tuning status (a read), and says goodbye on every way out. Nothing here has a way to change a
//! speaker: the ports it is given (`Events`, `RoomTuning`) hold no call that does.
//!
//! What a notice says is read in memory (`domain::tuning::hear`) and dropped: only the RoomCalibration values and the
//! names of the other parts are kept, never what the other parts say (an account token can be among them).
//!
//! Each speaker has a thread of its own that does nothing but listen, renew and subscribe again, so a slow status
//! question or a slow disk never makes it miss a notice. One thread reads what they hear and writes the file.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant};

use super::live::FIRST_NOTICE;
use super::ports::{EventService, Events, Refused, RoomTuning, TuningLog, WatchFile, MAX_NOTICE};
use super::tuning::{allow, report, size_text, Goodbye};
use super::upnp_off::{is_off, UpnpOff};
use crate::domain::now::clean_text;
use crate::domain::tuning::{hear, watch_entry, watch_header, Field, Role};
use crate::i18n::msg;
use crate::R;

/// One speaker to listen to: what it is in the room, how to ask it for notices and how to ask it for its tuning status.
pub struct Unit<'a> {
    pub role: Role,
    pub events: &'a dyn Events,
    pub speaker: &'a dyn RoomTuning,
}

/// The times a watch runs by. A test makes them short.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// How often the loops look at the clock and at the stop sign.
    pub tick: Duration,
    /// The most time the speakers get to answer the first request for notices.
    pub subscribe_wait: Duration,
    /// How long after the speakers said yes the first notice may take. Without one, the notices don't reach us.
    pub first_notice: Duration,
    /// How often the tuning status is asked for.
    pub status_every: Duration,
    /// How often a speaker that dropped out, or never answered, is asked again.
    pub retry_every: Duration,
    /// Stop by itself after this long.
    pub limit: Option<Duration>,
}

impl Plan {
    pub fn new(limit: Option<Duration>) -> Plan {
        Plan { tick: Duration::from_millis(100), subscribe_wait: Duration::from_secs(15), first_notice: FIRST_NOTICE, status_every: Duration::from_secs(60), retry_every: Duration::from_secs(10), limit }
    }
}

/// How a value was seen: for the first time, changed, or changed back to one it had before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    New,
    Changed,
    Again,
}

/// Something worth telling the person while it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happened {
    Listening { speaker: String, again: bool },
    CantListen { speaker: String, why: String },
    Lost { speaker: String, why: String },
    /// Every speaker that can listen does, and a first notice came: the person can start Trueplay.
    Ready { limit: Option<Duration> },
    Silent { speaker: String },
    /// A RoomCalibration value came in or changed. `length` is its length in characters; the value itself is only in the file.
    Value { speaker: String, name: String, length: usize, how: How },
    /// The answer to the tuning status question held these values, new or changed.
    Status { speaker: String, names: Vec<String> },
    /// Names of parts of a notice that no earlier notice from this speaker had.
    NewNames { speaker: String, names: Vec<String> },
    Unreadable { speaker: String, names: Vec<String> },
    StatusFailed { speaker: String, why: String },
    Refused { speaker: String, what: Refused },
    /// Notices came that were not kept, for no reason the speaker's listener gave.
    Missed { speaker: String, count: usize },
}

/// A length of time as 0:12:05.
pub fn hms(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

impl Happened {
    pub fn text(&self) -> String {
        let name = |n: &str| clean_text(n);
        let list = |names: &[String]| crate::i18n::list_comma(&names.iter().map(|n| clean_text(n)).collect::<Vec<_>>());
        match self {
            Happened::Listening { speaker, again: false } => msg!("tuning-watch-listening", speaker = speaker.as_str()),
            Happened::Listening { speaker, again: true } => msg!("tuning-watch-listening-again", speaker = speaker.as_str()),
            Happened::CantListen { speaker, why } => msg!("tuning-watch-cant", speaker = speaker.as_str(), why = why.as_str()),
            Happened::Lost { speaker, why } => msg!("tuning-watch-lost", speaker = speaker.as_str(), why = why.as_str()),
            Happened::Ready { limit: None } => msg!("tuning-watch-ready"),
            Happened::Ready { limit: Some(l) } => msg!("tuning-watch-ready-for", time = hms(*l)),
            Happened::Silent { speaker } => msg!("tuning-watch-silent", speaker = speaker.as_str()),
            Happened::Value { speaker, name: n, length, how } => {
                let length = msg!("tuning-characters", count = (*length as i64));
                match how {
                    How::New => msg!("tuning-watch-value-new", speaker = speaker.as_str(), name = name(n), length = length),
                    How::Changed => msg!("tuning-watch-value", speaker = speaker.as_str(), name = name(n), length = length),
                    How::Again => msg!("tuning-watch-value-again", speaker = speaker.as_str(), name = name(n), length = length),
                }
            }
            Happened::Status { speaker, names } => msg!("tuning-watch-status", speaker = speaker.as_str(), names = list(names)),
            Happened::NewNames { speaker, names } => msg!("tuning-watch-names", speaker = speaker.as_str(), names = list(names)),
            Happened::Unreadable { speaker, names } => msg!("tuning-watch-unreadable", speaker = speaker.as_str(), names = list(names)),
            Happened::StatusFailed { speaker, why } => msg!("tuning-watch-status-failed", speaker = speaker.as_str(), why = why.as_str()),
            Happened::Refused { speaker, what: Refused::TooBig(n) } => msg!("tuning-watch-too-big", speaker = speaker.as_str(), size = size_text(*n), max = size_text(MAX_NOTICE), report = report()),
            Happened::Refused { speaker, what: Refused::NotText } => msg!("tuning-watch-not-text", speaker = speaker.as_str(), report = report()),
            Happened::Missed { speaker, count } => msg!("tuning-watch-missed", speaker = speaker.as_str(), count = (*count as i64)),
        }
    }
}

/// How a watch ended, when it ended well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The person stopped it (Ctrl-C).
    Stopped,
    /// The time limit was up.
    TimeUp,
}

/// What came in from one speaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitReport {
    pub speaker: String,
    pub notices: usize,
    /// RoomCalibration values that came in, other than the Enabled and Available flags the first time, or that changed.
    pub values: usize,
    /// Notices that came but could not be kept.
    pub missed: usize,
    pub heard: bool,
}

pub struct Watched {
    pub path: PathBuf,
    pub ended: Ended,
    pub elapsed: Duration,
    pub units: Vec<UnitReport>,
}

impl Watched {
    /// Did anything about a tuning come in?
    pub fn tuning_came_in(&self) -> bool {
        self.units.iter().any(|u| u.values > 0)
    }
}

/// Why a speaker stopped listening: said by the program, or by the computer.
enum Why {
    Dropped,
    Said(String),
}

enum Msg {
    Up(usize),
    Down { i: usize, why: Why, off: bool },
    Body(usize, String),
    /// Notices that came without a text we could keep, and the reason the listener gave.
    Missed { i: usize, count: usize, refused: Option<Refused> },
}

/// Sets the stop sign when it goes out of scope, a panic included, so no listener is left running.
struct StopOnDrop<'a>(&'a AtomicBool);

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Listen to every unit until `stop` is set or the time is up. `said` hears what is worth telling, with the time since
/// the start. Returns what came in; the file is complete up to the last entry when it returns, and also when it fails.
pub fn watch(units: &[Unit], log: &dyn TuningLog, started_unix: u64, room: &str, plan: Plan, stop: &AtomicBool, said: &mut dyn FnMut(Duration, Happened)) -> R<Watched> {
    let roles: Vec<String> = units.iter().map(|u| u.role.key()).collect();
    let file = log.begin_watch(started_unix, &watch_header(started_unix, room, &roles))?;
    let path = file.path().to_path_buf();
    let (done, pokes): (AtomicBool, Vec<AtomicBool>) = (AtomicBool::new(false), units.iter().map(|_| AtomicBool::new(false)).collect());
    let (tx, rx) = channel();
    let result = std::thread::scope(|scope| {
        let _stop_listeners = StopOnDrop(&done);
        for (i, unit) in units.iter().enumerate() {
            let (tx, done, poke) = (tx.clone(), &done, &pokes[i]);
            scope.spawn(move || listen(i, unit, tx, stop, done, poke, plan));
        }
        drop(tx);
        let mut run = Run::new(units, file, started_unix, plan, stop, &pokes, said);
        run.drive(&rx).map(|ended| (ended, run.report()))
    });
    let (ended, (elapsed, reports)) = result?;
    Ok(Watched { path, ended, elapsed, units: reports })
}

/// One speaker's thread: subscribe, pass on every notice, renew, and subscribe again when the speaker dropped out.
fn listen(i: usize, unit: &Unit, tx: Sender<Msg>, stop: &AtomicBool, done: &AtomicBool, poke: &AtomicBool, plan: Plan) {
    let over = || stop.load(Ordering::SeqCst) || done.load(Ordering::SeqCst);
    let mut sub: Option<Goodbye> = None;
    let (mut renew_at, mut next_try) = (Instant::now(), Instant::now());
    let mut told_down = false;
    // notices that came (their wake-ups) and notices whose text we got: the wake-up comes after the text
    let (mut wakeups, mut kept) = (0usize, 0usize);
    while !over() {
        let now = Instant::now();
        if sub.is_none() {
            if now < next_try {
                std::thread::sleep(plan.tick.min(next_try - now));
                continue;
            }
            match unit.events.subscribe(&[EventService::Rendering], done) {
                Ok(s) => {
                    renew_at = now + (s.timeout() / 2).max(Duration::from_millis(1));
                    sub = Some(Goodbye(s));
                    (wakeups, kept, told_down) = (0, 0, false);
                    let _ = tx.send(Msg::Up(i));
                }
                Err(e) => {
                    next_try = now + plan.retry_every;
                    if !std::mem::replace(&mut told_down, true) {
                        let _ = tx.send(Msg::Down { i, off: is_off(&*e), why: Why::Said(e.to_string()) });
                    }
                }
            }
            continue;
        }
        let Some(s) = sub.as_mut().map(|g| &mut g.0) else { continue };
        // wait for a notice; whatever else is waiting is taken at once
        let mut bodies = Vec::new();
        let mut dead = false;
        match s.bodies().recv_timeout(plan.tick) {
            Ok(b) => bodies.push(b),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => dead = true,
        }
        // the wake-ups first: a wake-up counted here has its text in the queue already
        loop {
            match s.changes().try_recv() {
                Ok(()) => wakeups += 1,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    dead = true;
                    break;
                }
            }
        }
        while let Ok(b) = s.bodies().try_recv() {
            bodies.push(b);
        }
        kept += bodies.len();
        for b in bodies {
            let _ = tx.send(Msg::Body(i, b));
        }
        if wakeups > kept {
            let _ = tx.send(Msg::Missed { i, count: wakeups - kept, refused: s.refused() });
            kept = wakeups;
        }
        let mut lost = dead.then_some(Why::Dropped);
        // a failed status question is a hint that the speaker went away: renew now instead of at the usual time
        if lost.is_none() && (poke.swap(false, Ordering::SeqCst) || Instant::now() >= renew_at) {
            match s.renew() {
                Ok(()) => renew_at = Instant::now() + (s.timeout() / 2).max(Duration::from_millis(1)),
                Err(e) => lost = Some(Why::Said(e.to_string())),
            }
        }
        if let Some(why) = lost {
            // dropping it says goodbye; the next round asks again at once
            sub = None;
            next_try = Instant::now();
            told_down = true;
            let _ = tx.send(Msg::Down { i, why, off: false });
        }
    }
}

/// Every value a speaker gave for one name: the one now, and each so far with the entry that holds it in full.
type Values = (String, Vec<(String, usize)>);

/// What the watch knows about one speaker.
struct State {
    label: String,
    key: String,
    up: bool,
    ever_up: bool,
    /// It has answered the first request, well or not.
    answered: bool,
    off: bool,
    why: Option<String>,
    heard: bool,
    notices: usize,
    values: usize,
    missed: usize,
    names: BTreeSet<String>,
    told_unreadable: BTreeSet<String>,
    /// For each (kind, name): the value now, and every value so far with the entry that holds it in full.
    seen: HashMap<(&'static str, String), Values>,
    status_failed: bool,
    next_status: Instant,
}

struct Run<'a, 'b> {
    units: &'a [Unit<'a>],
    states: Vec<State>,
    file: Box<dyn WatchFile>,
    entries: usize,
    t0: Instant,
    started_unix: u64,
    plan: Plan,
    stop: &'a AtomicBool,
    pokes: &'a [AtomicBool],
    said: &'b mut dyn FnMut(Duration, Happened),
    ready: bool,
    answered_at: Option<Instant>,
    first_refused: Option<(String, Refused)>,
}

/// How a value compares with what came before.
enum Kept {
    Same,
    Seen(How),
}

impl<'a, 'b> Run<'a, 'b> {
    fn new(units: &'a [Unit<'a>], file: Box<dyn WatchFile>, started_unix: u64, plan: Plan, stop: &'a AtomicBool, pokes: &'a [AtomicBool], said: &'b mut dyn FnMut(Duration, Happened)) -> Self {
        let now = Instant::now();
        let states = units
            .iter()
            .map(|u| State {
                label: u.role.name(),
                key: u.role.key(),
                up: false,
                ever_up: false,
                answered: false,
                off: false,
                why: None,
                heard: false,
                notices: 0,
                values: 0,
                missed: 0,
                names: BTreeSet::new(),
                told_unreadable: BTreeSet::new(),
                seen: HashMap::new(),
                status_failed: false,
                next_status: now,
            })
            .collect();
        Run { units, states, file, entries: 0, t0: now, started_unix, plan, stop, pokes, said, ready: false, answered_at: None, first_refused: None }
    }

    fn report(&self) -> (Duration, Vec<UnitReport>) {
        (self.t0.elapsed(), self.states.iter().map(|s| UnitReport { speaker: s.label.clone(), notices: s.notices, values: s.values, missed: s.missed, heard: s.heard }).collect())
    }

    fn say(&mut self, what: Happened) {
        let t = self.t0.elapsed();
        (self.said)(t, what);
    }

    fn drive(&mut self, rx: &Receiver<Msg>) -> R<Ended> {
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return Ok(Ended::Stopped);
            }
            if self.plan.limit.is_some_and(|l| self.t0.elapsed() >= l) {
                return Ok(Ended::TimeUp);
            }
            match rx.recv_timeout(self.plan.tick) {
                Ok(m) => self.handle(m)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(Ended::Stopped),
            }
            if self.ready {
                self.poll_due()?;
            } else {
                self.check_ready()?;
            }
        }
    }

    fn handle(&mut self, m: Msg) -> R<()> {
        match m {
            Msg::Up(i) => {
                let again = self.states[i].ever_up;
                let st = &mut self.states[i];
                (st.up, st.ever_up, st.answered, st.why) = (true, true, true, None);
                if st.answered && self.states.iter().all(|s| s.answered) && self.answered_at.is_none() {
                    self.answered_at = Some(Instant::now());
                }
                let speaker = self.states[i].label.clone();
                self.say(Happened::Listening { speaker, again });
            }
            Msg::Down { i, why, off } => {
                let was_up = self.states[i].up;
                let why = match why {
                    Why::Dropped => msg!("tuning-watch-why-dropped"),
                    Why::Said(w) => w,
                };
                let st = &mut self.states[i];
                (st.up, st.answered, st.off, st.why) = (false, true, off, Some(why.clone()));
                let speaker = st.label.clone();
                if self.states.iter().all(|s| s.answered) && self.answered_at.is_none() {
                    self.answered_at = Some(Instant::now());
                }
                self.say(if was_up { Happened::Lost { speaker, why } } else { Happened::CantListen { speaker, why } });
            }
            Msg::Body(i, text) => self.heard(i, &text)?,
            Msg::Missed { i, count, refused } => {
                self.states[i].missed += count;
                let speaker = self.states[i].label.clone();
                match refused {
                    Some(what) => {
                        self.first_refused.get_or_insert((speaker.clone(), what));
                        self.say(Happened::Refused { speaker, what });
                    }
                    None => self.say(Happened::Missed { speaker, count }),
                }
            }
        }
        Ok(())
    }

    /// Write one entry to the file.
    fn write(&mut self, i: usize, kind: &str, lines: &[(&str, &str)]) -> R<usize> {
        self.entries += 1;
        let at = self.started_unix + self.t0.elapsed().as_secs();
        let text = watch_entry(self.entries, at, &self.states[i].key, kind, lines);
        self.file.append(&text)?;
        Ok(self.entries)
    }

    /// Keep a value if it is not the one the speaker last gave for it. A value that was there before is not written
    /// again: the entry says which one holds it.
    fn keep(&mut self, i: usize, kind: &'static str, f: &Field) -> R<Kept> {
        let key = (kind, f.name.clone());
        let known = self.states[i].seen.get(&key).map(|(now, all)| (now.clone(), all.iter().find(|(r, _)| *r == f.raw).map(|(_, n)| *n)));
        let how = match &known {
            Some((now, _)) if *now == f.raw => return Ok(Kept::Same),
            Some((_, Some(_))) => How::Again,
            Some((_, None)) => How::Changed,
            None => How::New,
        };
        let entry = match known {
            Some((_, Some(earlier))) => {
                self.write(i, kind, &[("name", &f.name), ("again", &earlier.to_string())])?;
                earlier
            }
            _ => self.write(i, kind, &[("name", &f.name), ("value", &f.value), ("raw", &f.raw)])?,
        };
        let st = &mut self.states[i];
        let slot = st.seen.entry(key).or_insert_with(|| (String::new(), Vec::new()));
        slot.0 = f.raw.clone();
        if !slot.1.iter().any(|(r, _)| *r == f.raw) {
            slot.1.push((f.raw.clone(), entry));
        }
        // the flags that say whether Trueplay is on are not a tuning: only a change in them is news
        if how != How::New || !matches!(f.name.as_str(), "RoomCalibrationEnabled" | "RoomCalibrationAvailable") {
            st.values += 1;
        }
        Ok(Kept::Seen(how))
    }

    /// A notice came: keep its tuning values, the names of what else it held, and ask for the status when a value changed.
    fn heard(&mut self, i: usize, text: &str) -> R<()> {
        let h = hear(text);
        let speaker = self.states[i].label.clone();
        let first = !self.states[i].heard;
        self.states[i].notices += 1;
        let new: Vec<String> = h.names.iter().filter(|n| self.states[i].names.insert((*n).clone())).cloned().collect();
        if first || !new.is_empty() {
            self.write(i, "names", &[("first", if first { "yes" } else { "no" }), ("names", &new.join(", "))])?;
            if !first && !new.is_empty() {
                self.say(Happened::NewNames { speaker: speaker.clone(), names: new });
            }
        }
        let unreadable: Vec<String> = h.unreadable.iter().filter(|n| self.states[i].told_unreadable.insert((*n).clone())).cloned().collect();
        if !unreadable.is_empty() {
            self.write(i, "unreadable", &[("names", &unreadable.join(", "))])?;
            self.say(Happened::Unreadable { speaker: speaker.clone(), names: unreadable });
        }
        let mut changed = false;
        for f in &h.fields {
            if let Kept::Seen(how) = self.keep(i, "event", f)? {
                changed = true;
                self.say(Happened::Value { speaker: speaker.clone(), name: f.name.clone(), length: f.value.chars().count(), how });
            }
        }
        self.states[i].heard = true;
        if (first || changed) && self.states[i].up {
            self.status(i)?;
        }
        Ok(())
    }

    /// Ask a speaker for its tuning status and keep what is new in it. A speaker that does not answer is a hint that it
    /// went away: its listener renews at once.
    fn status(&mut self, i: usize) -> R<()> {
        self.states[i].next_status = Instant::now() + self.plan.status_every;
        let speaker = self.states[i].label.clone();
        match self.units[i].speaker.calibration_status() {
            Ok(fields) => {
                self.states[i].status_failed = false;
                let mut names = Vec::new();
                for f in &fields {
                    if let Kept::Seen(_) = self.keep(i, "status", f)? {
                        names.push(f.name.clone());
                    }
                }
                if !names.is_empty() {
                    self.say(Happened::Status { speaker, names });
                }
            }
            Err(e) => {
                self.pokes[i].store(true, Ordering::SeqCst);
                if !std::mem::replace(&mut self.states[i].status_failed, true) {
                    self.say(Happened::StatusFailed { speaker, why: e.to_string() });
                }
            }
        }
        Ok(())
    }

    fn poll_due(&mut self) -> R<()> {
        for i in 0..self.states.len() {
            if self.states[i].up && self.states[i].heard && Instant::now() >= self.states[i].next_status {
                self.status(i)?;
            }
        }
        Ok(())
    }

    /// Before the person is told to start: every speaker has answered, and a first notice came. With no speaker
    /// listening, or none that sends a notice, it ends now with the advice, not after a Trueplay run that nobody sees.
    fn check_ready(&mut self) -> R<()> {
        let now = Instant::now();
        let all_answered = self.states.iter().all(|s| s.answered);
        let listening: Vec<&State> = self.states.iter().filter(|s| s.up).collect();
        let settled = all_answered && (!listening.is_empty() && listening.iter().all(|s| s.heard) || self.answered_at.is_some_and(|t| now >= t + self.plan.first_notice));
        if !settled && now < self.t0 + self.plan.subscribe_wait + self.plan.first_notice {
            return Ok(());
        }
        if listening.is_empty() {
            // the main speaker has its UPnP switch off: the usual advice for that, and no more
            if self.states.first().is_some_and(|s| s.off) {
                return Err(Box::new(UpnpOff));
            }
            let problems = self.states.iter().map(|s| msg!("tuning-watch-problem", speaker = s.label.as_str(), why = s.why.clone().unwrap_or_else(|| msg!("events-slow")))).collect::<Vec<_>>().join(" ");
            return Err(msg!("tuning-watch-nobody", problems = problems, allow = allow()).into());
        }
        if !self.states.iter().any(|s| s.heard) {
            return Err(match &self.first_refused {
                Some((_, Refused::TooBig(n))) => msg!("tuning-notice-too-big", size = size_text(*n), max = size_text(MAX_NOTICE), report = report()),
                Some((_, Refused::NotText)) => msg!("tuning-notice-not-text", report = report()),
                None => msg!("tuning-watch-no-notice", seconds = (self.plan.first_notice.as_secs().max(1) as i64), allow = allow()),
            }
            .into());
        }
        let silent: Vec<String> = self.states.iter().filter(|s| s.up && !s.heard).map(|s| s.label.clone()).collect();
        self.ready = true;
        for speaker in silent {
            self.say(Happened::Silent { speaker });
        }
        self.say(Happened::Ready { limit: self.plan.limit });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{field, FakeEvents, MemStore};
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};

    /// MADE UP: a RenderingControl notice shaped like the speaker's, with invented values. The other parts carry a
    /// made-up account token that must never be seen anywhere.
    const TOKEN: &str = "MADE-UP-TOKEN-8f3a9c";

    fn notice(fields: &str) -> String {
        let doc = format!("<Event><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/><AccountToken val=\"{TOKEN}\"/><Household>{TOKEN}</Household>{fields}</InstanceID></Event>");
        format!("<e:propertyset><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", doc.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))
    }

    fn tuning(id: &str, coefficients: &str) -> String {
        format!("<RoomCalibrationID val=\"{id}\"/><RoomCalibrationCoefficients val=\"{coefficients}\"/><RoomCalibrationCalibrationMode val=\"MADE_UP\"/>")
    }

    fn plan(limit: Option<Duration>) -> Plan {
        Plan { tick: Duration::from_millis(10), subscribe_wait: Duration::from_secs(2), first_notice: Duration::from_millis(300), status_every: Duration::from_secs(600), retry_every: Duration::from_millis(40), limit }
    }

    /// A speaker whose answer to the tuning status question a test can change, and that counts the questions.
    struct Scripted {
        status: Mutex<Result<Vec<Field>, String>>,
        asked: AtomicUsize,
    }

    impl Scripted {
        fn new() -> Self {
            Scripted { status: Mutex::new(Ok(vec![field("RoomCalibrationEnabled", "1"), field("RoomCalibrationAvailable", "1")])), asked: AtomicUsize::new(0) }
        }
        fn answers(&self, a: Result<Vec<Field>, String>) {
            *self.status.lock().unwrap() = a;
        }
        fn asked(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }
    }

    impl RoomTuning for Scripted {
        fn player(&self) -> &crate::domain::Player {
            unreachable!("a watch never asks who the speaker is")
        }
        fn about(&self) -> R<crate::app::ports::About> {
            unreachable!("a watch never asks about the model")
        }
        fn calibration_status(&self) -> R<Vec<Field>> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            self.status.lock().unwrap().clone().map_err(Into::into)
        }
    }

    /// A room: a bar and a sub, each with its own fake events and status answers.
    struct Room {
        bar: FakeEvents,
        sub: FakeEvents,
        bar_says: Scripted,
        sub_says: Scripted,
    }

    fn room() -> Room {
        Room { bar: FakeEvents::new(Duration::from_millis(600)), sub: FakeEvents::new(Duration::from_millis(600)), bar_says: Scripted::new(), sub_says: Scripted::new() }
    }

    impl Room {
        fn units(&self) -> Vec<Unit<'_>> {
            vec![Unit { role: Role::Main, events: &self.bar, speaker: &self.bar_says }, Unit { role: Role::Sub, events: &self.sub, speaker: &self.sub_says }]
        }
    }

    /// Run a watch on its own thread and let \`script\` act as the speakers and the person; \`script\` ends the run by
    /// setting the flag it is given (or the time limit does).
    fn run(units: &[Unit], store: &MemStore, plan: Plan, script: impl FnOnce(&AtomicBool, &Arc<Mutex<Vec<Happened>>>)) -> (R<Watched>, Vec<Happened>) {
        let stop = AtomicBool::new(false);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let result = std::thread::scope(|s| {
            let (sink, stop_ref) = (heard.clone(), &stop);
            let handle = s.spawn(move || watch(units, store, 1_000_000_000, "Living Room", plan, stop_ref, &mut |_, h| sink.lock().unwrap().push(h)));
            // a script that fails its checks must still end the watch, or the test would never finish
            let _end = StopOnDrop(&stop);
            script(&stop, &heard);
            drop(_end);
            handle.join().unwrap()
        });
        let said = heard.lock().unwrap().clone();
        (result, said)
    }

    fn until(what: &str, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !ok() {
            assert!(Instant::now() < end, "gave up waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn ready(said: &Arc<Mutex<Vec<Happened>>>) -> bool {
        said.lock().unwrap().iter().any(|h| matches!(h, Happened::Ready { .. }))
    }

    fn lines(file: &str, key: &str) -> Vec<String> {
        file.lines().filter_map(|l| l.strip_prefix(&format!("{key}=")).map(str::to_string)).collect()
    }

    #[test]
    fn what_each_speaker_announces_is_kept_with_its_role_in_order_and_the_person_is_told_when_to_start() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("BAR-1", "0.1,0.2")));
        r.sub.first_notice(&notice(&tuning("SUB-1", "0.3")));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| until("ready", || ready(said)));
        let watched = result.unwrap();
        assert_eq!(watched.ended, Ended::Stopped);
        assert!(watched.tuning_came_in());
        assert_eq!(watched.units.iter().map(|u| (u.speaker.as_str(), u.notices, u.values)).collect::<Vec<_>>(), [("Main speaker", 1, 3), ("Sub", 1, 3)]);
        let file = &store.watch_files()[0];
        assert_eq!(lines(file, "speakers"), ["main, sub"]);
        assert_eq!(lines(file, "raw").len(), 6 + 4, "three tuning values from each, and the two flags the status question gave each: {file}");
        assert!(file.contains("speaker=main\nkind=event\nname=RoomCalibrationID\nvalue=BAR-1\nraw=BAR-1\n"), "{file}");
        assert!(file.contains("speaker=sub\nkind=event\nname=RoomCalibrationCoefficients\nvalue=0.3\nraw=0.3\n"), "{file}");
        assert!(file.contains("kind=status\nname=RoomCalibrationEnabled\nvalue=1\n"), "the status answer is kept too: {file}");
        // the first notice of a speaker is the baseline: its names are written, and not told as new
        assert!(file.contains("kind=names\nfirst=yes\nnames=Event, InstanceID, Volume, AccountToken, Household, RoomCalibrationID"), "{file}");
        let said_text: Vec<String> = said.iter().map(Happened::text).collect();
        assert!(said_text.iter().any(|t| t == "Main speaker: RoomCalibrationID came in (5 characters)."), "{said_text:?}");
        assert!(said_text.iter().any(|t| t == "Sub: RoomCalibrationCoefficients came in (3 characters)."), "{said_text:?}");
        let ready_at = said_text.iter().position(|t| t.starts_with("Now run Trueplay in the Sonos app")).expect("told to start");
        assert!(said_text[ready_at..].iter().all(|t| !t.contains("came in")), "everything from the first notices comes before: {said_text:?}");
    }

    #[test]
    fn a_value_is_written_once_a_change_is_written_and_a_return_to_an_earlier_one_points_back_to_it() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            r.bar.notify_with(&notice(&tuning("A", "0.1")));
            r.bar.notify_with(&notice(&tuning("B", "0.1")));
            r.bar.notify_with(&notice(&tuning("A", "0.1")));
            until("the last notice", || said.lock().unwrap().iter().filter(|h| matches!(h, Happened::Value { how: How::Again, .. })).count() == 1);
        });
        let watched = result.unwrap();
        let file = &store.watch_files()[0];
        let ids: Vec<&str> = file.split("\nentry=").filter(|e| e.contains("name=RoomCalibrationID\n")).collect();
        assert_eq!(ids.len(), 3, "first A, then B, then A again: {file}");
        assert!(ids[0].contains("value=A\nraw=A\n") && ids[1].contains("value=B\nraw=B\n"), "{file}");
        assert!(ids[2].contains("again=") && !ids[2].contains("value=") && !ids[2].contains("raw="), "a value seen before is not written twice: {file}");
        let first_entry: String = ids[0].lines().next().unwrap().to_string();
        assert!(ids[2].contains(&format!("again={first_entry}\n")), "it names the entry that holds it: {file}");
        assert_eq!(watched.units[0].notices, 4);
        let hows: Vec<How> = said.iter().filter_map(|h| if let Happened::Value { name, how, .. } = h { (name == "RoomCalibrationID").then_some(*how) } else { None }).collect();
        assert_eq!(hows, [How::New, How::Changed, How::Again]);
    }

    #[test]
    fn a_value_exactly_as_sent_is_kept_even_with_escapes_and_a_new_line() {
        let r = room();
        let raw = crate::domain::tuning::escape_xml("a <b> \"c\"\nd").replace('\n', "&#10;");
        r.bar.first_notice(&notice(&format!("<RoomCalibrationCoefficients val=\"{raw}\"/>")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, _) = run(&r.units(), &store, plan(None), |_, said| until("ready", || ready(said)));
        result.unwrap();
        let file = &store.watch_files()[0];
        assert!(file.contains(&format!("raw={raw}\n")), "{file}");
        assert!(file.contains("value=a <b> \"c\"\\nd\n"), "the value read by a person has its new line written as \\n: {file}");
    }

    #[test]
    fn nothing_the_notices_say_besides_the_tuning_is_kept_shown_or_in_an_error() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            r.bar.notify_with(&notice("<SomethingNew val=\"x\"/>"));
            until("the new name", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::NewNames { .. })));
        });
        let watched = result.unwrap();
        let everything = format!("{}\n{:?}\n{}", store.watch_files().join("\n"), watched.units, said.iter().map(Happened::text).collect::<Vec<_>>().join("\n"));
        assert!(!everything.contains(TOKEN), "{everything}");
        assert!(!everything.contains("MADE-UP-TOKEN") && !everything.contains("33"), "no value of any other part: {everything}");
        assert!(everything.contains("AccountToken") && everything.contains("Household"), "but their names are: {everything}");
        // a run that fails shows nothing of the notice either
        let (r2, store2) = (room(), MemStore::default());
        r2.bar.first_notice(&notice(&tuning("A", "0.1")));
        store2.watch_fails_after(1);
        let (result, said) = run(&r2.units(), &store2, plan(None), |_, _| std::thread::sleep(Duration::from_millis(500)));
        let err = result.err().expect("the disk was full").to_string();
        assert!(!err.contains(TOKEN) && err.contains("the disk is full"), "{err}");
        assert!(!said.iter().map(Happened::text).collect::<String>().contains(TOKEN));
        assert!(!store2.watch_files().join("").contains(TOKEN));
    }

    #[test]
    fn a_name_that_first_shows_up_during_tuning_is_told_and_kept() {
        let r = room();
        r.bar.first_notice(&notice(""));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            r.sub.notify_with(&notice("<TuningProgress val=\"1\"/><Volume channel=\"Master\" val=\"5\"/>"));
            until("the new name", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::NewNames { .. })));
        });
        result.unwrap();
        let new: Vec<String> = said.iter().filter(|h| matches!(h, Happened::NewNames { .. })).map(Happened::text).collect();
        assert_eq!(new, ["Sub: new parts in its notices: TuningProgress."]);
        assert!(store.watch_files()[0].contains("speaker=sub\nkind=names\nfirst=no\nnames=TuningProgress\n"));
    }

    #[test]
    fn a_speaker_that_refuses_is_named_once_and_the_rest_carries_on_until_it_comes_round() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(&tuning("S", "0.2")));
        r.sub.refuse_subscribes(3);
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            until("the sub", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Listening { speaker, .. } if speaker == "Sub")));
            until("its tuning", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Value { speaker, .. } if speaker == "Sub")));
        });
        result.unwrap();
        let cant: Vec<String> = said.iter().filter(|h| matches!(h, Happened::CantListen { .. })).map(Happened::text).collect();
        assert_eq!(cant, ["Sub: can't listen (the speaker said no). The others carry on."], "named once, not at every try");
        assert_eq!(r.sub.subscribes().len(), 4, "it was asked again until it said yes");
        assert!(said.iter().any(|h| matches!(h, Happened::Value { speaker, name, .. } if speaker == "Main speaker" && name == "RoomCalibrationID")));
    }

    #[test]
    fn when_no_speaker_can_be_listened_to_each_is_named_with_the_advice_and_nothing_is_left_subscribed() {
        let r = room();
        r.bar.refuse_subscribes(100);
        r.sub.refuse_subscribes(100);
        let store = MemStore::default();
        let (result, _) = run(&r.units(), &store, plan(None), |_, _| std::thread::sleep(Duration::from_millis(500)));
        let err = result.err().expect("nobody to listen to").to_string();
        assert!(err.contains("Main speaker: the speaker said no.") && err.contains("Sub: the speaker said no.") && err.contains("Allow incoming connections") || err.contains("firewall"), "{err}");
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (0, 0), "nothing was subscribed, so nothing to end");
        // the main speaker has its UPnP switch off: the usual advice
        let r = room();
        r.bar.upnp_off();
        r.sub.upnp_off();
        let (result, _) = run(&r.units(), &MemStore::default(), plan(None), |_, _| std::thread::sleep(Duration::from_millis(500)));
        assert!(is_off(&*result.err().unwrap()));
    }

    #[test]
    fn with_no_first_notice_the_advice_comes_at_once_and_not_after_a_whole_trueplay_run() {
        let r = room();
        let (stop, mut said) = (AtomicBool::new(false), Vec::new());
        let t = Instant::now();
        let err = watch(&r.units(), &MemStore::default(), 1, "Den", plan(Some(Duration::from_secs(3))), &stop, &mut |_, h| said.push(h)).err().expect("no notice").to_string();
        assert!(err.contains("No speaker sent a notice within 1 second") && err.contains("Allow incoming connections"), "{err}");
        assert!(t.elapsed() < Duration::from_secs(2), "it did not wait for the person to stop it: {:?}", t.elapsed());
        assert!(!said.iter().any(|h| matches!(h, Happened::Ready { .. })), "and never said it was ready");
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 1));
    }

    #[test]
    fn a_notice_too_big_to_keep_is_named_with_its_size_and_the_limit() {
        let r = room();
        r.bar.refused(Refused::TooBig(2_000_000));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, _| {
            until("a subscription", || !r.bar.subscribes().is_empty());
            r.bar.notify();
            std::thread::sleep(Duration::from_millis(600));
        });
        let err = result.err().expect("nothing could be kept").to_string();
        assert!(err.contains("a notice of 1954 KB, more than the 1024 KB we accept") && !err.contains("firewall"), "{err}");
        assert!(said.iter().any(|h| h.text() == "Main speaker: a notice of 1954 KB was turned away, more than the 1024 KB we accept. Nothing in it was kept. Please report this at https://github.com/nijkampr/sonostune/issues/51"), "{:?}", said.iter().map(Happened::text).collect::<Vec<_>>());
    }

    #[test]
    fn a_notice_that_came_without_text_later_on_is_counted_and_told() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            r.bar.notify();
            until("the word", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Missed { .. })));
            r.bar.refused(Refused::NotText);
            r.bar.notify();
            until("the reason", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Refused { what: Refused::NotText, .. })));
        });
        let watched = result.unwrap();
        assert_eq!(watched.units[0].missed, 2);
        assert!(said.contains(&Happened::Missed { speaker: "Main speaker".into(), count: 1 }));
        assert!(said.iter().any(|h| h.text().contains("isn't text we can read")));
    }

    #[test]
    fn a_speaker_that_drops_out_is_subscribed_to_again_and_what_it_says_next_is_kept() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            // the sub's listener dies: no more notices, ever
            r.sub.hang_up();
            until("a second subscription", || r.sub.subscribes().len() == 2);
            r.sub.notify_with(&notice(&tuning("NEW", "0.9")));
            until("its new tuning", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Value { speaker, name, .. } if speaker == "Sub" && name == "RoomCalibrationID")));
        });
        result.unwrap();
        let texts: Vec<String> = said.iter().map(Happened::text).collect();
        assert!(texts.contains(&"Sub: lost the connection (it stopped sending notices). Trying again.".to_string()), "{texts:?}");
        assert!(texts.contains(&"Sub: listening again.".to_string()), "{texts:?}");
        assert!(store.watch_files()[0].contains("speaker=sub\nkind=event\nname=RoomCalibrationID\nvalue=NEW\n"));
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 2), "the dead subscription was ended too");
    }

    #[test]
    fn subscriptions_are_renewed_for_as_long_as_it_runs_and_a_renewal_that_fails_means_subscribing_again() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| {
            until("ready", || ready(said));
            // a subscription lasts 600 ms and is renewed at half of that
            until("three renewals", || r.bar.renews() >= 3);
            r.sub.refuse_renewals(true);
            until("a new subscription for the sub", || r.sub.subscribes().len() >= 2);
        });
        result.unwrap();
        assert_eq!(r.bar.subscribes().len(), 1, "no need to subscribe again while renewals work");
        assert!(said.iter().any(|h| matches!(h, Happened::Lost { speaker, .. } if speaker == "Sub")));
        assert!(said.iter().any(|h| matches!(h, Happened::Listening { speaker, again: true } if speaker == "Sub")));
    }

    #[test]
    fn the_tuning_status_is_asked_at_the_first_notice_after_a_change_and_every_so_often_and_its_values_are_kept() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let mut p = plan(None);
        p.status_every = Duration::from_millis(100);
        let store = MemStore::default();
        let (result, _) = run(&r.units(), &store, p, |_, said| {
            until("ready", || ready(said));
            until("a few questions", || r.bar_says.asked() >= 3);
            r.bar_says.answers(Ok(vec![field("RoomCalibrationEnabled", "1"), field("RoomCalibrationAvailable", "1"), field("RoomCalibrationID", "FROM-STATUS")]));
            until("the new answer", || said.lock().unwrap().iter().any(|h| matches!(h, Happened::Status { names, .. } if names == &["RoomCalibrationID"])));
            let before = r.bar_says.asked();
            r.bar.notify_with(&notice(&tuning("B", "0.1")));
            until("a question after the change", || r.bar_says.asked() > before + 1 || r.bar_says.asked() > before);
        });
        result.unwrap();
        let file = &store.watch_files()[0];
        assert_eq!(file.matches("speaker=main\nkind=status\nname=RoomCalibrationEnabled\n").count(), 1, "an answer that did not change is not written again: {file}");
        assert!(file.contains("kind=status\nname=RoomCalibrationID\nvalue=FROM-STATUS\n"), "{file}");
    }

    #[test]
    fn a_status_question_that_fails_is_told_once_and_prompts_a_renewal() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        r.bar_says.answers(Err("no answer".into()));
        let mut p = plan(None);
        p.status_every = Duration::from_millis(60);
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, p, |_, said| {
            until("ready", || ready(said));
            until("more questions", || r.bar_says.asked() >= 4);
            std::thread::sleep(Duration::from_millis(50));
        });
        result.unwrap();
        let failed: Vec<String> = said.iter().filter(|h| matches!(h, Happened::StatusFailed { .. })).map(Happened::text).collect();
        assert_eq!(failed, ["Main speaker: couldn't ask for its tuning status (no answer). We keep listening."]);
        assert!(r.bar.renews() >= 2, "each failure asks the speaker to keep us at once: {}", r.bar.renews());
    }

    #[test]
    fn a_speaker_that_sends_nothing_is_named_and_the_others_go_on() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        let store = MemStore::default();
        let (result, said) = run(&r.units(), &store, plan(None), |_, said| until("ready", || ready(said)));
        let watched = result.unwrap();
        let texts: Vec<String> = said.iter().map(Happened::text).collect();
        assert!(texts.contains(&"Sub: no notice yet. We keep listening.".to_string()), "{texts:?}");
        assert!(!watched.units[1].heard && watched.units[0].heard);
    }

    #[test]
    fn every_way_out_says_goodbye_to_every_speaker() {
        // the person stops it
        let r = room();
        r.bar.first_notice(&notice(""));
        r.sub.first_notice(&notice(""));
        let (result, _) = run(&r.units(), &MemStore::default(), plan(None), |_, said| until("ready", || ready(said)));
        assert_eq!(result.unwrap().ended, Ended::Stopped);
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 1), "stopped");
        // the time is up
        let r = room();
        r.bar.first_notice(&notice(""));
        r.sub.first_notice(&notice(""));
        let stop = AtomicBool::new(false);
        let watched = watch(&r.units(), &MemStore::default(), 1, "Den", plan(Some(Duration::from_millis(400))), &stop, &mut |_, _| {}).unwrap();
        assert_eq!(watched.ended, Ended::TimeUp);
        assert!(watched.elapsed >= Duration::from_millis(400));
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 1), "time up");
        // the file can't be written
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        store.watch_fails_after(2);
        let (result, _) = run(&r.units(), &store, plan(None), |_, _| std::thread::sleep(Duration::from_millis(700)));
        assert!(result.is_err());
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 1), "error");
        // the file can't even be started
        struct NoFile;
        impl TuningLog for NoFile {
            fn begin_watch(&self, _: u64, _: &str) -> R<Box<dyn WatchFile>> {
                Err("no folder".into())
            }
        }
        let r = room();
        let stop = AtomicBool::new(false);
        assert!(watch(&r.units(), &NoFile, 1, "Den", plan(None), &stop, &mut |_, _| {}).is_err());
        assert_eq!((r.bar.subscribes().len(), r.sub.subscribes().len()), (0, 0), "no speaker was asked for anything when the file could not be made");
        // a panic while telling the person something
        let r = room();
        r.bar.first_notice(&notice(""));
        r.sub.first_notice(&notice(""));
        let store = MemStore::default();
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let stop = AtomicBool::new(false);
            let _ = watch(&r.units(), &store, 1, "Den", plan(None), &stop, &mut |_, h| {
                if matches!(h, Happened::Ready { .. }) {
                    panic!("the screen exploded");
                }
            });
        }));
        assert!(crashed.is_err());
        assert_eq!((r.bar.shutdowns(), r.sub.shutdowns()), (1, 1), "panic");
    }

    #[test]
    fn it_only_asks_for_sound_notices_and_never_for_anything_else() {
        let r = room();
        r.bar.first_notice(&notice(&tuning("A", "0.1")));
        r.sub.first_notice(&notice(""));
        let (result, _) = run(&r.units(), &MemStore::default(), plan(None), |_, said| until("ready", || ready(said)));
        result.unwrap();
        assert_eq!(r.bar.subscribes(), vec![vec![EventService::Rendering]]);
        assert_eq!(r.sub.subscribes(), vec![vec![EventService::Rendering]]);
    }

    #[test]
    fn the_time_for_a_person_reads_hours_minutes_seconds() {
        assert_eq!(hms(Duration::from_secs(0)), "0:00:00");
        assert_eq!(hms(Duration::from_secs(725)), "0:12:05");
        assert_eq!(hms(Duration::from_secs(3 * 3600 + 61)), "3:01:01");
    }
}
