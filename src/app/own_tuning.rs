//! Our own room tuning: send it to the speakers of a room, remove it again, and remember what was sent.
//!
//! The order of a send, each step in its own place so it is tested on its own:
//! 1. `prepare` only reads. It reads the record and the room's speakers, asks each speaker for its channels and refuses when
//!    anything is missing or does not match. Nothing is written anywhere.
//! 2. `Prepared::go` writes the record (a send is now pending), switches Trueplay off, gives each speaker its tuning, switches
//!    Trueplay on and waits until every speaker says it is on.
//! 3. Any way out that is not a finish (a failed call, a stop, a panic) puts the speakers right: when the tuning that was on before
//!    is one we sent, it is sent again; otherwise it is removed from every speaker of the set. Removing changes the distance of
//!    the rear speakers, so they are read before and put back after. Whatever the outcome, it is said plainly, also when the
//!    clean-up itself fails.
//! 4. The record says what was found at the end. A record that still says "pending" is a crash: it never claims more than that.
//!
//! A stop (Ctrl-C) is only looked at while sending. The clean-up never stops halfway.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::ports::{Layout, OwnTunings, Rears, TuningLine, Unfit, Unit};
use crate::domain::nerds::Tuned;
use crate::domain::own_tuning::{biquads, calibration_id, Tuning};
use crate::domain::own_tuning_record::{Doing, On, Pending, Record};
use crate::domain::setting::Distance;
use crate::domain::tuning::Role;
use crate::domain::tuning_wire::{apply_message, rate_fits};
use crate::domain::{Player, Setting};
use crate::i18n::{list_and, msg};
use crate::R;

type E = Box<dyn std::error::Error + Send + Sync>;

/// How long to wait for the speakers to say they are on, and how often to try a removal.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// How many times the status is asked while waiting, with `pause` between.
    pub tries: usize,
    pub pause: Duration,
    /// How many times one speaker is asked to clear before it is given up.
    pub clear_tries: usize,
}

/// What the program uses.
pub const WAITS: Waits = Waits { tries: 15, pause: Duration::from_secs(1), clear_tries: 3 };

/// What a run needs from the outside.
pub struct Run<'a> {
    pub line: &'a dyn TuningLine,
    pub records: &'a dyn OwnTunings,
    /// Set by Ctrl-C (or a stop signal). Looked at between the steps of a send, never during a clean-up.
    pub stop: &'a AtomicBool,
    /// Now, in seconds since 1970.
    pub now: u64,
    /// The seconds the person's clock is ahead of UTC.
    pub offset: i64,
    pub waits: Waits,
}

impl Run<'_> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn pause(&self) {
        if !self.waits.pause.is_zero() {
            std::thread::sleep(self.waits.pause);
        }
    }

    fn local(&self) -> u64 {
        self.now.saturating_add_signed(self.offset)
    }
}

/// Where a tuning comes from.
pub enum Source {
    /// A tuning just read from a file.
    New(Tuning),
    /// One of the room's kept ones, by its number.
    Number(u32),
}

/// What a send is about to replace, for the question put to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replaces {
    /// A tuning we sent (it is kept, and can be sent again).
    Ours { number: u32, name: String },
    /// Whatever is there: a Trueplay tuning from the Sonos app, or nothing. It can't be read back.
    Other,
}

/// The tuning that was on before, ready to be sent again: its number, its ID and its messages.
type Previous = (u32, String, Vec<(Unit, Vec<u8>)>);

/// Everything a send found out before it writes anything.
pub struct Prepared {
    pub room: Player,
    pub tuning: Tuning,
    pub replaces: Replaces,
    /// The speakers that get the tuning, by role.
    pub units: Vec<Unit>,
    existing: Option<u32>,
    record: Record,
    id: String,
    plan: Vec<(Unit, Vec<u8>)>,
    /// The tuning that was on before, ready to be sent again (its number, its ID, its messages).
    previous: Option<Previous>,
    rears: Rears,
    /// Whether Trueplay was on before, and None when the speaker did not say.
    was_on: Option<bool>,
}

/// A speaker's words made safe to show: no address, no unit id.
pub fn plain(text: &str) -> String {
    let hidden = super::tuning_watch::hide_addresses(text);
    let mut out = String::new();
    let mut rest = hidden.as_str();
    while let Some(at) = rest.find("RINCON_") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 7..];
        let end = tail.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(tail.len());
        out.push_str(&msg!("tuning-watch-address-hidden"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn unit_name(unit: &Unit) -> String {
    unit.role.name()
}

fn unfit_error(why: Unfit) -> E {
    match why {
        Unfit::StereoPair => msg!("own-refuse-pair"),
        Unfit::Part => msg!("own-refuse-part"),
        Unfit::Unknown => msg!("own-refuse-unknown"),
    }
    .into()
}

/// The room's speakers, or the reason this room is not one we send to.
fn units_of(run: &Run) -> R<Vec<Unit>> {
    let Layout { units, unfit } = run.line.layout().map_err(|e| E::from(msg!("own-layout-failed", why = plain(&e.to_string()))))?;
    if let Some(why) = unfit {
        return Err(unfit_error(why));
    }
    if units.is_empty() || units[0].role != Role::Main || units.iter().any(|u| matches!(u.role, Role::Other(_) | Role::Left | Role::Right)) {
        return Err(unfit_error(Unfit::Unknown));
    }
    Ok(units)
}

/// The messages for each speaker: its own channels, filled from the tuning, with neutral filters where the tuning says nothing.
fn plan_for(tuning: &Tuning, id: &str, units: &[Unit], channels: &[Vec<u32>]) -> R<Vec<(Unit, Vec<u8>)>> {
    for wanted in tuning.channels() {
        if !channels.iter().any(|c| c.contains(&wanted)) {
            return Err(msg!("own-channel-missing", channel = crate::domain::own_tuning::channel_text(wanted)).into());
        }
    }
    let mut plan = Vec::new();
    for (unit, own) in units.iter().zip(channels) {
        let per_channel: Vec<(u32, Vec<_>)> = own.iter().map(|c| (*c, biquads(tuning.filters.get(c).map_or(&[][..], Vec::as_slice)))).collect();
        plan.push((unit.clone(), apply_message(id, &per_channel)?));
    }
    Ok(plan)
}

/// Look at everything and write nothing. A refusal here leaves the speakers and the settings folder as they were.
pub fn prepare(run: &Run, source: Source) -> R<Prepared> {
    let room = run.line.room().clone();
    let record = run.records.load_own(&room)?;
    let (tuning, existing) = match source {
        Source::New(t) => (t, None),
        Source::Number(n) => (record.get(n).ok_or_else(|| E::from(msg!("own-no-such-number", number = i64::from(n), command = "sonostune tuning list")))?.tuning.clone(), Some(n)),
    };
    tuning.check()?;
    let units = units_of(run)?;
    // every speaker says which channels it has, and the answer has to be one we can work with
    let mut channels = Vec::new();
    for unit in &units {
        let config = run.line.device_config(unit).map_err(|e| E::from(msg!("own-config-failed", speaker = unit_name(unit), why = plain(&e.to_string()))))?;
        let numbers: Vec<u32> = config.channels.iter().map(|c| c.channel).collect();
        let mut unique = numbers.clone();
        unique.sort_unstable();
        unique.dedup();
        if numbers.is_empty() || unique.len() != numbers.len() || numbers.len() > crate::domain::tuning_wire::MAX_CHANNELS || config.biquads as usize != crate::domain::own_tuning::MAX_FILTERS || config.channels.iter().any(|c| !rate_fits(c.rate)) {
            return Err(msg!("own-config-mismatch", speaker = unit_name(unit)).into());
        }
        channels.push(numbers);
    }
    let id = calibration_id(&room.uuid, run.local());
    let plan = plan_for(&tuning, &id, &units, &channels)?;
    // what is on now, as far as we know, and whether the old one can be sent again
    let (replaces, previous) = match (&record.on, record.pending) {
        (On::Ours { number, .. }, None) => match record.get(*number) {
            Some(kept) => {
                let again = calibration_id(&room.uuid, run.local() + 1);
                let messages = kept.tuning.check().ok().and_then(|_| plan_for(&kept.tuning, &again, &units, &channels).ok());
                (Replaces::Ours { number: *number, name: kept.tuning.name.clone() }, messages.map(|m| (*number, again, m)))
            }
            None => (Replaces::Other, None),
        },
        _ => (Replaces::Other, None),
    };
    let rears = run.line.rears().map_err(|e| E::from(msg!("own-rears-unreadable", why = plain(&e.to_string()))))?;
    let was_on = run.line.status(&units[0]).map(|s| s == Tuned::On);
    Ok(Prepared { room, tuning, replaces, units, existing, record, id, plan, previous, rears, was_on })
}

/// Where the speakers are left when a send did not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Left {
    /// Nothing was written to a speaker: they hold what they held.
    Unchanged,
    /// The tuning that was on before was sent again (its number).
    Previous(u32),
    /// The tuning is removed from every speaker, and they said so.
    Nothing,
    /// Not confirmed: some speaker may still hold a tuning.
    Unsure,
}

/// What became of the distance of the rear speakers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RearsBack {
    /// The room has no rear speakers, or nothing was removed.
    NotNeeded,
    /// They are as they were before.
    Unchanged,
    /// They had changed and are put back, and read again to check.
    Restored,
    /// Could not be put back or checked: the settings to set by hand.
    Lost(Vec<(Setting, Distance)>),
}

