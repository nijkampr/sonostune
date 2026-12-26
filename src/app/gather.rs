//! Several rooms together with one command: `group --here Kitchen Bath` and `group --all` bring rooms to the room you control (or
//! to the room that leads its group), `ungroup --all` lets every room of the group play on its own again.
//!
//! Joining takes away what a room played. So a room that plays something of its own, shows the TV or a line-in, holds a session
//! from another app, or can't be read is left out and named with the reason, unless the person said `--anyway`. A room that plays
//! together with other rooms is left out too (joining would take it out of that group; with `--anyway` it goes), and a room that
//! leads other rooms only goes with `--anyway` and when every room it leads was asked for too: those join first. Every refusal about names is made before anything is sent. One room that
//! fails does not stop the others, and the answer says how the group looks afterwards, from a fresh reading of the layout.
//! No volume is changed, and nothing is put back when the person stops: rooms that joined stay joined, and the answer says so.

use super::coded::{Code, Worded};
use super::grouping::{find_other, names};
use super::playback::{self, Open};
use super::ports::{LockOutcome, Speaker, Store};
use super::regroup;
use super::retry::retry;
use super::scene::Voice;
use crate::domain::now::clean_text;
use crate::domain::{Play, Player, Source};
use crate::i18n::msg;
use crate::R;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The option that lets a room go on although what it plays is lost.
pub const ANYWAY: &str = "--anyway";

/// Which rooms are asked to join.
#[derive(Clone, Copy, Debug)]
pub enum Asked<'a> {
    /// These rooms, by name (or address or id).
    Named(&'a [String]),
    /// Every room on the network that can be joined.
    All,
}

/// Why a room was left out. Fixed words in `--json`, never translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Something else is using the room (a measurement, a fade, a held profile).
    Busy,
    /// Something that was cut short left the room changed: waiting does not help, `recover` does.
    CutShort,
    /// What it plays, or what is loaded in it, can't be read.
    Unreadable,
    /// It shows the TV.
    Tv,
    /// It plays from its line-in.
    LineIn,
    /// It plays music of its own.
    Playing,
    /// It holds a session from another app (the Spotify app, AirPlay), which can't be put back.
    Session,
    /// It follows another group.
    InGroup,
    /// It leads rooms that are not coming along.
    LeadsOthers,
}

impl Why {
    /// The order the reasons are said in.
    pub const ORDER: [Why; 9] = [Why::Playing, Why::Tv, Why::LineIn, Why::Session, Why::Unreadable, Why::InGroup, Why::LeadsOthers, Why::Busy, Why::CutShort];

    /// The word `--json` uses.
    pub fn word(self) -> &'static str {
        match self {
            Why::Busy => "busy",
            Why::CutShort => "cut_short",
            Why::Unreadable => "unreadable",
            Why::Tv => "tv",
            Why::LineIn => "line_in",
            Why::Playing => "playing",
            Why::Session => "app_session",
            Why::InGroup => "in_group",
            Why::LeadsOthers => "leads_others",
        }
    }

    /// Does `--anyway` bring the room? A room that is busy or was left changed, or that leads rooms that stay behind, never goes.
    pub fn anyway_joins(self) -> bool {
        !matches!(self, Why::Busy | Why::CutShort | Why::LeadsOthers)
    }
}

/// What a gathering came to, room by room. Names are cleaned.
#[derive(Debug, Default)]
pub struct Gathered {
    /// The room the others joined: the room that leads the group of the room we control.
    pub lead: String,
    /// `--all`: no room was named.
    pub all: bool,
    pub joined: Vec<String>,
    /// Rooms that were in the group already.
    pub already: Vec<String>,
    pub left_out: Vec<(String, Why)>,
    /// A room that did not join, and why.
    pub failed: Vec<(String, String)>,
    /// A room that may or may not have joined: the layout could not tell, and why.
    pub unsure: Vec<(String, String)>,
    /// Rooms not tried because the person stopped.
    pub not_tried: Vec<String>,
    /// Rooms that joined from the TV: their TV sound is off.
    pub tv_off: Vec<String>,
    /// Who plays with the lead afterwards (the lead first), from a fresh reading. None when it can't be read.
    pub group: Option<Vec<String>>,
    /// How many rooms were not in the group and were meant to join.
    pub wanted: usize,
}

impl Gathered {
    /// Did it come to what was asked? A room named and not joined is a failure. With `--all` a room left out is not as long as another
    /// one joined; a failure is, and so is a run where no room joined although not every room was in the group already.
    pub fn ok(&self) -> bool {
        let clean = self.failed.is_empty() && self.unsure.is_empty() && self.not_tried.is_empty();
        if self.all {
            clean && !(self.joined.is_empty() && self.wanted > 0)
        } else {
            clean && self.left_out.is_empty()
        }
    }

    /// The whole story in short sentences, one per line.
    pub fn text(&self) -> String {
        self.said(Voice::Command)
    }

    /// The same for the window and the phone: no command and no option anywhere, and no hint about `--anyway` (the window asks about it
    /// in a question of its own, see `gather_window`).
    pub fn window_text(&self) -> String {
        self.said(Voice::Window)
    }

    fn said(&self, voice: Voice) -> String {
        let mut lines = Vec::new();
        let lead = self.lead.as_str();
        if !self.joined.is_empty() {
            lines.push(msg!("gather-joined", count = (self.joined.len() as i64), rooms = names(&self.joined), lead = lead));
        }
        if !self.already.is_empty() {
            lines.push(msg!("gather-already", count = (self.already.len() as i64), rooms = names(&self.already), lead = lead));
        }
        for why in Why::ORDER {
            let rooms: Vec<String> = self.left_out.iter().filter(|(_, w)| *w == why).map(|(r, _)| r.clone()).collect();
            match why {
                // the command that helps names one room, so each has a line of its own
                Why::CutShort => lines.extend(rooms.iter().map(|room| left_line(why, std::slice::from_ref(room), voice))),
                _ if rooms.is_empty() => {}
                _ => lines.push(left_line(why, &rooms, voice)),
            }
        }
        // the rooms are named: others in the list may be ones that never come along
        let could: Vec<String> = self.left_out.iter().filter(|(_, w)| w.anyway_joins()).map(|(r, _)| r.clone()).collect();
        if !could.is_empty() && voice == Voice::Command {
            lines.push(msg!("gather-anyway-hint", rooms = names(&could), flag = ANYWAY));
        }
        lines.extend(self.failed.iter().map(|(room, why)| match voice {
            Voice::Command => msg!("gather-failed", room = room.as_str(), lead = lead, why = why.as_str()),
            Voice::Window => msg!("window-gather-failed", room = room.as_str(), lead = lead, why = why.as_str()),
        }));
        lines.extend(self.unsure.iter().map(|(room, why)| msg!("gather-unsure", room = room.as_str(), lead = lead, why = why.as_str())));
        if !self.not_tried.is_empty() {
            lines.push(match voice {
                Voice::Command => msg!("gather-not-tried", rooms = names(&self.not_tried)),
                Voice::Window => msg!("window-gather-not-tried", rooms = names(&self.not_tried)),
            });
        }
        for room in &self.tv_off {
            lines.push(match voice {
                Voice::Command => msg!("gather-tv-gone", room = room.as_str(), ungroup = ungroup_command(room), tv = format!("sonostune {} tv", regroup::option("--room", room))),
                Voice::Window => msg!("window-gather-tv-gone", room = room.as_str(), button = msg!("window-rooms-leave")),
            });
        }
        lines.push(group_line(lead, self.group.as_deref()));
        lines.join("\n")
    }
}

fn ungroup_command(room: &str) -> String {
    format!("sonostune {} ungroup", regroup::option("--room", room))
}

