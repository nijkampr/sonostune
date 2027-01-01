//! Switching profiles by themselves. Each time the source changes (a notice
//! from the speaker) or the clock ticks over to a new minute, the first rule
//! that fits decides which profile should be on. We switch to it, remember the
//! sound from before the first switch, and put that back when no rule fits any
//! more, and on every way out: Ctrl-C, the window closing, an error, a panic.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

use super::ceiling;
use super::control;
use super::live::{Clock, Pace, SystemClock, Watcher};
use super::lease::{Lease, Lent};
use super::ports::{change_auto, LockOutcome, Speaker, Store};
use super::recover::{self, Recovery, Told};
use super::rulegroup::{self, Seen, Undone};
use super::ruleplay::{self, Found, Paused};
use crate::domain::auto::{pick, Action, AutoFile, Input, Rule, Trigger};
use crate::domain::note::{music_digest, plan_group, GroupJob, GroupPlan, Job, Note};
use crate::domain::now::{clean_text, Play};
use crate::domain::{Capabilities, Family, Media, Setting, Sound, State, Value};
use crate::i18n::{list_and, list_comma, msg};
use crate::R;

/// How long no rule must fit before the old sound comes back. Pausing a film
/// can report "no audio" for a moment; that must not undo and redo the switch.
pub const GRACE: Duration = Duration::from_secs(90);
/// Without notices from the speaker, look this often.
pub const FAST: Duration = Duration::from_secs(2);
/// A TV rule's room that is out of its group this soon after the rule started was taken out by Sonos, not by hand.
const PULL_WINDOW: Duration = Duration::from_secs(10);
/// How long dropping a loop waits for the sound to be put back.
const FINISH_WAIT: Duration = Duration::from_secs(4);
/// How long the last chance to put the sound back waits (the window's Cmd-Q): each call to the
/// speaker is tried three times, so a slow speaker needs this long.
pub const PUT_BACK_WAIT: Duration = Duration::from_secs(40);
/// A music start that came late still runs when it is at most this many minutes after the rule began (07:05 at the latest for
/// a start at 07:00, the whole minute counts): one that waited for its group (another rule was moving rooms), one that waited
/// for a speaker that did not answer or a note that could not be kept, and one whose start minute passed inside a slow look
/// (`start_unseen`). Later than this, the day has no music: morning radio at ten is worse than none. A start whose minute a
/// jump of the wall clock skipped (the hour that is lost in spring) never counts.
const DEFERRED_MUSIC_MINUTES: u16 = 5;

/// The longest time between two looks of a loop that is running (it looks every minute at least, and a slow speaker can
/// hold one up). Longer means the computer slept or the clock was set.
const LONGEST_GAP: Duration = Duration::from_secs(3 * 60);
/// The lock that a rule takes while it looks at other rooms and moves them (next to the rooms' locks, and not a room's unit id).
const GROUPING: &str = "grouping";
/// How long a rule waits for another rule that is moving rooms at this moment (a few calls to the speakers).
const GROUPING_WAIT: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(10) };