/// The result of taking the tuning off every speaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    pub cleared: usize,
    pub of: usize,
    /// Every speaker said, when asked, that it has no tuning it can use.
    pub gone: bool,
    pub rears: RearsBack,
    /// The speakers that did not confirm, by role, as a person reads them.
    pub unconfirmed: Vec<String>,
    /// The same speakers by the fixed word of their role, for `--json`.
    pub unconfirmed_roles: Vec<String>,
}

impl Removal {
    /// Removed only when every speaker confirmed the clear and the status says so. The status alone is no proof: one speaker
    /// without a tuning makes all of them say "unavailable".
    pub fn confirmed(&self) -> bool {
        self.cleared == self.of && self.gone
    }
}

fn wait_for(run: &Run, units: &[Unit], want: Tuned, stoppable: bool) -> Result<Vec<Option<Tuned>>, Vec<Option<Tuned>>> {
    let mut last: Vec<Option<Tuned>> = Vec::new();
    for turn in 0..run.waits.tries.max(1) {
        last = units.iter().map(|u| run.line.status(u)).collect();
        if last.iter().all(|s| *s == Some(want)) {
            return Ok(last);
        }
        if stoppable && run.stopped() {
            return Err(last);
        }
        if turn + 1 < run.waits.tries {
            run.pause();
        }
    }
    Err(last)
}

/// Put the distance of the rear speakers back as they were, and read them again to check.
fn put_rears_back(run: &Run, before: &Rears) -> RearsBack {
    let sides = [(Setting::LeftRearDistance, before.left), (Setting::RightRearDistance, before.right)];
    let wanted: Vec<(Setting, Distance)> = sides.iter().filter_map(|(s, d)| d.map(|d| (*s, d))).collect();
    if wanted.is_empty() {
        return RearsBack::NotNeeded;
    }
    let now_of = |r: &Rears, s: Setting| if s == Setting::LeftRearDistance { r.left } else { r.right };
    let found = run.line.rears();
    let mut wrote = false;
    for (setting, distance) in &wanted {
        // a read that failed is no reason to leave them: write, then check
        let same = found.as_ref().is_ok_and(|r| now_of(r, *setting) == Some(*distance));
        if !same {
            wrote = true;
            let _ = run.line.set_rear(*setting, *distance);
        }
    }
    let after = run.line.rears();
    let lost: Vec<(Setting, Distance)> = wanted.iter().filter(|(s, d)| !after.as_ref().is_ok_and(|r| now_of(r, *s) == Some(*d))).copied().collect();
    if !lost.is_empty() {
        RearsBack::Lost(lost)
    } else if wrote {
        RearsBack::Restored
    } else {
        RearsBack::Unchanged
    }
}

/// Switch Trueplay off and clear every speaker, each on its own so one that fails does not skip another. Then put the rear
/// speakers' distance back. Never stops because of a stop signal.
fn take_out(run: &Run, units: &[Unit], rears: &Rears) -> Removal {
    // a switch that fails changes nothing here: the result is decided by the clears and by what the speakers say after
    let _ = run.line.switch(false);
    let (mut unconfirmed, mut unconfirmed_roles) = (Vec::new(), Vec::new());
    let mut cleared = 0;
    for unit in units {
        let mut done = false;
        for turn in 0..run.waits.clear_tries.max(1) {
            if run.line.clear(unit).is_ok() {
                done = true;
                break;
            }
            if turn + 1 < run.waits.clear_tries {
                run.pause();
            }
        }
        if done {
            cleared += 1;
        } else {
            unconfirmed.push(unit_name(unit));
            unconfirmed_roles.push(unit.role.key());
        }
    }
    let gone = wait_for(run, units, Tuned::Unavailable, false).is_ok();
    let rears = put_rears_back(run, rears);
    Removal { cleared, of: units.len(), gone, rears, unconfirmed, unconfirmed_roles }
}

/// What a finished send did.
#[derive(Clone, Debug)]
pub struct Sent {
    pub number: u32,
    pub name: String,
    pub id: String,
    pub speakers: Vec<String>,
    /// The same speakers by the fixed word of their role, for `--json`.
    pub roles: Vec<String>,
    pub channels: Vec<u32>,
    pub record_saved: bool,
    pub replaced: Replaces,
}

impl Sent {
    pub fn text(&self) -> String {
        let mut s = msg!("own-sent", name = self.name.as_str(), number = i64::from(self.number), speakers = list_and(&self.speakers));
        if !self.record_saved {
            s += &format!("\n{}", msg!("own-record-not-saved"));
        }
        s
    }
}

/// What is known about the Trueplay switch when a send stopped before anything was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trueplay {
    /// As it was, or not a question (something was written, and the clean-up says where the speakers are).
    AsItWas,
    /// It was on, was switched off for the send, and could not be switched on again.
    MayBeOff,
    /// The speaker did not say whether it was on, so it was left alone.
    Unknown,
}

/// A send that did not finish: why, and where the speakers are now.
#[derive(Clone, Debug)]
pub struct SendFailed {
    pub why: String,
    pub left: Left,
    pub removal: Option<Removal>,
    pub rears: RearsBack,
    pub record_saved: bool,
    /// The number of the tuning in the record.
    pub number: u32,
    /// A send again of the tuning from before was tried and failed.
    pub resend_failed: bool,
    pub trueplay: Trueplay,
}