fn recover_command(room: &str) -> String {
    format!("sonostune recover {}", regroup::option("--room", room))
}

/// The line for the rooms left out for one reason.
fn left_line(why: Why, rooms: &[String], voice: Voice) -> String {
    let (count, list) = (rooms.len() as i64, names(rooms));
    match why {
        Why::Busy => msg!("gather-left-busy", count = count, rooms = list),
        Why::Unreadable => msg!("gather-left-unreadable", count = count, rooms = list),
        Why::Tv => msg!("gather-left-tv", count = count, rooms = list),
        Why::LineIn => msg!("gather-left-line-in", count = count, rooms = list),
        Why::Playing => msg!("gather-left-playing", count = count, rooms = list),
        Why::Session => msg!("gather-left-session", count = count, rooms = list),
        Why::InGroup => msg!("gather-left-in-group", count = count, rooms = list),
        Why::CutShort if voice == Voice::Window => msg!("window-gather-left-cut-short", room = list),
        Why::CutShort => msg!("gather-left-cut-short", room = list, command = recover_command(&rooms[0])),
        Why::LeadsOthers if voice == Voice::Window => msg!("window-gather-left-leads", count = count, rooms = list, button = msg!("window-rooms-leave")),
        Why::LeadsOthers => msg!("gather-left-leads", count = count, rooms = list, command = ungroup_command(&rooms[0])),
    }
}

/// How the group looks, in one sentence.
fn group_line(lead: &str, group: Option<&[String]>) -> String {
    match group {
        None => msg!("gather-group-unknown"),
        Some(g) if g.len() > 1 => msg!("group-now-with", room = lead, rooms = names(&g[1..])),
        Some(_) => msg!("group-alone", room = lead),
    }
}

/// Who plays with the room `lead` right now, the lead first, from a fresh reading of the layout. None when any answer is missing:
/// a half list would say a room is out of the group when it is only unread.
fn fresh_group(sp: &dyn Speaker, rooms: &[Player], lead: &Player) -> Option<Vec<String>> {
    let mut group = vec![clean_text(&lead.room)];
    let me = sp.player();
    for p in rooms.iter().chain(std::iter::once(me).filter(|m| !rooms.iter().any(|p| p.uuid == m.uuid))) {
        if p.uuid != lead.uuid && sp.coordinator_of(&p.uuid).ok()? == lead.uuid {
            group.push(clean_text(&p.room));
        }
    }
    Some(group)
}

/// The locks held, and the rooms that can't be touched, by uuid, with the reason (`Busy` or `CutShort`).
type Held = (Vec<Box<dyn Send>>, HashMap<String, Why>);

/// Hold the rooms in `must` (the room we control and the room that is joined), the rooms that are asked and the grouping lock while
/// rooms change, so a measurement, a fade or a rule can't change them meanwhile. A room in `must` that is busy stops the whole
/// command; another room that is busy, or that holds a note of something cut short or a clock rule's profile, is returned by id so
/// it is left out with a word of its own.
fn hold(store: &dyn Store, must: &[&Player], others: &[Player]) -> R<Held> {
    let needed = |p: &Player| must.iter().any(|m| m.uuid == p.uuid);
    // always in one order, so two commands can't wait on each other
    let mut all: Vec<&Player> = others.iter().collect();
    all.extend(must);
    all.sort_by(|a, b| a.uuid.cmp(&b.uuid));
    all.dedup_by(|a, b| a.uuid == b.uuid);
    let mut held = Vec::new();
    let mut busy = HashMap::new();
    for p in all {
        let room = clean_text(&p.room);
        match super::service::lock_for_job(store, &p.uuid) {
            Ok(LockOutcome::Got(lock)) => held.push(lock),
            Ok(_) if needed(p) => return Err(msg!("scene-room-busy", room = room.as_str()).into()),
            Ok(_) => {
                busy.insert(p.uuid.clone(), Why::Busy);
            }
            Err(e) => return Err(msg!("scene-cant-lock", why = e.to_string()).into()),
        }
    }
    match super::auto::grouping_lock(store) {
        Ok(Some(lock)) => held.push(lock),
        Ok(None) => return Err(msg!("scene-grouping-busy").into()),
        Err(e) => return Err(msg!("scene-cant-lock", why = e.to_string()).into()),
    }
    // a clock rule's profile or a note of something cut short sits on the room: a join would be written over by its put-back
    for p in others.iter().chain(must.iter().copied()) {
        let room = clean_text(&p.room);
        let found = if let Some(said) = super::recover::held_by_clock_room(store, &p.uuid, &room) {
            Some((Why::Busy, said))
        } else if !matches!(store.load_note(&p.uuid), Ok(None)) {
            Some((Why::CutShort, msg!("gather-note-pending", room = room.as_str(), command = recover_command(&room))))
        } else {
            None
        };
        if let Some((why, said)) = found {
            if needed(p) {
                // the window has no command to type: it says what to press
                return Err(if why == Why::CutShort { Worded::boxed(Code::Failed, said, msg!("window-gather-note-pending", room = room.as_str())) } else { said.into() });
            }
            // a room that is in use right now is only busy: its note is of the job that runs
            busy.entry(p.uuid.clone()).or_insert(why);
        }
    }
    Ok((held, busy))
}

/// Who leads every room of the house, each asked fresh. A room that can't be read stops the command: the layout is the whole
/// house's, so a failure here says nothing can be trusted.
fn layout(sp: &dyn Speaker, rooms: &[Player], me: &Player) -> R<HashMap<String, String>> {
    let mut leads = HashMap::new();
    for p in rooms.iter().chain(std::iter::once(me)) {
        if !leads.contains_key(&p.uuid) {
            let lead = sp.coordinator_of(&p.uuid).map_err(|_| msg!("group-cant-check", room = clean_text(&me.room)))?;
            leads.insert(p.uuid.clone(), lead);
        }
    }
    Ok(leads)
}

/// Which rooms the person lets join although they lose something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Yes {
    /// None: such a room is left out.
    No,
    /// All of them, whatever they lose (`--anyway`).
    ToAll,
    /// These rooms (unit ids), each for the loss it was asked about and no other: a room that plays something else by now (a session that
    /// can't be put back, where it was the queue) is left out again.
    To(Vec<(String, Why)>),
}

impl Yes {
    fn to(&self, uuid: &str, why: Why) -> bool {
        match self {
            Yes::No => false,
            Yes::ToAll => true,
            Yes::To(asked) => asked.iter().any(|(id, w)| id == uuid && *w == why),
        }
    }
}

/// What stops a room that is on its own from joining, and whether it shows the TV. `Err` is the reason; `Ok(true)` is a TV room
/// that goes along because the person said yes to that.
fn own_state(room: &Player, open: Open, yes: &Yes) -> Result<bool, Why> {
    let speaker = open(room.clone());
    let n = match playback::now(&*speaker, None) {
        Ok(n) => n,
        Err(_) if yes.to(&room.uuid, Why::Unreadable) => return Ok(false),
        Err(_) => return Err(Why::Unreadable),
    };
    let why = match n.source {
        Source::Tv => Some(Why::Tv),
        Source::LineIn => Some(Why::LineIn),
        // a session from another app has its own loss, whether it plays or not. When what is loaded can't be read we can't tell
        // whether it is one, playing or not, and a yes would end it: that room is unreadable, not playing
        _ => match super::session::read(&*speaker) {
            Err(_) => Some(Why::Unreadable),
            Ok(Some(_)) => Some(Why::Session),
            Ok(None) if matches!(n.state, Play::Playing | Play::Busy) => Some(Why::Playing),
            Ok(None) => None,
        },
    };
    match why {
        Some(w) if !yes.to(&room.uuid, w) => Err(w),
        _ => Ok(n.source == Source::Tv),
    }
}