/// The grouping lock; None when another rule still has it after the wait.
pub(super) fn grouping_lock(store: &dyn Store) -> R<Option<Box<dyn Send>>> {
    let until = Instant::now() + GROUPING_WAIT;
    loop {
        if let LockOutcome::Got(lock) = store.lock_raw(GROUPING)? {
            return Ok(Some(lock));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        sleep(Duration::from_millis(25));
    }
}

pub fn unreachable() -> String {
    msg!("auto-unreachable")
}

/// The time of day on this computer's clock.
pub trait Wall: Send + Sync {
    /// Minutes after midnight, local time.
    /// The minute and the day of the week (0 is Sunday) read from one instant, so a look across midnight can't pair
    /// 23:59 with the next day.
    fn when(&self) -> (u16, u8);
    fn minute(&self) -> u16 {
        self.when().0
    }
}

/// What wakes the loop up besides the clock.
pub trait Wake {
    /// Wait up to `max`. True when the speaker said something changed.
    fn wait(&mut self, max: Duration) -> bool;
    /// How often to look anyway: `fast`, or slower while notices come in.
    fn every(&self, fast: Duration) -> Duration {
        fast
    }
    /// One line for the person, once, if there is something to say (live updates don't work).
    fn note(&mut self) -> Option<String> {
        None
    }
}

impl<C: Clock> Wake for Watcher<C> {
    fn wait(&mut self, max: Duration) -> bool {
        Watcher::wait(self, max)
    }
    fn every(&self, fast: Duration) -> Duration {
        self.interval(fast)
    }
    fn note(&mut self) -> Option<String> {
        self.take_note()
    }
}

/// Notices from the window's own live updates (`Live::wake_on`).
pub struct Channel {
    rx: Receiver<()>,
    pace: Pace,
}

impl Channel {
    pub fn new(rx: Receiver<()>, pace: Pace) -> Channel {
        Channel { rx, pace }
    }
}

impl Wake for Channel {
    fn wait(&mut self, max: Duration) -> bool {
        match self.rx.recv_timeout(max) {
            Ok(()) => {
                while self.rx.try_recv().is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => {
                sleep(max);
                false
            }
        }
    }
    fn every(&self, fast: Duration) -> Duration {
        self.pace.every(fast)
    }
}

/// The settings the automatic switches have written, and what they were before the first one.
struct Before {
    sound: Sound,
    touched: Vec<Setting>,
    /// The last value we wrote to each setting, over all switches. A setting that no longer
    /// has that value was changed by hand since, and is never written over.
    wrote: Sound,
}

/// The rule we last switched for, and how we left the sound it set.
struct Active {
    rule: Rule,
    left: Sound,
    /// The person changed one of those by hand: leave it alone until the rule changes.
    held: bool,
    /// When the rule came into charge, on the loop's own clock.
    since: Duration,
}

#[derive(Default)]
pub struct Auto {
    /// The day of the week the loop last looked at (0 is Sunday), for rules that only fit on some days. The loop
    /// sets it before each look; it starts as Sunday.
    pub weekday: u8,
    active: Option<Active>,
    before: Option<Before>,
    /// Since when no rule has fitted.
    quiet_since: Option<Duration>,
    /// The undo step for the going back has been kept already.
    undo_kept: bool,
    /// What is left to put back, as last said, and when to try again.
    left_said: Vec<Setting>,
    /// When the note was last written, on the loop's own clock.
    noted_at: Option<Duration>,
    /// A final try left things not put back: the note keeps these (what they were, what we left in them).
    leftover: Option<(Sound, Sound)>,
    /// The person was told once that no note can be kept.
    note_warned: bool,
    /// Every value the switches have left in a setting since the note was started, newest last.
    wrote_all: Sound,
    retry_at: Option<Duration>,
    /// What a rule grouped, as it left the rooms. It is put back with the rule.
    grouped: Option<GroupJob>,
    /// A final try could not take the group apart: the note keeps what is left.
    leftover_group: Option<GroupJob>,
    /// The person was told once that the group could not be put back yet.
    group_said: bool,
    /// The group the room was in at the last look, for a TV rule that puts it back.
    seen: Option<Seen>,
    /// The group Sonos took the room out of when the TV rule started.
    pulled: Option<Seen>,
    /// Since when the room has read as alone with the last group still remembered.
    alone_since: Option<Duration>,
    /// The rules at the last look: when they change, what was remembered about the room's group is dropped.
    rules_then: Vec<Rule>,
    /// The ceiling of the rule that fits now, for this room. It is only a cap on the volume while the rule fits:
    /// nothing is written for it, so there is nothing to put back.
    rule_ceiling: Option<i64>,
    /// A profile held for a while (app/hold.rs): the switch says nothing of its own, the hold says it.
    holding: bool,
    /// A final put back left something on the speaker (kept in the note).
    not_back: bool,
    /// The music could not be paused on the way out: the volume is not raised under it, but kept in the note.
    hold_volume: bool,
    /// The digest of the music a rule started (`note::music_digest`). It is paused when the rule ends, if it is still that.
    played: Option<String>,
    /// A final try could not pause it: the note keeps it.
    leftover_played: Option<String>,
    /// The person was told once that the music could not be paused yet.
    music_said: bool,
    /// The rule the person was told about once: another rule was moving rooms, so it waits for a later look.
    busy_said: Option<Rule>,
    /// The last switch of a group found the grouping lock busy: nothing was done, and the rule is tried again.
    group_busy: bool,
    /// A rule that starts music begins while its group waits for the lock: the music starts when the group is made.
    music_due: Option<Rule>,
    /// The last look that could read the speaker. A rule whose start lies between that look and this one began while we
    /// could not see it (see `start_unseen`).
    looked: Option<Look>,
    /// The loop's own time of the last look, also one the speaker did not answer. After a long gap (the computer slept)
    /// `looked` says nothing about the starts in between.
    tried: Option<Duration>,
}

/// What a look saw: the minute on the wall, the loop's own time and the rules as they were then.
struct Look {
    minute: u16,
    at: Duration,
    rules: Vec<Rule>,
}

/// While the loop holds a switched sound, it writes its note again at least this often, so the note's time
/// stays recent for as long as the loop runs: a profile held for days and then killed is still put back.
pub const NOTE_REFRESH: Duration = Duration::from_secs(60 * 60);

/// How long to wait before trying again to put back what could not be put back.
pub const RETRY: Duration = Duration::from_secs(5);

/// Why a note could not be kept (`Keep`) or taken away (`Clear`), as the store said it.
enum Unkept {
    Keep(String),
    Clear(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// One try; what fails stays to be tried again.
    Quick,
    /// The way out: patient, and nothing is kept for later.
    Final,
}

impl Auto {
    /// The volume ceiling the rule that fits now sets for this room, if any.
    pub fn rule_ceiling(&self) -> Option<i64> {
        self.rule_ceiling
    }

    /// Is the speaker's sound changed by us, with something to put back?
    pub fn switched(&self) -> bool {
        self.before.is_some() || self.grouped.is_some() || self.played.is_some()
    }

    /// The state of a loop that is gone, read from its note: what it changed and what it left in each setting. For a
    /// one-shot use (a clock rule on the phone, app/clock.rs): the next switch goes on from the same "before", so the
    /// sound from before the first switch is still what comes back. None for a note of another kind.
    pub fn resume(note: &Note) -> Option<Auto> {
        let Job::Auto { before, wrote, group, played } = &note.job else { return None };
        let mut last: Sound = Vec::new();
        for &(s, v) in wrote {
            last.retain(|(k, _)| *k != s);
            last.push((s, v));
        }
        let touched = before.iter().map(|(s, _)| *s).collect();
        Some(Auto { before: Some(Before { sound: before.clone(), touched, wrote: last }), wrote_all: wrote.clone(), grouped: group.clone(), played: played.clone(), ..Auto::default() })
    }

    /// Switch to the profile `name` now, for a hold (app/hold.rs). Like `apply_rule`, but it says only what went
    /// wrong or what could not be kept (None when all is well): the hold says the rest.
    pub fn hold_profile(&mut self, sp: &dyn Speaker, store: &dyn Store, name: &str) -> R<Option<String>> {
        let st = sp.read().map_err(|_| unreachable())?;
        let rule = Rule { trigger: Trigger::Any, window: None, action: Action::Profile(name.to_string()), regroup: false, light: None, lock: None, ceiling: None, play: None, days: None, off: false, alarm: None };
        self.holding = true;
        let said = self.switch(sp, store, &st, &rule, Duration::ZERO);
        self.holding = false;
        said.map(|s| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    }

    /// A final put back left something on the speaker: the note keeps it for the next start.
    pub fn left_over(&self) -> bool {
        self.not_back
    }

    /// Switch to `rule` now, once, whatever the source is. The note comes before the first write, like for every switch.
    pub fn apply_rule(&mut self, sp: &dyn Speaker, store: &dyn Store, rule: &Rule) -> R<Option<String>> {
        let st = sp.read().map_err(|_| unreachable())?;
        self.switch(sp, store, &st, rule, Duration::ZERO)
    }

    /// Look at the speaker and the clock, and switch if the rule in charge changed.
    /// `now` only has to grow; the grace period is measured on it. An error means we
    /// couldn't tell, and nothing was touched.
    pub fn tick(&mut self, sp: &dyn Speaker, store: &dyn Store, rules: &[Rule], minute: u16, now: Duration) -> R<Option<String>> {
        // a loop that did not look for a while was not waiting for a speaker: it slept, and a start it slept through makes no noise
        if self.tried.replace(now).is_some_and(|t| now.saturating_sub(t) > LONGEST_GAP) {
            self.looked = None;
        }
        let (st, playing) = match (sp.read(), sp.now_playing()) {
            (Ok(st), Ok(p)) => (st, p),
            _ => return Err(unreachable().into()),
        };
        let prev = self.looked.replace(Look { minute, at: now, rules: rules.to_vec() });
        // something could not be put back last time: try again, and never start over with a new snapshot
        if self.active.is_none() && self.switched() && self.retry_at.is_none_or(|t| now >= t) {
            if let Some(m) = self.put_back(sp, store, false, Some(&st), Way::Quick, now) {
                return Ok(Some(m));
            }
        }
        // a quiet loop (a profile held, no switch) keeps its note young: the age is counted from its last write
        if !self.switched() {
            self.noted_at = None;
        } else if self.noted_at.is_none_or(|t| now.saturating_sub(t) >= NOTE_REFRESH) {
            self.sync_note(sp, store);
            self.noted_at = Some(now);
        }
        let input = Input {
            source: &playing.source,
            tv_sound: st.caps.tv && st.format.family() != Family::Silent,
            layout: st.caps.tv.then(|| st.format.layout()).flatten(),
            active: playing.state != Play::Stopped,
            minute,
            weekday: self.weekday,
        };
        let chosen = pick(rules, &st.caps, &input);
        // the ceiling of every rule that fits counts, not only the one that picks the profile
        self.rule_ceiling = crate::domain::auto::ceiling_of(rules, &st.caps, &input);
        if self.rules_then != rules {
            self.rules_then = rules.to_vec();
            self.alone_since = None;
        }
        if rules.iter().any(|r| r.regroup) {
            self.watch_group(sp, &st, chosen, now);
        }
        let in_charge = self.active.as_ref().map(|a| a.rule.clone());
        // a format that flickers (a film that drops to stereo for a moment) doesn't switch the profile: the rule in
        // charge keeps it until the format has stayed away for the grace period, like a source that goes away.
        // Only the format counts: the TV still sends sound and only the layout differs. A format we don't know
        // is let go after the same 90 seconds. Another source switches at once, and so does the end of a time window while the format stays the same.
        // The clock is quiet_since, shared with the "no rule fits" wait: a TV that was silent for a while
        // before the new format came has already used up part of the 90 seconds.
        if let (Some(cur), Some(next)) = (&in_charge, chosen) {
            let format_only = input.source == &crate::domain::Source::Tv && input.tv_sound && input.layout != cur.trigger.layout();
            if cur.trigger.layout().is_some() && format_only && next != cur && rules.contains(cur) {
                let since = *self.quiet_since.get_or_insert(now);
                if now.saturating_sub(since) < GRACE {
                    return Ok(None);
                }
            }
        }
        // a deferred start belongs to the rule that was waiting for its group: no other rule inherits it
        if self.music_due.as_ref() != chosen {
            self.music_due = None;
        }
        match (chosen, in_charge) {
            (Some(rule), Some(cur)) if cur == *rule => {
                self.quiet_since = None;
                // a start that was turned away because its note could not be kept is tried again, as far as the limit allows
                if let Some(due) = self.music_due.take_if(|d| d == rule) {
                    if rule.window.is_some_and(|w| (minute + 1440 - w.from) % 1440 <= DEFERRED_MUSIC_MINUTES) {
                        let said = self.start_music(sp, store, &due);
                        // the same refusal again is said once, like any other trouble
                        return match said {
                            Some(m) if self.music_due.is_some() => Err(m.into()),
                            said => Ok(said),
                        };
                    }
                }
                // a layout that could not be read says nothing: it is not a group the person changed
                let group_changed = !st.layout_unread && self.grouped.as_ref().is_some_and(|g| plan_group(g, &st.grouped_with) != GroupPlan::Undo);
                if let Some(a) = self.active.as_mut().filter(|a| !a.held) {
                    if group_changed || a.left.iter().any(|(s, v)| st.value(*s).is_some_and(|now| now != *v)) {
                        a.held = true;
                    }
                }
                Ok(None)
            }
            (Some(rule), _) => {
                self.quiet_since = None;
                // a rule that grouped rooms is over: its group goes back before the next rule starts. If it can't be put
                // back yet, nothing new starts (it would take this group for the room's own and bury the old one);
                // the undo is tried again every few seconds.
                let begins = rule.window.is_some_and(|w| w.from == minute || start_unseen(rule, w.from, prev.as_ref(), minute, now));
                let mut gone = None;
                // the music of a rule that is over stops first, and only when it is still what that rule started
                if self.played.is_some() {
                    let (said, theirs) = self.put_back_music(sp, Way::Quick, now);
                    gone = said;
                    if theirs {
                        self.keep_volume();
                    }
                    if self.played.is_some() {
                        return Ok(gone);
                    }
                }
                if self.grouped.is_some() {
                    if self.retry_at.is_some_and(|t| now < t) {
                        return Ok(None);
                    }
                    gone = [gone, self.put_back_group(sp, Way::Quick, now)].into_iter().flatten().reduce(|a, b| format!("{a} {b}"));
                    if self.grouped.is_some() {
                        return Ok(gone);
                    }
                }
                if !rule.regroup {
                    self.pulled = None;
                }
                let mut switched = self.switch(sp, store, &st, rule, now);
                // the music starts once, in the minute the rule begins: starting the loop later, or turning the rules on
                // inside the time, makes no noise. A group that had to wait for another rule's move starts it when it is made
                // (and not before: music with no group would be paused at the next look as the music of a rule that is over).
                // The deferred start runs only within DEFERRED_MUSIC_MINUTES of the rule's start. A start whose minute passed
                // between two looks (the speaker did not answer, so one look took long) counts as the start, once, within the same limit.
                let late_ok = rule.window.is_some_and(|w| (minute + 1440 - w.from) % 1440 <= DEFERRED_MUSIC_MINUTES);
                let deferred = self.music_due.take().is_some() && late_ok;
                if std::mem::take(&mut self.group_busy) {
                    if rule.play.is_some() && (begins || deferred) {
                        self.music_due = Some(rule.clone());
                    }
                } else if rule.play.is_some() && (begins || deferred) && switched.is_err() && self.active.as_ref().is_none_or(|a| a.rule != *rule) {
                    // the speaker did not answer, or the note could not be kept: the start is tried again at the next
                    // look, as far as DEFERRED_MUSIC_MINUTES allow. A switch that was held (nothing written) is not tried
                    // again, and so has no music.
                    self.music_due = Some(rule.clone());
                } else if rule.play.is_some() && (begins || deferred) && switched.is_ok() {
                    let music = self.start_music(sp, store, rule);
                    switched = Ok(match (switched.unwrap_or(None), music) {
                        (Some(s), Some(m)) => Some(format!("{s} {m}")),
                        (s, m) => s.or(m),
                    });
                }
                match (gone, switched) {
                    (Some(g), Ok(s)) => Ok(Some(match s {
                        Some(s) => format!("{g} {s}"),
                        None => g,
                    })),
                    (Some(g), Err(e)) => Err(format!("{g} {e}").into()),
                    (None, s) => s,
                }
            }
            (None, Some(cur)) => {
                // the grace is for the source going away; a rule that was taken out is not coming back
                let removed = !rules.contains(&cur);
                let regroup = cur.regroup && !removed;
                let since = *self.quiet_since.get_or_insert(now);
                if !removed && now.saturating_sub(since) < GRACE {
                    return Ok(None);
                }
                let said = self.put_back(sp, store, true, Some(&st), Way::Quick, now);
                let said = said.map(|m| format!("{} {m}", if removed { msg!("auto-rule-gone") } else { msg!("auto-no-rule-fits") }));
                // the TV is off, not just the rule gone: the room goes back where Sonos took it from
                let back = self.pulled.take().filter(|_| regroup).and_then(|p| rulegroup::rejoin(sp, &p));
                self.pulled = None;
                Ok(match (said, back) {
                    (Some(s), Some(b)) => Some(format!("{s} {b}")),
                    (s, b) => s.or(b),
                })
            }
            (None, None) => {
                self.quiet_since = None;
                Ok(None)
            }
        }
    }

    /// Look at the group the room is in, for a TV rule that puts it back. Sonos may take the soundbar out of its
    /// group before we see it, so the group from the last look is what counts.
    fn watch_group(&mut self, sp: &dyn Speaker, st: &State, chosen: Option<&Rule>, now: Duration) {
        // a layout that could not be read is not "on its own": what was seen and how long the room has been alone stay as they were
        if st.layout_unread {
            return;
        }
        rulegroup::look(sp, st, &mut self.seen);
        if !st.grouped_with.is_empty() {
            self.alone_since = None;
            return;
        }
        // Sonos can take the bar out a look before the TV source shows, so the last group stays for a short while
        let since = *self.alone_since.get_or_insert(now);
        let recent = now.saturating_sub(since) <= PULL_WINDOW;
        match chosen {
            Some(rule) if rule.regroup => {
                // out of its group at the start of the rule: Sonos did it. Later it may have been the person.
                let fresh = self.active.as_ref().is_none_or(|a| a.rule != *rule || now.saturating_sub(a.since) <= PULL_WINDOW);
                if fresh && recent && self.pulled.is_none() {
                    self.pulled = self.seen.clone();
                }
            }
            // on its own for long enough and no TV rule to put it back: whatever we remembered is not true any more
            _ if !recent => self.seen = None,
            _ => {}
        }
    }

    fn switch(&mut self, sp: &dyn Speaker, store: &dyn Store, st: &State, rule: &Rule, now: Duration) -> R<Option<String>> {
        match &rule.action {
            Action::Profile(profile) => self.switch_profile(sp, store, st, rule, Some(profile), now),
            Action::Join(_) | Action::Lead(_) => self.switch_group(sp, store, rule, now),
            // the light and the lock go the way a profile's settings go: noted first, put back on every way out
            Action::Nothing if !rule.switches().is_empty() => self.switch_profile(sp, store, st, rule, None, now),
            Action::Nothing => {
                self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: false, since: now });
                Ok(None)
            }
        }
    }

    /// Group the rooms the rule names. The note comes before the first change, like for a profile.
    fn switch_group(&mut self, sp: &dyn Speaker, store: &dyn Store, rule: &Rule, now: Duration) -> R<Option<String>> {
        let room = crate::domain::now::clean_text(&sp.player().room);
        // said once: with the rule recorded, the next look doesn't try again
        let hold = |me: &mut Auto| me.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
        self.group_busy = false;
        // a rule that moves rooms (a join moves this room, a lead moves the others) looks and moves with this lock held, so
        // two of them never both see a room as free
        let _grouping = match grouping_lock(store) {
            Ok(Some(l)) => l,
            // another rule is in the middle of it: not held, so the next look tries again. Said once.
            Ok(None) => {
                self.group_busy = true;
                return Ok(if self.busy_said.as_ref() == Some(rule) {
                    None
                } else {
                    self.busy_said = Some(rule.clone());
                    Some(msg!("auto-group-busy"))
                });
            }
            Err(e) => {
                hold(self);
                return Err(e);
            }
        };
        self.busy_said = None;
        let plan = match rulegroup::prepare(sp, rule).and_then(|p| match &p {
            Some(plan) => rulegroup::taken(store, sp, rule, plan).map(|_| p),
            None => Ok(p),
        }) {
            Ok(Some(p)) => p,
            Ok(None) => {
                hold(self);
                return Ok(Some(msg!("auto-group-already", room = room.as_str())));
            }
            Err(e) => {
                hold(self);
                return Err(e.into());
            }
        };
        self.grouped = Some(plan.job.clone());
        // the note comes before the first move; without it nothing is moved, and the next look tries again
        if let Err(why) = self.sync_note_strict(sp, store) {
            self.grouped = None;
            return Err(recover::refuse_no_note(&why).into());
        }
        let ran = match rulegroup::run(sp, rule, plan) {
            Ok(r) => r,
            Err(e) => {
                self.grouped = None;
                self.sync_note(sp, store);
                hold(self);
                return Err(e.into());
            }
        };
        self.grouped = ran.job;
        let warned = self.sync_note(sp, store);
        self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: false, since: now });
        let rooms = self.grouped.as_ref().map(|g| g.ours.clone()).unwrap_or_default();
        let mut said = msg!("auto-grouped", room = room.as_str(), rooms = list_and(&rooms), because = rule.because());
        if !ran.failed.is_empty() {
            said = format!("{said} {}", msg!("auto-group-partly", rooms = list_and(&ran.failed)));
        }
        Ok(Some(match warned {
            Some(w) => format!("{said} {w}"),
            None => said,
        }))
    }

    fn switch_profile(&mut self, sp: &dyn Speaker, store: &dyn Store, st: &State, rule: &Rule, name: Option<&str>, now: Duration) -> R<Option<String>> {
        let profile = match name {
            Some(name) => control::profile_sound(store, name).map_err(|why| CantSwitch { profile: name.to_string(), why, hold: self.holding }),
            None => Ok(Vec::new()),
        };
        // a profile that sets nothing here: an old file that held only a volume, the light or the lock, or one whose settings this speaker lacks
        let mut unused: Option<Unused> = None;
        let mut profile: Sound = match profile {
            Ok(p) => {
                let had = !p.is_empty();
                let kept: Sound = p.into_iter().filter(|(s, _)| st.supports(*s)).collect();
                if kept.is_empty() && name.is_some() {
                    unused = Some(if had { Unused::Unsupported } else { Unused::Empty });
                }
                kept
            }
            Err(e) => {
                // say so once: with the rule recorded, the next look doesn't try again
                self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
                return Err(e.into());
            }
        };
        if let (Some(why), Some(name), true) = (unused, name, self.holding) {
            // a hold that would change nothing never starts: nothing is written or kept
            self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
            let why = match why {
                Unused::Empty => msg!("auto-hold-unused"),
                Unused::Unsupported => msg!("auto-hold-unsupported"),
            };
            return Err(CantSwitch { profile: name.to_string(), why: why.into(), hold: true }.into());
        }
        // the light and the lock go last, and win over the profile; a speaker that doesn't report them gets neither
        for (s, v) in rule.switches() {
            if st.supports(s) && st.value(s).is_some() {
                profile.retain(|(k, _)| *k != s);
                profile.push((s, v));
            }
        }
        // the profile is never a volume (`profile_sound` leaves it out, and a rule sets only the light and the lock), so no ceiling applies here
        let told = |unused: Unused| match unused {
            Unused::Empty => msg!("auto-profile-unused", profile = name.unwrap_or_default()),
            Unused::Unsupported => msg!("auto-profile-unsupported", profile = name.unwrap_or_default()),
        };
        if let (Some(why), true) = (unused, profile.is_empty()) {
            // nothing of the profile and nothing of the rule's own to set: said once, then not tried again until the rule changes
            self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
            return Ok(Some(told(why)));
        }
        if name.is_none() && profile.is_empty() {
            // nothing to set here: said once, then not tried again until the rule changes
            self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
            return Ok(Some(msg!("auto-nothing-to-set")));
        }
        // the sound from now is the undo step (kept once a write went through), and what we go back to if this is the first switch
        let snapshot = st.sound();
        // the note comes before the first write: if we are killed from here on, the next start knows what to put back
        // a note that can't be kept means no write: a change nobody could put back after a crash is not made, and it is tried again at the next look
        self.note_before_switch(sp, store, &snapshot, &profile).map_err(|why| recover::refuse_no_note(&why))?;
        let (mut written, mut failed): (Sound, Vec<String>) = (Vec::new(), Vec::new());
        for &(s, v) in &profile {
            match sp.write(s, v) {
                Ok(()) => written.push((s, v)),
                Err(_) => failed.push(s.name()),
            }
        }
        if written.is_empty() && !profile.is_empty() {
            // nothing changed, so nothing to put back; said once, then not tried again until the rule changes
            self.sync_note(sp, store);
            self.active = Some(Active { rule: rule.clone(), left: Vec::new(), held: true, since: now });
            return Err(match (name, unused) {
                (Some(name), None) => msg!("auto-switch-failed", profile = name),
                // it was the rule's own light or lock that failed: the profile had nothing to write
                (Some(_), Some(why)) => format!("{} {}", msg!("auto-set-failed"), told(why)),
                (None, _) => msg!("auto-set-failed"),
            }
            .into());
        }
        // the undo step holds only what the profile can change, never a volume it does not set
        let _ = store.save_undo(&sp.player().uuid, &control::only_settings_of(&snapshot, &profile));
        // a first write went through: from here the old sound is ours to bring back
        let before = self.before.get_or_insert_with(|| Before { sound: snapshot, touched: Vec::new(), wrote: Vec::new() });
        for (s, _) in &written {
            if !before.touched.contains(s) {
                before.touched.push(*s);
            }
        }
        let keys: Vec<Setting> = written.iter().map(|(s, _)| *s).collect();
        let left: Sound = match sp.read() {
            Ok(after) => after.sound().into_iter().filter(|(s, _)| keys.contains(s)).collect(),
            Err(_) => written,
        };
        for &(s, v) in &left {
            before.wrote.retain(|(w, _)| *w != s);
            before.wrote.push((s, v));
        }
        let done: Vec<String> = left.iter().filter_map(|&(s, v)| Rule::did(s, v)).collect();
        self.active = Some(Active { rule: rule.clone(), left, held: false, since: now });
        // what we really left in each setting is what the next start compares with
        let warned = self.sync_note(sp, store);
        let problem = if failed.is_empty() { String::new() } else { format!(" {}", msg!("auto-couldnt-set", list = list_comma(&failed))) };
        let no_note = warned.map(|w| format!(" {w}")).unwrap_or_default();
        let said = match (name, unused) {
            (Some(_), None) if self.holding => String::new(),
            (Some(name), None) => msg!("auto-switched", profile = name, because = rule.because()),
            // only the rule's own light or lock was set: the sentence does not claim the profile
            (Some(_), Some(why)) => format!("{} {}", msg!("auto-set-switches", list = capital(&list_and(&done)), because = rule.because()), told(why)),
            (None, _) => msg!("auto-set-switches", list = capital(&list_and(&done)), because = rule.because()),
        };
        Ok(Some(format!("{said}{problem}{no_note}")))
    }

    /// Keep the note for what the switches have changed, or take it away when nothing is left to put back.
    /// Says once if it can't be kept.
    fn sync_note(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
        match self.sync_note_try(sp, store) {
            Ok(()) => None,
            Err(Unkept::Clear(why)) => Some(msg!("auto-note-clear-failed", why = why)),
            Err(Unkept::Keep(why)) => self.warn_once(&why),
        }
    }

    /// Like `sync_note`, for a change that is not made when its note can't be kept: Err is the reason.
    fn sync_note_strict(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Result<(), String> {
        self.sync_note_try(sp, store).map_err(|e| match e {
            Unkept::Keep(why) | Unkept::Clear(why) => why,
        })
    }

    fn sync_note_try(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Result<(), Unkept> {
        let uuid = sp.player().uuid.clone();
        let leftover = self.leftover.take();
        let from_group = if self.grouped.is_none() { self.leftover_group.take() } else { None };
        let from_played = if self.played.is_none() { self.leftover_played.take() } else { None };
        let group = self.grouped.clone().or_else(|| from_group.clone());
        let played = self.played.clone().or_else(|| from_played.clone());
        let (before, mut wrote): (Sound, Sound) = match (&leftover, &self.before) {
            (Some((before, wrote)), _) => (before.clone(), wrote.clone()),
            (None, Some(b)) => (b.sound.iter().filter(|(s, _)| b.touched.contains(s)).copied().collect(), b.wrote.clone()),
            // only a group to put back: the note holds no settings
            (None, None) if group.is_some() || played.is_some() => (Vec::new(), Vec::new()),
            (None, None) => {
                self.wrote_all.clear();
                return store.clear_note(&uuid).map_err(|e| Unkept::Clear(e.to_string()));
            }
        };
        // every value we ever left in a setting stays in the note: a kill between two switches may find any of them
        for w in wrote.drain(..) {
            if !self.wrote_all.contains(&w) {
                self.wrote_all.push(w);
            }
        }
        let wrote: Sound = self.wrote_all.iter().filter(|(s, _)| before.iter().any(|(b, _)| b == s)).copied().collect();
        // the age counts from this write: a loop that held a profile for days and is killed is still put back
        let since = recover::unix_now();
        let saved = store.save_note(&Note { room: uuid, name: clean_text(&sp.player().room), since, job: Job::Auto { before, wrote, group, played } });
        saved.map_err(|e| {
            // what a final put back could not do stays to be kept at the next try
            self.leftover = leftover;
            self.leftover_group = from_group;
            self.leftover_played = from_played;
            Unkept::Keep(e.to_string())
        })
    }

    /// The note as it must be before a switch writes: the settings it is about to write join the ones
    /// already touched, and the value we plan to leave in each joins the values left before (a kill between the
    /// note and the write finds the speaker with the older one).
    fn note_before_switch(&mut self, sp: &dyn Speaker, store: &dyn Store, snapshot: &Sound, profile: &Sound) -> Result<(), String> {
        let kept_all = self.wrote_all.clone();
        if self.before.is_none() {
            self.wrote_all.clear();
        }
        let (base, mut touched) = match &self.before {
            Some(b) => (&b.sound, b.touched.clone()),
            None => (snapshot, Vec::new()),
        };
        for &(s, v) in profile {
            if !touched.contains(&s) {
                touched.push(s);
            }
            if !self.wrote_all.contains(&(s, v)) {
                self.wrote_all.push((s, v));
            }
        }
        if let Some(b) = &self.before {
            for w in &b.wrote {
                if !self.wrote_all.contains(w) {
                    self.wrote_all.push(*w);
                }
            }
        }
        let before: Sound = base.iter().filter(|(s, _)| touched.contains(s)).copied().collect();
        let wrote: Sound = self.wrote_all.iter().filter(|(s, _)| touched.contains(s)).copied().collect();
        let since = recover::unix_now();
        let note = Note { room: sp.player().uuid.clone(), name: clean_text(&sp.player().room), since, job: Job::Auto { before, wrote, group: self.grouped.clone(), played: self.played.clone() } };
        store.save_note(&note).map_err(|e| {
            // nothing is written: the values we planned to leave are not ones we left
            self.wrote_all = kept_all;
            e.to_string()
        })
    }

    /// Said once: the note can't be kept, so a crash would leave the sound as it is.
    fn warn_once(&mut self, why: &str) -> Option<String> {
        (!std::mem::replace(&mut self.note_warned, true)).then(|| recover::no_note(why))
    }

    /// Put back what the automatic switches changed. `undo`: also keep the sound from just
    /// before this as the undo step (not on the way out, when nothing is left to undo to).
    /// What can't be put back stays in `before` for the next try, unless this is the way out.
    fn put_back(&mut self, sp: &dyn Speaker, store: &dyn Store, undo: bool, seen: Option<&State>, way: Way, now: Duration) -> Option<String> {
        let had = self.switched();
        let said = self.put_back_inner(sp, store, undo, seen, way, now);
        // the note takes what is left from the fields below: remember that something was left
        self.not_back |= self.leftover.is_some() || self.leftover_group.is_some();
        // the note follows what is left: gone when everything is back, kept (and cut down) when not
        match (had.then(|| self.sync_note(sp, store)).flatten(), said) {
            (Some(warning), Some(said)) => Some(format!("{said} {warning}")),
            (warning, said) => said.or(warning),
        }
    }

    fn put_back_inner(&mut self, sp: &dyn Speaker, store: &dyn Store, undo: bool, seen: Option<&State>, way: Way, now: Duration) -> Option<String> {
        // the music first, so the volume does not go back up under it; then the settings, the group last
        let (music, theirs) = self.put_back_music(sp, way, now);
        if theirs {
            self.keep_volume();
        }
        if self.played.is_some() && way == Way::Quick {
            // it could not be paused yet: nothing else is touched until it can
            return music;
        }
        self.hold_volume = way == Way::Final && self.leftover_played.is_some();
        let sound = self.put_back_sound(sp, store, undo, seen, way, now);
        self.hold_volume = false;
        let group = self.put_back_group(sp, way, now);
        [music, sound, group].into_iter().flatten().reduce(|a, b| format!("{a} {b}"))
    }

    /// Pause the music a rule started, when it is still that. What can't be done is kept for another try, unless this is the way out.
    /// What plays now is not ours: the volume never goes up under it, so it is no longer ours to put back.
    fn keep_volume(&mut self) {
        if let Some(b) = self.before.as_mut() {
            b.touched.retain(|s| *s != Setting::Volume);
            b.wrote.retain(|(s, _)| *s != Setting::Volume);
        }
    }

    /// The second part is true when something else plays now: the music was left alone.
    fn put_back_music(&mut self, sp: &dyn Speaker, way: Way, now: Duration) -> (Option<String>, bool) {
        let Some(digest) = self.played.take() else { return (None, false) };
        let said = |m: Option<String>| (m, false);
        match ruleplay::pause_if_ours(sp, &digest) {
            Ok(Paused::Done) => {
                self.music_said = false;
                said(Some(msg!("auto-play-paused")))
            }
            Ok(Paused::Nothing) => said(None),
            Ok(Paused::Theirs) => (Some(format!("{} {}", msg!("auto-play-theirs"), msg!("auto-play-volume-stays"))), true),
            Err(e) => {
                if way == Way::Final {
                    self.leftover_played = Some(digest);
                    self.not_back = true;
                    return said(Some(format!("{} {}", msg!("auto-play-final-left", command = "sonostune recover"), msg!("auto-play-volume-stays"))));
                }
                self.played = Some(digest);
                self.retry_at = Some(now + RETRY);
                said((!std::mem::replace(&mut self.music_said, true)).then(|| msg!("auto-play-pause-failed", why = crate::i18n::sentence(&e.to_string()))))
            }
        }
    }

    /// Set the volume a rule starts its music at, never above the room's ceiling, noted like every other write. Returns the
    /// volume the room has now, or None for a speaker that has no volume to set.
    fn set_start_volume(&mut self, sp: &dyn Speaker, store: &dyn Store, st: &State, rule: &Rule, level: i64) -> Result<(Option<i64>, Option<String>), String> {
        if !st.supports(Setting::Volume) || st.value(Setting::Volume).is_none() {
            return Ok((None, None));
        }
        let mut want: Sound = vec![(Setting::Volume, Value::Level(level))];
        let own = ceiling::standing(store, &sp.player().uuid).map_err(|e| e.to_string())?;
        ceiling::cap_sound(&mut want, crate::domain::ceiling::lowest(own, crate::domain::ceiling::lowest(rule.ceiling, self.rule_ceiling)));
        let (setting, value) = want[0];
        let used = if let Value::Level(n) = value { n } else { level };
        if st.value(setting) == Some(value) {
            return Ok((Some(used), None));
        }
        let snapshot = st.sound();
        let _ = store.save_undo(&sp.player().uuid, &snapshot);
        self.note_before_switch(sp, store, &snapshot, &want).map_err(|why| recover::refuse_no_note(&why))?;
        if sp.write(setting, value).is_err() {
            self.sync_note(sp, store);
            return Err(msg!("auto-couldnt-set", list = setting.name()));
        }
        let before = self.before.get_or_insert_with(|| Before { sound: snapshot, touched: Vec::new(), wrote: Vec::new() });
        if !before.touched.contains(&setting) {
            before.touched.push(setting);
        }
        let left = sp.read().ok().and_then(|after| after.value(setting)).unwrap_or(value);
        before.wrote.retain(|(w, _)| *w != setting);
        before.wrote.push((setting, left));
        Ok((Some(used), self.sync_note(sp, store)))
    }

    /// Start the favourite a clock rule names, once, when its time begins. Says what happened, in every case. A room
    /// that plays is left alone. The volume goes first, under the ceiling, and the note comes before the music.
    fn start_music(&mut self, sp: &dyn Speaker, store: &dyn Store, rule: &Rule) -> Option<String> {
        let start = rule.play.as_ref()?;
        // read again: the profile of this rule (or a group) may have changed the volume since the loop looked
        let Ok(st) = sp.read() else { return Some(unreachable()) };
        let st = &st;
        let (room, name) = (clean_text(&sp.player().room), start.favourite.as_str());
        match sp.now_playing() {
            Ok(np) if ruleplay::busy(&np) => return Some(msg!("auto-play-busy", room = room.as_str(), name = name)),
            Ok(_) => {}
            Err(_) => return Some(unreachable()),
        }
        let entry = match ruleplay::find(sp, name) {
            Ok(Found::Station(entry)) => entry,
            Ok(Found::Queue) => return Some(msg!("auto-play-queue", name = name)),
            Ok(Found::Missing) => return Some(msg!("auto-play-missing", name = name, command = "sonostune favourites")),
            Err(e) => return Some(msg!("auto-play-list-failed", why = crate::i18n::sentence(&e.to_string()))),
        };
        let (volume, warned) = match start.volume {
            Some(level) => match self.set_start_volume(sp, store, st, rule, level) {
                Ok(done) => done,
                Err(e) => {
                    // nothing started: tried again at the next look, as far as the limit allows
                    self.music_due = Some(rule.clone());
                    return Some(e);
                }
            },
            None => (None, None),
        };
        // from here on the speaker's own name for it
        let name = clean_text(&entry.title);
        let name = name.as_str();
        self.played = Some(music_digest(&entry.uri));
        // the note comes before the music: without it nothing is started
        if let Err(why) = self.sync_note_strict(sp, store) {
            self.played = None;
            // tried again at the next look
            self.music_due = Some(rule.clone());
            return Some(recover::refuse_no_note(&why));
        }
        if let Err(e) = sp.play_media(&Media { uri: entry.uri.clone(), meta: entry.meta.clone() }) {
            self.played = None;
            self.sync_note(sp, store);
            return Some(msg!("auto-play-failed", name = name, room = room.as_str(), why = crate::i18n::sentence(&e.to_string())));
        }
        let said = match volume {
            Some(v) => msg!("auto-play-started-volume", name = name, room = room.as_str(), volume = v, because = rule.because()),
            None => msg!("auto-play-started", name = name, room = room.as_str(), because = rule.because()),
        };
        Some(match warned {
            Some(w) => format!("{said} {w}"),
            None => said,
        })
    }

    /// Take apart what a rule grouped, when it is still ours. What can't be done is kept for another try, unless this is the way out.
    fn put_back_group(&mut self, sp: &dyn Speaker, way: Way, now: Duration) -> Option<String> {
        let g = self.grouped.take()?;
        let room = crate::domain::now::clean_text(&sp.player().room);
        let said = match rulegroup::undo(sp, &g, way == Way::Final) {
            Undone::Done => msg!("auto-group-undone"),
            Undone::Nothing => return None,
            Undone::Theirs(mates) if mates.is_empty() => msg!("auto-group-theirs-alone", room = room.as_str()),
            Undone::Theirs(mates) => msg!("auto-group-theirs", room = room.as_str(), rooms = list_and(&mates)),
            Undone::Stuck { left, hand } => {
                if way == Way::Final {
                    self.leftover_group = Some(left);
                    return Some(msg!("auto-group-final-left", room = room.as_str(), hand = hand));
                }
                self.grouped = Some(left);
                self.retry_at = Some(now + RETRY);
                return (!std::mem::replace(&mut self.group_said, true)).then(|| msg!("auto-group-keep-trying", room = room.as_str()));
            }
        };
        self.group_said = false;
        if self.before.is_none() {
            self.retry_at = None;
        }
        Some(said)
    }

    fn put_back_sound(&mut self, sp: &dyn Speaker, store: &dyn Store, undo: bool, seen: Option<&State>, way: Way, now: Duration) -> Option<String> {
        self.active = None;
        self.quiet_since = None;
        self.before.as_ref()?;
        // what the person changed by hand since we last set it is theirs: so read the speaker first
        let current = match seen {
            Some(st) => Some(st.clone()),
            None => {
                let mut got = None;
                for i in 0..if way == Way::Final { 3 } else { 1 } {
                    if i > 0 {
                        sleep(Duration::from_millis(200));
                    }
                    if let Ok(st) = sp.read() {
                        got = Some(st);
                        break;
                    }
                }
                got
            }
        };
        let Some(current) = current else {
            if way == Way::Quick {
                self.retry_at = Some(now + RETRY);
                return None;
            }
            // we can't tell what is theirs, so we write nothing over it
            let before = self.before.take()?;
            let old: Sound = before.sound.iter().filter(|(s, _)| before.touched.contains(s)).copied().collect();
            // the note stays: the next start reads the speaker and puts back what still looks like ours
            self.leftover = Some((old.clone(), before.wrote.clone()));
            return Some(format!("{} {}", msg!("auto-no-read", names = names_of(&old), count = (old.len() as i64)), set_by_hand(&old)));
        };
        if let (true, false) = (undo, self.undo_kept) {
            let _ = store.save_undo(&sp.player().uuid, &current.sound());
            self.undo_kept = true;
        }
        let before = self.before.as_mut()?;
        // speech that is off at another level than before is ours only when it is the level the rule wrote (the switch went
        // off and the level did not follow); the person who switches off at exactly that level cannot be told apart
        let theirs: Vec<Setting> = before.wrote.iter().filter(|(s, v)| current.value(*s).is_some_and(|c| match before.sound.iter().find(|(b, _)| b == s) {
            Some(&(_, was)) if c.level_differs(was) => !c.level_left_behind(was, *v),
            _ => c != *v,
        })).map(|(s, _)| *s).collect();
        let mut left: Sound = before.sound.iter().filter(|(s, _)| before.touched.contains(s) && !theirs.contains(s)).copied().collect();
        // the volume from before comes back, but never above the room's ceiling. When the ceilings can't be read the
        // volume is left where it is (it was held under the ceiling when the rule started), and we say so.
        let mut volume_kept = None;
        // a volume that became fixed meanwhile ignores the write: it is left out
        if current.caps.fixed_volume {
            left.retain(|(s, _)| *s != Setting::Volume);
        }
        if left.iter().any(|(s, _)| *s == Setting::Volume) {
            match ceiling::standing(store, &sp.player().uuid) {
                Ok(own) => ceiling::cap_sound(&mut left, own),
                Err(e) => {
                    left.retain(|(s, _)| *s != Setting::Volume);
                    volume_kept = Some(msg!("auto-volume-kept", why = e.to_string()));
                }
            }
        }
        // music that could not be paused keeps playing: the volume stays where it is, and stays in the note for recover
        let held: Sound = if self.hold_volume {
            let held = left.iter().filter(|(s, _)| *s == Setting::Volume).copied().collect();
            left.retain(|(s, _)| *s != Setting::Volume);
            held
        } else {
            Vec::new()
        };
        // one dropped packet shouldn't leave someone's speaker on the wrong sound
        let waits: &[u64] = if way == Way::Final { &[0, 300, 1000] } else { &[0] };
        for wait in waits {
            sleep(Duration::from_millis(*wait));
            left.retain(|&(s, v)| sp.write(s, v).is_err());
            if left.is_empty() {
                break;
            }
        }
        left.extend(held);
        let keys: Vec<Setting> = left.iter().map(|(s, _)| *s).collect();
        if way == Way::Final && !left.is_empty() {
            self.leftover = Some((left.clone(), before.wrote.iter().filter(|(s, _)| keys.contains(s)).copied().collect()));
        }
        if left.is_empty() || way == Way::Final {
            self.before = None;
            self.undo_kept = false;
            self.retry_at = None;
        } else {
            before.touched = keys.clone();
            before.wrote.retain(|(s, _)| keys.contains(s));
            self.retry_at = Some(now + RETRY);
        }
        if left.is_empty() {
            self.left_said.clear();
            return Some(match volume_kept {
                Some(kept) => format!("{} {kept}", msg!("auto-put-back-done")),
                None => msg!("auto-put-back-done"),
            });
        }
        // trying again every few seconds is not news: say it once per set of leftovers
        if way == Way::Quick && std::mem::replace(&mut self.left_said, keys.clone()) == keys {
            return None;
        }
        if way == Way::Final {
            return Some(format!("{} {}", msg!("auto-final-left", names = names_of(&left), count = (left.len() as i64)), set_by_hand(&left)));
        }
        Some(msg!("auto-keep-trying", names = names_of(&left)))
    }

    /// A job had the room and gave it back: keep our note again, in case the job's took its place.
    pub fn keep_note(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
        if self.switched() {
            self.sync_note(sp, store)
        } else {
            None
        }
    }

    /// The way out without the room: a job still has it, so nothing is written. Says what was not put back. The
    /// loop's note is in a slot the job does not touch, so when it is there the next start puts the sound back.
    pub fn give_up(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
        let before = self.before.take()?;
        let old: Sound = before.sound.iter().filter(|(s, _)| before.touched.contains(s)).copied().collect();
        let room = clean_text(&sp.player().room);
        let (names, count) = (names_of(&old), old.len() as i64);
        if store.load_note(&sp.player().uuid).is_ok_and(|n| n.is_some()) {
            return Some(msg!("auto-lent-kept", room = room.as_str(), names = names, count = count, command = "sonostune recover"));
        }
        Some(format!("{} {}", msg!("auto-lent-left", room = room.as_str(), names = names, count = count), set_by_hand(&old)))
    }

    /// The way out: put the sound back as it was before the first switch, if there was one.
    pub fn finish(&mut self, sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
        self.put_back(sp, store, false, None, Way::Final, Duration::ZERO)
    }

    /// The switch was turned off: put the sound back at once.
    pub fn stand_down(&mut self, sp: &dyn Speaker, store: &dyn Store, now: Duration) -> Option<String> {
        // switching the rules on again inside the time of a rule makes no noise, however soon it is
        self.looked = None;
        if self.retry_at.is_some_and(|t| now < t) {
            return None;
        }
        self.put_back(sp, store, true, None, Way::Quick, now).map(|m| format!("{} {m}", msg!("auto-off-now")))
    }
}

/// The first letter as a capital, for a sentence that is built from lower-case phrases.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Does this rule change nothing on this speaker? It has no status light or button lock the speaker takes, and no profile, or one
/// that sets nothing here. A profile that can't be read is not "nothing": that is told when the rule is applied.
pub fn changes_nothing(rule: &Rule, st: &State, store: &dyn Store) -> bool {
    let no_profile = rule.profile().is_none_or(|name| control::profile_sound(store, name).is_ok_and(|p| !p.iter().any(|(s, _)| st.supports(*s))));
    no_profile && !rule.groups() && !rule.regroup && rule.play.is_none() && rule.switches().iter().all(|&(s, _)| !(st.supports(s) && st.value(s).is_some()))
}

/// "sub, height": the names of the settings.
fn names_of(old: &Sound) -> String {
    let names: Vec<String> = old.iter().map(|(s, _)| s.name()).collect();
    list_comma(&names)
}

/// What to do about settings that were not put back, with the values they had before.
fn set_by_hand(old: &Sound) -> String {
    let each: Vec<String> = old.iter().map(|&(s, v)| s.set_to(v)).collect();
    msg!("auto-set-by-hand", list = list_comma(&each))
}

/// Why a profile sets nothing on this speaker.
#[derive(Clone, Copy)]
enum Unused {
    /// An old file that held only a volume, the status light or the touch lock.
    Empty,
    /// The speaker has none of the settings in it.
    Unsupported,
}

/// A rule names a profile that can't be used. Kept as a type so the window can say the reason in its own words (`control::window_text`).
#[derive(Debug)]
pub struct CantSwitch {
    pub profile: String,
    pub why: Box<dyn std::error::Error + Send + Sync>,
    /// A profile held from the window, not a rule: there is no rule to remove.
    pub hold: bool,
}

impl CantSwitch {
    /// The same message, with the reason as `why` says it.
    pub fn said_with(&self, why: &str) -> String {
        let why = crate::i18n::sentence(why);
        if self.hold {
            msg!("auto-cant-hold", profile = self.profile.as_str(), why = why)
        } else {
            msg!("auto-cant-switch", profile = self.profile.as_str(), why = why)
        }
    }
}

impl std::fmt::Display for CantSwitch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said_with(&self.why.to_string()))
    }
}