impl SendFailed {
    pub fn text(&self) -> String {
        let mut lines = vec![self.why.clone()];
        lines.push(match &self.left {
            Left::Unchanged => match self.trueplay {
                Trueplay::AsItWas => msg!("own-left-unchanged"),
                Trueplay::MayBeOff => msg!("own-left-unchanged-off", command = "sonostune trueplay on"),
                Trueplay::Unknown => msg!("own-left-unchanged-unknown", command = "sonostune trueplay on"),
            },
            Left::Previous(n) => msg!("own-left-previous", number = i64::from(*n)),
            Left::Nothing => msg!("own-left-nothing"),
            Left::Unsure => match self.removal.as_ref().map(|r| r.unconfirmed.clone()).filter(|u| !u.is_empty()) {
                Some(speakers) => msg!("own-left-unsure", speakers = list_and(&speakers), command = "sonostune tuning remove"),
                // every speaker took the clear, and the room did not say it has no tuning now
                None => msg!("own-left-unsure-all", command = "sonostune tuning remove"),
            },
        });
        if self.resend_failed {
            lines.push(msg!("own-resend-failed"));
        }
        lines.extend(rears_line(&self.rears));
        if !self.record_saved {
            lines.push(msg!("own-record-not-saved"));
        }
        lines.join("\n")
    }
}

impl std::fmt::Display for SendFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.text())
    }
}

impl std::error::Error for SendFailed {}

/// The sentence about the rear speakers, when there is one.
pub fn rears_line(rears: &RearsBack) -> Option<String> {
    match rears {
        RearsBack::NotNeeded | RearsBack::Unchanged => None,
        RearsBack::Restored => Some(msg!("own-rears-restored")),
        RearsBack::Lost(list) => {
            let commands: Vec<String> = list.iter().map(|(s, d)| format!("sonostune {} {}", s.name(), d.word())).collect();
            Some(msg!("own-rears-lost", commands = list_and(&commands)))
        }
    }
}

/// A send goes wrong in one of these ways, and the speakers are then put right.
fn stopped() -> String {
    msg!("own-stopped")
}

impl Prepared {
    /// Write to the speakers. Every way out that is not a finish puts them right (see the top of this file).
    pub fn go(mut self, run: &Run) -> R<Sent> {
        let number = match self.existing {
            Some(n) => n,
            None => self.record.add(self.tuning.clone(), run.now),
        };
        // the record says a send is under way before the first write, so a crash leaves a record that says so
        let before = self.record.clone();
        self.record.pending = Some(Pending { doing: Doing::Sending(number), at: run.now });
        if let Err(e) = run.records.save_own(&self.room, &self.record) {
            return Err(msg!("own-record-first", why = plain(&e.to_string())).into());
        }
        let touched = std::cell::Cell::new(false);
        let written = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.write_all(run, &touched)));
        match written {
            Ok(Ok(())) => Ok(self.finish(run, number)),
            Ok(Err(why)) => Err(Box::new(self.clean_up(run, number, why, touched.get(), before))),
            Err(panic) => {
                // a bug in the middle of a send: the speakers are still put right before it goes on
                let _ = self.clean_up(run, number, msg!("own-bug"), touched.get(), before);
                std::panic::resume_unwind(panic)
            }
        }
    }

    fn write_all(&self, run: &Run, touched: &std::cell::Cell<bool>) -> Result<(), String> {
        let check = || if run.stopped() { Err(stopped()) } else { Ok(()) };
        check()?;
        run.line.switch(false).map_err(|e| msg!("own-step-switch", why = plain(&e.to_string())))?;
        for (unit, message) in &self.plan {
            check()?;
            touched.set(true);
            run.line.apply(unit, message).map_err(|e| msg!("own-step-apply", speaker = unit_name(unit), why = plain(&e.to_string())))?;
        }
        check()?;
        run.line.switch(true).map_err(|e| msg!("own-step-switch", why = plain(&e.to_string())))?;
        let units: Vec<Unit> = self.plan.iter().map(|(u, _)| u.clone()).collect();
        match wait_for(run, &units, Tuned::On, true) {
            Ok(_) if !run.stopped() => Ok(()),
            Ok(_) => Err(stopped()),
            Err(_) if run.stopped() => Err(stopped()),
            Err(got) => {
                let off: Vec<String> = units.iter().zip(got).filter(|(_, s)| *s != Some(Tuned::On)).map(|(u, _)| unit_name(u)).collect();
                Err(msg!("own-step-not-on", speakers = list_and(&off)))
            }
        }
    }

    fn finish(mut self, run: &Run, number: u32) -> Sent {
        self.record.on = On::Ours { number, id: self.id.clone(), at: run.now };
        self.record.pending = None;
        let record_saved = run.records.save_own(&self.room, &self.record).is_ok();
        Sent {
            number,
            name: self.tuning.name.clone(),
            id: self.id.clone(),
            speakers: self.units.iter().map(unit_name).collect(),
            roles: self.units.iter().map(|u| u.role.key()).collect(),
            channels: self.tuning.channels(),
            record_saved,
            replaced: self.replaces.clone(),
        }
    }

    /// Put the speakers right after a send that did not finish, and write down what they hold.
    fn clean_up(mut self, run: &Run, number: u32, why: String, touched: bool, before: Record) -> SendFailed {
        let mut failed = SendFailed { why, left: Left::Unchanged, removal: None, rears: RearsBack::NotNeeded, record_saved: true, number, resend_failed: false, trueplay: Trueplay::AsItWas };
        // the record as it was; a new number stays in it, so the tuning can be sent again
        self.record.on = before.on.clone();
        self.record.pending = before.pending;
        if !touched {
            // nothing was given to a speaker: only Trueplay may have been switched off, and a note from an earlier crash still holds
            match self.was_on {
                Some(true) => {
                    if run.line.switch(true).is_err() {
                        failed.trueplay = Trueplay::MayBeOff;
                    }
                }
                Some(false) => {}
                None => failed.trueplay = Trueplay::Unknown,
            }
        } else {
            let mut put_back = None;
            if let Some((old, id, messages)) = self.previous.take() {
                if send_again(run, &messages) {
                    put_back = Some((old, id));
                } else {
                    failed.resend_failed = true;
                }
            }
            match put_back {
                Some((old, id)) => {
                    failed.left = Left::Previous(old);
                    self.record.on = On::Ours { number: old, id, at: run.now };
                }
                None => {
                    let removal = take_out(run, &self.units, &self.rears);
                    failed.left = if removal.confirmed() { Left::Nothing } else { Left::Unsure };
                    self.record.on = if removal.confirmed() { On::Nothing } else { On::Unknown };
                    if removal.confirmed() {
                        self.record.pending = None;
                    }
                    failed.rears = removal.rears.clone();
                    failed.removal = Some(removal);
                }
            }
        }
        failed.record_saved = run.records.save_own(&self.room, &self.record).is_ok();
        failed
    }
}