/// Make the rooms asked for play together with the room `sp` controls, or with the room that leads its group. `rooms` is every room
/// on the network (a sub, a surround or the second of a stereo pair is no room of its own and is not in it).
///
/// `stop` is the person's Ctrl-C, looked at before each room: the rooms that joined stay joined, the others are not tried, and
/// the answer says which.
#[allow(clippy::too_many_arguments)]
pub fn gather(sp: &dyn Speaker, rooms: &[Player], open: Open, store: &dyn Store, asked: Asked, anyway: bool, stop: &AtomicBool) -> R<Gathered> {
    gather_as(sp, rooms, open, store, asked, if anyway { &Yes::ToAll } else { &Yes::No }, stop)
}

/// `gather` for a person who was asked about each room first: see [Yes].
#[allow(clippy::too_many_arguments)]
pub fn gather_as(sp: &dyn Speaker, rooms: &[Player], open: Open, store: &dyn Store, asked: Asked, yes: &Yes, stop: &AtomicBool) -> R<Gathered> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    // who is asked: every refusal about a name is made here, before anything is sent
    let mut wanted: Vec<Player> = Vec::new();
    match asked {
        Asked::Named(wanted_names) => {
            if wanted_names.is_empty() {
                // an empty name gives the sentence that says to name a room
                find_other(me, rooms, "")?;
            }
            for name in wanted_names {
                let p = find_other(me, rooms, name)?;
                if !wanted.iter().any(|w| w.uuid == p.uuid) {
                    wanted.push(p);
                }
            }
        }
        Asked::All => {
            for p in rooms.iter().filter(|p| p.uuid != me.uuid) {
                if !wanted.iter().any(|w| w.uuid == p.uuid) {
                    wanted.push(p.clone());
                }
            }
            if wanted.is_empty() {
                return Err(msg!("gather-no-other", room = mine.as_str()).into());
            }
        }
    }
    let leads = layout(sp, rooms, me)?;
    let lead_uuid = leads.get(&me.uuid).cloned().ok_or_else(|| msg!("group-cant-check", room = mine.as_str()))?;
    let lead = rooms.iter().chain(std::iter::once(me)).find(|p| p.uuid == lead_uuid).cloned().ok_or_else(|| msg!("group-cant-check", room = mine.as_str()))?;
    let (_held, busy) = hold(store, &[me, &lead], &wanted)?;
    // read again with the rooms held: the rooms are joined to a room that still leads, and none that leads others now is taken
    let mut leads = layout(sp, rooms, me)?;
    if leads.get(&me.uuid) != Some(&lead.uuid) {
        return Err(msg!("group-cant-check", room = mine.as_str()).into());
    }
    let leads_others = |leads: &HashMap<String, String>, uuid: &str| rooms.iter().any(|q| q.uuid != uuid && leads.get(&q.uuid).is_some_and(|l| l == uuid));
    if !matches!(yes, Yes::No) {
        // a room that leads others comes after them: when they all came along it leads nobody any more and can join too
        wanted.sort_by_key(|c| leads_others(&leads, &c.uuid));
    }
    let mut out = Gathered { lead: clean_text(&lead.room), all: matches!(asked, Asked::All), ..Gathered::default() };

    // one room at a time: what a room plays is looked at right before it joins, so music that starts there while the others join is seen
    for c in &wanted {
        let name = clean_text(&c.room);
        let theirs = leads.get(&c.uuid).cloned().unwrap_or_else(|| c.uuid.clone());
        if theirs == lead.uuid {
            out.already.push(name);
            continue;
        }
        out.wanted += 1;
        if stop.load(Ordering::SeqCst) {
            out.not_tried.push(name);
            continue;
        }
        let verdict = if let Some(why) = busy.get(&c.uuid) {
            Err(*why)
        } else if leads_others(&leads, &c.uuid) {
            Err(Why::LeadsOthers)
        } else if theirs != c.uuid {
            if yes.to(&c.uuid, Why::InGroup) { Ok(false) } else { Err(Why::InGroup) }
        } else {
            own_state(c, open, yes)
        };
        let was_tv = match verdict {
            Ok(tv) => tv,
            Err(why) => {
                out.left_out.push((name, why));
                continue;
            }
        };
        let sent = retry(|| sp.join_room(c, &lead.uuid));
        // trust the layout, not the answer: a join can land and still answer with an error
        match (sent, sp.coordinator_of(&c.uuid)) {
            (_, Ok(now)) if now == lead.uuid => {
                if was_tv {
                    out.tv_off.push(name.clone());
                }
                leads.insert(c.uuid.clone(), lead.uuid.clone());
                out.joined.push(name);
            }
            (Err(e), Ok(_)) => out.failed.push((name, e.to_string())),
            (Ok(()), Ok(_)) => out.failed.push((name, msg!("regroup-stayed"))),
            (sent, Err(e)) => out.unsure.push((name, sent.err().map_or_else(|| e.to_string(), |s| s.to_string()))),
        }
    }
    out.group = fresh_group(sp, rooms, &lead);
    Ok(out)
}

/// What taking a group apart came to. Names are cleaned.
#[derive(Debug, Default)]
pub struct Dissolved {
    /// The room that kept the music.
    pub lead: String,
    /// The group was only one room: nothing to do.
    pub alone: bool,
    pub left: Vec<String>,
    /// Rooms that stay because something else is using them.
    pub busy: Vec<String>,
    /// Rooms that stay because something that was cut short left them changed.
    pub cut_short: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub unsure: Vec<(String, String)>,
    pub not_tried: Vec<String>,
    /// Who still plays with the lead, the lead first, from a fresh reading. None when it can't be read.
    pub group: Option<Vec<String>>,
}

impl Dissolved {
    /// Every room of the group left.
    pub fn ok(&self) -> bool {
        self.failed.is_empty() && self.unsure.is_empty() && self.not_tried.is_empty() && self.busy.is_empty() && self.cut_short.is_empty()
    }

    pub fn text(&self) -> String {
        self.said(Voice::Command)
    }

    /// The same for the window and the phone: no command anywhere.
    pub fn window_text(&self) -> String {
        self.said(Voice::Window)
    }

    fn said(&self, voice: Voice) -> String {
        if self.alone {
            return msg!("group-not-grouped", room = self.lead.as_str());
        }
        let mut lines = Vec::new();
        if !self.left.is_empty() {
            lines.push(msg!("gather-ungrouped", count = (self.left.len() as i64), rooms = names(&self.left), lead = self.lead.as_str()));
        }
        if !self.busy.is_empty() {
            lines.push(msg!("gather-stays-busy", count = (self.busy.len() as i64), rooms = names(&self.busy)));
        }
        lines.extend(self.cut_short.iter().map(|room| match voice {
            Voice::Command => msg!("gather-stays-cut-short", room = room.as_str(), command = recover_command(room)),
            Voice::Window => msg!("window-gather-stays-cut-short", room = room.as_str()),
        }));
        lines.extend(self.failed.iter().map(|(room, why)| match voice {
            Voice::Command => msg!("gather-leave-failed", room = room.as_str(), why = why.as_str()),
            Voice::Window => msg!("window-gather-leave-failed", room = room.as_str(), why = why.as_str()),
        }));
        lines.extend(self.unsure.iter().map(|(room, why)| msg!("gather-leave-unsure", room = room.as_str(), why = why.as_str())));
        if !self.not_tried.is_empty() {
            lines.push(match voice {
                Voice::Command => msg!("gather-leave-not-tried", rooms = names(&self.not_tried)),
                Voice::Window => msg!("window-gather-leave-not-tried", rooms = names(&self.not_tried)),
            });
        }
        match &self.group {
            None => lines.push(msg!("gather-group-unknown")),
            Some(g) if g.len() > 1 => lines.push(msg!("gather-still-with", lead = self.lead.as_str(), rooms = names(&g[1..]))),
            Some(_) => {}
        }
        lines.join("\n")
    }
}