impl std::error::Error for CantSwitch {}

/// Everything the loop needs from the outside.
pub struct Env<'a> {
    pub sp: &'a dyn Speaker,
    pub store: &'a dyn Store,
    pub wall: &'a dyn Wall,
    pub clock: &'a dyn Clock,
    pub stop: &'a AtomicBool,
    /// How long to wait for a notice before checking `stop` again.
    pub tick: Duration,
    /// Obey the switch in the window (the command line doesn't).
    pub gated: bool,
    /// The window reads what is said: a trouble is told with its button, not with commands.
    pub window: bool,
    /// Kept up to date with whether anything is switched (so the window can say it is putting the sound back).
    pub switched: Option<&'a AtomicBool>,
    /// The room's lock, which the loop lets go of for a job that asks for the room (a fade, an announcement).
    pub lease: Option<&'a Lease<'a>>,
}

/// Run until `stop` is set, saying what happens. Whatever way it ends, including a
/// bug that panics, the sound from before the first switch is put back.
pub fn run(env: &Env, wake: &mut dyn Wake, say: &mut dyn FnMut(Told)) -> R<()> {
    let mut auto = Auto::default();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| watch(env, &mut auto, wake, say)));
    // the sound is only put back while the room is ours: a job that still has it (we were stopped, and it did not
    // finish in time) is not written over, and we say what was left
    if env.lease.is_none_or(|l| l.reclaim(Duration::ZERO)) {
        if let Some(m) = auto.finish(env.sp, env.store) {
            say(Told::News(m));
        }
    } else if let Some(m) = auto.give_up(env.sp, env.store) {
        say(Told::News(m));
    }
    res.unwrap_or_else(|_| Err(msg!("auto-internal-error").into()))
}

fn watch(env: &Env, auto: &mut Auto, wake: &mut dyn Wake, say: &mut dyn FnMut(Told)) -> R<()> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut on = !env.gated;
    let mut seen_version = None;
    let (mut last_minute, mut last_look) = (None, Instant::now());
    let (mut told, mut told_file): (Option<String>, Option<String>) = (None, None);
    let mut notice = true;
    // the volume ceilings: kept whether or not the rules are switched on
    let mut guard = ceiling::Guard::default();
    let mut dead_job = super::lease::DeadJob::default();
    let mut last_guard: Option<Instant> = None;
    // A note from a loop that died comes first. Until its speaker is put back, nothing new is switched
    // (that would bury the note), and it is tried again every few seconds.
    let (mut recovered, mut try_again, mut told_note): (bool, Option<Instant>, Option<String>) = (false, None, None);
    while !env.stop.load(Ordering::SeqCst) {
        if let Some(lease) = env.lease {
            match lease.make_room(env.stop) {
                Lent::No => {}
                Lent::Back => {
                    // a job that died while it had the room left a note of its own: it is put back first
                    dead_job.look(env.sp, env.store, true, say);
                    // our note was never touched, but is kept again in case it could not be written before. The sound
                    // we switched stays what it was: it was the job's starting point.
                    if let Some(m) = auto.keep_note(env.sp, env.store) {
                        say(Told::News(m));
                    }
                    notice = true;
                }
                Lent::Lost => return Ok(()),
            }
        }
        // a job that died on the room and could not be put back yet (the speaker did not answer) is tried again
        dead_job.look(env.sp, env.store, false, say);
        if let Some(s) = env.switched {
            s.store(auto.switched(), Ordering::SeqCst);
        }
        // The ceilings come first, even while an old note is waiting to be put back: the guard only ever turns a volume
        // down, so it can't bury the note, and what the recovery writes afterwards is looked at again a moment later.
        if notice || last_guard.is_none_or(|t| t.elapsed() >= wake.every(FAST)) {
            last_guard = Some(Instant::now());
            // a rule's ceiling counts only while the rules are on
            for m in guard.look(env.sp, env.store, if on { auto.rule_ceiling() } else { None }) {
                say(Told::News(m));
            }
        }
        if !recovered {
            if try_again.is_none_or(|t| Instant::now() >= t) {
                match recover::recover_locked(env.sp, env.store) {
                    Recovery::Nothing | Recovery::Done(None) => recovered = true,
                    Recovery::Done(Some(m)) => {
                        recovered = true;
                        say(Told::News(m));
                    }
                    Recovery::Pending(m) => {
                        once(&mut told_note, Told::Stuck(m), say);
                        try_again = Some(Instant::now() + RETRY);
                    }
                }
            }
            if !recovered {
                notice = wake.wait(env.tick);
                continue;
            }
        }
        // read again only when the file changed, so a rule added elsewhere counts at once
        let version = env.store.auto_version();
        let mut changed = false;
        if seen_version != Some(version) {
            match env.store.load_auto() {
                Ok(f) => {
                    seen_version = Some(version);
                    told_file = None;
                    let now_on = !env.gated || f.on;
                    changed = now_on != on || f.rules != rules;
                    on = now_on;
                    rules = f.rules;
                }
                Err(e) => once(&mut told_file, Told::News(e.to_string()), say),
            }
        }
        if !on {
            // switched off: nothing runs, and whatever a rule changed is put back at once
            if let Some(m) = auto.stand_down(env.sp, env.store, env.clock.now()) {
                say(Told::News(m));
            }
            notice = wake.wait(env.tick);
            continue;
        }
        let (minute, weekday) = env.wall.when();
        let due = notice || changed || last_minute != Some(minute) || last_look.elapsed() >= wake.every(FAST);
        if due {
            last_minute = Some(minute);
            last_look = Instant::now();
            auto.weekday = weekday;
            match auto.tick(env.sp, env.store, &rules, minute, env.clock.now()) {
                Ok(m) => {
                    told = None;
                    if let Some(m) = m {
                        say(Told::News(m));
                    }
                }
                // the same trouble is said once, not every two seconds
                Err(e) => once(&mut told, Told::News(if env.window { control::window_text(&*e) } else { e.to_string() }), say),
            }
        }
        if let Some(n) = wake.note() {
            say(Told::News(n));
        }
        notice = wake.wait(env.tick);
    }
    Ok(())
}

/// Did the start minute `from` of `rule` pass between the last look that could read the speaker (`prev`) and this one, no
/// more than DEFERRED_MUSIC_MINUTES ago? Only when all of this holds:
/// * the rule was in the list, switched on and the same (window, days and action) at the look before: a rule that was added,
///   edited, imported or switched on since has not "begun" for a start that already passed;
/// * the wall clock and the loop's own time moved by the same amount, give or take two minutes: a clock that jumped (time
///   zone, set by hand, summer time) never makes a start that it jumped over. So a start in the hour that is lost in
///   spring starts nothing, and a clock set back does not start it again;
/// * the loop did not sleep (`prev` is none then, like at the start of the loop or when the rules were switched off and on).
fn start_unseen(rule: &Rule, from: u16, prev: Option<&Look>, minute: u16, now: Duration) -> bool {
    let Some(prev) = prev.filter(|p| p.rules.contains(rule)) else { return false };
    let since = |m: u16| (minute + 1440 - m) % 1440;
    let moved = since(prev.minute);
    let real = now.saturating_sub(prev.at).as_secs() / 60;
    let agree = u64::from(moved).abs_diff(real) <= 2;
    agree && since(from) < moved && since(from) <= DEFERRED_MUSIC_MINUTES
}

/// Say `text` unless it is what was said last.
fn once(last: &mut Option<String>, told: Told, say: &mut dyn FnMut(Told)) {
    let text = told.text().to_string();
    if last.as_deref() != Some(text.as_str()) {
        say(told);
    }
    *last = Some(text);
}

/// Which refusals of a loop that could not take the room are not said.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quiet {
    /// All are said.
    No,
    /// Only one that comes from this sonostune (the window tries again).
    Here,
    /// None.
    All,
}

/// How long a new loop waits for the old one's restore, so it reads the "before" sound only after.
const PREDECESSOR_WAIT: Duration = Duration::from_secs(5);

/// What a person is told when another sonostune already runs the loop for this room.
pub fn already_running(room: &str) -> String {
    msg!("auto-already-running", room = room)
}

/// What a person is told when something else in this sonostune has the room: a measurement, or a loop still putting the sound back.
pub fn busy_here() -> String {
    msg!("auto-busy-here")
}

/// What a person is told when a measurement can't start because automatic profiles run elsewhere.
pub fn cant_measure(room: &str) -> String {
    msg!("auto-cant-measure", room = room)
}

/// How long a measurement waits for the loop before it to put the sound back.
const LOOP_END_WAIT: Duration = Duration::from_secs(10);

/// Before a measurement: take the room's lock, so no automatic loop runs during it, and hold it
/// until the guard is dropped.
pub fn measure_guard(store: &dyn Store, uuid: &str, room: &str) -> R<Box<dyn Send>> {
    // the background service, when it has the room, puts its sound back and lets go for the measurement
    match super::service::lock_for_job(store, uuid)? {
        LockOutcome::Got(guard) => Ok(guard),
        LockOutcome::HeldHere => Err(busy_here().into()),
        LockOutcome::HeldElsewhere => Err(cant_measure(room).into()),
    }
}

/// The window's way in to a measurement: the loop that ran in this window (`loop_end`: it was
/// stopped, and puts the sound back as it ends) must have ended before the room is locked, so the
/// measurement starts only once the sound is back and nothing else writes to the speaker.
pub fn measure_exclusive(store: &dyn Store, uuid: &str, room: &str, loop_end: Option<Receiver<()>>) -> R<Box<dyn Send>> {
    wait_loop_end(loop_end);
    measure_guard(store, uuid, room)
}

/// Wait (up to a limit) for the window's own loop to end and put the sound back. A job that takes the room's lock by
/// itself (the blind test does) waits here first, so the lock is free when it asks.
pub fn wait_loop_end(loop_end: Option<Receiver<()>>) {
    if let Some(end) = loop_end {
        let _ = end.recv_timeout(LOOP_END_WAIT);
    }
}

/// What `Handle::turned` holds: running or ended on its own, turned away by something in this sonostune, or by another.
const TURNED_NOT: u8 = 0;
const TURNED_HERE: u8 = 1;
const TURNED_ELSEWHERE: u8 = 2;

/// The loop on a thread of its own, for the window. Dropping it, or `finish`, stops
/// the loop and waits a moment for the sound to be put back.
pub struct Handle {
    stop: Arc<AtomicBool>,
    done: Option<Receiver<()>>,
    switched: Arc<AtomicBool>,
    /// Another sonostune holds the lock for this room, so this loop never ran.
    /// why the loop was turned away, if it was: one value so a reader never sees half of it
    turned: Arc<AtomicU8>,
    /// The refusal came from something in this very sonostune (a job has the room, a loop is ending): try again later.
    /// `is_done` saw the end once: it stays true, even if the channel then reads as empty for a moment.
    finished: AtomicBool,
}

/// A loop that is putting the sound back on its own thread (what `Handle::release` leaves behind).
/// Once it is seen to be done it stays done.
pub struct Ending {
    rx: Receiver<()>,
    done: AtomicBool,
}

impl Ending {
    pub fn new(rx: Receiver<()>) -> Ending {
        Ending { rx, done: AtomicBool::new(false) }
    }

    /// Done when it said so, or when its thread ended without a word (a crash): nobody waits for a message that can't come.
    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::SeqCst) || {
            let gone = !matches!(self.rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
            if gone {
                self.done.store(true, Ordering::SeqCst);
            }
            gone
        }
    }

    /// Wait up to `wait` for it.
    pub fn wait(&self, wait: Duration) {
        if !self.done.load(Ordering::SeqCst) && !matches!(self.rx.recv_timeout(wait), Err(RecvTimeoutError::Timeout)) {
            self.done.store(true, Ordering::SeqCst);
        }
    }

    /// For the places that wait on a plain receiver.
    pub fn into_receiver(self) -> Receiver<()> {
        self.rx
    }
}

impl Handle {
    /// `after`: the loop that ran before this one, if it is still putting the sound back. We wait
    /// for it (not for ever) and only then take the room's lock and read the sound.
    pub fn start(
        sp: Arc<dyn Speaker>,
        store: Arc<dyn Store>,
        wake: Box<dyn Wake + Send>,
        wall: Arc<dyn Wall>,
        say: Box<dyn FnMut(Told) + Send>,
        after: Option<Receiver<()>>,
    ) -> Handle {
        Handle::start_quiet(sp, store, wake, wall, say, after, Quiet::Here)
    }

    /// The same for the background service: a refusal is never said (the service asks again by itself, and it must not
    /// tell itself that the service has the room).
    pub fn start_silent(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, wake: Box<dyn Wake + Send>, wall: Arc<dyn Wall>, say: Box<dyn FnMut(Told) + Send>, after: Option<Receiver<()>>) -> Handle {
        Handle::start_quiet(sp, store, wake, wall, say, after, Quiet::All)
    }

    fn start_quiet(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, mut wake: Box<dyn Wake + Send>, wall: Arc<dyn Wall>, say: Box<dyn FnMut(Told) + Send>, after: Option<Receiver<()>>, quiet: Quiet) -> Handle {
        Handle::spawn(sp, store, say, after, quiet, move |sp, store, stop, on_air, say, lease| {
            let env = Env { sp, store, wall: &*wall, clock: &SystemClock, stop, tick: Duration::from_millis(250), gated: true, window: matches!(quiet, Quiet::Here), switched: Some(on_air), lease: Some(lease) };
            if let Err(e) = run(&env, &mut *wake, say) {
                say(Told::News(if env.window { control::window_text(&*e) } else { e.to_string() }));
            }
        })
    }

    /// A profile held for a while on a thread of its own (app/hold.rs), for the window. It is a loop like the
    /// others: the room's lock, stopping, and the sound put back before the lock goes.
    pub fn start_hold(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, profile: String, length: Duration, say: Box<dyn FnMut(Told) + Send>, after: Option<Receiver<()>>) -> Handle {
        Handle::spawn(sp, store, say, after, Quiet::No, move |sp, store, stop, on_air, say, _lease| {
            let env = super::hold::Env { sp, store, clock: &SystemClock, stop, tick: Duration::from_millis(250), switched: Some(on_air) };
            if let Err(e) = super::hold::run(&env, &profile, length, &mut super::hold::Nap, say) {
                // a hold is the window's: it says a trouble with its button, not with commands
                say(Told::News(control::window_text(&*e)));
            }
        })
    }

    /// `quiet`: which refusals are not said (the caller tries again later).
    fn spawn(
        sp: Arc<dyn Speaker>,
        store: Arc<dyn Store>,
        mut say: Box<dyn FnMut(Told) + Send>,
        after: Option<Receiver<()>>,
        quiet: Quiet,
        work: impl FnOnce(&dyn Speaker, &dyn Store, &AtomicBool, &AtomicBool, &mut dyn FnMut(Told), &Lease) + Send + 'static,
    ) -> Handle {
        let stop = Arc::new(AtomicBool::new(false));
        let (done_tx, done) = channel();
        let flag = stop.clone();
        let switched = Arc::new(AtomicBool::new(false));
        let on_air = switched.clone();
        let turned = Arc::new(AtomicU8::new(TURNED_NOT));
        let turned_away = turned.clone();
        thread::spawn(move || {
            if let Some(old) = after {
                let _ = old.recv_timeout(PREDECESSOR_WAIT);
            }
            let room = clean_text(&sp.player().room);
            let lock = match store.lock_auto(&sp.player().uuid) {
                Ok(LockOutcome::Got(l)) => l,
                other => {
                    // a room a loop lent to a job is free again in a while, whoever's loop it is
                    let here = matches!(other, Ok(LockOutcome::HeldHere)) || store.room_lent(&sp.player().uuid);
                    turned_away.store(if here { TURNED_HERE } else { TURNED_ELSEWHERE }, Ordering::SeqCst);
                    if !(quiet == Quiet::All || (quiet == Quiet::Here && here)) {
                        say(Told::News(match other {
                            Err(e) => e.to_string(),
                            Ok(LockOutcome::HeldHere) => busy_here(),
                            _ if super::service::running(&*store) => super::service::keeps_room_for_window(&room),
                            _ => already_running(&room),
                        }));
                    }
                    let _ = done_tx.send(());
                    return;
                }
            };
            let lease = Lease::new(&*store, &sp.player().uuid, lock);
            work(&*sp, &*store, &flag, &on_air, &mut *say, &lease);
            // the lock goes only after the sound is back
            drop(lease);
            let _ = done_tx.send(());
        });
        Handle { stop, done: Some(done), switched, turned, finished: AtomicBool::new(false) }
    }

    /// Only the volume ceilings, for the window when the rules are off: a room's ceiling holds whether or not the
    /// switch is on. A note from a run that died is dealt with first, as the rules' loop would. It makes room for
    /// jobs like the others, and does not say a refusal: another sonostune that holds the room keeps the ceilings too,
    /// and a job of this one is tried again by the caller.
    pub fn start_ceilings(sp: Arc<dyn Speaker>, store: Arc<dyn Store>, mut wake: Box<dyn Wake + Send>, say: Box<dyn FnMut(Told) + Send>, after: Option<Receiver<()>>) -> Handle {
        Handle::spawn(sp, store, say, after, Quiet::All, move |sp, store, stop, _on_air, say, lease| {
            match recover::recover_locked(sp, store) {
                Recovery::Nothing | Recovery::Done(None) => {}
                Recovery::Done(Some(m)) => say(Told::News(m)),
                Recovery::Pending(m) => say(Told::Stuck(m)),
            }
            ceiling::run(sp, store, stop, Duration::from_millis(250), &mut *wake, Some(lease), say);
        })
    }

    /// Start only if the switch is on: someone who never turned it on gets no loop and no messages.
    pub fn start_when_on(
        sp: Arc<dyn Speaker>,
        store: Arc<dyn Store>,
        wake: Box<dyn Wake + Send>,
        wall: Arc<dyn Wall>,
        say: Box<dyn FnMut(Told) + Send>,
        after: Option<Receiver<()>>,
    ) -> Option<Handle> {
        store.load_auto().ok().filter(|f| f.on).map(|_| Handle::start(sp, store, wake, wall, say, after))
    }

    /// Has a rule changed the sound, so there is something to put back?
    pub fn switched(&self) -> bool {
        self.switched.load(Ordering::SeqCst)
    }

    /// Was this loop turned away because another sonostune runs one for the room?
    pub fn refused(&self) -> bool {
        self.turned.load(Ordering::SeqCst) != TURNED_NOT
    }

    /// Was it turned away by something in this sonostune, which will be over in a while? The window says nothing then
    /// and tries again, instead of showing its switch as off.
    pub fn refused_here(&self) -> bool {
        self.turned.load(Ordering::SeqCst) == TURNED_HERE
    }

    /// Stop without waiting: the loop puts the sound back on its own thread and says so.
    /// The receiver gets a message when that is done.
    pub fn release(mut self) -> Receiver<()> {
        self.stop.store(true, Ordering::SeqCst);
        self.done.take().unwrap_or_else(|| channel().1)
    }

    /// Stop, and wait (not for ever) until the sound is back.
    pub fn finish(&self) {
        self.finish_within(FINISH_WAIT);
    }

    /// Stop, and wait up to `wait` until the sound is back.
    pub fn finish_within(&self, wait: Duration) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(d) = &self.done {
            let _ = d.recv_timeout(wait);
        }
    }

    /// Ask the loop to stop and put the sound back, and don't wait: `is_done` says when it has.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Has the loop's thread ended? It also has when it crashed, so nobody waits for a message that can't come.
    pub fn is_done(&self) -> bool {
        if self.finished.load(Ordering::SeqCst) {
            return true;
        }
        let done = match &self.done {
            None => true,
            Some(d) => !matches!(d.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
        };
        self.finished.store(done, Ordering::SeqCst);
        done
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.done.is_some() {
            self.finish();
        }
    }
}

// ------------------------------------------------------------ the rules themselves

/// `change_auto` for a change a person asks for: when another copy holds the file, a sentence that says what to do.
fn change_rules<T>(store: &dyn Store, change: impl FnMut(&mut AutoFile) -> R<(T, bool)>) -> R<T> {
    change_auto(store, change).map_err(|e| if e.is::<super::ports::ListBusy>() { msg!("auto-rules-busy").into() } else { e })
}

/// Add a rule from words (`tv 22:00-07:00 Late`) and say what it does.
pub fn add(store: &dyn Store, words: &[&str]) -> R<String> {
    let rule = Rule::parse(words)?;
    if let Action::Profile(name) = &rule.action {
        // a rule that switches to a profile with nothing in it, and does nothing else, could never change anything
        let alone = rule.switches().is_empty() && rule.play.is_none() && rule.ceiling.is_none() && !rule.regroup;
        if control::profile_sound(store, name)?.is_empty() && alone {
            return Err(msg!("auto-add-unused", profile = name.as_str()).into());
        }
    }
    let number = change_rules(store, |file| {
        if file.rules.contains(&rule) {
            return Err(msg!("auto-rule-exists", rule = rule.says()).into());
        }
        file.rules.push(rule.clone());
        Ok((file.rules.len() as i64, true))
    })?;
    Ok(msg!("auto-rule-added", number = number, rule = rule.says()))
}

/// The status light and the button lock a new rule sets: None leaves one alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub light: Option<bool>,
    pub lock: Option<bool>,
}