/// Send the tuning from before to every speaker again, switch Trueplay on and wait until all say so. True only when all did.
/// Never stops because of a stop signal.
fn send_again(run: &Run, messages: &[(Unit, Vec<u8>)]) -> bool {
    if run.line.switch(false).is_err() {
        return false;
    }
    for (unit, message) in messages {
        if run.line.apply(unit, message).is_err() {
            return false;
        }
    }
    let units: Vec<Unit> = messages.iter().map(|(u, _)| u.clone()).collect();
    run.line.switch(true).is_ok() && wait_for(run, &units, Tuned::On, false).is_ok()
}

/// The tunings kept, for `tuning list`.
pub struct Listed {
    pub records: Vec<Record>,
    /// A sentence for each record file that could not be read.
    pub warnings: Vec<String>,
}

/// Every room's record, or only the rooms with this name (any case). No speaker is asked.
pub fn list(records: &dyn OwnTunings, room: Option<&str>) -> R<Listed> {
    let (mut all, warnings) = records.all_own()?;
    if let Some(name) = room {
        all.retain(|r| r.room.eq_ignore_ascii_case(name.trim()));
        if all.is_empty() && warnings.is_empty() {
            return Err(msg!("own-list-none-in-room", room = crate::domain::now::clean_text(name), command = "sonostune tuning send <file>").into());
        }
    }
    Ok(Listed { records: all, warnings })
}