/// Every room of the group of the room `sp` controls plays on its own again, except the room that leads: it keeps the music.
/// `stop` is looked at before each room, as for `gather`.
pub fn dissolve(sp: &dyn Speaker, rooms: &[Player], store: &dyn Store, stop: &AtomicBool) -> R<Dissolved> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let leads = layout(sp, rooms, me)?;
    let lead_uuid = leads.get(&me.uuid).cloned().ok_or_else(|| msg!("group-cant-check", room = mine.as_str()))?;
    let lead = rooms.iter().chain(std::iter::once(me)).find(|p| p.uuid == lead_uuid).cloned().ok_or_else(|| msg!("group-cant-check", room = mine.as_str()))?;
    let members: Vec<Player> = rooms.iter().chain(std::iter::once(me)).filter(|p| p.uuid != lead.uuid && leads.get(&p.uuid) == Some(&lead.uuid)).fold(Vec::new(), |mut all, p| {
        if !all.iter().any(|q: &Player| q.uuid == p.uuid) {
            all.push(p.clone());
        }
        all
    });
    let mut out = Dissolved { lead: clean_text(&lead.room), alone: members.is_empty(), ..Dissolved::default() };
    if members.is_empty() {
        out.group = Some(vec![out.lead.clone()]);
        return Ok(out);
    }
    // the rooms that leave are held too: one that something else is using stays
    let (_held, busy) = hold(store, &[me], &members)?;
    // the layout is read again with the rooms held: what is changed is what was seen
    let leads = layout(sp, rooms, me)?;
    if members.iter().any(|m| leads.get(&m.uuid) != Some(&lead.uuid)) {
        return Err(msg!("group-cant-check", room = mine.as_str()).into());
    }
    for m in members {
        let name = clean_text(&m.room);
        if let Some(why) = busy.get(&m.uuid) {
            if *why == Why::CutShort { &mut out.cut_short } else { &mut out.busy }.push(name);
            continue;
        }
        if stop.load(Ordering::SeqCst) {
            out.not_tried.push(name);
            continue;
        }
        let sent = retry(|| sp.leave_room(&m));
        match (sent, sp.coordinator_of(&m.uuid)) {
            (_, Ok(now)) if now == m.uuid => out.left.push(name),
            (Err(e), Ok(_)) => out.failed.push((name, e.to_string())),
            (Ok(()), Ok(_)) => out.failed.push((name, msg!("regroup-stayed"))),
            (sent, Err(e)) => out.unsure.push((name, sent.err().map_or_else(|| e.to_string(), |s| s.to_string()))),
        }
    }
    out.group = fresh_group(sp, rooms, &lead);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::shell::shell_word;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::NowPlaying;
    use std::sync::Arc;

    static NEVER: AtomicBool = AtomicBool::new(false);

    fn p(room: &str, uuid: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: uuid.into(), room: room.into() }
    }

    /// Living Room is the room we control. Kitchen, Bath and Den are quiet rooms on their own.
    struct House {
        sp: Arc<FakeSpeaker>,
        rooms: Vec<Player>,
        others: HashMap<String, Arc<FakeSpeaker>>,
        store: Arc<MemStore>,
    }

    fn quiet() -> NowPlaying {
        NowPlaying { state: Play::Stopped, source: Source::Nothing, ..NowPlaying::default() }
    }

    impl House {
        fn new() -> House {
            let rooms = vec![p("Living Room", "RINCON_L", 1), p("Kitchen", "RINCON_K", 2), p("Bath", "RINCON_B", 3), p("Den", "RINCON_D", 4)];
            let sp = Arc::new(FakeSpeaker::with_player(rooms[0].clone()));
            sp.set_now(quiet());
            let mut others = HashMap::new();
            for r in &rooms[1..] {
                let o = Arc::new(FakeSpeaker::with_player(r.clone()));
                o.set_now(quiet());
                others.insert(r.uuid.clone(), o);
            }
            House { sp, rooms, others, store: Arc::new(MemStore::default()) }
        }
        fn room(&self, name: &str) -> Player {
            self.rooms.iter().find(|r| r.room == name).unwrap().clone()
        }
        fn at(&self, name: &str) -> &FakeSpeaker {
            &self.others[&self.room(name).uuid]
        }
        fn open(&self) -> impl Fn(Player) -> Box<dyn Speaker> + '_ {
            |p| match self.others.get(&p.uuid) {
                Some(o) => Box::new(o.clone()),
                None => Box::new(self.sp.clone()),
            }
        }
        fn names(list: &[&str]) -> Vec<String> {
            list.iter().map(|s| s.to_string()).collect()
        }
        fn go(&self, asked: &[&str], anyway: bool) -> R<Gathered> {
            let asked = Self::names(asked);
            gather(&*self.sp, &self.rooms, &self.open(), &*self.store, Asked::Named(&asked), anyway, &NEVER)
        }
        fn all(&self, anyway: bool) -> R<Gathered> {
            gather(&*self.sp, &self.rooms, &self.open(), &*self.store, Asked::All, anyway, &NEVER)
        }
        fn lead_of(&self, name: &str) -> String {
            self.sp.coordinator_of(&self.room(name).uuid).unwrap()
        }
        fn follow(&self, room: &str, lead: &str) {
            self.sp.set_coordinator(&self.room(room).uuid, &self.room(lead).uuid);
        }
    }

    #[test]
    fn named_rooms_join_the_room_we_control_and_the_answer_says_how_the_group_looks() {
        let h = House::new();
        let r = h.go(&["Kitchen", "bath"], false).unwrap();
        assert_eq!(r.joined, ["Kitchen", "Bath"]);
        assert!(r.ok() && r.left_out.is_empty());
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L", "RINCON_B joins RINCON_L"]);
        assert_eq!(r.text(), "Kitchen and Bath joined Living Room.\nLiving Room now plays together with Kitchen and Bath.");
        assert_eq!(r.group.as_deref().unwrap(), ["Living Room", "Kitchen", "Bath"]);
    }

    #[test]
    fn the_group_is_read_again_and_holds_rooms_that_were_not_named() {
        let h = House::new();
        h.follow("Den", "Living Room");
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.group.as_deref().unwrap(), ["Living Room", "Kitchen", "Den"], "Den was there before: it is in the reading, not in what we sent");
        assert_eq!(r.joined, ["Kitchen"]);
    }

    #[test]
    fn when_this_room_follows_another_the_rooms_join_the_room_that_leads() {
        let h = House::new();
        h.follow("Living Room", "Den");
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_D"], "they join the leader, not the room we control");
        assert_eq!(r.lead, "Den");
        assert_eq!(r.group.as_deref().unwrap(), ["Den", "Living Room", "Kitchen"]);
        assert_eq!(r.text(), "Kitchen joined Den.\nDen now plays together with Living Room and Kitchen.");
    }

    #[test]
    fn a_room_that_is_in_the_group_already_is_said_and_not_joined_again() {
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        let r = h.go(&["Kitchen", "Bath"], false).unwrap();
        assert_eq!(r.already, ["Kitchen"]);
        assert_eq!(r.joined, ["Bath"]);
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L"], "Kitchen was not sent again");
        assert!(r.text().contains("Kitchen already plays together with Living Room, so it was not joined again."), "{}", r.text());
        // the leader of our group is in it too
        h.follow("Living Room", "Den");
        let r = h.go(&["Den"], false).unwrap();
        assert_eq!(r.already, ["Den"]);
        assert!(r.ok());
    }

    #[test]
    fn a_name_that_does_not_work_is_refused_before_anything_is_sent() {
        let h = House::new();
        // a good name first: still nothing is sent when a later one is bad
        for bad in ["Garage", "Living Room", " ", "RINCON_L"] {
            let e = h.go(&["Kitchen", bad], false).unwrap_err().to_string();
            assert!(!e.is_empty(), "{bad}");
            assert!(h.sp.changes().is_empty(), "{bad}: {:?}", h.sp.changes());
        }
        let e = h.go(&["Kitchen", "Garage"], false).unwrap_err().to_string();
        assert!(e.contains("no room called 'Garage'") && e.contains("Kitchen, Bath, Den"), "{e}");
        let e = h.go(&["living room"], false).unwrap_err().to_string();
        assert!(e.contains("can't join itself"), "{e}");
        assert!(h.go(&[], false).unwrap_err().to_string().contains("say which room"));
    }

    #[test]
    fn a_name_that_fits_two_rooms_is_refused_before_anything_is_sent() {
        let mut h = House::new();
        h.rooms.push(p("kitchen", "RINCON_K2", 9));
        let e = h.go(&["Bath", "KITCHEN"], false).unwrap_err();
        assert_eq!(crate::app::coded::code_of(&*e), crate::app::coded::Code::DuplicateRoom);
        assert!(h.sp.changes().is_empty());
        assert!(e.to_string().contains("RINCON_K2"), "{e}");
    }

    #[test]
    fn the_same_room_named_twice_is_joined_once() {
        let h = House::new();
        let r = h.go(&["Kitchen", "kitchen", "RINCON_K"], false).unwrap();
        assert_eq!(r.joined, ["Kitchen"]);
        assert_eq!(h.sp.changes().len(), 1);
    }

    #[test]
    fn a_room_that_plays_music_is_left_out_unless_anyway() {
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        let r = h.go(&["Kitchen", "Bath"], false).unwrap();
        assert_eq!(r.joined, ["Bath"]);
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Playing)]);
        assert!(!r.ok(), "a room that was named and did not join is a failure");
        assert!(r.text().contains("Kitchen is playing something, and joining would stop it, so it was left out.") && r.text().contains("--anyway"), "{}", r.text());
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L"]);
        let r = h.go(&["Kitchen"], true).unwrap();
        assert_eq!(r.joined, ["Kitchen"]);
        assert!(r.ok());
    }

    #[test]
    fn a_paused_or_stopped_room_is_free_to_join() {
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Paused, source: Source::Queue, ..NowPlaying::default() });
        assert!(h.go(&["Kitchen"], false).unwrap().ok());
    }

    #[test]
    fn a_room_on_the_tv_or_a_line_in_is_left_out_and_with_anyway_the_lost_tv_sound_is_said() {
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        h.at("Bath").set_now(NowPlaying { state: Play::Stopped, source: Source::LineIn, ..NowPlaying::default() });
        let r = h.go(&["Kitchen", "Bath"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Tv), ("Bath".to_string(), Why::LineIn)]);
        assert!(h.sp.changes().is_empty());
        let t = r.text();
        assert!(t.contains("Kitchen is set to the TV") && t.contains("Bath plays from its line-in"), "{t}");
        let r = h.go(&["Kitchen", "Bath"], true).unwrap();
        assert_eq!(r.joined, ["Kitchen", "Bath"]);
        assert_eq!(r.tv_off, ["Kitchen"], "only the TV room lost its sound");
        let t = r.text();
        assert!(t.contains("Kitchen's TV sound is off while it is grouped") && t.contains(&format!("sonostune --room {} ungroup", shell_word("Kitchen"))) && t.contains(&format!("sonostune --room {} tv", shell_word("Kitchen"))), "{t}");
    }

    #[test]
    fn a_room_that_cannot_be_read_is_left_out_unless_anyway() {
        let h = House::new();
        h.at("Kitchen").fail_read_answer(true);
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Unreadable)]);
        assert!(h.sp.changes().is_empty());
        assert_eq!(h.go(&["Kitchen"], true).unwrap().joined, ["Kitchen"]);
    }

    #[test]
    fn a_session_from_another_app_is_left_out_even_when_paused() {
        let h = House::new();
        h.at("Kitchen").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("Kitchen").edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        h.at("Kitchen").set_now(NowPlaying { state: Play::Paused, source: Source::Spotify, ..NowPlaying::default() });
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Session)]);
        assert!(r.text().contains("can't put it back"), "{}", r.text());
        assert_eq!(h.go(&["Kitchen"], true).unwrap().joined, ["Kitchen"]);
    }

    #[test]
    fn a_room_whose_loaded_music_cannot_be_read_is_unreadable_whether_it_plays_or_not() {
        // a session from another app can't be put back, and a failed read can't tell it is not one: such a room is not called Playing
        for state in [Play::Playing, Play::Busy, Play::Paused, Play::Stopped] {
            let h = House::new();
            h.at("Kitchen").set_now(NowPlaying { state, source: Source::Queue, ..NowPlaying::default() });
            h.at("Kitchen").fail_media(true);
            let r = h.go(&["Kitchen"], false).unwrap();
            assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Unreadable)], "{state:?}");
            assert!(h.sp.changes().is_empty());
            assert!(r.text().contains("Couldn't see what Kitchen is playing") && r.text().contains("--anyway"), "{}", r.text());
            // a yes was said to this: it joins
            assert_eq!(h.go(&["Kitchen"], true).unwrap().joined, ["Kitchen"], "{state:?}");
        }
        // when the read works, a playing room is still Playing and a quiet one joins
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        assert_eq!(h.go(&["Kitchen"], false).unwrap().left_out, [("Kitchen".to_string(), Why::Playing)]);
        assert!(House::new().go(&["Kitchen"], false).unwrap().ok());
    }

    #[test]
    fn a_yes_about_a_playing_room_does_not_cover_a_room_whose_loaded_music_cannot_be_read_by_then() {
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        let yes = Yes::To(vec![("RINCON_K".to_string(), Why::Playing)]);
        h.at("Kitchen").fail_media(true);
        let r = gather_as(&*h.sp, &h.rooms, &h.open(), &*h.store, Asked::Named(&["Kitchen".to_string()]), &yes, &NEVER).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Unreadable)]);
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn a_room_that_plays_a_session_from_another_app_is_left_out_as_a_session_and_not_as_playing() {
        let h = House::new();
        h.at("Kitchen").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Spotify, ..NowPlaying::default() });
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Session)]);
        assert!(r.text().contains("Joining would end it and stop its music, and sonostune can't put it back"), "{}", r.text());
        assert!(h.sp.changes().is_empty());
        assert_eq!(h.go(&["Kitchen"], true).unwrap().joined, ["Kitchen"]);
        // radio plays on its own and is not a session
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Radio, ..NowPlaying::default() });
        assert_eq!(h.go(&["Kitchen"], false).unwrap().left_out, [("Kitchen".to_string(), Why::Playing)]);
    }

    #[test]
    fn a_room_in_another_group_is_left_out_unless_anyway() {
        let h = House::new();
        h.follow("Kitchen", "Den"); // Kitchen plays with Den
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::InGroup)]);
        assert!(h.sp.changes().is_empty());
        let r = h.go(&["Kitchen"], true).unwrap();
        assert_eq!(r.joined, ["Kitchen"]);
        assert_eq!(h.lead_of("Kitchen"), "RINCON_L");
        assert_eq!(h.lead_of("Den"), "RINCON_D", "the other group goes on without it");
    }

    #[test]
    fn a_room_that_leads_other_rooms_is_never_taken_apart_not_even_with_anyway() {
        let h = House::new();
        h.follow("Bath", "Kitchen"); // Kitchen leads Bath
        for anyway in [false, true] {
            let r = h.go(&["Kitchen"], anyway).unwrap();
            assert_eq!(r.left_out, [("Kitchen".to_string(), Why::LeadsOthers)], "anyway {anyway}");
            assert!(h.sp.changes().is_empty());
            assert!(!r.ok());
            assert!(r.text().contains("Kitchen leads other rooms") && r.text().contains(&format!("sonostune --room {} ungroup", shell_word("Kitchen"))) && !r.text().contains("--anyway"), "{}", r.text());
        }
    }

    #[test]
    fn a_room_that_something_else_is_using_is_left_out_and_never_joined() {
        let h = House::new();
        h.store.foreign.lock().unwrap().push("RINCON_K".into());
        let r = h.go(&["Kitchen", "Bath"], true).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::Busy)]);
        assert_eq!(r.joined, ["Bath"]);
        assert!(!r.text().contains("--anyway"), "anyway does not help here: {}", r.text());
        // a clock rule's profile or a note of something cut short on the room does the same
        let h = House::new();
        h.store.hold_by_clock("RINCON_B");
        let r = h.go(&["Bath"], true).unwrap();
        assert_eq!(r.left_out, [("Bath".to_string(), Why::Busy)]);
        let h = House::new();
        let note = crate::domain::note::Note { room: "RINCON_D".into(), name: "Den".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let r = h.go(&["Den"], true).unwrap();
        assert_eq!(r.left_out, [("Den".to_string(), Why::CutShort)]);
        let recover = format!("sonostune recover --room {}", shell_word("Den"));
        assert!(r.text().contains(&recover) && !r.text().contains("Try again when it is done"), "waiting does not help: {}", r.text());
        assert!(h.sp.changes().is_empty());
        // while something uses the room, its note is of the job that runs: busy, and no advice to put the room back
        h.store.foreign.lock().unwrap().push("RINCON_D".into());
        let r = h.go(&["Den"], true).unwrap();
        assert_eq!(r.left_out, [("Den".to_string(), Why::Busy)]);
        assert!(!r.text().contains("recover"), "{}", r.text());
    }

    #[test]
    fn when_the_room_we_control_is_busy_nothing_is_sent() {
        let h = House::new();
        h.store.foreign.lock().unwrap().push("RINCON_L".into());
        let e = h.go(&["Kitchen"], false).unwrap_err().to_string();
        assert!(e.contains("Living Room is busy"), "{e}");
        assert!(h.sp.changes().is_empty());
        let h = House::new();
        let note = crate::domain::note::Note { room: "RINCON_L".into(), name: "Living Room".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let e = h.go(&["Kitchen"], false).unwrap_err().to_string();
        assert!(e.contains("cut short") && e.contains(&format!("sonostune recover --room {}", shell_word("Living Room"))), "{e}");
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn when_the_room_that_leads_our_group_is_busy_nothing_is_sent() {
        let h = House::new();
        h.follow("Living Room", "Den");
        h.store.foreign.lock().unwrap().push("RINCON_D".into());
        let e = h.go(&["Kitchen"], true).unwrap_err().to_string();
        assert!(e.contains("Den is busy"), "{e}");
        assert!(h.sp.changes().is_empty());
    }

    /// The locks of these rooms and of grouping that can't be had now.
    fn taken(store: &MemStore) -> Vec<&'static str> {
        ["RINCON_L", "RINCON_K", "RINCON_B", "RINCON_D", "grouping"].into_iter().filter(|r| !matches!(store.lock_raw(r), Ok(LockOutcome::Got(_)))).collect()
    }

    /// What `taken` saw at each join or leave.
    fn watch_locks(h: &House) -> Arc<std::sync::Mutex<Vec<Vec<&'static str>>>> {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (list, store) = (seen.clone(), h.store.clone());
        h.sp.after_step(move |_| list.lock().unwrap().push(taken(&store)));
        seen
    }

    #[test]
    fn the_rooms_and_the_grouping_are_held_while_rooms_join_and_free_after_every_way_out() {
        let h = House::new();
        h.follow("Living Room", "Den");
        let seen = watch_locks(&h);
        h.go(&["Kitchen", "Bath"], false).unwrap();
        // ours, the ones that join and the one that leads
        assert_eq!(*seen.lock().unwrap(), vec![vec!["RINCON_L", "RINCON_K", "RINCON_B", "RINCON_D", "grouping"]; 2]);
        assert!(taken(&h.store).is_empty(), "free after it worked");
        h.sp.refuse_room("RINCON_K");
        h.follow("Kitchen", "Kitchen");
        assert!(!h.go(&["Kitchen"], false).unwrap().ok());
        assert!(taken(&h.store).is_empty(), "free after a room that failed");
        h.store.foreign.lock().unwrap().push("RINCON_L".into());
        assert!(h.go(&["Kitchen"], false).is_err());
        h.store.foreign.lock().unwrap().clear();
        assert!(taken(&h.store).is_empty(), "free after a refusal");
    }

    #[test]
    fn the_rooms_and_the_grouping_are_held_while_a_group_is_taken_apart_and_free_after() {
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        h.follow("Bath", "Living Room");
        let seen = watch_locks(&h);
        dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(*seen.lock().unwrap(), vec![vec!["RINCON_L", "RINCON_K", "RINCON_B", "grouping"]; 2]);
        assert!(taken(&h.store).is_empty());
    }

    #[test]
    fn a_layout_that_changed_before_the_rooms_were_held_changes_nothing() {
        // the first look (Living Room, Kitchen, Bath, Den) says Living Room leads itself; by the second it follows Den
        let h = House::new();
        h.follow("Living Room", "Den");
        h.sp.script_coordinators(&["RINCON_L", "RINCON_K", "RINCON_B", "RINCON_D"]);
        let e = h.go(&["Kitchen"], false).unwrap_err().to_string();
        assert!(e.contains("Couldn't check how Living Room is grouped"), "{e}");
        assert!(h.sp.changes().is_empty());
        // taking apart: Kitchen was with us at the first look, and is not any more
        let h = House::new();
        h.sp.script_coordinators(&["RINCON_L", "RINCON_L", "RINCON_B", "RINCON_D"]);
        let e = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap_err().to_string();
        assert!(e.contains("Couldn't check how Living Room is grouped"), "{e}");
        assert!(h.sp.changes().is_empty());
        // a room that began to lead others between the two looks is left alone
        let h = House::new();
        h.follow("Bath", "Kitchen");
        h.sp.script_coordinators(&["RINCON_L", "RINCON_K", "RINCON_B", "RINCON_D"]);
        let r = h.go(&["Kitchen"], true).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::LeadsOthers)]);
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn music_that_starts_in_a_room_while_another_joins_is_seen() {
        let h = House::new();
        let bath = h.others["RINCON_B"].clone();
        h.sp.after_step(move |_| bath.set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() }));
        let r = h.go(&["Kitchen", "Bath"], false).unwrap();
        assert_eq!((r.joined, r.left_out), (vec!["Kitchen".to_string()], vec![("Bath".to_string(), Why::Playing)]));
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"]);
    }

    #[test]
    fn a_layout_that_cannot_be_read_changes_nothing() {
        let h = House::new();
        h.sp.fail_group_check(true);
        let e = h.go(&["Kitchen"], false).unwrap_err().to_string();
        assert!(e.contains("Couldn't check how Living Room is grouped"), "{e}");
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn one_room_that_fails_does_not_stop_the_others() {
        let h = House::new();
        h.sp.refuse_room("RINCON_K");
        let r = h.go(&["Kitchen", "Bath", "Den"], false).unwrap();
        assert_eq!(r.joined, ["Bath", "Den"]);
        assert_eq!(r.failed.len(), 1);
        assert_eq!(r.failed[0].0, "Kitchen");
        assert!(r.failed[0].1.contains("SetAVTransportURI"), "the speaker's reason is kept");
        assert!(!r.ok());
        let t = r.text();
        assert!(t.contains("Bath and Den joined Living Room.") && t.contains("Couldn't join Kitchen to Living Room") && t.ends_with("Living Room now plays together with Bath and Den."), "{t}");
    }

    #[test]
    fn a_join_that_landed_and_answered_with_an_error_counts_as_joined() {
        let h = House::new();
        h.sp.error_after_landing("join");
        let r = h.go(&["Kitchen"], false).unwrap();
        assert_eq!(r.joined, ["Kitchen"]);
        assert!(r.failed.is_empty() && r.ok());
    }

    #[test]
    fn a_join_the_speaker_accepts_but_the_layout_does_not_show_is_a_failure() {
        let h = House::new();
        let sp = h.sp.clone();
        // the speaker takes the join and the layout still shows Kitchen on its own
        h.sp.after_step(move |s| {
            if s == "join" {
                sp.set_coordinator("RINCON_K", "RINCON_K");
            }
        });
        let r = h.go(&["Kitchen"], false).unwrap();
        assert!(r.joined.is_empty() && !r.ok());
        assert!(r.failed.len() == 1 && r.failed[0].1.contains("it stayed in the group"), "{:?}", r.failed);
    }

    #[test]
    fn a_layout_that_cannot_be_read_after_a_join_is_said_to_be_unsure() {
        let h = House::new();
        let sp = h.sp.clone();
        h.sp.after_step(move |s| {
            if s == "join" {
                sp.fail_coordinator(true);
            }
        });
        let r = h.go(&["Kitchen"], false).unwrap();
        assert!(r.joined.is_empty());
        assert_eq!(r.unsure.len(), 1);
        assert!(!r.ok());
        assert!(r.group.is_none(), "a half reading is not shown");
        let t = r.text();
        assert!(t.contains("Couldn't be sure that Kitchen joined Living Room") && t.contains("Check the Sonos app") && t.contains("Couldn't read how the rooms are grouped now"), "{t}");
    }

    #[test]
    fn no_volume_is_changed() {
        let h = House::new();
        h.sp.set_room_volume(&h.room("Kitchen"), 70).unwrap();
        h.sp.set_room_volume(&h.room("Living Room"), 20).unwrap();
        h.go(&["Kitchen"], false).unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 70);
        assert_eq!(h.sp.volume_of("RINCON_L"), 20);
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"], "nothing but the join was sent");
    }

    #[test]
    fn all_brings_every_other_room_that_can_be_joined() {
        let h = House::new();
        h.at("Den").set_now(NowPlaying { state: Play::Playing, source: Source::Radio, ..NowPlaying::default() });
        let r = h.all(false).unwrap();
        assert_eq!(r.joined, ["Kitchen", "Bath"]);
        assert_eq!(r.left_out, [("Den".to_string(), Why::Playing)]);
        assert!(r.ok(), "leaving out a playing room is no failure with --all");
        assert_eq!(h.sp.changes().len(), 2);
        // anyway brings it too
        let h = House::new();
        h.at("Den").set_now(NowPlaying { state: Play::Playing, source: Source::Radio, ..NowPlaying::default() });
        assert_eq!(h.all(true).unwrap().joined, ["Kitchen", "Bath", "Den"]);
    }

    #[test]
    fn all_fails_when_none_joined_although_there_were_rooms_and_when_one_failed() {
        let h = House::new();
        for n in ["Kitchen", "Bath", "Den"] {
            h.at(n).set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        }
        let r = h.all(false).unwrap();
        assert!(r.joined.is_empty() && r.wanted == 3 && !r.ok(), "{r:?}");
        let h = House::new();
        h.sp.refuse_room("RINCON_B");
        let r = h.all(false).unwrap();
        assert_eq!(r.joined, ["Kitchen", "Den"]);
        assert!(!r.ok());
    }

    #[test]
    fn all_with_everyone_in_the_group_already_is_fine_and_sends_nothing() {
        let h = House::new();
        for n in ["Kitchen", "Bath", "Den"] {
            h.follow(n, "Living Room");
        }
        let r = h.all(false).unwrap();
        assert!(r.ok() && r.joined.is_empty() && r.wanted == 0);
        assert_eq!(r.already, ["Kitchen", "Bath", "Den"]);
        assert!(h.sp.changes().is_empty());
        assert!(r.text().contains("already play together with Living Room, so they were not joined again."), "{}", r.text());
    }

    #[test]
    fn all_with_no_other_room_says_so() {
        let mut h = House::new();
        h.rooms.truncate(1);
        let e = h.all(false).unwrap_err().to_string();
        assert!(e.contains("no other room") && e.contains("Wi-Fi"), "{e}");
    }

    #[test]
    fn all_only_knows_the_rooms_of_the_list_never_a_sub_or_a_second_unit() {
        // the list holds rooms only (rooms_in leaves out hidden units and bridges): a unit that is not in it is never sent a join
        let h = House::new();
        let r = h.all(false).unwrap();
        assert!(h.sp.changes().iter().all(|c| ["RINCON_K", "RINCON_B", "RINCON_D"].iter().any(|u| c.starts_with(u))), "{:?}", h.sp.changes());
        assert_eq!(r.joined.len(), 3);
    }

    #[test]
    fn a_stop_leaves_the_joined_rooms_joined_and_names_the_ones_not_tried() {
        let h = House::new();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        h.sp.after_step(move |s| {
            if s == "join" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let asked = House::names(&["Kitchen", "Bath", "Den"]);
        let r = gather(&*h.sp, &h.rooms, &h.open(), &*h.store, Asked::Named(&asked), false, &stop).unwrap();
        assert_eq!(r.joined, ["Kitchen"]);
        assert_eq!(r.not_tried, ["Bath", "Den"]);
        assert!(!r.ok());
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"], "the rest was not sent");
        let t = r.text();
        assert!(t.contains("Kitchen joined Living Room.") && t.contains("Stopped before Bath and Den"), "{t}");
        assert!(t.contains("Living Room now plays together with Kitchen."), "{t}");
    }

    #[test]
    fn a_stop_before_the_first_room_sends_nothing() {
        let h = House::new();
        let stop = AtomicBool::new(true);
        let asked = House::names(&["Kitchen"]);
        let r = gather(&*h.sp, &h.rooms, &h.open(), &*h.store, Asked::Named(&asked), false, &stop).unwrap();
        assert_eq!(r.not_tried, ["Kitchen"]);
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn names_from_the_network_are_cleaned() {
        let mut h = House::new();
        h.rooms[1].room = "Kit\u{202e}chen\u{7}".into();
        let r = h.all(false).unwrap();
        assert!(r.joined.iter().all(|n| !n.contains('\u{202e}') && !n.contains('\u{7}')), "{:?}", r.joined);
    }

    // taking the group apart

    #[test]
    fn dissolving_lets_every_room_play_alone_and_the_leader_keeps_the_music() {
        let h = House::new();
        for n in ["Kitchen", "Bath"] {
            h.follow(n, "Living Room");
        }
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(r.left, ["Kitchen", "Bath"]);
        assert!(r.ok());
        assert_eq!(h.sp.changes(), ["RINCON_K leaves", "RINCON_B leaves"], "the leader was not touched");
        assert_eq!(r.text(), "Kitchen and Bath now play on their own. Living Room keeps the music.");
        assert_eq!(r.group.as_deref().unwrap(), ["Living Room"]);
    }

    #[test]
    fn dissolving_from_a_room_that_follows_dissolves_the_whole_group_and_keeps_the_leader() {
        let h = House::new();
        for n in ["Living Room", "Kitchen", "Bath"] {
            h.follow(n, "Den");
        }
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(r.lead, "Den");
        assert_eq!(r.left, ["Living Room", "Kitchen", "Bath"]);
        assert_eq!(h.lead_of("Den"), "RINCON_D");
        assert!(!h.sp.changes().iter().any(|c| c.starts_with("RINCON_D")));
        assert_eq!(h.lead_of("Living Room"), "RINCON_L");
    }

    #[test]
    fn dissolving_a_room_on_its_own_does_nothing_and_says_so() {
        let h = House::new();
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert!(r.alone && r.ok() && r.left.is_empty());
        assert_eq!(r.text(), "Living Room isn't grouped with any other room. Nothing changed.");
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn dissolving_names_the_room_that_would_not_leave_and_the_others_still_do() {
        let h = House::new();
        for n in ["Kitchen", "Bath", "Den"] {
            h.follow(n, "Living Room");
        }
        h.sp.refuse_room("RINCON_B");
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(r.left, ["Kitchen", "Den"]);
        assert_eq!(r.failed.len(), 1);
        assert!(!r.ok());
        let t = r.text();
        assert!(t.contains("Couldn't take Bath out of the group") && t.contains("Living Room still plays together with Bath."), "{t}");
    }

    #[test]
    fn a_leave_that_the_layout_does_not_show_is_a_failure() {
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        let sp = h.sp.clone();
        // the speaker takes the leave and the layout still shows Kitchen in the group
        h.sp.after_step(move |s| {
            if s == "leave" {
                sp.set_coordinator("RINCON_K", "RINCON_L");
            }
        });
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert!(r.left.is_empty() && !r.failed.is_empty(), "{r:?}");
    }

    #[test]
    fn a_layout_that_cannot_be_read_after_a_leave_is_unsure() {
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        let sp = h.sp.clone();
        h.sp.after_step(move |s| {
            if s == "leave" {
                sp.fail_coordinator(true);
            }
        });
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(r.unsure.len(), 1);
        assert!(!r.ok() && r.group.is_none());
        assert!(r.text().contains("Couldn't be sure that Kitchen left the group"), "{}", r.text());
    }

    #[test]
    fn a_stop_while_dissolving_names_the_rooms_not_tried() {
        let h = House::new();
        for n in ["Kitchen", "Bath", "Den"] {
            h.follow(n, "Living Room");
        }
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        h.sp.after_step(move |s| {
            if s == "leave" {
                flag.store(true, Ordering::SeqCst);
            }
        });
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &stop).unwrap();
        assert_eq!(r.left, ["Kitchen"]);
        assert_eq!(r.not_tried, ["Bath", "Den"]);
        assert!(!r.ok());
        assert!(r.text().contains("Stopped before Bath and Den could leave") || r.text().contains("Bath and Den"), "{}", r.text());
    }

    #[test]
    fn a_room_that_something_else_is_using_stays_in_the_group_when_dissolving() {
        let h = House::new();
        for n in ["Kitchen", "Bath"] {
            h.follow(n, "Living Room");
        }
        h.store.foreign.lock().unwrap().push("RINCON_K".into());
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!(r.left, ["Bath"]);
        assert_eq!(r.busy, ["Kitchen"]);
        assert!(!r.ok());
        assert_eq!(h.lead_of("Kitchen"), "RINCON_L");
        // a room that something cut short left changed stays too, and the answer names the way out
        let h = House::new();
        for n in ["Kitchen", "Bath"] {
            h.follow(n, "Living Room");
        }
        let note = crate::domain::note::Note { room: "RINCON_K".into(), name: "Kitchen".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
        assert_eq!((r.left.clone(), r.busy.clone(), r.cut_short.clone()), (House::names(&["Bath"]), vec![], House::names(&["Kitchen"])));
        assert!(!r.ok() && r.text().contains(&format!("sonostune recover --room {}", shell_word("Kitchen"))), "{}", r.text());
        assert_eq!(h.lead_of("Kitchen"), "RINCON_L");
    }

    #[test]
    fn a_group_whose_rooms_were_all_asked_for_comes_along_whole_with_anyway() {
        // Kitchen leads Bath, and is named first
        let h = House::new();
        h.follow("Bath", "Kitchen");
        let r = h.go(&["Kitchen", "Bath"], true).unwrap();
        assert!(r.ok(), "{}", r.text());
        assert_eq!(r.joined, ["Bath", "Kitchen"], "the room that leads comes last");
        assert_eq!((h.lead_of("Kitchen"), h.lead_of("Bath")), ("RINCON_L".into(), "RINCON_L".into()));
        // the same for every room of the house
        let h = House::new();
        h.follow("Bath", "Kitchen");
        let r = h.all(true).unwrap();
        assert!(r.ok() && r.left_out.is_empty() && r.joined.len() == 3, "{}", r.text());
        // not without the option
        let h = House::new();
        h.follow("Bath", "Kitchen");
        let r = h.go(&["Kitchen", "Bath"], false).unwrap();
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::LeadsOthers), ("Bath".to_string(), Why::InGroup)]);
        assert!(h.sp.changes().is_empty());
        // a room of the group that does not come along keeps its leader
        let h = House::new();
        h.follow("Bath", "Kitchen");
        h.sp.refuse_room("RINCON_B");
        let r = h.go(&["Kitchen", "Bath"], true).unwrap();
        assert!(r.failed.iter().any(|(room, _)| room == "Bath"), "{}", r.text());
        assert_eq!(r.left_out, [("Kitchen".to_string(), Why::LeadsOthers)]);
        assert_eq!(h.lead_of("Kitchen"), "RINCON_K");
    }

    #[test]
    fn the_hint_about_anyway_names_only_the_rooms_it_brings() {
        let h = House::new();
        h.at("Den").set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        h.store.foreign.lock().unwrap().push("RINCON_K".into());
        let r = h.go(&["Kitchen", "Den"], false).unwrap();
        assert!(r.text().contains("To join Den anyway, run the same command with --anyway."), "{}", r.text());
    }

    #[test]
    fn every_line_of_the_answers_comes_from_the_language_file() {
        use crate::i18n::tests::in_language;
        let h = House::new();
        h.at("Kitchen").set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        h.at("Bath").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        h.follow("Den", "Kitchen");
        h.sp.refuse_room("RINCON_B");
        in_language("xx", || {
            let r = h.go(&["Kitchen", "Bath", "Den"], true).unwrap();
            for line in r.text().lines() {
                assert!(line.contains("xx: "), "{line}");
            }
            let r = h.go(&["Kitchen"], false).unwrap();
            assert!(r.text().lines().all(|l| l.contains("xx: ")), "{}", r.text());
        });
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        in_language("xx", || {
            let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
            assert!(r.text().lines().all(|l| l.contains("xx: ")), "{}", r.text());
            let r = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).unwrap();
            assert!(r.text().starts_with("xx: "), "{}", r.text());
        });
    }

    #[test]
    fn dissolving_with_a_layout_that_cannot_be_read_changes_nothing() {
        let h = House::new();
        h.follow("Kitchen", "Living Room");
        h.sp.fail_group_check(true);
        assert!(dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER).is_err());
        assert!(h.sp.changes().is_empty());
    }
}