/// What the window's form says a rule should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice<'a> {
    /// A profile, by name.
    Profile(&'a str),
    /// Join the group of this room.
    Join(&'a str),
    /// Lead a group with these rooms, separated by commas.
    Lead(&'a str),
    /// No profile: a rule that only sets the light or the lock, or a TV rule that only puts the room back in its group.
    Nothing,
}

/// Add a rule from the window's fields: a source, a time window (both times or neither) and a profile.
pub fn add_from_form(store: &dyn Store, trigger: Trigger, from: &str, to: &str, profile: &str) -> R<String> {
    add_rule_from_form(store, trigger, from, to, Choice::Profile(profile), false, Switches::default())
}

/// The same for any kind of rule. `regroup` is for a TV rule: put the room back in its group when it ends.
/// `switches` is the status light and the button lock to set while the rule is in charge;
/// a rule that joins or leads a group has none.
pub fn add_rule_from_form(store: &dyn Store, trigger: Trigger, from: &str, to: &str, what: Choice, regroup: bool, switches: Switches) -> R<String> {
    add_rule_from_form_with_music(store, trigger, from, to, what, regroup, switches, Music::default())
}

/// The music a clock rule starts, as the window's form has it: the name of a favourite and a volume, both as typed.
/// Both empty is no music. A volume without a favourite is a mistake that is told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Music<'a> {
    pub favourite: &'a str,
    pub volume: &'a str,
    /// The volume ceiling the rule sets (`+ceiling`, 1 to 100). Empty is none. A bad number is told by the rule's own check.
    pub ceiling: &'a str,
    /// The form has no "More options" row (nothing is offered under it), so an error must not send the person there.
    pub no_options: bool,
}

/// The same, with the music a clock rule starts.
#[allow(clippy::too_many_arguments)]
pub fn add_rule_from_form_with_music(store: &dyn Store, trigger: Trigger, from: &str, to: &str, what: Choice, regroup: bool, switches: Switches, music: Music) -> R<String> {
    let switches = if matches!(what, Choice::Join(_) | Choice::Lead(_)) { Switches::default() } else { switches };
    let (from, to) = (from.trim(), to.trim());
    let window = match (from.is_empty(), to.is_empty()) {
        (true, true) => None,
        (false, false) => Some(format!("{from}-{to}")),
        _ => return Err(msg!("auto-times-both").into()),
    };
    let mut words = vec![trigger.word()];
    words.extend(window.as_deref());
    match what {
        Choice::Profile(p) if p.trim().is_empty() => return Err(msg!("auto-pick-profile", options = msg!("window-auto-more"), more = if music.no_options { "is-off" } else { "is-on" }).into()),
        Choice::Join(r) | Choice::Lead(r) if r.trim().is_empty() => return Err(msg!("auto-pick-room").into()),
        Choice::Nothing if !regroup && switches == Switches::default() && music.favourite.trim().is_empty() && music.ceiling.trim().is_empty() => return Err(msg!("auto-keep-needs-regroup", checkbox = msg!("window-auto-regroup"), options = msg!("window-auto-more"), more = if music.no_options { "is-off" } else { "is-on" }).into()),
        Choice::Nothing => {}
        Choice::Profile(p) => words.push(p.trim()),
        Choice::Join(r) => words.extend(["+join", r.trim()]),
        Choice::Lead(r) => words.extend(["+lead", r.trim()]),
    }
    let on = |on: bool| if on { "on" } else { "off" };
    if let Some(l) = switches.light {
        words.extend(["+light", on(l)]);
    }
    if let Some(l) = switches.lock {
        words.extend(["+lock", on(l)]);
    }
    if !music.favourite.trim().is_empty() {
        words.extend(["+play", music.favourite.trim()]);
    }
    if !music.volume.trim().is_empty() {
        words.extend(["+volume", music.volume.trim()]);
    }
    if !music.ceiling.trim().is_empty() {
        words.extend(["+ceiling", music.ceiling.trim()]);
    }
    if regroup {
        words.push("+regroup");
    }
    add(store, &words)
}

/// The switch in the window.
pub fn set_switch(store: &dyn Store, on: bool) -> R<String> {
    change_rules(store, |file| {
        file.on = on;
        Ok(((), true))
    })?;
    Ok(if on { msg!("auto-switch-on", service = super::service::INSTALL) } else { msg!("auto-switch-off") })
}

/// Remove rule number `n` (counting from 1, as `list` shows them).
pub fn remove(store: &dyn Store, n: &str) -> R<String> {
    let (nth, gone) = change_rules(store, |file| {
        let nth = n.trim().parse::<usize>().ok().filter(|i| (1..=file.rules.len()).contains(i)).ok_or_else(|| {
            if file.rules.is_empty() {
                msg!("auto-no-rules")
            } else {
                msg!("auto-bad-number", text = n, count = (file.rules.len() as i64))
            }
        })?;
        Ok(((nth, file.rules.remove(nth - 1)), true))
    })?;
    Ok(msg!("auto-rule-removed", number = (nth as i64), rule = gone.says()))
}

/// Remove the rule a person was asked about. The rule is named by its line (what the rules file holds, `Rule::to_line`), not by its place in the
/// list, which another copy of sonostune, the service or the command line may have moved since: it is looked for in the file as it is now.
/// When the rule is gone or changed, nothing is removed. Of two rules that are exactly the same, one goes.
pub fn remove_rule(store: &dyn Store, line: &str) -> R<String> {
    let (at, gone) = change_rules(store, |file| {
        let Some(at) = file.rules.iter().position(|r| r.to_line() == line) else {
            return Err(msg!("auto-rule-changed").into());
        };
        Ok(((at, file.rules.remove(at)), true))
    })?;
    Ok(msg!("auto-rule-removed", number = ((at + 1) as i64), rule = gone.says()))
}

/// The rules as lines for a person. With the speaker's hardware known, a rule it can't
/// use says so.
pub fn list(file: &AutoFile, caps: Option<&Capabilities>) -> Vec<String> {
    let mut lines: Vec<String> = file
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            match caps.and_then(|c| r.not_applicable(c)) {
                Some(why) => msg!("auto-list-line-never", number = ((i + 1) as i64), rule = r.says(), why = why),
                None => msg!("auto-list-line", number = ((i + 1) as i64), rule = r.says()),
            }
        })
        .collect();
    lines.extend(file.unread.iter().map(|l| msg!("auto-unread-line", line = l.as_str())));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeClock, FakeSpeaker, FakeWake, FixedWall, MemStore};
    use crate::domain::{AudioFormat, NowPlaying, Source};

    const MIN: u16 = 12 * 60;

    fn rules(lines: &[&str]) -> Vec<Rule> {
        lines.iter().map(|l| Rule::parse_line(l).unwrap()).collect()
    }
    fn rig() -> (FakeSpeaker, MemStore) {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.format = AudioFormat(59)); // the TV is sending Atmos
        (sp, MemStore::default())
    }
    fn tv_off(sp: &FakeSpeaker) {
        sp.edit(|s| s.format = AudioFormat(0));
    }
    fn music(sp: &FakeSpeaker) {
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Spotify));
    }
    fn at(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }

    #[test]
    fn a_layout_that_cannot_be_read_is_not_a_group_the_person_changed() {
        let r = rules(&["any 06:00-18:00 +join Kitchen"]);
        let held_after = |layout_failing: bool| {
            let (sp, store) = rig();
            tv_off(&sp);
            let mut auto = Auto {
                grouped: Some(GroupJob { was: None, joined: true, moved: Vec::new(), ours: vec!["Kitchen".into()] }),
                active: Some(Active { rule: r[0].clone(), left: Vec::new(), held: false, since: at(0) }),
                ..Auto::default()
            };
            // the room is on its own now: when that is read, someone took it out of the group the rule made
            sp.fail_group_check(layout_failing);
            auto.tick(&sp, &store, &r, MIN, at(10)).unwrap();
            auto.active.as_ref().expect("the rule is still in charge").held
        };
        assert!(held_after(false), "read as alone: changed by someone, left alone from now on");
        assert!(!held_after(true), "not read: nothing is known, so nothing is held back");
    }

    #[test]
    fn a_rule_that_fits_switches_the_profile_and_keeps_an_undo_step() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&["tv late"]), MIN, at(0)).unwrap().unwrap();
        assert_eq!(said, "Switched to 'late' by itself: the TV is on. Undo puts the sound back.");
        assert!(sp.state().night && sp.state().speech != crate::domain::Speech::Off);
        assert!(auto.switched());
        control::undo(&sp, &store).unwrap();
        assert_eq!((sp.state().sub, sp.state().night), (4, false), "the normal undo puts the sound back");
    }

    #[test]
    fn a_rule_that_ends_puts_back_the_speech_level_kept_while_speech_was_off() {
        let (sp, store) = rig();
        sp.edit(|s| s.speech = crate::domain::Speech::OffAt(4));
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!(sp.state().speech, crate::domain::Speech::High);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(10)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap();
        assert!(!auto.switched());
        assert_eq!(sp.state().speech.kept_level(), Some(4), "off, and the level from before the rule");
    }

    #[test]
    fn a_level_write_that_fails_after_the_switch_went_off_is_tried_again_and_not_taken_for_their_change() {
        let (sp, store) = rig();
        sp.edit(|s| s.speech = crate::domain::Speech::OffAt(4));
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(10)).unwrap();
        sp.fail_level_write(true);
        auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap();
        assert_eq!(sp.state().speech, crate::domain::Speech::Off);
        assert_eq!(sp.state().speech.kept_level(), Some(3), "the switch is off, the level write failed");
        assert!(auto.switched(), "still holding the sound from before");
        sp.fail_level_write(false);
        auto.tick(&sp, &store, &r, MIN, at(10) + GRACE + RETRY * 2).unwrap();
        assert_eq!(sp.state().speech.kept_level(), Some(4), "the retry puts the level back");
        assert!(!auto.switched());
    }

    /// The rule writes `line`'s speech over off at level 4, the person then leaves speech off at level 2, the rule ends.
    fn level_after_the_person_changed_it(line: &str) -> (Option<u8>, bool) {
        use crate::domain::Speech;
        let (sp, store) = rig();
        sp.edit(|s| s.speech = Speech::OffAt(4));
        let mut auto = Auto::default();
        let r = rules(&[line]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        sp.edit(|s| s.speech = Speech::OffAt(2));
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(10)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap();
        (sp.state().speech.kept_level(), auto.switched())
    }

    #[test]
    fn a_rule_that_wrote_speech_on_leaves_the_level_the_person_set_while_off() {
        // the rule wrote high (level 3), they left speech off at level 2: theirs, so not put back
        assert_eq!(level_after_the_person_changed_it("tv late"), (Some(2), false));
    }

    #[test]
    fn a_rule_that_wrote_speech_off_leaves_the_level_the_person_set_while_off() {
        // the rule wrote off and left the level at 4; they changed it to 2
        assert_eq!(level_after_the_person_changed_it("tv film"), (Some(2), false));
    }

    #[test]
    fn the_same_rule_does_not_switch_again() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        let writes = sp.writes().len();
        for s in 1..5 {
            assert_eq!(auto.tick(&sp, &store, &r, MIN, at(s)).unwrap(), None);
        }
        assert_eq!(sp.writes().len(), writes);
    }

    #[test]
    fn the_time_window_decides_and_the_first_switch_is_what_comes_back() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv 22:00-07:00 late", "tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!(sp.state().sub, 5, "film in the daytime");
        let said = auto.tick(&sp, &store, &r, 23 * 60, at(60)).unwrap().unwrap();
        assert!(said.contains("'late'") && said.contains("between 22:00 and 07:00"), "{said}");
        assert_eq!((sp.state().sub, sp.state().night), (0, true));
        tv_off(&sp);
        assert_eq!(auto.tick(&sp, &store, &r, 23 * 60, at(100)).unwrap(), None, "wait out the grace period first");
        let said = auto.tick(&sp, &store, &r, 23 * 60, at(100) + GRACE).unwrap().unwrap();
        assert!(said.starts_with("No rule fits any more") && said.contains("before the automatic switch"), "{said}");
        assert_eq!((sp.state().sub, sp.state().night, sp.state().height), (4, false, 2), "the sound from before film, not film's");
        assert!(!auto.switched());
    }

    #[test]
    fn going_back_only_touches_what_the_switches_wrote() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        sp.edit(|s| s.volume = 40); // the TV remote
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(10)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap();
        assert_eq!(sp.state().volume, 40, "the volume was never ours to put back");
        assert!(!sp.writes().contains(&Setting::Volume) && !sp.writes().contains(&Setting::Light));
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn a_short_gap_does_not_undo_and_redo_the_switch() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        let writes = sp.writes().len();
        tv_off(&sp); // paused: "no audio" for a moment
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30)).unwrap(), None);
        sp.edit(|s| s.format = AudioFormat(59));
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(60)).unwrap(), None);
        tv_off(&sp);
        // the clock for the gap starts over: 60 s later is not 90 s of quiet
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(70)).unwrap(), None);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(120)).unwrap(), None);
        assert_eq!(sp.writes().len(), writes, "nothing was written in between");
    }

    #[test]
    fn a_change_by_hand_is_left_alone_until_the_rule_changes() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv 22:00-07:00 late", "tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap(); // film
        sp.edit(|s| s.sub = -3); // the person turns the sub down
        let writes = sp.writes().len();
        for s in 1..4 {
            assert_eq!(auto.tick(&sp, &store, &r, MIN, at(s)).unwrap(), None);
        }
        assert_eq!((sp.state().sub, sp.writes().len()), (-3, writes), "not fought");
        // another rule takes over: that is a new decision
        assert!(auto.tick(&sp, &store, &r, 23 * 60, at(10)).unwrap().unwrap().contains("'late'"));
        assert_eq!(sp.state().sub, 0);
        // and the first sound is still what comes back
        tv_off(&sp);
        auto.tick(&sp, &store, &r, 23 * 60, at(20)).unwrap();
        auto.tick(&sp, &store, &r, 23 * 60, at(20) + GRACE).unwrap();
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn after_it_went_back_the_next_switch_starts_fresh() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(1) + GRACE).unwrap();
        sp.edit(|s| {
            s.sub = 8; // a new sound the person likes
            s.format = AudioFormat(59);
        });
        assert!(auto.tick(&sp, &store, &r, MIN, at(300)).unwrap().is_some(), "a new switch, not a held one");
        assert_eq!(sp.state().sub, 5);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(301)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(301) + GRACE).unwrap();
        assert_eq!(sp.state().sub, 8, "back to the sound from before this switch");
    }

    #[test]
    fn a_rule_for_hardware_the_speaker_lacks_never_fires() {
        let (sp, store) = rig();
        sp.edit(|s| s.caps = Capabilities { tv: false, ..s.caps });
        let mut auto = Auto::default();
        let r = rules(&["tv late", "any film"]);
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
        assert!(said.contains("'film'"), "the TV rule is skipped: {said}");
        let (sp2, store2) = rig();
        sp2.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::LineIn));
        sp2.edit(|s| s.caps = Capabilities { line_in: false, ..s.caps });
        assert_eq!(Auto::default().tick(&sp2, &store2, &rules(&["line-in late"]), MIN, at(0)).unwrap(), None);
        assert!(sp2.writes().is_empty());
        sp2.edit(|s| s.caps = Capabilities { line_in: true, ..s.caps });
        assert!(Auto::default().tick(&sp2, &store2, &rules(&["line-in late"]), MIN, at(0)).unwrap().is_some());
    }

    #[test]
    fn music_and_line_in_rules_follow_the_source() {
        let (sp, store) = rig();
        music(&sp);
        let mut auto = Auto::default();
        let r = rules(&["music music", "line-in party"]);
        assert!(auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap().contains("music is playing"));
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::LineIn));
        assert!(auto.tick(&sp, &store, &r, MIN, at(5)).unwrap().unwrap().contains("'party'"));
        assert_eq!(sp.state().sub, 9);
    }

    #[test]
    fn a_failed_read_changes_nothing() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        let writes = sp.writes().len();
        sp.fail_reads(true);
        // a Wi-Fi blip is not "no rule fits": no going back, however long it lasts
        for s in [10, 200, 4000] {
            assert_eq!(auto.tick(&sp, &store, &r, MIN, at(s)).unwrap_err().to_string(), unreachable());
        }
        sp.fail_reads(false);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(4001)).unwrap(), None);
        assert_eq!((sp.writes().len(), sp.state().night), (writes, true));
        sp.fail_read_answer(true);
        assert!(auto.tick(&sp, &store, &r, MIN, at(4002)).is_err(), "not knowing what plays is not knowing");
    }

    #[test]
    fn a_missing_profile_is_said_once_and_changes_nothing() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv ghost"]);
        let e = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap_err().to_string();
        assert!(e.contains("no profile called 'ghost'") && e.contains("Remove that rule"), "{e}");
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1)).unwrap(), None, "not again every look");
        assert!(sp.writes().is_empty());
        assert!(!auto.switched());
        assert_eq!(auto.finish(&sp, &store), None);
    }

    #[test]
    fn a_saved_profile_works_in_a_rule() {
        let (sp, store) = rig();
        sp.edit(|s| s.sub = -2);
        control::save_profile(&sp, &store, "movie night").unwrap();
        sp.edit(|s| s.sub = 4);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv movie night"]), MIN, at(0)).unwrap();
        assert_eq!(sp.state().sub, -2);
    }

    #[test]
    fn removing_the_rule_that_is_on_puts_the_sound_back_at_once() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        assert_eq!(sp.state().sub, 5);
        let said = auto.tick(&sp, &store, &[], MIN, at(5)).unwrap().unwrap();
        assert!(said.starts_with("That rule is gone."), "{said}");
        assert_eq!(sp.state().sub, 4, "no 90 seconds of waiting for a rule that was taken out");
    }

    #[test]
    fn what_the_person_changed_by_hand_is_never_put_back_over() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!((sp.state().sub, sp.state().height), (5, 3));
        sp.edit(|s| s.sub = -3); // the person turns the sub down
        auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(2)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(2) + GRACE).unwrap();
        assert_eq!(sp.state().sub, -3, "theirs");
        assert_eq!(sp.state().height, 2, "the rest goes back");
        assert!(!sp.writes().iter().skip(8).any(|s| *s == Setting::Sub), "the sub was not written again");
    }

    #[test]
    fn a_hand_change_survives_a_switch_to_a_profile_that_leaves_that_setting_alone() {
        let (sp, store) = rig();
        store.save_profile("plain", &vec![(Setting::Sub, crate::domain::Value::Level(1))]).unwrap();
        let mut auto = Auto::default();
        let r = rules(&["tv 22:00-07:00 plain", "tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!(sp.state().height, 3, "film sets the height");
        sp.edit(|s| s.height = -2); // the person's own
        auto.tick(&sp, &store, &r, 23 * 60, at(10)).unwrap();
        assert_eq!((sp.state().sub, sp.state().height), (1, -2), "plain doesn't touch the height");
        tv_off(&sp);
        auto.tick(&sp, &store, &r, 23 * 60, at(20)).unwrap();
        auto.tick(&sp, &store, &r, 23 * 60, at(20) + GRACE).unwrap();
        assert_eq!(sp.state().height, -2, "still theirs");
        assert_eq!(sp.state().sub, 4, "what we set goes back");
    }

    #[test]
    fn a_switch_that_wrote_nothing_leaves_no_before_and_says_so_once() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv film"]);
        sp.fail_all_writes(true);
        let e = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap_err().to_string();
        assert!(e.contains("didn't take it"), "{e}");
        assert!(!auto.switched(), "no write went through, so there is nothing to put back");
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1)).unwrap(), None, "not tried again every look");
        sp.fail_all_writes(false);
        assert_eq!(auto.finish(&sp, &store), None);
        assert!(sp.writes().is_empty());
        // the speaker is fine again and another rule applies: now it works, with a fresh snapshot
        sp.edit(|s| s.sub = 7);
        assert!(auto.tick(&sp, &store, &rules(&["tv party"]), MIN, at(2)).unwrap().is_some());
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 7);
    }

    #[test]
    fn a_partly_failed_switch_puts_back_only_what_it_changed() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        sp.fail_writes_of(Setting::Height);
        let said = auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.contains("Couldn't set height"), "{said}");
        assert!(auto.switched());
        auto.finish(&sp, &store).unwrap();
        assert_eq!((sp.state().sub, sp.state().height), (4, 2));
        assert!(!sp.writes().iter().skip_while(|s| **s != Setting::Height).skip(1).any(|s| *s == Setting::Height), "height was never written");
    }

    #[test]
    fn what_could_not_be_put_back_is_kept_and_tried_again() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        sp.fail_writes_of(Setting::Sub);
        tv_off(&sp);
        auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
        let said = auto.tick(&sp, &store, &r, MIN, at(1) + GRACE).unwrap().unwrap();
        assert!(said.contains("Couldn't put back sub") && said.contains("We keep trying"), "{said}");
        assert!(auto.switched(), "the sub is still ours to put back");
        assert_eq!((sp.state().sub, sp.state().height), (5, 2), "the rest went back");
        // too soon to try again, and a repeat try with the same leftovers is not news
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(2) + GRACE).unwrap(), None);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1) + GRACE + RETRY).unwrap(), None);
        sp.clear_write_failures();
        let said = auto.tick(&sp, &store, &r, MIN, at(1) + GRACE + RETRY * 2).unwrap().unwrap();
        assert!(said.starts_with("Put the sound back"), "{said}");
        assert_eq!(sp.state().sub, 4);
        assert!(!auto.switched());
    }

    #[test]
    fn a_new_switch_while_something_is_left_does_not_take_a_fresh_snapshot() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        sp.fail_writes_of(Setting::Sub);
        auto.tick(&sp, &store, &[], MIN, at(1)).unwrap(); // the rule is gone: put back at once, the sub fails
        assert!(auto.switched());
        assert_eq!(sp.state().sub, 5);
        sp.clear_write_failures();
        // the TV rule fits again before the retry is due: the first sound (sub 4) is still what comes back
        assert!(auto.tick(&sp, &store, &rules(&["tv party"]), MIN, at(2)).unwrap().unwrap().contains("'party'"));
        assert_eq!(sp.state().sub, 9);
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 4, "not film's 5, which was never the person's sound");
    }

    #[test]
    fn on_the_way_out_a_failed_read_is_tried_again_and_then_nothing_is_written_over_what_we_cannot_check() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        sp.fail_next_reads(2);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.starts_with("Put the sound back"), "the third try read it: {said}");
        assert_eq!(sp.state().sub, 4);

        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(10)).unwrap();
        let writes = sp.writes().len();
        sp.fail_reads(true);
        let said = auto.finish(&sp, &store).unwrap();
        sp.fail_reads(false);
        assert!(said.contains("Couldn't read the speaker") && said.contains("not put back") && said.contains("by hand, or run sonostune undo"), "{said}");
        assert!(said.contains("sub to +4") && !said.contains("keep trying"), "{said}");
        assert_eq!(sp.writes().len(), writes, "nothing written over what could not be checked");
        assert!(!auto.switched(), "the way out is the last chance");
    }

    /// Wait for something the loop thread does. Generous, so a slow machine never fails a test, and loud, so a stuck loop fails here and not three lines later.
    fn wait_until(what: impl Fn() -> bool) {
        let t = Instant::now();
        while !what() {
            assert!(t.elapsed() < Duration::from_secs(10), "gave up waiting for the loop thread");
            sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_loop_in_the_middle_of_a_switch_ends_before_the_measurement_and_starts_again_after() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let (uuid, room) = (sp.player().uuid.clone(), "Fake Room");
        let running = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| running.switched());
        assert_eq!(sp.state().sub, 5, "film is on: the loop is mid-switch");
        // "play the noise" is pressed: the loop is stopped first, and the room is locked once it has ended
        let guard = measure_exclusive(&*store, &uuid, room, Some(running.release())).unwrap();
        assert_eq!(sp.state().sub, 4, "the sound was back before the measurement could start");
        let writes = sp.writes().len();
        // meanwhile no loop can start, and nothing writes to the speaker
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let late = loop_for(&sp, &store, None, said.clone());
        wait_until(|| late.refused());
        wait_until(|| late.refused_here());
        assert!(said.lock().unwrap().is_empty(), "the window says nothing for this refusal and tries again: {:?}", said.lock().unwrap());
        sleep(Duration::from_millis(150));
        assert_eq!(sp.writes().len(), writes, "nothing written during the measurement");
        drop(late);
        // the measurement is over: the lock goes, and the loop starts again
        drop(guard);
        let again = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| again.switched());
        assert_eq!(sp.state().sub, 5, "the rules run again");
        drop(again);
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn a_measurement_is_refused_in_plain_words_while_something_else_has_the_room() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        let (uuid, room) = (sp.player().uuid.clone(), "Fake Room");
        // another sonostune runs the rules
        store.foreign.lock().unwrap().push(uuid.clone());
        let e = measure_guard(&*store, &uuid, room).err().expect("refused").to_string();
        assert_eq!(e, cant_measure(room));
        assert!(e.contains("Another sonostune") && e.contains("keeps a volume ceiling") && e.contains("then measure"), "{e}");
        store.foreign.lock().unwrap().clear();
        // something in this sonostune has it: not "another sonostune"
        let guard = measure_guard(&*store, &uuid, room).unwrap();
        let e = measure_guard(&*store, &uuid, room).err().expect("refused").to_string();
        assert_eq!(e, busy_here());
        assert!(!e.contains("another sonostune") && e.contains("Wait a moment"), "{e}");
        drop(guard);
        assert!(measure_guard(&*store, &uuid, room).is_ok(), "free again");
    }

    #[test]
    fn a_loop_turned_away_by_this_sonostune_and_by_another_say_different_things() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        let uuid = sp.player().uuid.clone();
        with_rules(&store, &[]);
        store.foreign.lock().unwrap().push(uuid.clone());
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let h = loop_for(&sp, &store, None, said.clone());
        wait_until(|| !said.lock().unwrap().is_empty());
        assert!(h.refused());
        assert_eq!(*said.lock().unwrap(), [already_running("Fake Room")]);
        assert!(said.lock().unwrap()[0].contains("Close it, then try again.") && !said.lock().unwrap()[0].contains("service"));
    }

    #[test]
    fn a_loop_turned_away_while_the_background_service_runs_says_the_service_has_the_room() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        let uuid = sp.player().uuid.clone();
        with_rules(&store, &[]);
        store.foreign.lock().unwrap().push(uuid.clone());
        let _service = crate::app::service::take_lock(&*store).unwrap();
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let h = loop_for(&sp, &store, None, said.clone());
        wait_until(|| !said.lock().unwrap().is_empty());
        assert!(h.refused());
        assert_eq!(*said.lock().unwrap(), [crate::app::service::keeps_room_for_window("Fake Room")]);
    }

    #[test]
    fn on_the_way_out_what_was_not_put_back_is_said_with_its_old_value_and_never_retried() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        sp.fail_writes_of(Setting::Sub);
        sp.fail_writes_of(Setting::Height);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.starts_with("Couldn't put back the sound: sub, height were not put back."), "{said}");
        assert!(said.ends_with("Set sub to +4, height to +2 by hand, or run sonostune undo."), "{said}");
        assert!(!said.contains("keep trying"), "{said}");
        assert!(!auto.switched(), "nothing is kept for later: this is the end");
        assert_eq!(auto.finish(&sp, &store), None);
    }

    #[test]
    fn a_by_hand_change_is_also_kept_on_the_way_out() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        sp.edit(|s| s.sub = -3);
        auto.finish(&sp, &store).unwrap();
        assert_eq!((sp.state().sub, sp.state().height), (-3, 2));
    }

    #[test]
    fn leaving_without_a_switch_writes_nothing() {
        let (sp, _) = rig();
        assert_eq!(Auto::default().finish(&sp, &MemStore::default()), None);
        assert!(sp.writes().is_empty());
    }

    // ---------------------------------------------------------- every way out of the loop

    fn env<'a>(sp: &'a FakeSpeaker, store: &'a MemStore, wall: &'a FixedWall, clock: &'a FakeClock, stop: &'a AtomicBool) -> Env<'a> {
        Env { sp, store, wall, clock, stop, tick: Duration::from_millis(1), gated: false, window: false, switched: None, lease: None }
    }
    fn with_rules(store: &MemStore, lines: &[&str]) {
        store.save_auto(&AutoFile { on: true, rules: rules(lines), unread: vec![] }).unwrap();
    }

    #[test]
    fn stopping_with_ctrl_c_puts_the_sound_back() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                assert_eq!(sp.state().sub, 5);
                stop.store(true, Ordering::SeqCst); // Ctrl-C
            }
            said.push(m);
        })
        .unwrap();
        assert_eq!(sp.state().sub, 4);
        assert!(said.last().unwrap().starts_with("Put the sound back"), "{said:?}");
    }

    #[test]
    fn the_loop_reads_the_day_of_the_week_from_the_wall_for_a_rule_with_days() {
        let (sp, store) = rig();
        with_rules(&store, &["any film +days sat"]);
        // a Saturday: the rule fits, and it is switched
        let (wall, clock, stop) = (FixedWall::at(MIN).on(6), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                stop.store(true, Ordering::SeqCst);
            }
            said.push(m);
        })
        .unwrap();
        assert!(said.iter().any(|m| m.starts_with("Switched")), "{said:?}");
        assert_eq!(sp.state().sub, 4, "and put back on the way out");
    }

    #[test]
    fn the_loop_switches_back_by_itself_when_the_tv_goes_off() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::advancing(&clock, GRACE / 3), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                tv_off(&sp);
            } else if m.starts_with("No rule fits") {
                stop.store(true, Ordering::SeqCst);
            }
            said.push(m);
        })
        .unwrap();
        assert_eq!(sp.state().sub, 4);
        assert_eq!(said.len(), 2, "no second 'put back' on the way out: {said:?}");
    }

    #[test]
    fn an_unreachable_speaker_is_said_once_and_stopping_says_what_was_left() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        let mut waited = 0;
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                sp.fail_reads(true);
            } else if m == unreachable() {
                waited += 1;
                // a few more looks pass before the person gives up
                if waited == 1 {
                    std::thread::sleep(Duration::from_millis(30));
                    stop.store(true, Ordering::SeqCst);
                }
            }
            said.push(m);
        })
        .unwrap();
        assert_eq!(said.iter().filter(|m| **m == unreachable()).count(), 1, "{said:?}");
        sp.fail_reads(false);
        assert_eq!(sp.state().sub, 5, "it couldn't check what is the person's, so it left the sound alone");
        assert!(said.iter().any(|m| m.contains("Couldn't read the speaker") && m.contains("by hand")), "{said:?}");
    }

    #[test]
    fn a_panic_inside_still_puts_the_sound_back() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut boom = true;
        let mut said = Vec::new();
        let res = run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") && std::mem::take(&mut boom) {
                panic!("a bug in the code that says things");
            }
            said.push(m);
        });
        assert!(res.unwrap_err().to_string().contains("internal error"));
        assert_eq!(sp.state().sub, 4);
        assert!(said.iter().any(|m| m.starts_with("Put the sound back")), "{said:?}");
    }

    #[test]
    fn the_window_switch_off_means_no_rules_and_the_sound_goes_back() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut gated = env(&sp, &store, &wall, &clock, &stop);
        gated.gated = true;
        run(&gated, &mut FakeWake::advancing(&clock, GRACE / 3), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                let mut f = store.load_auto().unwrap();
                f.on = false;
                store.save_auto(&f).unwrap();
            } else if m.starts_with("Automatic profiles are off.") {
                stop.store(true, Ordering::SeqCst);
            }
        })
        .unwrap();
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn switching_off_puts_the_sound_back_at_once_without_any_waiting() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut gated = env(&sp, &store, &wall, &clock, &stop);
        gated.gated = true;
        let mut said = Vec::new();
        run(&gated, &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                let mut f = store.load_auto().unwrap();
                f.on = false;
                store.save_auto(&f).unwrap();
            } else if m.starts_with("Automatic profiles are off.") {
                stop.store(true, Ordering::SeqCst);
            }
            said.push(m);
        })
        .unwrap();
        assert_eq!(clock.now(), Duration::ZERO, "the clock never moved, so no grace was waited");
        assert_eq!(sp.state().sub, 4);
        assert_eq!(said.len(), 2, "{said:?}");
    }

    #[test]
    fn while_the_switch_is_off_nothing_is_read_written_or_said() {
        let (sp, store) = rig();
        store.save_auto(&AutoFile { on: false, rules: rules(&["tv film"]), unread: vec![] }).unwrap();
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut gated = env(&sp, &store, &wall, &clock, &stop);
        gated.gated = true;
        let mut looks = 0;
        struct Count<'a>(&'a AtomicBool, &'a mut u32);
        impl Wake for Count<'_> {
            fn wait(&mut self, _: Duration) -> bool {
                *self.1 += 1;
                if *self.1 == 20 {
                    self.0.store(true, Ordering::SeqCst);
                }
                false
            }
        }
        let mut said = Vec::new();
        run(&gated, &mut Count(&stop, &mut looks), &mut |m| said.push(m.text().to_string())).unwrap();
        assert!(said.is_empty() && sp.writes().is_empty(), "{said:?}");
        assert_eq!(store.auto_loads.load(Ordering::SeqCst), 1, "the file is read once, not on every look");
    }

    #[test]
    fn no_loop_is_started_for_someone_who_never_switched_it_on() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        store.save_auto(&AutoFile { on: false, rules: rules(&["tv film"]), unread: vec![] }).unwrap();
        let (_tx, rx) = channel();
        let h = Handle::start_when_on(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(|_| {}), None);
        assert!(h.is_none());
        set_switch(&*store, true).unwrap();
        let (_tx, rx) = channel();
        let h = Handle::start_when_on(sp, store, Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(|_| {}), None);
        assert!(h.is_some());
    }

    #[test]
    fn releasing_the_loop_does_not_wait_and_the_loop_thread_puts_the_sound_back() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let (_tx, rx) = channel();
        let said = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let handle = Handle::start(sp.clone(), store, Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(move |m| log.lock().unwrap().push(m.text().to_string())), None);
        wait_until(|| handle.switched());
        assert!(handle.switched());
        let done = handle.release();
        done.recv_timeout(Duration::from_secs(5)).expect("the loop thread finished");
        assert_eq!(sp.state().sub, 4);
        assert!(said.lock().unwrap().iter().any(|m| m.starts_with("Put the sound back")), "{:?}", said.lock().unwrap());
    }

    fn loop_for(sp: &Arc<FakeSpeaker>, store: &Arc<MemStore>, after: Option<Receiver<()>>, said: Arc<std::sync::Mutex<Vec<String>>>) -> Handle {
        let (_tx, rx) = channel();
        Handle::start(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(move |m| said.lock().unwrap().push(m.text().to_string())), after)
    }

    #[test]
    fn a_second_loop_for_the_same_room_is_refused_with_a_plain_sentence() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let first = loop_for(&sp, &store, None, said.clone());
        wait_until(|| first.switched());
        let second_said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let second = loop_for(&sp, &store, None, second_said.clone());
        wait_until(|| second.refused() && second.refused_here());
        assert!(second_said.lock().unwrap().is_empty(), "the holder is in this process: the window tries again and says nothing");
        assert!(!first.refused());
        assert!(store.load_auto().unwrap().on, "turning a loop away doesn't touch the switch the other one runs on");
        drop(second);
        assert_eq!(sp.state().sub, 5, "the refused one touched nothing, and the first still runs");
        drop(first);
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn a_clock_alarm_does_not_put_back_a_live_loops_or_a_live_measurements_switch() {
        use crate::app::clock::{apply_due, Outcome};
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let first = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| first.switched());
        let uuid = sp.player().uuid.clone();
        assert!(store.note_text(&uuid).is_some(), "the loop keeps its note while it holds the sound");
        // no clock rule is due and none is held, but there is a note: the loop has the room, so the alarm leaves it alone
        let out = apply_due(&*sp, &*store, 12 * 60, recover::unix_now());
        assert!(matches!(out, Outcome::Busy(_)), "{out:?}");
        assert_eq!(sp.state().sub, 5, "the loop's profile is still on");
        assert!(store.note_text(&uuid).is_some());
        drop(first);
        assert_eq!(sp.state().sub, 4);
        // a measurement holds the room by the same lock for as long as its note lives
        let _measuring = measure_guard(&*store, &uuid, "Fake Room").unwrap();
        store.put_note_text(&uuid, &store_note_text());
        let out = apply_due(&*sp, &*store, 12 * 60, recover::unix_now());
        assert!(matches!(out, Outcome::Busy(_)), "{out:?}");
        assert!(store.note_text(&uuid).is_some(), "left alone");
    }

    /// An auto note as a run that is still going would have written it.
    fn store_note_text() -> String {
        use crate::domain::note::{Job, Note};
        Note { room: FakeSpeaker::new().player().uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Auto { before: vec![], wrote: vec![], group: None, played: None } }.to_text()
    }

    #[test]
    fn the_room_lock_is_let_go_of_when_the_loop_ends() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        with_rules(&store, &[]);
        let uuid = sp.player().uuid.clone();
        let handle = loop_for(&sp, &store, None, Arc::default());
        // look without trying for the lock: a try would hold it for a moment and turn the loop away
        wait_until(|| store.lock_held(&uuid));
        drop(handle);
        assert!(!store.lock_held(&uuid), "free again once it has ended");
        assert!(store.lock_auto(&uuid).unwrap().got().is_some(), "and it can be taken");
    }

    #[test]
    fn a_new_loop_waits_for_the_old_ones_restore_before_it_reads_the_before_sound() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let old = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| old.switched());
        assert_eq!(sp.state().sub, 5);
        // re-picking the same room: the old loop is released and the new one starts straight away
        let restoring = old.release();
        let new = loop_for(&sp, &store, Some(restoring), Arc::default());
        wait_until(|| new.switched());
        assert!(new.switched());
        drop(new);
        assert_eq!(sp.state().sub, 4, "back to the real sound, not film's: the new loop never saw film as 'before'");
    }

    #[test]
    fn a_rules_file_that_cannot_be_read_for_a_while_keeps_the_last_good_rules() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut gated = env(&sp, &store, &wall, &clock, &stop);
        gated.gated = true;
        let mut said = Vec::new();
        let mut looks = 0;
        struct Flaky<'a>(&'a MemStore, &'a AtomicBool, &'a mut u32);
        impl Wake for Flaky<'_> {
            fn wait(&mut self, _: Duration) -> bool {
                *self.2 += 1;
                match *self.2 {
                    1 => {
                        self.0.fail_auto_loads.store(true, Ordering::SeqCst);
                        // the file changes too, so it is read (and fails) at the next look
                        let mut f = self.0.load_auto().unwrap_or_default();
                        f.rules.clear();
                        self.0.save_auto(&f).unwrap();
                    }
                    8 => self.1.store(true, Ordering::SeqCst),
                    _ => {}
                }
                std::thread::sleep(Duration::from_millis(1));
                true
            }
        }
        run(&gated, &mut Flaky(&store, &stop, &mut looks), &mut |m| said.push(m.text().to_string())).unwrap();
        assert!(said.iter().any(|m| m.starts_with("Switched")), "{said:?}");
        assert!(!said.iter().any(|m| m.starts_with("Automatic profiles are off") || m.contains("gone")), "an unreadable file is not 'off': {said:?}");
        assert_eq!(said.iter().filter(|m| m.contains("can't read")).count(), 1, "said once: {said:?}");
        assert_eq!(sp.state().sub, 4, "put back on the way out, not before");
    }

    #[test]
    fn switching_room_puts_the_old_rooms_sound_back_and_starts_on_the_new_one() {
        let store = Arc::new(MemStore::default());
        with_rules(&store, &["tv film"]);
        let (a, b) = (Arc::new(FakeSpeaker::new()), Arc::new(FakeSpeaker::with_room("Kitchen")));
        for s in [&a, &b] {
            s.edit(|st| st.format = AudioFormat(59));
        }
        let start = |sp: &Arc<FakeSpeaker>| {
            let (_tx, rx) = channel();
            Handle::start(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(|_| {}), None)
        };
        let wait_for = |sp: &FakeSpeaker, sub: i64| {
            wait_until(|| sp.state().sub == sub);
        };
        let first = start(&a);
        wait_for(&a, 5);
        assert_eq!(a.state().sub, 5);
        drop(first); // "switch room" drops the session
        assert_eq!(a.state().sub, 4, "back before the drop returns");
        let second = start(&b);
        wait_for(&b, 5);
        assert_eq!(b.state().sub, 5);
        drop(second);
        assert_eq!(b.state().sub, 4);
    }

    #[test]
    fn a_rule_added_while_it_runs_counts_at_once() {
        let (sp, store) = rig();
        with_rules(&store, &[]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut looks = 0;
        struct AddLater<'a>(&'a MemStore, &'a mut i32);
        impl Wake for AddLater<'_> {
            fn wait(&mut self, _: Duration) -> bool {
                *self.1 += 1;
                if *self.1 == 3 {
                    add(self.0, &["tv", "film"]).unwrap();
                }
                std::thread::sleep(Duration::from_millis(1));
                false
            }
        }
        run(&env(&sp, &store, &wall, &clock, &stop), &mut AddLater(&store, &mut looks), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                assert_eq!(sp.state().sub, 5, "film is on when it is said");
                stop.store(true, Ordering::SeqCst);
            }
        })
        .unwrap();
        assert!(looks >= 3);
        assert_eq!(sp.state().sub, 4, "put back on the way out");
        assert!(sp.writes().contains(&Setting::Height), "film was applied in between");
    }

    #[test]
    fn closing_the_window_puts_the_sound_back_before_it_returns() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let (tx, rx) = channel();
        let said = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let handle = Handle::start(
            sp.clone(),
            store.clone(),
            Box::new(Channel::new(rx, Pace::default())),
            Arc::new(FixedWall::at(MIN)),
            Box::new(move |m| log.lock().unwrap().push(m.text().to_string())),
            None,
        );
        let _ = tx.send(());
        wait_until(|| sp.state().sub == 5);
        assert_eq!(sp.state().sub, 5, "the rule switched the profile");
        drop(handle); // the window closes, or the room is switched
        assert_eq!(sp.state().sub, 4);
        assert!(said.lock().unwrap().iter().any(|m| m.starts_with("Put the sound back")));
    }

    #[test]
    fn the_window_switch_off_does_nothing_until_it_is_on() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        store.save_auto(&AutoFile { on: false, rules: rules(&["tv film"]), unread: vec![] }).unwrap();
        let (_tx, rx) = channel();
        let handle = Handle::start(sp.clone(), store, Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(|_| {}), None);
        sleep(Duration::from_millis(400));
        drop(handle);
        assert!(sp.writes().is_empty());
    }

    // ---------------------------------------------------------- the rules file

    #[test]
    fn the_window_form_makes_rules_that_group_and_asks_for_what_is_missing() {
        let store = MemStore::default();
        let said = add_rule_from_form(&store, Trigger::Any, "06:55", "07:30", Choice::Lead("Kitchen, Office"), false, Switches::default()).unwrap();
        assert!(said.contains("between 06:55 and 07:30, lead a group with Kitchen and Office"), "{said}");
        add_rule_from_form(&store, Trigger::Tv, "", "", Choice::Profile("Film"), true, Switches::default()).unwrap();
        add_rule_from_form(&store, Trigger::Music, "", "", Choice::Join("Den"), false, Switches::default()).unwrap();
        let lines: Vec<String> = store.load_auto().unwrap().rules.iter().map(|r| r.to_line()).collect();
        assert_eq!(lines, ["any 06:55-07:30 +lead Kitchen, Office", "tv Film +regroup", "music +join Den"]);
        assert!(add_rule_from_form(&store, Trigger::Any, "", "", Choice::Join("  "), false, Switches::default()).unwrap_err().to_string().contains("name of the room"));
        assert!(add_rule_from_form(&store, Trigger::Tv, "", "", Choice::Join("Den"), false, Switches::default()).unwrap_err().to_string().contains("loses the TV sound"));
        assert!(add_rule_from_form(&store, Trigger::Any, "", "", Choice::Profile(""), false, Switches::default()).unwrap_err().to_string().contains("Pick a profile"));
    }

    #[test]
    fn the_form_makes_a_tv_rule_that_only_puts_the_room_back() {
        let store = MemStore::default();
        add_rule_from_form(&store, Trigger::Tv, "", "", Choice::Nothing, true, Switches::default()).unwrap();
        assert_eq!(store.load_auto().unwrap().rules[0].to_line(), "tv +regroup");
        let e = add_rule_from_form(&store, Trigger::Tv, "", "", Choice::Nothing, false, Switches::default()).unwrap_err().to_string();
        assert!(e.contains("tick 'put the room back in the group it was in'"), "{e}");
    }

    #[test]
    fn the_list_says_what_group_rules_do() {
        let store = MemStore::default();
        add(&store, &["any", "06:55-07:30", "+join", "Kitchen"]).unwrap();
        let lines = list(&store.load_auto().unwrap(), None);
        assert_eq!(lines, ["1. between 06:55 and 07:30, join the group of Kitchen"]);
    }

    #[test]
    fn rules_are_added_listed_and_removed_by_number() {
        let store = MemStore::default();
        let said = add(&store, &["tv", "22:00-07:00", "Late"]).unwrap();
        assert!(said.starts_with("Added rule 1: when the TV is on, between 22:00 and 07:00, use Late."), "{said}");
        add(&store, &["any", "film"]).unwrap();
        let lines = list(&store.load_auto().unwrap(), None);
        assert_eq!(lines, ["1. when the TV is on, between 22:00 and 07:00, use Late", "2. always, use film"]);
        assert!(remove(&store, "1").unwrap().starts_with("Removed rule 1"));
        assert_eq!(list(&store.load_auto().unwrap(), None), ["1. always, use film"]);
    }

    #[test]
    fn a_tv_rule_that_is_on_and_removed_by_its_line_puts_the_sound_back() {
        let (sp, store) = rig();
        with_rules(&store, &["tv late"]);
        let line = store.load_auto().unwrap().rules[0].to_line();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &store.load_auto().unwrap().rules, MIN, at(0)).unwrap().unwrap();
        assert!(sp.state().night, "the TV rule is on");
        // the person removes the rule that is on now, as the phone's question does; the loop reads the file again
        remove_rule(&store, &line).unwrap();
        let rules = store.load_auto().unwrap().rules;
        assert!(rules.is_empty());
        let mut said = Vec::new();
        for secs in [1, 2, 3] {
            said.extend(auto.tick(&sp, &store, &rules, MIN, at(secs) + GRACE).unwrap());
        }
        assert_eq!((sp.state().sub, sp.state().night), (4, false), "the sound from before is back: {said:?}");
        assert!(!auto.switched());
    }

    #[test]
    fn the_rule_that_was_asked_about_is_the_one_removed_whatever_moved_in_the_list() {
        let store = MemStore::default();
        add(&store, &["tv", "late"]).unwrap();
        add(&store, &["any", "film"]).unwrap();
        let asked = store.load_auto().unwrap().rules[1].to_line();
        // while the question is open another copy puts a rule in front: the place of the asked rule moves from 2 to 3
        let mut file = store.load_auto().unwrap();
        file.rules.insert(0, Rule::parse_line("music night").unwrap());
        store.save_auto(&file).unwrap();
        assert!(remove_rule(&store, &asked).unwrap().starts_with("Removed rule 3"));
        assert_eq!(list(&store.load_auto().unwrap(), None), ["1. when music is playing, use night", "2. when the TV is on, use late"]);
    }

    #[test]
    fn a_rule_that_is_gone_or_changed_removes_nothing_and_says_so() {
        let store = MemStore::default();
        add(&store, &["tv", "late"]).unwrap();
        add(&store, &["any", "film"]).unwrap();
        let asked = store.load_auto().unwrap().rules[0].to_line();
        // changed: the same place now holds another rule
        let mut file = store.load_auto().unwrap();
        file.rules[0] = Rule::parse_line("music night").unwrap();
        store.save_auto(&file).unwrap();
        let before = store.load_auto().unwrap().rules;
        let said = remove_rule(&store, &asked).unwrap_err().to_string();
        assert!(said.contains("nothing was removed"), "{said}");
        assert_eq!(store.load_auto().unwrap().rules, before);
        // gone: asked twice, the second finds nothing
        let second = store.load_auto().unwrap().rules[1].to_line();
        remove_rule(&store, &second).unwrap();
        let before = store.load_auto().unwrap().rules;
        assert!(remove_rule(&store, &second).is_err());
        assert_eq!(store.load_auto().unwrap().rules, before);
        // an empty file
        let empty = MemStore::default();
        assert!(remove_rule(&empty, &asked).is_err());
    }

    #[test]
    fn of_two_rules_that_are_exactly_the_same_one_goes() {
        let store = MemStore::default();
        add(&store, &["any", "film"]).unwrap();
        // `add` refuses a copy, but a file edited by hand can hold two
        let mut file = store.load_auto().unwrap();
        file.rules.push(file.rules[0].clone());
        store.save_auto(&file).unwrap();
        let asked = store.load_auto().unwrap().rules[0].to_line();
        remove_rule(&store, &asked).unwrap();
        assert_eq!(store.load_auto().unwrap().rules.len(), 1);
        remove_rule(&store, &asked).unwrap();
        assert!(store.load_auto().unwrap().rules.is_empty());
    }

    #[test]
    fn the_window_form_makes_the_same_rules() {
        let store = MemStore::default();
        add_from_form(&store, Trigger::Tv, " 22:00", "07:00 ", "Late").unwrap();
        add_from_form(&store, Trigger::Music, "", "", "film").unwrap();
        assert_eq!(list(&store.load_auto().unwrap(), None), ["1. when the TV is on, between 22:00 and 07:00, use Late", "2. when music is playing, use film"]);
        for (from, to, profile, why) in [("22:00", "", "late", "both times"), ("", "07:00", "late", "both times"), ("", "", "  ", "Pick a profile"), ("25:00", "07:00", "late", "24-hour")] {
            let e = add_from_form(&store, Trigger::Any, from, to, profile).unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        }
        assert_eq!(store.load_auto().unwrap().rules.len(), 2, "nothing half added");
    }

    #[test]
    fn the_switch_is_kept_and_leaves_the_rules_alone() {
        let store = MemStore::default();
        add(&store, &["tv", "late"]).unwrap();
        assert!(set_switch(&store, true).unwrap().contains("are on"));
        assert!(store.load_auto().unwrap().on);
        assert!(set_switch(&store, false).unwrap().contains("are off"));
        let f = store.load_auto().unwrap();
        assert!(!f.on);
        assert_eq!(f.rules.len(), 1);
    }

    /// The rules file is in use by another sonostune (its lock is held): the change is turned away and the file is as it was.
    fn busy_store(rules: &[&str]) -> MemStore {
        let store = MemStore::default();
        store.save_auto(&AutoFile { on: true, rules: rules.iter().map(|l| Rule::parse_line(l).unwrap()).collect(), unread: Vec::new() }).unwrap();
        store.foreign.lock().unwrap().push(crate::app::ports::AUTO_LIST.to_string());
        store
    }

    #[test]
    fn switching_the_rules_off_or_adding_a_rule_waits_for_the_lock_and_changes_nothing_while_it_is_held() {
        let store = busy_store(&["tv late"]);
        let before = store.load_auto().unwrap().to_text();
        let e = set_switch(&store, false).unwrap_err();
        assert!(e.to_string().ends_with("Wait a moment and try again."), "{e}");
        let e = add(&store, &["music", "late"]).unwrap_err();
        assert!(e.to_string().ends_with("Wait a moment and try again."), "{e}");
        assert_eq!(store.load_auto().unwrap().to_text(), before);
    }

    #[test]
    fn removing_a_rule_waits_for_the_lock_and_changes_nothing_while_it_is_held() {
        let store = busy_store(&["tv late", "music night"]);
        let before = store.load_auto().unwrap().to_text();
        assert!(remove(&store, "1").unwrap_err().to_string().ends_with("Wait a moment and try again."));
        assert!(remove_rule(&store, "music night").unwrap_err().to_string().ends_with("Wait a moment and try again."));
        assert_eq!(store.load_auto().unwrap().to_text(), before);
    }

    #[test]
    fn a_change_to_the_rules_gets_the_lock_and_gives_it_back() {
        let store = MemStore::default();
        add(&store, &["tv", "late"]).unwrap();
        set_switch(&store, true).unwrap();
        remove(&store, "1").unwrap();
        assert!(store.foreign.lock().unwrap().is_empty());
        assert!(store.load_auto().unwrap().rules.is_empty() && store.load_auto().unwrap().on);
    }

    #[test]
    fn bad_rules_and_numbers_say_what_to_do() {
        let store = MemStore::default();
        assert!(add(&store, &["tv", "ghost"]).unwrap_err().to_string().contains("no profile called 'ghost'"));
        assert!(add(&store, &["radio", "late"]).unwrap_err().to_string().contains("tv, atmos, surround, stereo, music, line-in or any"));
        assert!(add(&store, &["tv", "late"]).is_ok());
        assert!(add(&store, &["tv", "late"]).unwrap_err().to_string().contains("already there"));
        for bad in ["0", "2", "x", "-1", ""] {
            let e = remove(&store, bad).unwrap_err().to_string();
            assert!(e.contains("from 1 to 1") && e.contains("auto list"), "{bad:?}: {e}");
        }
        remove(&store, "1").unwrap();
        assert_eq!(remove(&store, "1").unwrap_err().to_string(), "There are no rules to remove.");
    }

    #[test]
    fn the_list_marks_rules_the_speaker_cannot_use_and_lines_it_could_not_read() {
        let mut file = AutoFile::from_text("tv late\nline-in film\nmusic party\nbroken line");
        let none = Capabilities { tv: false, line_in: false, ..Capabilities::default() };
        let lines = list(&file, Some(&none));
        assert_eq!(lines[0], "1. when the TV is on, use late (never fires: this speaker has no TV input)");
        assert_eq!(lines[1], "2. when the line-in is playing, use film (never fires: this speaker has no line-in)");
        assert_eq!(lines[2], "3. when music is playing, use party");
        assert!(lines[3].contains("Couldn't read this line") && lines[3].ends_with("broken line"));
        file.unread.clear();
        assert_eq!(list(&file, Some(&Capabilities::default()))[0], "1. when the TV is on, use late");
    }

    #[test]
    fn a_hand_edited_line_survives_adding_a_rule() {
        let store = MemStore::default();
        store.save_auto(&AutoFile::from_text("tv late\nsomething odd")).unwrap();
        add(&store, &["any", "film"]).unwrap();
        assert_eq!(store.load_auto().unwrap().unread, ["something odd"]);
        remove(&store, "1").unwrap();
        assert_eq!(store.load_auto().unwrap().unread, ["something odd"]);
    }

    #[test]
    fn a_notice_wakes_the_window_loop_and_a_burst_is_one() {
        let (tx, rx) = channel();
        let mut w = Channel::new(rx, Pace::default());
        assert!(!w.wait(Duration::from_millis(1)));
        for _ in 0..5 {
            tx.send(()).unwrap();
        }
        assert!(w.wait(Duration::from_millis(1)));
        assert!(!w.wait(Duration::from_millis(1)), "one wake-up for the burst");
        drop(tx);
        assert!(!w.wait(Duration::from_millis(1)), "a closed window is not a notice");
    }

    #[test]
    fn the_loop_can_be_stopped_without_waiting_and_says_when_the_sound_is_back() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let handle = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| handle.switched());
        assert!(handle.switched() && !handle.is_done(), "running, so the window must not close yet");
        handle.stop();
        wait_until(|| handle.is_done());
        assert!(handle.is_done());
        assert_eq!(sp.state().sub, 4, "the sound is back when it says it is done");
        assert!(handle.is_done(), "and it stays done once the message was taken");
    }

    #[test]
    fn a_loop_that_crashed_counts_as_done_so_the_window_can_close() {
        let (tx, rx) = channel::<()>();
        drop(tx); // the thread ended without a word
        let handle = Handle { stop: Arc::default(), done: Some(rx), switched: Arc::default(), turned: Arc::default(), finished: AtomicBool::new(false) };
        assert!(handle.is_done());
        let (_keep, rx) = channel::<()>();
        let mut handle = Handle { stop: Arc::default(), done: Some(rx), switched: Arc::default(), turned: Arc::default(), finished: AtomicBool::new(false) };
        assert!(!handle.is_done(), "still running");
        handle.done = None; // nothing to wait for when this test ends
    }

    #[test]
    fn a_reader_sees_a_turn_away_whole_never_half() {
        let with = |v: u8| Handle { stop: Arc::default(), done: None, switched: Arc::default(), turned: Arc::new(AtomicU8::new(v)), finished: AtomicBool::new(false) };
        let running = with(TURNED_NOT);
        assert!(!running.refused() && !running.refused_here());
        let here = with(TURNED_HERE);
        assert!(here.refused() && here.refused_here());
        // another sonostune: refused, and not something that will be over soon
        let elsewhere = with(TURNED_ELSEWHERE);
        assert!(elsewhere.refused() && !elsewhere.refused_here());
    }

    // ---- a loop that is killed: the note, and the next start

    const ME: &str = "RINCON_FAKE01400";

    fn sound_of(sp: &FakeSpeaker) -> Sound {
        sp.state().sound()
    }

    #[test]
    fn a_switch_keeps_a_note_and_every_way_back_takes_it_away() {
        let r = rules(&["tv film"]);
        for way in ["no rule fits", "switched off", "the way out"] {
            let (sp, store) = rig();
            let mut auto = Auto::default();
            auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
            match store.load_note(ME).unwrap().expect("a note after the switch").job {
                Job::Auto { before, wrote, .. } => {
                    assert!(before.contains(&(Setting::Sub, crate::domain::Value::Level(4))), "the sound from before: {before:?}");
                    assert!(wrote.contains(&(Setting::Sub, crate::domain::Value::Level(5))), "what we left in it: {wrote:?}");
                    assert!(!before.iter().any(|(s, _)| *s == Setting::Volume), "only what a switch touched");
                }
                other => panic!("{other:?}"),
            }
            match way {
                "no rule fits" => {
                    tv_off(&sp);
                    auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
                    auto.tick(&sp, &store, &r, MIN, at(1) + GRACE).unwrap();
                }
                "switched off" => {
                    auto.stand_down(&sp, &store, at(5)).unwrap();
                }
                _ => {
                    auto.finish(&sp, &store).unwrap();
                }
            }
            assert_eq!(sp.state().sub, 4, "{way}");
            assert_eq!(store.note_count(), 0, "{way}");
        }
    }

    #[test]
    fn a_switch_that_wrote_nothing_leaves_no_note() {
        let (sp, store) = rig();
        sp.fail_all_writes(true);
        assert!(Auto::default().tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).is_err());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_switch_whose_note_cannot_be_kept_writes_nothing_and_is_tried_again_at_the_next_look() {
        let (sp, store) = rig();
        store.fail_note_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut auto = Auto::default();
        let e = auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap_err().to_string();
        assert!(e.contains("we didn't start, and nothing was changed") && e.contains("try again"), "{e}");
        assert!(sp.writes().is_empty(), "{:?}", sp.writes());
        assert!(!auto.switched() && store.note_count() == 0);
        // the folder can be written again: the next look switches
        store.fail_note_saves.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(2)).unwrap().is_some());
        assert!(!sp.writes().is_empty() && store.note_count() == 1);
    }

    #[test]
    fn a_note_that_cannot_be_saved_keeps_what_a_final_put_back_left_over() {
        use crate::domain::setting::Value;
        use std::sync::atomic::Ordering;
        let (sp, store) = rig();
        let mut auto = Auto { leftover: Some((vec![(Setting::Volume, Value::Level(20))], vec![(Setting::Volume, Value::Level(30))])), leftover_played: Some("abc".into()), ..Auto::default() };
        store.fail_note_saves.store(true, Ordering::SeqCst);
        assert!(auto.sync_note_try(&sp, &store).is_err());
        assert!(auto.leftover.is_some() && auto.leftover_played.as_deref() == Some("abc"), "still there for the next try");
        store.fail_note_saves.store(false, Ordering::SeqCst);
        assert!(auto.sync_note_try(&sp, &store).is_ok());
        assert_eq!(store.note_count(), 1, "the next try keeps it");
    }

    #[test]
    fn a_hold_whose_note_cannot_be_kept_does_not_start() {
        let (sp, store) = rig();
        store.fail_note_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut auto = Auto::default();
        let e = auto.hold_profile(&sp, &store, "late").unwrap_err().to_string();
        assert!(e.contains("nothing was changed"), "{e}");
        assert!(sp.writes().is_empty() && !auto.switched());
    }

    #[test]
    fn a_stopped_loop_that_could_not_put_everything_back_keeps_the_note() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        sp.fail_writes_of(Setting::Sub);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.starts_with("Couldn't put back the sound: sub was"), "{said}");
        let kept = store.load_note(ME).unwrap().expect("what is left is still noted");
        match kept.job {
            Job::Auto { before, .. } => assert_eq!(before, vec![(Setting::Sub, crate::domain::Value::Level(4))]),
            other => panic!("{other:?}"),
        }
        // the next start, with the speaker answering again
        sp.clear_write_failures();
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("Put back: sub"), "{m}");
        assert_eq!(sp.state().sub, 4);
        assert_eq!(store.note_count(), 0);
    }

    fn said_by(r: Recovery) -> String {
        match r {
            Recovery::Done(Some(m)) => m,
            other => panic!("expected a message, got {other:?}"),
        }
    }

    #[test]
    fn a_kill_between_two_switches_keeps_the_sound_from_before_the_first() {
        let (sp, store) = rig();
        let start = sound_of(&sp);
        let r = rules(&["tv 22:00-07:00 late", "tv film"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap(); // film
        auto.tick(&sp, &store, &r, 23 * 60, at(60)).unwrap(); // late
        drop(auto); // killed: nothing was put back, and the loop's own memory is gone
        assert_eq!((sp.state().sub, sp.state().night), (0, true));

        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.starts_with("Last time automatic profiles for Fake Room ended before it finished") && m.contains("Put back:"), "{m}");
        assert_eq!(sound_of(&sp), start, "the sound from before the first switch, not the one from before the second");
        assert_eq!(store.note_count(), 0);
        // undo goes to the sound we found, like any other going back
        assert_eq!(store.load_undo(ME).unwrap().unwrap().iter().find(|(s, _)| *s == Setting::Night).unwrap().1, crate::domain::Value::On(true));

        // the next loop starts from the restored sound: its "before" is the real one
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!(sp.state().sub, 5);
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sound_of(&sp), start);
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn what_was_changed_by_hand_while_the_loop_was_dead_is_left_alone_and_reported() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv late"]), MIN, at(0)).unwrap();
        drop(auto);
        sp.edit(|s| s.sub = -3); // the person turned the sub down
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("Left alone, because it changed since: sub is -3"), "{m}");
        assert_eq!(sp.state().sub, -3);
        assert!(!sp.state().night, "the rest went back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_loop_that_starts_after_a_kill_puts_the_old_sound_back_before_it_switches() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let start = sound_of(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        drop(auto);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                stop.store(true, Ordering::SeqCst);
            }
            said.push(m);
        })
        .unwrap();
        assert!(said[0].starts_with("Last time automatic profiles"), "{said:?}");
        assert!(said[1].starts_with("Switched"), "{said:?}");
        assert_eq!(sound_of(&sp), start, "the way out put back the real sound, not the film one");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_loop_that_cannot_reach_the_speaker_after_a_kill_switches_nothing_and_keeps_the_note() {
        let (sp, store) = rig();
        with_rules(&store, &["tv film"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        drop(auto);
        let (note, writes) = (store.note_text(ME).unwrap(), sp.writes().len());
        sp.fail_reads(true);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            said.push(m);
            stop.store(true, Ordering::SeqCst);
        })
        .unwrap();
        assert!(said[0].contains("couldn't reach the speaker to put things back"), "{said:?}");
        assert_eq!(sp.writes().len(), writes, "nothing was written");
        assert_eq!(store.note_text(ME), Some(note), "the note is untouched");
    }

    #[test]
    fn a_stuck_note_is_told_as_a_problem_whatever_the_language() {
        for language in ["en", "xx"] {
            crate::i18n::tests::in_language(language, || {
                let (sp, store) = rig();
                with_rules(&store, &["tv film"]);
                let mut auto = Auto::default();
                auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
                drop(auto);
                sp.fail_reads(true);
                let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
                let mut said = Vec::new();
                run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
                    said.push(m);
                    stop.store(true, Ordering::SeqCst);
                })
                .unwrap();
                assert!(matches!(&said[0], Told::Stuck(t) if t.contains("couldn't reach the speaker to put things back")), "{language}: {said:?}");
                assert_eq!(said[0].text().starts_with("xx: "), language == "xx");
            });
        }
    }

    #[test]
    fn a_loop_does_not_touch_a_note_another_sonostune_is_working_on() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        drop(auto);
        store.foreign.lock().unwrap().push(ME.to_string());
        assert_eq!(recover::recover(&sp, &store), recover::Looked::Busy, "its lock is held elsewhere");
        assert_eq!(sp.state().sub, 5);
        assert_eq!(store.note_count(), 1);
        // and once nobody holds it, the next start does the job
        store.foreign.lock().unwrap().clear();
        assert!(matches!(recover::recover(&sp, &store), recover::Looked::Said(m) if m.contains("Put back")));
        assert_eq!(sp.state().sub, 4);
        assert!(store.lock_auto(ME).unwrap().got().is_some(), "the lock was let go again");
    }


    #[test]
    fn a_kill_between_the_note_and_the_write_still_finds_the_earlier_value_ours() {
        let (sp, store) = rig();
        let start = sound_of(&sp);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap(); // film: sub 5, the note says so
        // the next switch (late: sub 0) saves its note first, and the process dies before it writes
        let late = crate::domain::profile::built_in("late").unwrap();
        let snapshot = sp.state().sound();
        auto.note_before_switch(&sp, &store, &snapshot, &late).unwrap();
        drop(auto);
        assert_eq!(sp.state().sub, 5, "the speaker still has film's value");
        match store.load_note(ME).unwrap().unwrap().job {
            Job::Auto { wrote, .. } => {
                let subs: Vec<_> = wrote.iter().filter(|(s, _)| *s == Setting::Sub).map(|(_, v)| *v).collect();
                assert_eq!(subs, vec![crate::domain::Value::Level(5), crate::domain::Value::Level(0)], "both values are ours");
            }
            other => panic!("{other:?}"),
        }
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(!m.contains("Left alone"), "{m}");
        assert_eq!(sound_of(&sp), start);
        assert_eq!(store.note_count(), 0);
    }


    #[test]
    fn the_age_of_an_auto_note_counts_from_its_last_write() {
        let (sp, store) = rig();
        let r = rules(&["tv 22:00-07:00 late", "tv film"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap(); // film
        // pretend that first switch was three days ago: the note is that old
        let old = Note { since: recover::unix_now() - 3 * 24 * 3600, ..store.load_note(ME).unwrap().unwrap() };
        store.save_note(&old).unwrap();
        // a loop that has held a profile for days and switches again writes the note again
        auto.tick(&sp, &store, &r, 23 * 60, at(60)).unwrap(); // late
        let fresh = store.load_note(ME).unwrap().unwrap();
        assert!(recover::unix_now() - fresh.since < 60, "the time moved with the write");
        drop(auto); // killed
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("Put back"), "{m}");
        assert_eq!(sp.state().sub, 4, "put back, not reported as too old");
    }


    #[test]
    fn a_profile_held_for_days_without_a_switch_is_still_put_back_after_a_kill() {
        let (sp, store) = rig();
        let r = rules(&["tv film"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap(); // film: sub 5
        // days pass with the rule still fitting and nothing switching: the note on disk ages
        let aged = Note { since: recover::unix_now() - 3 * 24 * 3600, ..store.load_note(ME).unwrap().unwrap() };
        store.save_note(&aged).unwrap();
        for hours in 1..=72u64 {
            assert_eq!(auto.tick(&sp, &store, &r, MIN, at(hours * 3600)).unwrap(), None, "no switch");
        }
        let since = store.load_note(ME).unwrap().unwrap().since;
        assert!(recover::unix_now() - since < 60, "the loop wrote its note again while it held the profile");
        drop(auto); // killed
        assert_eq!(sp.state().sub, 5);
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("Put back"), "{m}");
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn the_note_is_written_again_at_most_once_an_hour_and_never_without_a_switch() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(1)).unwrap(); // first look after the switch
        let old = Note { since: 5, ..store.load_note(ME).unwrap().unwrap() };
        store.save_note(&old).unwrap();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(60)).unwrap();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(3000)).unwrap();
        assert_eq!(store.load_note(ME).unwrap().unwrap().since, 5, "not within the hour");
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(3601)).unwrap();
        assert!(store.load_note(ME).unwrap().unwrap().since > 5, "after the hour");
        // nothing switched: no note is made up
        let (sp2, store2) = rig();
        let mut quiet = Auto::default();
        quiet.tick(&sp2, &store2, &rules(&["music film"]), MIN, at(0)).unwrap();
        quiet.tick(&sp2, &store2, &rules(&["music film"]), MIN, at(7200)).unwrap();
        assert_eq!(store2.note_count(), 0);
    }

    #[test]
    fn a_note_that_cannot_be_removed_is_said_by_the_loop() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv film"]), MIN, at(0)).unwrap();
        store.fail_note_clears.store(true, Ordering::SeqCst);
        let said = auto.finish(&sp, &store).unwrap();
        assert!(said.contains("Put the sound back") && said.contains("Couldn't remove the note about the sound switches"), "{said}");
        assert_eq!(sp.state().sub, 4);
    }


    // ---------------------------------------------------------- the status light and the button lock (#137)

    fn light_lock(sp: &FakeSpeaker) -> (Option<bool>, Option<bool>) {
        let s = sp.state();
        (s.light, s.lock)
    }

    #[test]
    fn a_rule_sets_the_light_and_the_lock_and_every_way_back_puts_them_back_with_the_note() {
        let r = rules(&["tv +light on +lock on"]);
        for way in ["no rule fits", "switched off", "the way out", "the rule is taken out"] {
            let (sp, store) = rig();
            let mut auto = Auto::default();
            let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
            assert_eq!(said, "Turned the status light on and locked the buttons by itself: the TV is on. Undo puts it back.", "{way}");
            assert_eq!(light_lock(&sp), (Some(true), Some(true)), "{way}");
            match store.load_note(ME).unwrap().expect("a note before anything is lost").job {
                Job::Auto { before, wrote, .. } => {
                    assert_eq!(before, [(Setting::Light, crate::domain::Value::On(false)), (Setting::Lock, crate::domain::Value::On(false))], "{way}");
                    assert_eq!(wrote, [(Setting::Light, crate::domain::Value::On(true)), (Setting::Lock, crate::domain::Value::On(true))], "{way}");
                }
                other => panic!("{other:?}"),
            }
            match way {
                "no rule fits" => {
                    tv_off(&sp);
                    auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
                    auto.tick(&sp, &store, &r, MIN, at(1) + GRACE).unwrap();
                }
                "switched off" => {
                    auto.stand_down(&sp, &store, at(5)).unwrap();
                }
                "the rule is taken out" => {
                    auto.tick(&sp, &store, &[], MIN, at(5)).unwrap();
                }
                _ => {
                    auto.finish(&sp, &store).unwrap();
                }
            }
            assert_eq!(light_lock(&sp), (Some(false), Some(false)), "{way}");
            assert_eq!(store.note_count(), 0, "{way}");
            assert!(!auto.switched(), "{way}");
        }
    }

    #[test]
    fn ctrl_c_and_a_panic_put_the_light_and_the_lock_back_too() {
        for panic in [false, true] {
            let (sp, store) = rig();
            with_rules(&store, &["tv +light on +lock on"]);
            let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
            let res = run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
                if m.text().starts_with("Turned the status light on") {
                    assert_eq!(light_lock(&sp), (Some(true), Some(true)));
                    if panic {
                        panic!("a bug in the code that says things");
                    }
                    stop.store(true, Ordering::SeqCst);
                }
            });
            assert_eq!(res.is_err(), panic);
            assert_eq!(light_lock(&sp), (Some(false), Some(false)), "panic: {panic}");
            assert_eq!(store.note_count(), 0, "panic: {panic}");
        }
    }

    #[test]
    fn a_kill_leaves_a_note_and_the_next_start_puts_the_light_and_the_lock_back() {
        let (sp, store) = rig();
        sp.edit(|s| s.light = Some(true));
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv +light off +lock on"]), MIN, at(0)).unwrap();
        assert_eq!(light_lock(&sp), (Some(false), Some(true)));
        drop(auto);
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(!m.contains("Left alone"), "{m}");
        assert_eq!(light_lock(&sp), (Some(true), Some(false)));
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_light_or_lock_the_person_changed_is_theirs_on_every_way_out() {
        // while the rule runs: put back leaves it alone
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["tv +light on +lock on"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        sp.edit(|s| s.lock = Some(false)); // the person unlocked the buttons
        let lock_writes = sp.values_written(Setting::Lock).len();
        auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
        assert!(auto.finish(&sp, &store).unwrap().starts_with("Put the sound back"));
        assert_eq!(sp.values_written(Setting::Lock).len(), lock_writes, "no write over the person's change");
        assert_eq!(light_lock(&sp), (Some(false), Some(false)), "the light still went back");
        // after a kill: the same
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        drop(auto);
        sp.edit(|s| s.lock = Some(false));
        let lock_writes = sp.values_written(Setting::Lock).len();
        let m = said_by(recover::recover_locked(&sp, &store));
        assert!(m.contains("status light to off") && !m.contains("touch lock"), "only the light is put back: {m}");
        assert_eq!(sp.values_written(Setting::Lock).len(), lock_writes, "no write over the person's change");
        assert_eq!(sp.state().light, Some(false), "the rest went back");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_light_that_does_not_take_is_said_and_the_lock_still_goes_on_and_back() {
        let (sp, store) = rig();
        sp.fail_writes_of(Setting::Light);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&["tv +light on +lock on"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Locked the buttons by itself") && said.contains("Couldn't set status light."), "{said}");
        assert_eq!(light_lock(&sp), (Some(false), Some(true)));
        auto.finish(&sp, &store).unwrap();
        assert_eq!(light_lock(&sp), (Some(false), Some(false)));
        assert_eq!(store.note_count(), 0);
        // both fail: said as an error, nothing to put back, no note
        let (sp, store) = rig();
        sp.fail_all_writes(true);
        let e = Auto::default().tick(&sp, &store, &rules(&["tv +light on"]), MIN, at(0)).unwrap_err().to_string();
        assert!(e.starts_with("Couldn't change the status light or the buttons") && e.contains("Wi-Fi"), "{e}");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_profile_and_the_light_go_together_and_the_light_wins_over_the_profile() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&["tv late +light on"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'late'"), "{said}");
        assert!(sp.state().night && sp.state().light == Some(true));
        assert_eq!(sp.values_written(Setting::Light).len(), 1, "written once");
        auto.finish(&sp, &store).unwrap();
        assert!(!sp.state().night && sp.state().light == Some(false));
    }

    #[test]
    fn a_speaker_without_the_light_or_the_lock_leaves_them_out_and_writes_nothing() {
        // a rule that only sets what is not there: said once, nothing written, no note
        let (sp, store) = rig();
        sp.edit(|s| {
            s.light = None;
            s.lock = None;
        });
        let mut auto = Auto::default();
        let r = rules(&["tv +light off +lock on"]);
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
        assert!(said.contains("no status light or button lock"), "{said}");
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1)).unwrap(), None, "said once");
        assert!(sp.writes().is_empty());
        assert_eq!(store.note_count(), 0);
        assert_eq!(auto.finish(&sp, &store), None);
        // with a profile, the profile goes on and the light is left out
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv late +light off"]), MIN, at(10)).unwrap();
        assert!(sp.state().night);
        assert!(!sp.writes().contains(&Setting::Light));
    }

    #[test]
    fn the_window_form_makes_rules_for_the_light_and_the_lock() {
        let store = MemStore::default();
        let said = add_rule_from_form(&store, Trigger::Any, "22:00", "07:00", Choice::Nothing, false, Switches { light: Some(false), lock: None }).unwrap();
        assert!(said.contains("between 22:00 and 07:00, turn the status light off"), "{said}");
        add_rule_from_form(&store, Trigger::Tv, "", "", Choice::Profile("Film"), true, Switches { light: Some(true), lock: Some(false) }).unwrap();
        add_rule_from_form(&store, Trigger::Music, "", "", Choice::Join("Den"), false, Switches { light: Some(true), lock: None }).unwrap();
        let lines: Vec<String> = store.load_auto().unwrap().rules.iter().map(|r| r.to_line()).collect();
        assert_eq!(lines, ["any 22:00-07:00 +light off", "tv Film +light on +lock off +regroup", "music +join Den"], "a group rule has none");
        let e = add_rule_from_form(&store, Trigger::Any, "", "", Choice::Nothing, false, Switches::default()).unwrap_err().to_string();
        assert!(e.contains("no profile has to do something else"), "{e}");
    }

    fn film_and_music() -> Vec<Rule> {
        rules(&["atmos film", "stereo late"])
    }
    fn send(sp: &FakeSpeaker, code: i64) {
        sp.edit(|s| s.format = AudioFormat(code));
    }

    #[test]
    fn a_format_rule_switches_when_the_format_changes_and_stays_a_while_when_it_flickers() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = film_and_music();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'film'") && said.contains("the TV sends Dolby Atmos"), "{said}");
        assert_eq!(sp.state().sub, 5);
        // stereo for a moment: nothing is undone or redone
        let writes = sp.writes().len();
        send(&sp, 2);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30)).unwrap(), None);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30) + GRACE - Duration::from_secs(1)).unwrap(), None);
        assert_eq!((sp.state().sub, sp.writes().len()), (5, writes), "still film");
        // Atmos is back: the clock starts over
        send(&sp, 59);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30) + GRACE).unwrap(), None);
        send(&sp, 2);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30) + GRACE + Duration::from_secs(10)).unwrap(), None);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(30) + GRACE + Duration::from_secs(10) + GRACE - Duration::from_secs(1)).unwrap(), None, "the grace period started again");
        // stereo stays: now the stereo rule takes over
        let said = auto.tick(&sp, &store, &r, MIN, at(30) + GRACE + Duration::from_secs(10) + GRACE).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'late'") && said.contains("the TV sends stereo"), "{said}");
        assert_eq!((sp.state().sub, sp.state().night), (0, true));
        send(&sp, 0);
        auto.tick(&sp, &store, &r, MIN, at(400)).unwrap();
        auto.tick(&sp, &store, &r, MIN, at(400) + GRACE).unwrap();
        assert_eq!((sp.state().sub, sp.state().night, sp.state().height), (4, false, 2), "the sound from before the first switch");
        assert!(!auto.switched());
    }

    #[test]
    fn a_format_nobody_knows_holds_the_rule_for_the_grace_period_and_then_lets_go() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["atmos film"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        send(&sp, 123_456);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(10)).unwrap(), None);
        let said = auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap().unwrap();
        assert!(said.starts_with("No rule fits any more"), "{said}");
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn a_format_rule_goes_back_when_the_tv_goes_off_and_when_the_rule_is_taken_out() {
        for how in ["tv off", "rule removed"] {
            let (sp, store) = rig();
            let mut auto = Auto::default();
            let r = rules(&["atmos film"]);
            auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
            assert_eq!(sp.state().sub, 5);
            if how == "tv off" {
                tv_off(&sp);
                assert_eq!(auto.tick(&sp, &store, &r, MIN, at(10)).unwrap(), None);
                auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap();
            } else {
                let said = auto.tick(&sp, &store, &[], MIN, at(10)).unwrap().unwrap();
                assert!(said.contains("That rule is gone"), "{said}");
            }
            assert_eq!(sp.state().sub, 4, "{how}");
            assert!(!auto.switched(), "{how}");
        }
    }

    #[test]
    fn a_format_rule_is_put_back_when_the_loop_stops_fails_or_panics() {
        // stopped
        let (sp, store) = rig();
        with_rules(&store, &["atmos film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                assert_eq!(sp.state().sub, 5);
                stop.store(true, Ordering::SeqCst);
            }
            said.push(m);
        })
        .unwrap();
        assert_eq!(sp.state().sub, 4);
        assert!(said.last().unwrap().starts_with("Put the sound back"), "{said:?}");
        // panicked
        let (sp, store) = rig();
        with_rules(&store, &["atmos film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut boom = true;
        let res = run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            if m.text().starts_with("Switched") && std::mem::take(&mut boom) {
                panic!("a bug in the code that says things");
            }
        });
        assert!(res.unwrap_err().to_string().contains("internal error"));
        assert_eq!(sp.state().sub, 4);
        // the window's switch turned off
        let (sp, store) = rig();
        with_rules(&store, &["atmos film"]);
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let mut gated = env(&sp, &store, &wall, &clock, &stop);
        gated.gated = true;
        run(&gated, &mut FakeWake::advancing(&clock, GRACE / 3), &mut |m| {
            let m = m.text().to_string();
            if m.starts_with("Switched") {
                let mut f = store.load_auto().unwrap();
                f.on = false;
                store.save_auto(&f).unwrap();
            } else if m.starts_with("Automatic profiles are off.") {
                stop.store(true, Ordering::SeqCst);
            }
        })
        .unwrap();
        assert_eq!(sp.state().sub, 4);
        // finished by the caller
        let (sp, store) = rig();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["atmos film"]), MIN, at(0)).unwrap();
        assert!(auto.switched());
        assert!(auto.finish(&sp, &store).is_some());
        assert!(!auto.switched());
        assert_eq!(sp.state().sub, 4);
    }

    #[test]
    fn a_speaker_without_a_tv_input_never_fires_a_format_rule() {
        let (sp, store) = rig();
        sp.edit(|s| s.caps.tv = false);
        let mut auto = Auto::default();
        assert_eq!(auto.tick(&sp, &store, &rules(&["atmos film", "stereo film", "surround film"]), MIN, at(0)).unwrap(), None);
        assert!(sp.writes().is_empty() && !auto.switched());
    }

    #[test]
    fn a_format_rule_is_left_at_once_for_another_source_or_when_its_window_ends() {
        // the person starts music while the TV input still reads as Atmos
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["atmos film", "music late"]);
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        music(&sp);
        let said = auto.tick(&sp, &store, &r, MIN, at(5)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'late'") && said.contains("music is playing"), "{said}");
        // the window of the format rule ends and a later rule fits: no waiting
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = rules(&["atmos 22:00-07:00 late", "tv film"]);
        auto.tick(&sp, &store, &r, 23 * 60, at(0)).unwrap();
        assert_eq!((sp.state().sub, sp.state().night), (0, true));
        let said = auto.tick(&sp, &store, &r, 8 * 60, at(5)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'film'"), "{said}");
        assert_eq!((sp.state().sub, sp.state().night), (5, false));
    }

    #[test]
    fn the_wait_for_a_new_format_counts_from_when_the_old_one_went_quiet() {
        // intended: one clock for "the format that fitted is gone", silent or not
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let r = film_and_music();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        tv_off(&sp);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(10)).unwrap(), None);
        send(&sp, 2);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(10) + GRACE - Duration::from_secs(1)).unwrap(), None, "still held");
        let said = auto.tick(&sp, &store, &r, MIN, at(10) + GRACE).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'late'"), "90 seconds after the format went, not after stereo came: {said}");
    }

    #[test]
    fn rules_from_before_this_still_run_and_say_the_same() {
        let (sp, store) = rig();
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &rules(&["tv late"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'late'"), "{said}");
        assert_eq!(light_lock(&sp), (Some(false), Some(false)), "untouched");
        assert!(!sp.writes().contains(&Setting::Light) && !sp.writes().contains(&Setting::Lock));
    }

    // ---------------------------------------------------------- the volume ceiling

    fn ceiling_for_me(store: &MemStore, level: i64) {
        let list = crate::domain::ceiling::with(&store.load_ceilings().unwrap(), ME, "Fake Room", Some(level));
        store.save_ceilings(&list).unwrap();
    }

    #[test]
    fn a_ceiling_rule_caps_the_volume_while_its_time_window_fits_and_lets_go_after_it() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 80);
        with_rules(&store, &["any 22:00-07:00 +ceiling 30"]);
        let (wall, clock, stop) = (FixedWall::at(23 * 60), FakeClock::default(), AtomicBool::new(false));
        let mut said = Vec::new();
        run(&env(&sp, &store, &wall, &clock, &stop), &mut FakeWake::default(), &mut |m| {
            said.push(m.text().to_string());
            stop.store(true, Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(sp.state().volume, 30, "{said:?}");
        assert_eq!(store.note_count(), 0, "a ceiling writes nothing that needs putting back");
        // the same rule outside its window: no cap, and nothing is raised or lowered
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 80);
        let r = rules(&["any 22:00-07:00 +ceiling 30"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, 12 * 60, at(0)).unwrap();
        assert_eq!(auto.rule_ceiling(), None);
        assert!(ceiling::Guard::default().look(&sp, &store, auto.rule_ceiling()).is_empty());
        assert_eq!(sp.state().volume, 80);
    }

    #[test]
    fn a_ceiling_rule_never_raises_a_quiet_room_and_does_not_hold_a_note() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 12);
        let mut auto = Auto::default();
        let r = rules(&["any +ceiling 30"]);
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(0)).unwrap(), None, "a ceiling alone says nothing and sets nothing");
        assert_eq!((auto.rule_ceiling(), auto.switched(), sp.state().volume, store.note_count()), (Some(30), false, 12, 0));
        assert!(sp.writes().is_empty() && sp.step_log().is_empty());
        auto.tick(&sp, &store, &[], MIN, at(1)).unwrap();
        assert_eq!(auto.rule_ceiling(), None, "the rule is gone, so is its ceiling");
    }

    #[test]
    fn the_rooms_own_ceiling_holds_when_the_rules_are_switched_off_and_a_rule_ceiling_does_not() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 90);
        ceiling_for_me(&store, 40);
        store.save_auto(&AutoFile { on: false, rules: rules(&["any +ceiling 20"]), unread: vec![] }).unwrap();
        let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
        let gated = Env { gated: true, ..env(&sp, &store, &wall, &clock, &stop) };
        run(&gated, &mut FakeWake::default(), &mut |_| stop.store(true, Ordering::SeqCst)).unwrap();
        assert_eq!(sp.state().volume, 40, "the room's ceiling, not the rule's 20");
    }

    #[test]
    fn a_profile_from_an_older_version_on_a_fixed_volume_sets_the_sound_and_says_nothing_about_the_volume() {
        let (sp, store) = rig();
        sp.edit(|s| {
            s.volume = 10;
            s.caps.fixed_volume = true;
        });
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(70)), (Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let r = rules(&["tv loud"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap_or_default();
        assert!(!said.contains("fixed"), "{said}");
        assert_eq!((sp.state().volume, sp.state().sub), (10, 2), "the sub was set, the volume was not");
        assert!(!sp.writes().contains(&Setting::Volume), "{:?}", sp.writes());
        auto.finish(&sp, &store).unwrap();
        assert_eq!((sp.state().volume, sp.state().sub), (10, 4), "the sub came back");
        assert!(!sp.writes().contains(&Setting::Volume));
    }

    #[test]
    fn a_rule_that_names_a_built_in_profile_switches_to_your_own_version_and_a_damaged_one_is_said() {
        let (sp, store) = rig();
        store.save_profile("film", &vec![(Setting::Sub, crate::domain::Value::Level(-4))]).unwrap();
        let r = rules(&["tv FILM"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!(sp.state().sub, -4, "your own film, not the built-in 5");
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.state().sub, 4, "the sub came back");
        // a damaged own version is an error that says what to do, and nothing is switched to the built-in
        store.damage_own_profile("film");
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).map(|s| s.unwrap_or_default()).unwrap_or_else(|e| e.to_string());
        assert!(said.contains("sonostune remove film"), "{said}");
        assert_eq!(sp.state().sub, 4, "the built-in 5 was not written");
        assert!(add(&store, &["tv", "Film"]).is_err(), "a rule for a damaged profile is not added quietly");
    }

    #[test]
    fn a_damaged_own_version_is_said_with_commands_on_the_command_line_and_with_the_button_in_the_window() {
        for (window, line) in [(false, true), (true, false)] {
            let (sp, store) = rig();
            store.damage_own_profile("film");
            with_rules(&store, &["tv film"]);
            let (wall, clock, stop) = (FixedWall::at(MIN), FakeClock::default(), AtomicBool::new(false));
            let env = Env { window, gated: true, ..env(&sp, &store, &wall, &clock, &stop) };
            let mut said = Vec::new();
            run(&env, &mut FakeWake::default(), &mut |t| {
                said.push(t.text().to_string());
                stop.store(true, Ordering::SeqCst)
            })
            .unwrap();
            let said = said.join(" ");
            assert_eq!(said.contains("sonostune remove film"), line, "{said}");
            assert!(said.contains("Can't switch to 'film'"), "{said}");
            if window {
                assert!(said.contains(&msg!("window-builtin-original-back")) && !said.contains("sonostune") && !said.contains("own-profiles"), "{said}");
            }
        }
    }

    /// What the loop said about a rule for a damaged own "film", started the way the window or the service starts it.
    type Starter = fn(Arc<dyn Speaker>, Arc<dyn Store>, Box<dyn Wake + Send>, Arc<dyn Wall>, Box<dyn FnMut(Told) + Send>, Option<Receiver<()>>) -> Handle;
    fn said_by_loop_for_damaged_film(start: Starter) -> String {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        store.damage_own_profile("film");
        with_rules(&store, &["tv film"]);
        let (_tx, rx) = channel();
        let (said_tx, said_rx) = channel();
        let h = start(sp, store, Box::new(Channel::new(rx, Pace::default())), Arc::new(FixedWall::at(MIN)), Box::new(move |m| drop(said_tx.send(m.text().to_string()))), None);
        let said = said_rx.recv_timeout(Duration::from_secs(5)).expect("the trouble is said");
        drop(h);
        said
    }

    #[test]
    fn the_windows_loop_says_a_damaged_own_sound_with_the_button_and_the_service_s_with_the_commands() {
        let window = said_by_loop_for_damaged_film(Handle::start);
        assert!(window.contains(&msg!("window-builtin-original-back")) && !window.contains("sonostune") && !window.contains("own-profiles"), "{window}");
        let service = said_by_loop_for_damaged_film(Handle::start_silent);
        assert!(service.contains("sonostune remove film"), "{service}");
    }

    #[test]
    fn a_profile_held_in_the_window_with_a_damaged_own_sound_says_the_button_and_no_rule() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        store.damage_own_profile("late");
        let (said_tx, said_rx) = channel();
        let h = Handle::start_hold(sp.clone(), store, "late".into(), Duration::from_secs(600), Box::new(move |m| drop(said_tx.send(m.text().to_string()))), None);
        let said = said_rx.recv_timeout(Duration::from_secs(5)).expect("the trouble is said");
        drop(h);
        assert!(said.contains("Can't switch to 'late'"), "{said}");
        assert!(said.contains(&msg!("window-builtin-original-back")), "{said}");
        assert!(!said.contains("sonostune") && !said.contains("own-profiles") && !said.contains("rule"), "{said}");
        assert!(sp.writes().is_empty(), "nothing was changed on the speaker");
    }

    #[test]
    fn a_profile_with_a_volume_from_an_older_version_never_writes_it_and_the_volume_stays_put() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 10);
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(70)), (Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let r = rules(&["tv loud +ceiling 30"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert_eq!((sp.state().volume, sp.state().sub), (10, 2));
        auto.finish(&sp, &store).unwrap();
        assert_eq!(sp.state().volume, 10);
        assert!(!sp.writes().contains(&Setting::Volume), "{:?}", sp.writes());
        // a volume above the room's ceiling is not this profile's to turn down or put back
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 50);
        ceiling_for_me(&store, 40);
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(70))]).unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv loud"]), MIN, at(0)).unwrap();
        // the profile holds nothing that is used: nothing was switched, so nothing is put back
        assert!(auto.finish(&sp, &store).is_none());
        assert!(!sp.writes().contains(&Setting::Volume), "{:?}", sp.writes());
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_clock_rule_with_an_old_profile_never_writes_the_volume_light_or_lock() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 10);
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(70)), (Setting::Light, crate::domain::Value::On(true)), (Setting::Lock, crate::domain::Value::On(true)), (Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["any 12:00-13:00 loud"]), MIN, at(0)).unwrap();
        assert_eq!(sp.writes(), [Setting::Sub], "{:?}", sp.writes());
        // a rule's own light still goes on
        let (sp, store) = rig();
        store.save_profile("loud", &vec![(Setting::Light, crate::domain::Value::On(true)), (Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv loud +light off"]), MIN, at(0)).unwrap();
        assert_eq!(sp.state().light, Some(false), "the rule's own light wins, the profile's is ignored");
    }

    #[test]
    fn the_undo_step_a_rule_makes_holds_only_what_the_profile_changes() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 33);
        store.save_profile("calm", &vec![(Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv calm"]), MIN, at(0)).unwrap();
        let kept = store.load_undo(ME).unwrap().unwrap();
        assert!(kept.iter().all(|(s, _)| *s == Setting::Sub), "{kept:?}");
    }

    #[test]
    fn a_rule_ceiling_holds_when_an_earlier_rule_picks_the_profile() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 80);
        let r = rules(&["tv film", "any +ceiling 30"]);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
        assert!(auto.switched(), "the first rule picked the profile");
        assert_eq!(auto.rule_ceiling(), Some(30), "and the ceiling of the second still holds");
        ceiling::Guard::default().look(&sp, &store, auto.rule_ceiling());
        assert_eq!(sp.state().volume, 30);
        // the lowest of the rules that fit
        let r = rules(&["tv film +ceiling 50", "any +ceiling 40", "music +ceiling 5"]);
        sp.edit(|s| s.volume = 80);
        auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
        assert_eq!(auto.rule_ceiling(), Some(40), "music does not fit, so 5 does not count");
    }

    #[test]
    fn a_profile_with_an_old_volume_does_not_need_the_ceilings_file_and_the_volume_is_not_put_back() {
        let (sp, store) = rig();
        sp.edit(|s| s.volume = 10);
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(30)), (Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        store.fail_ceiling_loads.store(true, Ordering::SeqCst);
        let mut auto = Auto::default();
        auto.tick(&sp, &store, &rules(&["tv loud"]), MIN, at(0)).unwrap();
        assert_eq!((sp.state().volume, sp.state().sub), (10, 2), "the volume is not the profile's");
        let said = auto.finish(&sp, &store).unwrap();
        assert_eq!((sp.state().volume, sp.state().sub), (10, 4), "the sub came back");
        assert!(!said.contains("volume stays as it is"), "{said}");
        assert!(!sp.writes().contains(&Setting::Volume));
    }

    // ---------------------------------------------------------- the ceilings without the rules, and loops that make room for jobs

    /// A pace for a fade that waits for nothing.
    struct Instant_;
    impl crate::app::fade::Pace for Instant_ {
        fn wait(&self, _: Duration) -> bool {
            true
        }
    }

    fn fade_out(sp: &FakeSpeaker, store: &MemStore) -> crate::app::fade::Done {
        let o = crate::app::fade::Opts { way: crate::domain::fade::Way::Out, length: Duration::from_secs(300), to: None, only_if_playing: false };
        crate::app::fade::fade(sp, store, &o, &Instant_, &mut |_| {}).unwrap()
    }

    fn ceilings_only(sp: &Arc<FakeSpeaker>, store: &Arc<MemStore>) -> (Handle, std::sync::mpsc::Sender<()>, Arc<std::sync::Mutex<Vec<String>>>) {
        let (tx, rx) = channel();
        let said = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = said.clone();
        let h = Handle::start_ceilings(sp.clone(), store.clone(), Box::new(Channel::new(rx, Pace::default())), Box::new(move |m| log.lock().unwrap().push(m.text().to_string())), None);
        (h, tx, said)
    }

    #[test]
    fn a_ceiling_holds_with_the_rules_off_and_nothing_else_is_touched() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| {
            s.volume = 80;
            s.format = AudioFormat(59); // a rule for the TV would fire, if the rules were on
        });
        store.save_auto(&AutoFile { on: false, rules: rules(&["tv film"]), unread: vec![] }).unwrap();
        ceiling::set(&*sp, &*store, Some(40), ceiling::Via::Window).unwrap();
        let (h, tx, said) = ceilings_only(&sp, &store);
        wait_until(|| sp.state().volume == 40);
        sp.edit(|s| s.volume = 70);
        tx.send(()).unwrap();
        wait_until(|| sp.state().volume == 40);
        assert_eq!(sp.state().sub, 4, "no rule ran: the switch is off");
        assert!(sp.writes().iter().all(|w| *w == Setting::Volume), "only the volume was written: {:?}", sp.writes());
        assert!(said.lock().unwrap().iter().any(|m| m.contains("Turned Fake Room down")), "{:?}", said.lock().unwrap());
        h.finish();
        assert!(!store.lock_held(&sp.player().uuid), "the room is free when the loop ends");
        assert_eq!(sp.state().volume, 40, "the pull stays");
    }

    #[test]
    fn the_ceiling_loop_puts_back_what_a_dead_run_left_before_it_looks() {
        use crate::domain::note::{Job, Note};
        use crate::domain::Value;
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.sub = 5);
        let uuid = sp.player().uuid.clone();
        store.save_note(&Note { room: uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(5))], group: None, played: None } }).unwrap();
        ceiling::set(&*sp, &*store, Some(40), ceiling::Via::Window).unwrap();
        let (h, _tx, _said) = ceilings_only(&sp, &store);
        wait_until(|| sp.state().sub == 4);
        wait_until(|| store.note_text(&uuid).is_none());
        h.finish();
    }

    #[test]
    fn the_ceiling_loop_is_turned_away_quietly_when_the_room_is_taken() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        ceiling::set(&*sp, &*store, Some(40), ceiling::Via::Window).unwrap();
        let _measuring = measure_guard(&*store, &sp.player().uuid, "Fake Room").unwrap();
        let (h, _tx, said) = ceilings_only(&sp, &store);
        wait_until(|| h.refused());
        assert!(said.lock().unwrap().is_empty(), "the window tries again later, so it says nothing: {:?}", said.lock().unwrap());
    }

    #[test]
    fn a_fade_gets_the_room_from_the_rules_loop_and_the_loop_carries_on_with_its_switch_and_its_note() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| {
            s.format = AudioFormat(59);
            s.volume = 30;
        });
        with_rules(&store, &["tv film"]);
        let uuid = sp.player().uuid.clone();
        let handle = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| handle.switched());
        assert_eq!(sp.state().sub, 5);
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
        let done = fade_out(&sp, &store);
        assert_eq!(done.ended, crate::app::fade::Ended::Finished, "{}", done.said);
        assert_eq!(sp.state().sub, 5, "the loop's switch was not taken for a dead run's and undone");
        assert_eq!(sp.state().volume, 30, "the fade put the volume back");
        wait_until(|| store.lock_held(&uuid));
        wait_until(|| store.note_text(&uuid).is_some());
        assert!(handle.switched() && !handle.is_done(), "the loop carries on");
        drop(handle);
        assert_eq!(sp.state().sub, 4, "and puts the sound from before back when it ends");
        assert!(store.note_text(&uuid).is_none());
    }

    #[test]
    fn the_ceiling_is_held_again_after_a_fade_that_used_the_room() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.volume = 30);
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
        ceiling::set(&*sp, &*store, Some(50), ceiling::Via::Window).unwrap();
        let (h, tx, _said) = ceilings_only(&sp, &store);
        wait_until(|| store.lock_held(&sp.player().uuid));
        let done = fade_out(&sp, &store);
        assert_eq!(done.ended, crate::app::fade::Ended::Finished, "{}", done.said);
        wait_until(|| store.lock_held(&sp.player().uuid));
        sp.edit(|s| s.volume = 90);
        tx.send(()).unwrap();
        wait_until(|| sp.state().volume == 50);
        h.finish();
    }

    #[test]
    fn a_loop_stopped_while_a_fade_has_the_room_writes_nothing_over_it_and_says_what_was_left() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let uuid = sp.player().uuid.clone();
        // a loop with little patience, run by hand so the test can hold the room
        let (_tx, rx) = channel::<()>();
        let stop = AtomicBool::new(false);
        let (log, wall) = (said.clone(), FixedWall::at(MIN));
        std::thread::scope(|s| {
            struct Stops<'a>(&'a AtomicBool);
            impl Drop for Stops<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
            let _stops = Stops(&stop);
            let looping = s.spawn(|| {
                let lock = store.lock_auto(&uuid).unwrap().got().unwrap();
                let lease = Lease::new(&*store, &uuid, lock).with_patience(Duration::from_millis(150));
                let env = Env { sp: &*sp, store: &*store, wall: &wall, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(5), gated: true, window: false, switched: None, lease: Some(&lease) };
                run(&env, &mut Channel::new(rx, Pace::default()), &mut |m| log.lock().unwrap().push(m.text().to_string())).unwrap();
            });
            wait_until(|| sp.state().sub == 5);
            let (taken, lent) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
            assert!(lent);
            let job = taken.got().unwrap();
            stop.store(true, Ordering::SeqCst);
            looping.join().unwrap();
            assert_eq!(sp.state().sub, 5, "nothing was written while the job had the room");
            drop(job);
        });
        let said = said.lock().unwrap().join(" ");
        assert!(said.contains("Stopped while a fade or an announcement still had Fake Room") && said.contains("sub"), "{said}");
    }

    #[test]
    fn a_loop_stopped_between_two_jobs_still_puts_the_sound_back_when_the_room_is_free() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let handle = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| handle.switched());
        let uuid = sp.player().uuid.clone();
        let (taken, _) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
        let job = taken.got().unwrap();
        let done = handle.release();
        std::thread::sleep(Duration::from_millis(80));
        drop(job);
        done.recv_timeout(Duration::from_secs(5)).expect("the loop ended");
        assert_eq!(sp.state().sub, 4, "it took the room back, and put the sound back");
    }

    // ---------------------------------------------------------- two note slots: the loop's and a job's on a lent room

    /// A fade that was killed at volume 0: its note says the volume was 30.
    fn fade_note(key: &str) -> crate::domain::note::Note {
        use crate::domain::note::{Fade, Job, Note};
        Note { room: key.into(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Fade(Fade { before: 30, low: 0, high: 30, started: false, restore: true }) }
    }

    #[test]
    fn a_job_killed_on_a_lent_room_is_put_back_by_the_loop_when_it_gets_the_room_back_and_its_note_stays() {
        use crate::app::ports::job_slot;
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| {
            s.format = AudioFormat(59);
            s.volume = 30;
        });
        with_rules(&store, &["tv film"]);
        let uuid = sp.player().uuid.clone();
        let handle = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| handle.switched());
        assert!(store.note_text(&uuid).is_some(), "the loop's note");
        let (taken, lent) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
        assert!(lent, "a live loop lent the room");
        let job = taken.got().unwrap();
        // the job writes to its own slot, never over the loop's note, and dies at volume 0
        store.save_note_for(true, &fade_note(&uuid)).unwrap();
        sp.edit(|s| s.volume = 0);
        assert!(store.note_text(&uuid).unwrap().contains("auto"), "the loop's note is still its own: {}", store.note_text(&uuid).unwrap());
        drop(job);
        wait_until(|| sp.state().volume == 30);
        wait_until(|| store.note_text(&job_slot(&uuid)).is_none());
        assert_eq!(sp.state().sub, 5, "the loop's profile is still on");
        assert!(store.note_text(&uuid).is_some(), "and its note is still there");
        assert!(!handle.is_done());
        drop(handle);
        assert_eq!(sp.state().sub, 4);
        assert!(store.note_text(&uuid).is_none());
    }

    #[test]
    fn startup_recovery_puts_back_the_job_slot_first_and_then_the_loops_note() {
        use crate::app::ports::job_slot;
        use crate::domain::note::{Job, Note};
        use crate::domain::Value;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let uuid = sp.player().uuid.clone();
        sp.edit(|s| {
            s.sub = 5;
            s.volume = 0;
        });
        store.save_note(&Note { room: uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(5))], group: None, played: None } }).unwrap();
        store.save_note(&fade_note(&job_slot(&uuid))).unwrap();
        let Recovery::Done(Some(said)) = recover::recover_locked(&sp, &store) else { panic!("both slots are dealt with") };
        assert_eq!((sp.state().volume, sp.state().sub), (30, 4));
        assert!(store.note_text(&uuid).is_none() && store.note_text(&job_slot(&uuid)).is_none());
        let (fade_at, auto_at) = (said.find("fade").unwrap_or(usize::MAX), said.find("automatic").unwrap_or(usize::MAX - 1));
        assert!(fade_at != usize::MAX && auto_at != usize::MAX - 1, "{said}");
        assert!(fade_at < auto_at, "the job's change is undone first: {said}");
        assert!(matches!(recover::recover_locked(&sp, &store), Recovery::Nothing));
    }

    #[test]
    fn a_loop_killed_during_a_lent_job_keeps_its_note_and_recovery_puts_the_profile_back_after_the_jobs_change() {
        use crate::app::ports::job_slot;
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| {
            s.format = AudioFormat(59);
            s.volume = 30;
        });
        with_rules(&store, &["tv film"]);
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let uuid = sp.player().uuid.clone();
        let (_tx, rx) = channel::<()>();
        let stop = AtomicBool::new(false);
        let (log, wall) = (said.clone(), FixedWall::at(MIN));
        std::thread::scope(|s| {
            struct Stops<'a>(&'a AtomicBool);
            impl Drop for Stops<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
            let _stops = Stops(&stop);
            let looping = s.spawn(|| {
                let lock = store.lock_auto(&uuid).unwrap().got().unwrap();
                let lease = Lease::new(&*store, &uuid, lock).with_patience(Duration::from_millis(150));
                let env = Env { sp: &*sp, store: &*store, wall: &wall, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(5), gated: true, window: false, switched: None, lease: Some(&lease) };
                run(&env, &mut Channel::new(rx, Pace::default()), &mut |m| log.lock().unwrap().push(m.text().to_string())).unwrap();
            });
            wait_until(|| sp.state().sub == 5);
            let (taken, lent) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
            assert!(lent);
            let job = taken.got().unwrap();
            store.save_note_for(true, &fade_note(&uuid)).unwrap();
            sp.edit(|s| s.volume = 0);
            stop.store(true, Ordering::SeqCst);
            looping.join().unwrap();
            // the loop is gone and the job dies too: both notes are on disk
            drop(job);
        });
        let said = said.lock().unwrap().join(" ");
        assert!(said.contains("kept in a note") && said.contains("sonostune recover"), "{said}");
        assert!(store.note_text(&uuid).is_some() && store.note_text(&job_slot(&uuid)).is_some(), "both notes survive");
        let Recovery::Done(Some(_)) = recover::recover_locked(&*sp, &*store) else { panic!("recovery has work") };
        assert_eq!((sp.state().volume, sp.state().sub), (30, 4), "the job's change is undone, then the profile");
        assert!(store.note_text(&uuid).is_none() && store.note_text(&job_slot(&uuid)).is_none());
    }

    #[test]
    fn a_second_job_recovers_what_the_first_one_left_on_a_lent_room_and_leaves_the_loops_note() {
        use crate::app::ports::job_slot;
        use crate::domain::note::{Job, Note};
        use crate::domain::Value;
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let uuid = sp.player().uuid.clone();
        sp.edit(|s| {
            s.volume = 0;
            s.sub = 5;
        });
        sp.set_now(NowPlaying { state: Play::Playing, ..Default::default() });
        store.save_note(&Note { room: uuid.clone(), name: "Fake Room".into(), since: recover::unix_now(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(5))], group: None, played: None } }).unwrap();
        // a live loop waits for the room, and the first job died on it
        let _waiting = store.lend_room(&uuid).unwrap().unwrap();
        store.save_note_for(true, &fade_note(&uuid)).unwrap();
        let mut log = Vec::new();
        let o = crate::app::fade::Opts { way: crate::domain::fade::Way::Out, length: Duration::from_secs(300), to: None, only_if_playing: false };
        let done = crate::app::fade::fade(&sp, &store, &o, &Instant_, &mut |m| log.push(m.to_string())).unwrap();
        assert_eq!(done.ended, crate::app::fade::Ended::Finished, "{}", done.said);
        assert!(log.iter().any(|l| l.contains("fade")), "the first job's leftover was dealt with first: {log:?}");
        assert_eq!(sp.volumes_written()[0], 30, "its volume was put back before the new fade started");
        assert_eq!(sp.state().sub, 5, "the loop's profile was not undone");
        assert!(store.note_text(&uuid).unwrap().contains("auto"), "the loop's note is untouched");
        assert!(store.note_text(&job_slot(&uuid)).is_none(), "the second job cleared its own slot");
    }

    #[test]
    fn the_ceiling_loop_puts_back_a_job_that_died_on_its_lent_room() {
        use crate::app::ports::job_slot;
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.volume = 30);
        ceiling::set(&*sp, &*store, Some(50), ceiling::Via::Window).unwrap();
        let uuid = sp.player().uuid.clone();
        let (h, _tx, _said) = ceilings_only(&sp, &store);
        wait_until(|| store.lock_held(&uuid));
        let (taken, lent) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
        assert!(lent);
        let job = taken.got().unwrap();
        store.save_note_for(true, &fade_note(&uuid)).unwrap();
        sp.edit(|s| s.volume = 0);
        drop(job);
        wait_until(|| sp.state().volume == 30);
        wait_until(|| store.note_text(&job_slot(&uuid)).is_none());
        wait_until(|| !store.room_lent(&uuid));
        h.finish();
    }
    #[test]
    fn a_measurement_or_a_hold_is_refused_on_a_lent_room_and_the_loops_note_is_untouched() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        let uuid = sp.player().uuid.clone();
        let handle = loop_for(&sp, &store, None, Arc::default());
        wait_until(|| handle.switched());
        let note = store.note_text(&uuid).unwrap();
        // a job asks, the loop lets go and waits: the lock is free for a moment but the room is lent
        let ask = store.ask_for_room(&uuid).unwrap().unwrap();
        // the loop marks the room lent first and lets go of its lock right after: wait for both
        wait_until(|| store.room_lent(&uuid) && !store.lock_held(&uuid));
        let e = measure_guard(&*store, &uuid, "Fake Room").err().expect("refused").to_string();
        assert!(e.contains("Another sonostune"), "{e}");
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = said.clone();
        let hold = Handle::start_hold(sp.clone(), store.clone(), "late".into(), Duration::from_secs(600), Box::new(move |m| log.lock().unwrap().push(m.text().to_string())), None);
        wait_until(|| hold.refused());
        assert!(matches!(store.lock_auto(&uuid).unwrap(), LockOutcome::HeldElsewhere | LockOutcome::HeldHere), "a plain taker never gets a lent room");
        assert_eq!(store.note_text(&uuid).unwrap(), note, "the loop's note was not written over");
        assert_eq!(sp.state().sub, 5, "and nothing was changed on the speaker");
        drop(ask);
        drop(hold);
        // the loop is only waiting for the ask to end: it takes the room back and goes on
        wait_until(|| !store.room_lent(&uuid));
        assert!(!handle.is_done());
        drop(handle);
        assert_eq!(sp.state().sub, 4);
    }
    #[test]
    fn rules_started_while_the_ceiling_loop_has_lent_the_room_are_turned_away_for_now_and_start_after() {
        let (sp, store) = (Arc::new(FakeSpeaker::new()), Arc::new(MemStore::default()));
        sp.edit(|s| s.format = AudioFormat(59));
        with_rules(&store, &["tv film"]);
        ceiling::set(&*sp, &*store, Some(90), ceiling::Via::Window).unwrap();
        let uuid = sp.player().uuid.clone();
        let (ceilings, _tx, _said) = ceilings_only(&sp, &store);
        wait_until(|| store.lock_held(&uuid));
        // a job has the room and the ceiling loop waits for it
        let (taken, lent) = crate::app::lease::take_room_within(&*store, &uuid, Duration::from_secs(5)).unwrap();
        assert!(lent);
        let job = taken.got().unwrap();
        // the window starts the rules' loop: turned away, and told to try again, not "another sonostune"
        let said = Arc::new(std::sync::Mutex::new(Vec::new()));
        let early = loop_for(&sp, &store, None, said.clone());
        wait_until(|| early.refused_here());
        assert!(said.lock().unwrap().is_empty(), "{:?}", said.lock().unwrap());
        assert_eq!(sp.state().sub, 4, "nothing was switched");
        drop(early);
        // the job ends and the ceiling loop is released, as the window does: the next try gets the room
        drop(job);
        let done = ceilings.release();
        done.recv_timeout(Duration::from_secs(5)).expect("the ceiling loop ended");
        let late = loop_for(&sp, &store, None, said.clone());
        wait_until(|| late.switched());
        assert!(!late.refused());
        drop(late);
    }

    // ---------------------------------------------------------- a profile that sets nothing (0.6.0 left old files empty)

    fn old_volume_only(store: &MemStore) {
        store.save_profile("loud", &vec![(Setting::Volume, crate::domain::Value::Level(80)), (Setting::Light, crate::domain::Value::On(true)), (Setting::Lock, crate::domain::Value::On(true))]).unwrap();
    }

    /// Something that leaves the undo step of an earlier change in the store.
    fn earlier_step(store: &MemStore) -> Sound {
        let step = vec![(Setting::Sub, crate::domain::Value::Level(9))];
        store.save_undo(ME, &step).unwrap();
        step
    }

    #[test]
    fn a_rule_with_an_empty_profile_writes_nothing_keeps_the_undo_step_and_says_so_once() {
        let (sp, store) = rig();
        old_volume_only(&store);
        let step = earlier_step(&store);
        let r = rules(&["tv loud"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().expect("it says so");
        assert!(said.contains("'loud' holds nothing that is used any more") && said.contains("did not switch to it") && said.contains("remove the rule"), "{said}");
        assert!(!said.contains("Switched") && !said.contains("Undo puts"), "{said}");
        assert!(sp.writes().is_empty(), "{:?}", sp.writes());
        assert_eq!(store.load_undo(ME).unwrap(), Some(step), "the undo step stays");
        assert_eq!(store.note_count(), 0, "no note for a switch that never happened");
        assert!(!auto.switched());
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1)).unwrap(), None, "said once");
        auto.finish(&sp, &store);
        assert!(sp.writes().is_empty());
    }

    #[test]
    fn a_rule_with_an_empty_profile_still_sets_a_ceiling() {
        let (sp, store) = rig();
        old_volume_only(&store);
        sp.edit(|s| s.volume = 80);
        let r = rules(&["tv loud +ceiling 30"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
        assert!(!said.contains("changed nothing") && !said.contains("Nothing was changed"), "{said}");
        assert_eq!(auto.rule_ceiling(), Some(30));
        ceiling::Guard::default().look(&sp, &store, auto.rule_ceiling());
        assert_eq!(sp.state().volume, 30);
    }

    #[test]
    fn a_rule_with_an_empty_profile_and_its_own_light_sets_the_light_and_does_not_claim_the_profile() {
        for way in ["finish", "no rule fits", "the rule is taken out"] {
            let (sp, store) = rig();
            old_volume_only(&store);
            let r = rules(&["tv loud +light on"]);
            let mut auto = Auto::default();
            let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().unwrap();
            assert!(said.starts_with("Turned the status light on by itself: the TV is on."), "{way}: {said}");
            assert!(said.contains("'loud' holds nothing that is used any more") && !said.contains("Switched to"), "{way}: {said}");
            assert!(said.ends_with(&format!(". {}", msg!("auto-profile-unused", profile = "loud"))), "{way}: {said}");
            assert_eq!(sp.state().light, Some(true), "{way}");
            assert_eq!(store.load_undo(ME).unwrap().unwrap(), [(Setting::Light, crate::domain::Value::On(false))], "{way}: undo holds the light");
            assert_eq!(store.note_count(), 1, "{way}");
            match way {
                "no rule fits" => {
                    tv_off(&sp);
                    auto.tick(&sp, &store, &r, MIN, at(1)).unwrap();
                    auto.tick(&sp, &store, &r, MIN, at(1) + GRACE).unwrap();
                }
                "the rule is taken out" => {
                    auto.tick(&sp, &store, &[], MIN, at(5)).unwrap();
                }
                _ => {
                    auto.finish(&sp, &store);
                }
            }
            assert_eq!(sp.state().light, Some(false), "{way}: put back");
            assert_eq!(store.note_count(), 0, "{way}");
        }
    }

    #[test]
    fn a_rule_whose_profile_has_nothing_this_speaker_takes_writes_nothing_and_says_so() {
        let (sp, store) = rig();
        sp.edit(|s| s.caps.sub = false);
        store.save_profile("bass", &vec![(Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let step = earlier_step(&store);
        let r = rules(&["tv bass"]);
        let mut auto = Auto::default();
        let said = auto.tick(&sp, &store, &r, MIN, at(0)).unwrap().expect("it says so");
        assert!(said.contains("none of the settings in 'bass'") && said.contains("did not switch to it") && said.contains("remove the rule"), "{said}");
        assert!(!said.contains("Switched") && !said.contains("Undo puts"), "{said}");
        assert!(sp.writes().is_empty(), "{:?}", sp.writes());
        assert_eq!(store.load_undo(ME).unwrap(), Some(step), "the undo step stays");
        assert_eq!((store.note_count(), auto.switched()), (0, false));
        assert_eq!(auto.tick(&sp, &store, &r, MIN, at(1)).unwrap(), None, "said once");
        // with its own light the light is still set, and the sentence does not claim the profile
        let (sp, store) = rig();
        sp.edit(|s| s.caps.sub = false);
        store.save_profile("bass", &vec![(Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let said = Auto::default().tick(&sp, &store, &rules(&["tv bass +light on"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Turned the status light on by itself") && said.contains("none of the settings in 'bass'") && !said.contains("Switched to"), "{said}");
        assert_eq!(sp.state().light, Some(true));
    }

    #[test]
    fn a_light_that_fails_beside_an_empty_profile_keeps_the_undo_step_and_never_names_a_switch_that_failed() {
        let (sp, store) = rig();
        old_volume_only(&store);
        let step = earlier_step(&store);
        sp.fail_writes_of(Setting::Light);
        let mut auto = Auto::default();
        let e = auto.tick(&sp, &store, &rules(&["tv loud +light on"]), MIN, at(0)).unwrap_err().to_string();
        assert_eq!(e, format!("{} {}", msg!("auto-set-failed"), msg!("auto-profile-unused", profile = "loud")));
        assert_eq!(store.load_undo(ME).unwrap(), Some(step), "nothing was written, so the undo step stays");
        assert_eq!(store.note_count(), 0);
    }

    #[test]
    fn a_profile_the_speaker_refuses_keeps_the_undo_step() {
        let (sp, store) = rig();
        store.save_profile("bass", &vec![(Setting::Sub, crate::domain::Value::Level(2))]).unwrap();
        let step = earlier_step(&store);
        sp.fail_writes_of(Setting::Sub);
        let mut auto = Auto::default();
        let e = auto.tick(&sp, &store, &rules(&["tv bass"]), MIN, at(0)).unwrap_err().to_string();
        assert_eq!(e, msg!("auto-switch-failed", profile = "bass"));
        assert_eq!(store.load_undo(ME).unwrap(), Some(step), "nothing was written, so the undo step stays");
    }

    #[test]
    fn a_profile_that_is_used_still_switches_when_the_speaker_takes_some_of_it() {
        let (sp, store) = rig();
        sp.edit(|s| s.caps.sub = false);
        store.save_profile("mix", &vec![(Setting::Sub, crate::domain::Value::Level(2)), (Setting::Bass, crate::domain::Value::Level(3))]).unwrap();
        let said = Auto::default().tick(&sp, &store, &rules(&["tv mix"]), MIN, at(0)).unwrap().unwrap();
        assert!(said.starts_with("Switched to 'mix' by itself"), "{said}");
        assert_eq!(sp.writes(), [Setting::Bass]);
    }

    #[test]
    fn an_empty_profile_after_another_rule_switched_leaves_the_sound_from_before_to_come_back() {
        for way in ["finish", "no rule fits", "the rule is taken out"] {
            let (sp, store) = rig();
            old_volume_only(&store);
            let r = rules(&["tv film", "music loud"]);
            let mut auto = Auto::default();
            auto.tick(&sp, &store, &r, MIN, at(0)).unwrap();
            assert_eq!(sp.state().sub, 5, "the first rule switched");
            let step = store.load_undo(ME).unwrap();
            assert!(step.as_ref().is_some_and(|s| s.contains(&(Setting::Sub, crate::domain::Value::Level(4)))), "{way}");
            // the next rule in charge has a profile that sets nothing
            tv_off(&sp);
            music(&sp);
            let writes = sp.writes().len();
            let said = auto.tick(&sp, &store, &r, MIN, at(1)).unwrap().unwrap();
            assert!(said.contains("'loud' holds nothing"), "{way}: {said}");
            assert_eq!(sp.writes().len(), writes, "{way}: nothing written");
            assert_eq!(store.load_undo(ME).unwrap(), step, "{way}: the undo step is the first rule's");
            assert_eq!(store.note_count(), 1, "{way}: the note for the first switch stays");
            assert!(auto.switched(), "{way}");
            match way {
                "no rule fits" => {
                    sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
                    auto.tick(&sp, &store, &r, MIN, at(2)).unwrap();
                    auto.tick(&sp, &store, &r, MIN, at(2) + GRACE).unwrap();
                }
                "the rule is taken out" => {
                    auto.tick(&sp, &store, &[], MIN, at(5)).unwrap();
                }
                _ => {
                    auto.finish(&sp, &store);
                }
            }
            assert_eq!((sp.state().sub, sp.state().night), (4, false), "{way}: the sound from before is back");
            assert_eq!(store.note_count(), 0, "{way}");
        }
    }

    #[test]
    fn a_rule_naming_an_empty_profile_is_refused_unless_it_does_something_else() {
        let store = MemStore::default();
        old_volume_only(&store);
        let e = add(&store, &["tv", "loud"]).unwrap_err().to_string();
        assert!(e.contains("'loud' holds nothing that is used any more") && e.contains("Save"), "{e}");
        assert!(store.load_auto().unwrap().rules.is_empty(), "no rule was made");
        for extra in [&["+light", "on"][..], &["+lock", "off"], &["+ceiling", "30"], &["+regroup"]] {
            let mut words = vec!["tv", "loud"];
            words.extend(extra);
            add(&store, &words).unwrap_or_else(|e| panic!("{extra:?}: {e}"));
        }
        add(&store, &["any", "07:00-09:00", "loud", "+play", "Radio"]).unwrap();
        // the same through the form
        let e = add_from_form(&store, Trigger::Any, "", "", "loud").unwrap_err().to_string();
        assert!(e.contains("holds nothing"), "{e}");
        // a profile that is used, and one that is not there, are as before
        store.save_profile("bed", &vec![(Setting::Sub, crate::domain::Value::Level(1))]).unwrap();
        add(&store, &["music", "bed"]).unwrap();
        assert!(add(&store, &["music", "nope"]).unwrap_err().to_string().contains("nope"));
    }
}