/// A date and time for a person, in their own time zone: 2027-01-02 14:03.
pub fn when(at: u64, offset: i64) -> String {
    let (y, mo, d, h, mi, _) = crate::domain::tuning::civil(at.saturating_add_signed(offset));
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

impl Listed {
    pub fn text(&self, offset: i64) -> String {
        if self.records.is_empty() {
            return [self.warnings.clone(), vec![msg!("own-list-empty", command = "sonostune tuning send <file>")]].concat().join("\n");
        }
        let mut out: Vec<String> = Vec::new();
        for r in &self.records {
            let mut block = vec![msg!("own-list-room", room = r.room.as_str())];
            block.push(format!("  {}", match &r.on {
                On::Ours { number, at, .. } => msg!("own-list-on-ours", number = i64::from(*number), name = r.get(*number).map_or_else(String::new, |k| k.tuning.name.clone()), when = when(*at, offset)),
                On::Nothing => msg!("own-list-on-nothing"),
                On::Unknown => msg!("own-list-on-unknown"),
            }));
            match r.pending {
                Some(Pending { doing: Doing::Sending(n), at }) => block.push(format!("  {}", msg!("own-list-pending-send", number = i64::from(n), when = when(at, offset), command = "sonostune tuning remove"))),
                Some(Pending { doing: Doing::Removing, at }) => block.push(format!("  {}", msg!("own-list-pending-remove", when = when(at, offset), command = "sonostune tuning remove"))),
                None => {}
            }
            for k in &r.kept {
                let names: Vec<String> = k.tuning.channels().iter().map(|c| crate::domain::own_tuning::channel_text(*c)).collect();
                let count: usize = k.tuning.filters.values().map(Vec::len).sum();
                block.push(format!("  {}", msg!("own-list-item", number = i64::from(k.number), name = k.tuning.name.as_str(), when = when(k.at, offset), channels = crate::i18n::list_comma(&names), count = (count as i64))));
            }
            if r.kept.is_empty() {
                block.push(format!("  {}", msg!("own-list-nothing-kept")));
            }
            out.push(block.join("\n"));
        }
        out.extend(self.warnings.clone());
        out.join("\n\n")
    }
}

/// The result of `remove`.
#[derive(Clone, Debug)]
pub struct Removed {
    pub removal: Removal,
    pub record_saved: bool,
    /// What the record said was on the speakers before.
    pub was: On,
}

impl Removed {
    pub fn ok(&self) -> bool {
        self.removal.confirmed() && !matches!(self.removal.rears, RearsBack::Lost(_))
    }

    pub fn text(&self) -> String {
        let r = &self.removal;
        let mut lines = vec![if r.confirmed() {
            msg!("own-removed")
        } else if r.unconfirmed.is_empty() {
            msg!("own-remove-unsure-all", command = "sonostune tuning remove")
        } else {
            msg!("own-remove-unsure", speakers = list_and(&r.unconfirmed), command = "sonostune tuning remove")
        }];
        if r.confirmed() || r.cleared < r.of || !r.gone {
            // when the removal did not confirm, say how far it got
            if !r.confirmed() {
                lines.push(msg!("own-remove-count", done = (r.cleared as i64), of = (r.of as i64)));
            }
        }
        lines.extend(rears_line(&r.rears));
        if !self.record_saved {
            lines.push(msg!("own-record-not-saved"));
        }
        lines.join("\n")
    }
}

/// What a removal is about to throw away, for the question put to the person.
pub struct PreparedRemoval {
    pub room: Player,
    pub replaces: Replaces,
    pub units: Vec<Unit>,
    record: Record,
    rears: Rears,
}

pub fn prepare_removal(run: &Run) -> R<PreparedRemoval> {
    let room = run.line.room().clone();
    let record = run.records.load_own(&room)?;
    let units = units_of(run)?;
    let rears = run.line.rears().map_err(|e| E::from(msg!("own-rears-unreadable", why = plain(&e.to_string()))))?;
    let replaces = match (&record.on, record.pending) {
        (On::Ours { number, .. }, None) => record.get(*number).map_or(Replaces::Other, |k| Replaces::Ours { number: *number, name: k.tuning.name.clone() }),
        _ => Replaces::Other,
    };
    Ok(PreparedRemoval { room, replaces, units, record, rears })
}

impl PreparedRemoval {
    pub fn go(mut self, run: &Run) -> R<Removed> {
        let was = self.record.on.clone();
        let before = self.record.clone();
        self.record.pending = Some(Pending { doing: Doing::Removing, at: run.now });
        if let Err(e) = run.records.save_own(&self.room, &self.record) {
            return Err(msg!("own-record-first", why = plain(&e.to_string())).into());
        }
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| take_out(run, &self.units, &self.rears)));
        match done {
            Ok(removal) => {
                self.record.on = if removal.confirmed() { On::Nothing } else { On::Unknown };
                self.record.pending = None;
                let record_saved = run.records.save_own(&self.room, &self.record).is_ok();
                Ok(Removed { removal, record_saved, was })
            }
            Err(panic) => {
                // we don't know what it left: the record says so instead of what it said before
                self.record.on = On::Unknown;
                self.record.pending = before.pending;
                let _ = run.records.save_own(&self.room, &self.record);
                std::panic::resume_unwind(panic)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeLine, MemOwn};
    use crate::domain::own_tuning_record::Doing;
    use crate::domain::tuning::Role;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    const WAITS_FAST: Waits = Waits { tries: 3, pause: Duration::ZERO, clear_tries: 3 };
    const NOW: u64 = 1_800_000_000;

    fn tuning(name: &str) -> Tuning {
        Tuning::parse(&format!("name {name}\nL peak 400 -8 1.4\nL peak 2500 -8 1.4\nSUB peak 56 -4 1\n"), "x").unwrap()
    }

    struct Rig {
        line: FakeLine,
        records: MemOwn,
        stop: AtomicBool,
    }

    impl Rig {
        fn new() -> Rig {
            Rig { line: FakeLine::new(), records: MemOwn::default(), stop: AtomicBool::new(false) }
        }

        fn run(&self) -> Run<'_> {
            Run { line: &self.line, records: &self.records, stop: &self.stop, now: NOW, offset: 3600, waits: WAITS_FAST }
        }

        fn send(&self, t: Tuning) -> R<Sent> {
            prepare(&self.run(), Source::New(t))?.go(&self.run())
        }

        fn record(&self) -> Record {
            self.records.get(self.line.room()).expect("a record")
        }

        fn writes(&self) -> Vec<String> {
            self.line.called().into_iter().filter(|c| c.starts_with("apply") || c.starts_with("clear") || c.starts_with("switch") || c.starts_with("set_rear")).collect()
        }
    }

    use crate::app::ports::TuningLine;

    fn failed(e: &E) -> &SendFailed {
        e.downcast_ref::<SendFailed>().unwrap_or_else(|| panic!("not a SendFailed: {e}"))
    }

    /// The room answers with its speakers, one of them with another role.
    fn set_role(rig: &Rig, at: usize, role: Role) {
        let mut units = rig.line.units.clone();
        units[at].role = role;
        rig.line.layout_units.lock().unwrap().replace(units);
    }

    const ROLES: [&str; 4] = ["main", "sub", "left-rear", "right-rear"];

    #[test]
    fn a_send_checks_everything_then_writes_in_order_and_remembers() {
        let rig = Rig::new();
        let sent = rig.send(tuning("Evening")).unwrap();
        assert_eq!((sent.number, sent.name.as_str(), sent.record_saved), (1, "Evening", true));
        assert_eq!(rig.writes(), ["switch off", "apply main", "apply sub", "apply left-rear", "apply right-rear", "switch on"]);
        // every speaker holds a message, each its own
        let held = rig.line.held();
        assert!(held.iter().all(|h| h.is_some()));
        assert_ne!(held[0], held[1]);
        assert!(rig.line.is_on());
        let record = rig.record();
        assert_eq!(record.pending, None);
        assert!(matches!(&record.on, On::Ours { number: 1, .. }));
        assert_eq!(record.get(1).unwrap().tuning.name, "Evening");
        // the record said "sending" before the first write, and "on" at the end
        let saves = rig.records.saves.lock().unwrap();
        assert_eq!(saves.len(), 2);
        assert_eq!(saves[0].pending.map(|p| p.doing), Some(Doing::Sending(1)));
        assert_eq!(saves[0].on, On::Unknown);
        assert_eq!(saves[1].pending, None);
        assert!(sent.text().contains("Evening"));
    }

    #[test]
    fn the_id_is_the_apps_form_and_the_same_on_every_speaker() {
        let rig = Rig::new();
        rig.send(tuning("A")).unwrap();
        let On::Ours { id, .. } = rig.record().on else { panic!("not ours") };
        // the unit id of the main speaker, its version, and the local time (the clock plus the offset of an hour)
        assert_eq!(id, "trueplay_FAKE1001400_6.2.7.0_2027-01-15_09-00-00".replace("2027-01-15_09-00-00", &{
            let (y, mo, d, h, mi, s) = crate::domain::tuning::civil(NOW + 3600);
            format!("{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
        }));
        for held in rig.line.held().into_iter().flatten() {
            let (read_id, _) = crate::domain::tuning_wire::read_apply_message(&held).unwrap();
            assert_eq!(read_id, id);
        }
    }

    #[test]
    fn everything_that_is_wrong_is_refused_before_anything_is_written() {
        type Break = Box<dyn Fn(&Rig)>;
        let cases: Vec<(&str, Break, Tuning)> = vec![
            ("pair", Box::new(|r: &Rig| *r.line.unfit.lock().unwrap() = Some(Unfit::StereoPair)), tuning("T")),
            ("part", Box::new(|r: &Rig| *r.line.unfit.lock().unwrap() = Some(Unfit::Part)), tuning("T")),
            ("unknown layout", Box::new(|r: &Rig| *r.line.unfit.lock().unwrap() = Some(Unfit::Unknown)), tuning("T")),
            ("layout unreadable", Box::new(|r: &Rig| r.line.fail_always("layout")), tuning("T")),
            ("config fails", Box::new(|r: &Rig| r.line.fail_always("config left-rear")), tuning("T")),
            ("no channels", Box::new(|r: &Rig| r.line.channels.lock().unwrap()[1] = vec![]), tuning("T")),
            ("a channel twice", Box::new(|r: &Rig| r.line.channels.lock().unwrap()[1] = vec![4, 4]), tuning("T")),
            ("a channel nobody has", Box::new(|_: &Rig| {}), Tuning::parse("name T\nLW peak 400 -3 1\n", "x").unwrap()),
            ("a boost", Box::new(|_: &Rig| {}), {
                // a tuning made in code does not go through the file's own check
                let mut t = Tuning::new("T");
                t.filters.insert(1, vec![crate::domain::own_tuning::Filter { kind: crate::domain::own_tuning::Kind::Peak, hz: 400.0, db: 6.0, q: 1.0 }]);
                t
            }),
            ("rate not 44100", Box::new(|r: &Rig| r.line.config.lock().unwrap().0 = 48000), tuning("T")),
            ("not 16 biquads", Box::new(|r: &Rig| r.line.config.lock().unwrap().1 = 15), tuning("T")),
            ("17 biquads", Box::new(|r: &Rig| r.line.config.lock().unwrap().1 = 17), tuning("T")),
            ("too many channels", Box::new(|r: &Rig| r.line.channels.lock().unwrap()[1] = (1..=17).collect()), tuning("T")),
            ("the first unit is not the main one", Box::new(|r: &Rig| {
                r.line.layout_units.lock().unwrap().replace(r.line.units.iter().rev().cloned().collect());
            }), tuning("T")),
            ("an unknown part", Box::new(|r: &Rig| set_role(r, 2, Role::Other(1))), tuning("T")),
            ("a left speaker of a pair", Box::new(|r: &Rig| set_role(r, 2, Role::Left)), tuning("T")),
            ("a right speaker of a pair", Box::new(|r: &Rig| set_role(r, 3, Role::Right)), tuning("T")),
            ("no units", Box::new(|r: &Rig| {
                r.line.layout_units.lock().unwrap().replace(Vec::new());
            }), tuning("T")),
            ("rears unreadable", Box::new(|r: &Rig| r.line.fail_always("rears")), tuning("T")),
            ("record damaged", Box::new(|r: &Rig| r.records.damaged.store(true, Ordering::SeqCst)), tuning("T")),
            ("record can't be written first", Box::new(|r: &Rig| *r.records.fail_after.lock().unwrap() = Some(0)), tuning("T")),
        ];
        for (what, spoil, t) in cases {
            let rig = Rig::new();
            rig.line.hold_something(true);
            spoil(&rig);
            let err = rig.send(t).err().unwrap_or_else(|| panic!("{what}: was not refused"));
            assert!(!err.to_string().is_empty(), "{what}");
            assert_eq!(rig.writes(), Vec::<String>::new(), "{what}: something was written");
            assert!(rig.line.is_on(), "{what}: Trueplay was changed");
            assert!(rig.line.held().iter().all(|h| h == &Some(vec![1])), "{what}: a speaker was changed");
            assert!(rig.records.saves.lock().unwrap().is_empty(), "{what}: the record was written");
        }
    }

    #[test]
    fn a_speaker_we_cannot_work_with_is_refused_by_the_check_on_its_own_answer() {
        // the wire code refuses some of these too, so the wording shows which check did it
        type Spoil = Box<dyn Fn(&Rig)>;
        let spoilers: Vec<(&str, Spoil)> = vec![
            ("rate", Box::new(|r: &Rig| r.line.config.lock().unwrap().0 = 48000)),
            ("biquads", Box::new(|r: &Rig| r.line.config.lock().unwrap().1 = 15)),
            ("channels", Box::new(|r: &Rig| r.line.channels.lock().unwrap()[1] = (1..=17).collect())),
        ];
        for (what, spoil) in spoilers {
            let rig = Rig::new();
            spoil(&rig);
            let err = rig.send(tuning("T")).err().unwrap();
            assert!(err.to_string().contains("described its channels"), "{what}: {err}");
        }
    }

    #[test]
    fn a_send_by_a_number_that_is_not_there_is_refused_and_says_where_to_look() {
        let rig = Rig::new();
        let err = prepare(&rig.run(), Source::Number(7)).err().unwrap();
        assert!(err.to_string().contains("7") && err.to_string().contains("sonostune tuning list"), "{err}");
        assert!(rig.writes().is_empty());
    }

    #[test]
    fn a_failure_at_each_speaker_in_turn_leaves_none_with_a_tuning_and_the_rears_as_they_were() {
        for role in ROLES {
            let rig = Rig::new();
            rig.line.fail_always(&format!("apply {role}"));
            let err = rig.send(tuning("T")).err().unwrap();
            let f = failed(&err);
            assert_eq!(f.left, Left::Nothing, "{role}");
            assert_eq!(f.rears, RearsBack::Restored, "{role}");
            assert!(rig.line.held().iter().all(|h| h.is_none()), "{role}: a speaker still holds it");
            assert_eq!(rig.line.rears_now(), Rears { left: Some(Distance::Far), right: Some(Distance::Far) }, "{role}");
            assert!(f.record_saved);
            let record = rig.record();
            assert_eq!((record.on.clone(), record.pending), (On::Nothing, None), "{role}");
            // the tuning stays in the record, so it can be sent again
            assert!(record.get(1).is_some());
            // every speaker was cleared, also the ones that never got it
            for r in ROLES {
                assert!(rig.line.called().contains(&format!("clear {r}")), "{role}: {r} not cleared");
            }
            assert!(f.text().contains("Nothing") || f.text().contains("taken off"), "{}", f.text());
        }
    }

    #[test]
    fn the_tuning_from_before_is_sent_again_when_a_send_fails() {
        let rig = Rig::new();
        rig.send(tuning("First")).unwrap();
        let held_before = rig.line.held();
        // the second send fails at the sub, once
        rig.line.fail("apply sub", 1);
        let err = rig.send(tuning("Second")).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.left, Left::Previous(1));
        assert!(!f.resend_failed);
        assert!(rig.line.is_on());
        // the same tuning as before, with a new ID
        let now = rig.line.held();
        for (a, b) in held_before.iter().zip(&now) {
            let (_, ca) = crate::domain::tuning_wire::read_apply_message(a.as_ref().unwrap()).unwrap();
            let (_, cb) = crate::domain::tuning_wire::read_apply_message(b.as_ref().unwrap()).unwrap();
            assert_eq!(ca, cb);
        }
        let record = rig.record();
        assert!(matches!(&record.on, On::Ours { number: 1, .. }));
        assert_eq!(record.pending, None);
        assert_eq!(record.kept.len(), 2);
        // no speaker was cleared: nothing had to be taken away
        assert!(!rig.line.called().iter().any(|c| c.starts_with("clear")));
        assert!(f.text().contains('1'));
    }

    #[test]
    fn when_the_tuning_from_before_cannot_be_sent_again_everything_is_removed() {
        let rig = Rig::new();
        rig.send(tuning("First")).unwrap();
        // fails once in the second send and once more in the send again
        rig.line.fail("apply left-rear", 2);
        let err = rig.send(tuning("Second")).err().unwrap();
        let f = failed(&err);
        assert!(f.resend_failed);
        assert_eq!(f.left, Left::Nothing);
        assert!(rig.line.held().iter().all(|h| h.is_none()));
        assert_eq!(rig.record().on, On::Nothing);
        assert!(f.text().contains("again"), "{}", f.text());
    }

    #[test]
    fn a_speaker_that_does_not_confirm_the_removal_is_named_and_the_others_are_still_cleared() {
        let rig = Rig::new();
        rig.line.fail_always("apply right-rear");
        rig.line.fail_always("clear sub");
        let err = rig.send(tuning("T")).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.left, Left::Unsure);
        let removal = f.removal.as_ref().unwrap();
        assert_eq!((removal.cleared, removal.of), (3, 4));
        assert_eq!(removal.unconfirmed, [crate::domain::tuning::Role::Sub.name()]);
        // three tries for the one that says no, and the others were cleared anyway
        assert_eq!(rig.line.called().iter().filter(|c| *c == "clear sub").count(), 3);
        for r in ["main", "left-rear", "right-rear"] {
            assert!(rig.line.called().contains(&format!("clear {r}")));
        }
        assert_eq!(rig.record().on, On::Unknown);
        assert!(f.text().contains("sonostune tuning remove"), "{}", f.text());
        assert!(f.text().contains(&crate::domain::tuning::Role::Sub.name()), "{}", f.text());
    }

    #[test]
    fn rear_distances_that_cannot_be_put_back_are_said_with_what_to_set() {
        let rig = Rig::new();
        rig.line.fail_always("apply sub");
        rig.line.fail_always(&format!("set_rear {}", Setting::LeftRearDistance.name()));
        let err = rig.send(tuning("T")).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.left, Left::Nothing);
        match &f.rears {
            RearsBack::Lost(list) => assert_eq!(list, &[(Setting::LeftRearDistance, Distance::Far)]),
            other => panic!("{other:?}"),
        }
        assert!(f.text().contains(&Setting::LeftRearDistance.name()), "{}", f.text());
        assert!(f.text().contains(Distance::Far.word()), "{}", f.text());
        // the other side was put back
        assert_eq!(rig.line.rears_now().right, Some(Distance::Far));
    }

    #[test]
    fn a_room_without_rear_speakers_needs_no_putting_back() {
        let rig = Rig::new();
        rig.line.set_rears(None, None);
        rig.line.fail_always("apply main");
        let err = rig.send(tuning("T")).err().unwrap();
        assert_eq!(failed(&err).rears, RearsBack::NotNeeded);
    }

    #[test]
    fn a_stop_during_the_send_puts_the_speakers_right_first() {
        let rig = Rig::new();
        rig.line.hold_something(false);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            if call == "apply sub" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        let f = failed(&err);
        assert!(f.why.contains("Stopped"), "{}", f.why);
        assert_eq!(f.left, Left::Nothing);
        assert!(rig.line.held().iter().all(|h| h.is_none()));
        assert_eq!(f.rears, RearsBack::Restored);
        // main was written, the others never were
        assert!(!rig.line.called().contains(&"apply left-rear".to_string()));
    }

    #[test]
    fn a_stop_before_anything_is_written_only_puts_trueplay_back() {
        let rig = Rig::new();
        rig.line.hold_something(true);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            if call == "switch off" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        assert_eq!(failed(&err).left, Left::Unchanged);
        assert!(rig.line.is_on());
        assert!(!rig.line.called().iter().any(|c| c.starts_with("apply") || c.starts_with("clear")));
        assert!(rig.line.held().iter().all(|h| h == &Some(vec![1])));
    }

    #[test]
    fn a_stop_during_the_clean_up_does_not_cut_it_short() {
        let rig = Rig::new();
        rig.line.fail_always("apply right-rear");
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            // Ctrl-C arrives while the speakers are being cleared
            if call == "clear main" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.left, Left::Nothing);
        assert!(rig.line.held().iter().all(|h| h.is_none()));
        assert_eq!(f.rears, RearsBack::Restored);
    }

    #[test]
    fn a_stop_while_waiting_for_trueplay_puts_the_speakers_right() {
        let rig = Rig::new();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            // Ctrl-C arrives as Trueplay is switched on again, while it waits for the speakers
            if call == "switch on" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        assert_eq!(failed(&err).left, Left::Nothing);
    }

    #[test]
    fn a_bug_in_the_middle_of_a_send_still_puts_the_speakers_right() {
        let rig = Rig::new();
        rig.line.on_call(|call| {
            if call == "apply left-rear" {
                panic!("a made-up bug");
            }
        });
        let prepared = prepare(&rig.run(), Source::New(tuning("T"))).unwrap();
        let run = rig.run();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepared.go(&run)));
        assert!(outcome.is_err());
        // the hook only panicked once: the clean-up's own calls go on
        assert!(rig.line.held().iter().all(|h| h.is_none()));
        assert_eq!(rig.line.rears_now().left, Some(Distance::Far));
        assert_eq!(rig.record().on, On::Nothing);
        assert_eq!(rig.record().pending, None);
    }

    #[test]
    fn a_crash_leaves_a_record_that_says_a_send_did_not_finish() {
        let rig = Rig::new();
        // the record takes the first write (the note that a send is under way) and no other
        *rig.records.fail_after.lock().unwrap() = Some(1);
        let sent = rig.send(tuning("T")).unwrap();
        assert!(!sent.record_saved);
        assert!(sent.text().contains("could not write down"), "{}", sent.text());
        let record = rig.record();
        assert_eq!(record.pending.map(|p| p.doing), Some(Doing::Sending(1)));
        assert_eq!(record.on, On::Unknown);
        // and a listing says so, with the way out
        let listed = list(&rig.records, None).unwrap().text(0);
        assert!(listed.contains("did not finish") && listed.contains("sonostune tuning remove"), "{listed}");
    }

    #[test]
    fn a_failed_clean_up_write_of_the_record_is_said() {
        let rig = Rig::new();
        *rig.records.fail_after.lock().unwrap() = Some(1);
        rig.line.fail_always("apply sub");
        let err = rig.send(tuning("T")).err().unwrap();
        let f = failed(&err);
        assert!(!f.record_saved);
        assert_eq!(f.left, Left::Nothing);
        assert!(f.text().contains("could not write down"), "{}", f.text());
    }

    #[test]
    fn a_number_is_sent_again_from_the_record() {
        let rig = Rig::new();
        rig.send(tuning("First")).unwrap();
        let first = rig.line.held();
        rig.send(tuning("Second")).unwrap();
        let sent = prepare(&rig.run(), Source::Number(1)).unwrap().go(&rig.run()).unwrap();
        assert_eq!((sent.number, sent.name.as_str()), (1, "First"));
        assert!(matches!(rig.record().on, On::Ours { number: 1, .. }));
        assert_eq!(rig.record().kept.len(), 2);
        let now = rig.line.held();
        let (_, a) = crate::domain::tuning_wire::read_apply_message(first[0].as_ref().unwrap()).unwrap();
        let (_, b) = crate::domain::tuning_wire::read_apply_message(now[0].as_ref().unwrap()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn what_a_send_replaces_is_known_before_it_writes() {
        let rig = Rig::new();
        assert_eq!(prepare(&rig.run(), Source::New(tuning("A"))).unwrap().replaces, Replaces::Other);
        rig.send(tuning("A")).unwrap();
        assert_eq!(prepare(&rig.run(), Source::New(tuning("B"))).unwrap().replaces, Replaces::Ours { number: 1, name: "A".into() });
    }

    #[test]
    fn a_tuning_is_not_the_same_on_a_speaker_that_lacks_a_channel_it_asks_for() {
        // neutral filters go to every channel a speaker has and the tuning has none for
        let rig = Rig::new();
        rig.send(tuning("T")).unwrap();
        let held = rig.line.held();
        let (_, sub) = crate::domain::tuning_wire::read_apply_message(held[1].as_ref().unwrap()).unwrap();
        assert_eq!(sub.len(), 1);
        let (_, left_rear) = crate::domain::tuning_wire::read_apply_message(held[2].as_ref().unwrap()).unwrap();
        assert_eq!(left_rear.len(), 2);
        assert!(left_rear.iter().all(|(_, _, b)| b.iter().all(|x| *x == crate::domain::own_tuning::NEUTRAL)));
    }

    #[test]
    fn a_removal_asks_every_speaker_and_puts_the_rears_back() {
        let rig = Rig::new();
        rig.send(tuning("T")).unwrap();
        let prepared = prepare_removal(&rig.run()).unwrap();
        assert_eq!(prepared.replaces, Replaces::Ours { number: 1, name: "T".into() });
        let removed = prepared.go(&rig.run()).unwrap();
        assert!(removed.ok(), "{}", removed.text());
        assert_eq!(removed.removal.rears, RearsBack::Restored);
        assert_eq!(rig.line.rears_now().left, Some(Distance::Far));
        assert_eq!(rig.record().on, On::Nothing);
        assert_eq!(rig.record().pending, None);
        // the tuning is still kept
        assert!(rig.record().get(1).is_some());
        assert!(rig.line.held().iter().all(|h| h.is_none()));
    }

    #[test]
    fn a_removal_where_one_speaker_does_not_confirm_is_not_called_done() {
        let rig = Rig::new();
        rig.send(tuning("T")).unwrap();
        rig.line.fail_always("clear left-rear");
        let removed = prepare_removal(&rig.run()).unwrap().go(&rig.run()).unwrap();
        assert!(!removed.ok());
        assert!(!removed.removal.confirmed());
        assert_eq!((removed.removal.cleared, removed.removal.of), (3, 4));
        assert_eq!(rig.record().on, On::Unknown);
        assert!(removed.text().contains("sonostune tuning remove") && removed.text().contains("3 of 4"), "{}", removed.text());
        // the other three were cleared
        assert_eq!(rig.line.held().iter().filter(|h| h.is_some()).count(), 1);
    }

    #[test]
    fn a_removal_is_refused_when_the_record_cannot_be_written_first() {
        let rig = Rig::new();
        rig.line.hold_something(true);
        *rig.records.fail_after.lock().unwrap() = Some(0);
        assert!(prepare_removal(&rig.run()).unwrap().go(&rig.run()).is_err());
        assert!(rig.line.held().iter().all(|h| h.is_some()));
    }

    #[test]
    fn a_removal_of_a_tuning_from_the_sonos_app_is_said_to_replace_something_unknown() {
        let rig = Rig::new();
        rig.line.hold_something(true);
        assert_eq!(prepare_removal(&rig.run()).unwrap().replaces, Replaces::Other);
    }

    #[test]
    fn a_list_names_the_rooms_and_a_room_that_is_not_there() {
        let rig = Rig::new();
        assert!(list(&rig.records, None).unwrap().text(0).contains("sonostune tuning send"));
        assert!(list(&rig.records, Some("Kitchen")).is_err());
        rig.send(tuning("Evening")).unwrap();
        let text = list(&rig.records, Some("living room")).unwrap().text(3600);
        assert!(text.contains("Living Room") && text.contains("Evening") && text.contains("L, SUB"), "{text}");
        assert!(text.contains("3 filters"), "{text}");
    }

    #[test]
    fn speaker_words_lose_their_addresses_and_ids() {
        let said = plain("no answer from 192.168.1.20 (RINCON_AABBCCDDEEFF01400) at 10.0.0.5:1443");
        assert!(!said.contains("192.168") && !said.contains("RINCON_") && !said.contains("10.0.0.5"), "{said}");
    }

    #[test]
    fn no_text_of_a_failed_send_shows_a_speaker_address_or_id() {
        let rig = Rig::new();
        rig.line.fail_always("apply sub");
        let err = rig.send(tuning("T")).err().unwrap();
        let text = err.to_string();
        assert!(!text.contains("192.0.2") && !text.contains("RINCON"), "{text}");
    }

    #[test]
    fn a_removal_the_room_does_not_confirm_is_not_called_done_though_every_clear_worked() {
        // every speaker takes the clear, and the status never says "unavailable"
        let rig = Rig::new();
        rig.send(tuning("T")).unwrap();
        rig.line.status_unknown.store(true, Ordering::SeqCst);
        let removed = prepare_removal(&rig.run()).unwrap().go(&rig.run()).unwrap();
        assert_eq!((removed.removal.cleared, removed.removal.of), (4, 4));
        assert!(removed.removal.unconfirmed.is_empty());
        assert!(!removed.removal.confirmed() && !removed.ok());
        assert_eq!(rig.record().on, On::Unknown);
        // the sentence is whole, with no empty list of speakers in it
        let text = removed.text();
        assert!(text.contains("did not say it has none") && text.contains("sonostune tuning remove"), "{text}");
        assert!(!text.contains("from .") && !text.contains("from  "), "{text}");
        // the same in a send that fails
        let rig = Rig::new();
        rig.line.status_unknown.store(true, Ordering::SeqCst);
        rig.line.fail_always("apply sub");
        let err = rig.send(tuning("T")).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.left, Left::Unsure);
        assert!(f.removal.as_ref().unwrap().unconfirmed.is_empty());
        assert!(f.text().contains("did not say it has none") && !f.text().contains("from ."), "{}", f.text());
        assert_eq!(rig.record().on, On::Unknown);
    }

    #[test]
    fn an_earlier_note_that_a_send_did_not_finish_goes_when_the_speakers_are_known_again() {
        use crate::domain::own_tuning_record::Pending;
        let note = |rig: &Rig| {
            let mut record = rig.records.get(rig.line.room()).unwrap_or_else(|| Record::new("Living Room"));
            record.pending = Some(Pending { doing: Doing::Sending(1), at: NOW - 10 });
            rig.records.save_own(rig.line.room(), &record).unwrap();
        };
        // a confirmed removal after a failed send
        let rig = Rig::new();
        note(&rig);
        rig.line.fail_always("apply sub");
        let err = rig.send(tuning("T")).err().unwrap();
        assert_eq!(failed(&err).left, Left::Nothing);
        assert_eq!(rig.record().pending, None, "the speakers are known to hold nothing");
        // a removal that is not confirmed keeps the doubt
        let rig = Rig::new();
        note(&rig);
        rig.line.fail_always("apply sub");
        rig.line.fail_always("clear main");
        let err = rig.send(tuning("T")).err().unwrap();
        assert_eq!(failed(&err).left, Left::Unsure);
        assert_eq!(rig.record().on, On::Unknown);
        // nothing was written: the note is still true
        let rig = Rig::new();
        note(&rig);
        rig.line.hold_something(true);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            if call == "switch off" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        assert_eq!(failed(&err).left, Left::Unchanged);
        assert_eq!(rig.record().pending.map(|p| p.doing), Some(Doing::Sending(1)));
    }

    #[test]
    fn the_note_goes_when_the_tuning_from_before_is_sent_again() {
        let rig = Rig::new();
        rig.send(tuning("First")).unwrap();
        // (the tuning from before is only sent again when no note from an earlier crash is there, so the note cannot survive this)
        rig.line.fail("apply sub", 1);
        let err = rig.send(tuning("Second")).err().unwrap();
        assert_eq!(failed(&err).left, Left::Previous(1));
        assert_eq!(rig.record().pending, None);
    }

    fn stop_at_switch_off(rig: &Rig) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        rig.line.on_call(move |call| {
            if call == "switch off" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        stop
    }

    #[test]
    fn a_stop_before_the_first_write_says_when_trueplay_could_not_be_put_back_or_is_not_known() {
        // it was on and the switch back fails
        let rig = Rig::new();
        rig.line.hold_something(true);
        let stop = stop_at_switch_off(&rig);
        let run = Run { stop: &stop, ..rig.run() };
        let prepared = prepare(&run, Source::New(tuning("T"))).unwrap();
        rig.line.fail_always("switch on");
        let err = prepared.go(&run).err().unwrap();
        let f = failed(&err);
        assert_eq!((f.left.clone(), f.trueplay), (Left::Unchanged, Trueplay::MayBeOff));
        assert!(f.text().contains("may be off") && f.text().contains("sonostune trueplay on"), "{}", f.text());
        // the speaker does not say whether it was on: it is left alone, and that is said
        let rig = Rig::new();
        rig.line.hold_something(true);
        rig.line.status_unknown.store(true, Ordering::SeqCst);
        let stop = stop_at_switch_off(&rig);
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        let f = failed(&err);
        assert_eq!(f.trueplay, Trueplay::Unknown);
        assert!(f.text().contains("did not say whether Trueplay was on") && f.text().contains("sonostune trueplay on"), "{}", f.text());
        assert!(!rig.line.called().contains(&"switch on".to_string()));
        // all fine: the plain sentence
        let rig = Rig::new();
        rig.line.hold_something(true);
        let stop = stop_at_switch_off(&rig);
        let run = Run { stop: &stop, ..rig.run() };
        let err = prepare(&run, Source::New(tuning("T"))).unwrap().go(&run).err().unwrap();
        assert_eq!(failed(&err).trueplay, Trueplay::AsItWas);
        assert!(failed(&err).text().contains("They hold what they held"), "{}", failed(&err).text());
    }

    #[test]
    fn the_roles_for_a_script_are_fixed_words_in_any_language() {
        crate::i18n::tests::in_language("nl", || {
            let rig = Rig::new();
            let sent = rig.send(tuning("T")).unwrap();
            assert_eq!(sent.roles, ["main", "sub", "left-rear", "right-rear"]);
            assert_ne!(sent.speakers, sent.roles, "the text for a person is translated");
            rig.line.fail_always("clear sub");
            let removed = prepare_removal(&rig.run()).unwrap().go(&rig.run()).unwrap();
            assert_eq!(removed.removal.unconfirmed_roles, ["sub"]);
            assert_ne!(removed.removal.unconfirmed, removed.removal.unconfirmed_roles);
        });
    }
}
