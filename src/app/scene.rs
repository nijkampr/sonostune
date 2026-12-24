//! Scenes: a name that puts rooms together, sets how loud each one is, applies a sound profile and, if wanted, starts a
//! favourite. Everything is kept on this computer; no Sonos account is involved.
//!
//! Running a scene is a plan first, then steps. The plan reads everything and changes nothing: every room must be there and
//! answer, the volume limits are applied, a fixed volume is left out with a line, a room that shows the TV is not taken along
//! unless the person said so, and a room that leads other rooms is not taken apart. Only when the plan holds do the steps start,
//! in this order, so that nothing plays loud on the way:
//!
//! 1. the volumes (a failure stops here: nothing after it is tried),
//! 2. the sound profile (a room that fails is named; the rest carries on),
//! 3. the group (a room that fails to join is named; the rest carries on),
//! 4. the favourite, only when the volumes and the group went through.
//!
//! What the steps changed is kept as one undo step (`undo` takes it back): the volumes, the sound and the groups, as far as
//! each room is still as the scene left it. What played before, and what the scene started, can't be put back.
//! A scene only ever changes grouping. Which speakers form one set (a stereo pair, a sub, surrounds) is never touched.

use super::coded::{Code, Coded};
use super::control;
use super::favourites::{self, Started};
use super::grouping::names;
use super::ports::{locked_change, QueueSpeaker, Speaker, Store};
use super::retry::retry;
use crate::domain::ceiling;
use crate::domain::library::{self, Entry};
use crate::domain::now::clean_text;
use crate::domain::player::is_tv;
use crate::domain::profile::{self, Sound};
use crate::domain::scene::{self, Before, Scene, SceneRoom, Step};
use crate::domain::{Player, Setting, State};
use crate::i18n::{list_and, msg};
use crate::R;

/// Opens the speaker of a room.
pub type Open<'a> = &'a dyn Fn(Player) -> Box<dyn QueueSpeaker>;

/// The name of the lock that keeps two programs from changing the list of scenes at the same moment.
const LIST: &str = "scenes";

/// What `save` is asked to keep besides the rooms and their volumes.
#[derive(Clone, Debug, Default)]
pub struct Keep {
    /// The name of a profile that exists (built in or saved).
    pub profile: Option<String>,
    /// Save the sound of the room we talk to as a profile with the scene's name, and use it.
    pub sound: bool,
    /// A favourite, by title or number as `play --favourite` takes it.
    pub favourite: Option<String>,
}

fn failed(text: String) -> Box<dyn std::error::Error + Send + Sync> {
    Coded::boxed(Code::Failed, text)
}

fn say_rooms(rooms: &[Player]) -> String {
    names(&rooms.iter().map(|p| p.room.clone()).collect::<Vec<_>>())
}

/// "Kitchen at 20", or "Den (fixed volume)": one room of a scene in words.
fn room_in_words(r: &SceneRoom) -> String {
    match r.volume {
        Some(v) => msg!("scene-room-at", room = clean_text(&r.room), level = v),
        None => msg!("scene-room-fixed", room = clean_text(&r.room)),
    }
}

/// What a scene is made of, in words.
pub fn describe(s: &Scene) -> String {
    let rooms = list_and(&s.rooms.iter().map(room_in_words).collect::<Vec<_>>());
    let mut out = msg!("scene-describe", name = s.name.as_str(), count = (s.rooms.len() as i64), rooms = rooms);
    if let Some(p) = &s.profile {
        out += &format!(" {}", msg!("scene-describe-profile", profile = p.as_str()));
    }
    if let Some(f) = &s.favourite {
        out += &format!(" {}", msg!("scene-describe-favourite", favourite = f.as_str()));
    }
    out
}

/// The scenes, in the order they were saved.
pub fn list(store: &dyn Store) -> R<Vec<Scene>> {
    store.load_scenes()
}

/// The names, for the places that offer a choice.
pub fn names_of(store: &dyn Store) -> Vec<String> {
    store.load_scenes().map(|l| l.into_iter().map(|s| s.name).collect()).unwrap_or_default()
}

/// One scene, or a sentence that names the ones there are.
pub fn get(store: &dyn Store, name: &str) -> R<Scene> {
    let all = store.load_scenes()?;
    Ok(scene::find(&all, name).ok_or_else(|| failed(none_called(&all, name)))?.clone())
}

/// One scene in words.
pub fn show(store: &dyn Store, name: &str) -> R<String> {
    Ok(describe(&get(store, name)?))
}

fn none_called(all: &[Scene], name: &str) -> String {
    if all.is_empty() {
        msg!("scene-none-saved", name = clean_text(name), command = "sonostune scene save <name>")
    } else {
        msg!("scene-none-called", name = clean_text(name), scenes = names(&all.iter().map(|s| s.name.clone()).collect::<Vec<_>>()))
    }
}

/// Take a scene away. Nothing on a speaker changes.
pub fn remove(store: &dyn Store, name: &str) -> R<String> {
    locked_change(store, LIST, || {
        let all = store.load_scenes()?;
        let (rest, had) = scene::without(&all, name);
        if !had {
            return Err(failed(none_called(&all, name)));
        }
        let was = scene::find(&all, name).map_or_else(|| clean_text(name), |s| s.name.clone());
        store.save_scenes(&rest)?;
        Ok(msg!("scene-removed", name = was.as_str()))
    })
}

/// Save what the house does now as a scene: the group of the room `sp` talks to (the room that leads first), how loud each
/// room is, and what `keep` says. A room with a fixed volume keeps no volume. A scene with that name is replaced.
pub fn save(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, keep: &Keep) -> R<String> {
    let name = scene::check_name(name)?;
    // the list is read first: a damaged file stops us before anything is asked of a speaker
    store.load_scenes()?;
    let me = sp.player();
    let cant_see = || failed(msg!("scene-cant-see-rooms", room = clean_text(&me.room)));
    let house = sp.layout_rooms().map_err(|_| cant_see())?;
    let lead_uuid = sp.coordinator_of(&me.uuid).map_err(|_| cant_see())?;
    let lead = house.iter().find(|p| p.uuid == lead_uuid).cloned().ok_or_else(cant_see)?;
    let mut group = vec![lead.clone()];
    for p in house.iter().filter(|p| p.uuid != lead.uuid) {
        if sp.coordinator_of(&p.uuid).map_err(|_| cant_see())? == lead.uuid {
            group.push(p.clone());
        }
    }
    if group.len() > scene::MAX_ROOMS {
        return Err(failed(msg!("scene-too-many-rooms", most = (scene::MAX_ROOMS as i64))));
    }
    let mut rooms = Vec::new();
    for p in &group {
        let volume = if sp.room_has_fixed_volume(p) == Some(true) {
            None
        } else {
            Some(sp.room_volume(p).map_err(|e| failed(msg!("scene-cant-read-volume", room = clean_text(&p.room), why = e.to_string())))?)
        };
        rooms.push(SceneRoom { uuid: p.uuid.clone(), room: clean_text(&p.room), volume });
    }
    let profile = match (&keep.profile, keep.sound) {
        (Some(p), _) => {
            control::profile_sound(store, p)?;
            Some(p.trim().to_string())
        }
        (None, true) => {
            profile::check_name(&name).map_err(|_| failed(msg!("scene-sound-name", name = name.as_str(), sound = "--sound", profile = "--profile")))?;
            if store.saved_profiles().iter().any(|p| p.eq_ignore_ascii_case(&name)) {
                return Err(failed(msg!("scene-sound-exists", name = name.as_str(), sound = "--sound", profile = "--profile")));
            }
            Some(name.clone())
        }
        (None, false) => None,
    };
    let favourite = match &keep.favourite {
        Some(query) => {
            let entries = favourites::favourites(&*open(lead.clone())).map_err(|e| failed(msg!("scene-cant-read-favourites", why = e.to_string())))?;
            Some(clean_text(&library::pick(&entries, "favourite", query)?.title))
        }
        None => None,
    };
    let made = Scene { name: name.clone(), rooms, profile, favourite };
    // the sound is saved as a profile only now that everything else is known to work
    let replaced = locked_change(store, LIST, || {
        let all = store.load_scenes()?;
        let replaced = scene::find(&all, &name).is_some();
        if keep.sound && keep.profile.is_none() {
            control::save_profile(sp, store, &name)?;
        }
        store.save_scenes(&scene::with(&all, made.clone()).map_err(failed)?)?;
        Ok(replaced)
    })?;
    let said = describe(&made);
    Ok(if replaced { msg!("scene-replaced", description = said) } else { msg!("scene-saved", description = said, command = format!("sonostune scene run {}", quoted(&made.name))) })
}

/// A name as it is typed in a command: in quotes when it holds a space.
pub fn quoted(name: &str) -> String {
    if name.contains(' ') { format!("\"{name}\"") } else { name.to_string() }
}

/// How a room's volume is made by the scene.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Vol {
    /// To this level. `asked` is what the scene says when a volume limit held it lower.
    Set { to: i64, asked: i64 },
    /// A fixed volume: left alone.
    Fixed,
    /// The scene keeps no volume for this room.
    Keep,
}

struct Member {
    player: Player,
    sp: Box<dyn QueueSpeaker>,
    state: State,
    volume: Vol,
    /// How loud the room is now, read when the scene sets a volume: undo puts it back.
    was: Option<i64>,
    /// The unit it follows now (when it follows another room), to put it back.
    follows: Option<String>,
    /// It has to join the group.
    joins: bool,
    /// The settings of the profile this room supports.
    sound: Sound,
}

/// What a scene is going to do, found out before anything is changed.
pub struct Plan {
    scene: Scene,
    members: Vec<Member>,
    /// The first room leaves the group it follows.
    lead_leaves: bool,
    lead_followed: Option<String>,
    favourite: Option<Entry>,
    /// What the rooms were: the profile text, for the lines.
    profile: Option<String>,
}

impl Plan {
    pub fn name(&self) -> &str {
        &self.scene.name
    }

    fn lead(&self) -> &Member {
        &self.members[0]
    }

    /// Nothing at all would change.
    pub fn is_empty(&self) -> bool {
        !self.lead_leaves && self.favourite.is_none() && self.members.iter().all(|m| !m.joins && matches!(m.volume, Vol::Fixed | Vol::Keep) && m.sound.is_empty())
    }

    /// What the scene would do, one sentence per line.
    pub fn text(&self) -> String {
        let mut lines = vec![msg!("scene-plan-head", name = self.scene.name.as_str())];
        for m in &self.members {
            let room = clean_text(&m.player.room);
            match &m.volume {
                Vol::Set { to, asked } if to == asked => lines.push(msg!("scene-plan-volume", room = room.as_str(), level = (*to))),
                Vol::Set { to, asked } => lines.push(msg!("scene-plan-volume-limited", room = room.as_str(), level = (*to), asked = (*asked))),
                Vol::Fixed => lines.push(msg!("scene-fixed", room = room.as_str())),
                Vol::Keep => {}
            }
        }
        if let Some(p) = &self.profile {
            let rooms: Vec<Player> = self.members.iter().filter(|m| !m.sound.is_empty()).map(|m| m.player.clone()).collect();
            if !rooms.is_empty() {
                lines.push(msg!("scene-plan-profile", profile = p.as_str(), rooms = say_rooms(&rooms)));
            }
        }
        let lead = clean_text(&self.lead().player.room);
        if self.lead_leaves {
            lines.push(msg!("scene-plan-leaves", room = lead.as_str()));
        }
        let joining: Vec<Player> = self.members.iter().filter(|m| m.joins).map(|m| m.player.clone()).collect();
        if !joining.is_empty() {
            lines.push(msg!("scene-plan-joins", count = (joining.len() as i64), rooms = say_rooms(&joining), lead = lead.as_str()));
        } else if self.members.len() > 1 {
            lines.push(msg!("scene-plan-together", lead = lead.as_str()));
        }
        if let Some(f) = &self.favourite {
            lines.push(msg!("scene-plan-favourite", title = clean_text(&f.title), room = lead.as_str()));
        }
        lines.join("\n  ")
    }
}

/// Look at the house and decide what the scene would do. Nothing is changed. `anyway` allows taking a room that shows the TV
/// along (it loses the TV sound while it is grouped).
pub fn plan(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, anyway: bool) -> R<Plan> {
    let all = store.load_scenes()?;
    let made = scene::find(&all, name).ok_or_else(|| failed(none_called(&all, name)))?.clone();
    let me = sp.player();
    let cant_see = || failed(msg!("scene-cant-see-rooms", room = clean_text(&me.room)));
    let house = sp.layout_rooms().map_err(|_| cant_see())?;
    // every room, by its unit id: a renamed room is still found, and a room that is gone is named
    let mut found: Vec<Player> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    for r in &made.rooms {
        match house.iter().find(|p| p.uuid == r.uuid) {
            Some(p) => found.push(p.clone()),
            None => gone.push(clean_text(&r.room)),
        }
    }
    if !gone.is_empty() {
        return Err(Coded::boxed(Code::NoSuchRoom, msg!("scene-rooms-gone", name = made.name.as_str(), count = (gone.len() as i64), rooms = names(&gone))));
    }
    let limits = store.load_ceilings()?;
    let sound = match &made.profile {
        Some(p) => Some(control::profile_sound(store, p)?.into_iter().filter(|(s, _)| *s != Setting::Volume).collect::<Sound>()),
        None => None,
    };
    let coordinator = |uuid: &str| sp.coordinator_of(uuid).map_err(|_| cant_see());
    let lead_uuid = found[0].uuid.clone();
    let in_scene = |uuid: &str| found.iter().any(|p| p.uuid == uuid);
    let mut members = Vec::new();
    let mut silent: Vec<Player> = Vec::new();
    for (p, r) in found.iter().zip(&made.rooms) {
        let room = open(p.clone());
        let state = match room.read() {
            Ok(st) => st,
            Err(_) => {
                silent.push(p.clone());
                continue;
            }
        };
        let fixed = state.caps.fixed_volume || sp.room_has_fixed_volume(p) == Some(true);
        let volume = match r.volume {
            _ if fixed && r.volume.is_some() => Vol::Fixed,
            Some(asked) => Vol::Set { to: ceiling::capped(asked, ceiling::of(&limits, &p.uuid)), asked },
            None => Vol::Keep,
        };
        let was = match volume {
            Vol::Set { .. } => Some(sp.room_volume(p).map_err(|e| failed(msg!("scene-cant-read-volume", room = clean_text(&p.room), why = e.to_string())))?),
            _ => None,
        };
        let c = coordinator(&p.uuid)?;
        let follows = (c != p.uuid).then_some(c);
        let sound = sound.as_ref().map(|s| s.iter().filter(|(k, _)| state.supports(*k)).copied().collect::<Sound>()).unwrap_or_default();
        members.push(Member { player: p.clone(), sp: room, state, volume, was, follows, joins: false, sound });
    }
    if !silent.is_empty() {
        return Err(Coded::boxed(Code::NoSpeaker, msg!("scene-rooms-silent", name = made.name.as_str(), count = (silent.len() as i64), rooms = say_rooms(&silent))));
    }
    // the group: the first room leads, the others join it
    let mut lead_leaves = false;
    let lead_followed = members[0].follows.clone();
    if members.len() > 1 {
        lead_leaves = members[0].follows.is_some();
        let mut moved_tv: Vec<Player> = Vec::new();
        for m in members.iter_mut().skip(1) {
            let uuid = m.player.uuid.clone();
            if coordinator(&uuid)? == lead_uuid {
                continue;
            }
            // a room that leads rooms outside the scene would take them along or leave them behind: it is not taken apart
            let mut others = Vec::new();
            for y in house.iter().filter(|y| y.uuid != uuid && !in_scene(&y.uuid)) {
                if coordinator(&y.uuid)? == uuid {
                    others.push(y.clone());
                }
            }
            if !others.is_empty() {
                return Err(failed(msg!("scene-room-leads", room = clean_text(&m.player.room), others = say_rooms(&others), command = format!("sonostune --room {} ungroup", quoted(&clean_text(&m.player.room))))));
            }
            m.joins = true;
            if m.sp.media().is_ok_and(|m| is_tv(&m.uri)) {
                moved_tv.push(m.player.clone());
            }
        }
        if !moved_tv.is_empty() && !anyway {
            return Err(failed(msg!("scene-tv", count = (moved_tv.len() as i64), rooms = say_rooms(&moved_tv), command = format!("sonostune scene run {} --anyway", quoted(&made.name)))));
        }
    }
    let favourite = match &made.favourite {
        Some(title) => {
            let entries = favourites::favourites(&*members[0].sp).map_err(|e| failed(msg!("scene-cant-read-favourites", why = e.to_string())))?;
            Some(library::pick(&entries, "favourite", title)?.clone())
        }
        None => None,
    };
    let profile = made.profile.clone();
    Ok(Plan { scene: made, members, lead_leaves, lead_followed, favourite, profile })
}

/// What running a scene came to, room by room.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    /// What was changed.
    pub done: Vec<String>,
    /// What was left alone on purpose (a fixed volume).
    pub left: Vec<String>,
    /// What went wrong, one sentence each.
    pub failed: Vec<String>,
    /// What was not tried because an earlier step failed.
    pub not_done: Vec<String>,
    /// The title of the favourite that started.
    pub started: Option<String>,
    /// A sentence for the favourite that was not started because it would replace the queue.
    pub asks: Option<String>,
    /// Said when the undo step could not be kept.
    pub no_undo: Option<String>,
    /// There is something to undo.
    pub undoable: bool,
}

impl Report {
    /// Everything that was asked was done.
    pub fn ok(&self) -> bool {
        self.failed.is_empty() && self.not_done.is_empty() && self.asks.is_none()
    }

    /// The report in words.
    pub fn text(&self) -> String {
        let mut lines = vec![if self.ok() { msg!("scene-on", name = self.name.as_str()) } else { msg!("scene-partly-on", name = self.name.as_str()) }];
        for line in self.done.iter().chain(&self.left).chain(&self.failed).chain(&self.not_done).chain(&self.asks) {
            lines.push(format!("  {line}"));
        }
        let mut out = lines.join("\n");
        if let Some(w) = &self.no_undo {
            out += &format!("\n{w}");
        } else if self.undoable {
            out += &format!("\n{}", msg!("scene-undo-hint", command = "sonostune undo"));
        }
        out
    }
}

/// What `run` came to, for a caller that may only look.
pub enum Outcome {
    /// A dry run: what would change.
    Plan(String),
    Ran(Report),
}

/// A step of the run that can be left out, as a word in a list.
fn step_word(step: &str) -> String {
    match step {
        "sound" => msg!("scene-step-sound"),
        "group" => msg!("scene-step-group"),
        _ => msg!("scene-step-music"),
    }
}

/// The steps that were not tried, as one sentence.
fn not_tried(steps: &[&str], why: String) -> String {
    msg!("scene-not-tried", steps = list_and(&steps.iter().map(|s| step_word(s)).collect::<Vec<_>>()), why = why)
}

/// Make the plan happen. `agreed` says the person allows a favourite that replaces the queue.
pub fn run(sp: &dyn Speaker, store: &dyn Store, plan: Plan, agreed: bool) -> Report {
    let mut r = Report { name: plan.scene.name.clone(), ..Report::default() };
    let lead = plan.lead().player.clone();
    // what is going to change is written down first, so that `undo` can put it back
    let step = Step {
        name: plan.scene.name.clone(),
        lead: (plan.members.len() > 1).then(|| lead.uuid.clone()),
        lead_followed: plan.lead_followed.clone().filter(|_| plan.lead_leaves),
        started: None,
        rooms: plan
            .members
            .iter()
            .map(|m| Before {
                uuid: m.player.uuid.clone(),
                room: clean_text(&m.player.room),
                volume: match (&m.volume, m.was) {
                    (Vol::Set { to, .. }, Some(was)) => Some((was, *to)),
                    _ => None,
                },
                sound: m.sound.iter().filter_map(|(s, _)| m.state.value(*s).map(|v| (*s, v.plain()))).collect(),
                wrote: m.sound.iter().map(|(s, v)| (*s, v.plain())).collect(),
                followed: (m.joins || (m.player.uuid == lead.uuid && plan.lead_leaves)).then(|| m.follows.clone()),
            })
            .collect(),
    };
    match store.save_scene_undo(&step) {
        Ok(()) => {
            r.undoable = true;
            // the scene is now the latest change of these rooms: an older step of a room would undo something else
            for m in &plan.members {
                store.clear_undo(&m.player.uuid);
                store.clear_group_undo(&m.player.uuid);
            }
        }
        Err(e) => r.no_undo = Some(msg!("scene-no-undo", why = e.to_string())),
    }
    // 1. the volumes, before anything can play
    let mut stopped = false;
    let sets: Vec<&Member> = plan.members.iter().filter(|m| matches!(m.volume, Vol::Set { .. })).collect();
    for (i, m) in sets.iter().enumerate() {
        let Vol::Set { to, asked } = m.volume else { continue };
        let room = clean_text(&m.player.room);
        let said = match sp.set_room_volume(&m.player, to) {
            Err(e) => Err(msg!("scene-failed-volume", room = room.as_str(), why = e.to_string())),
            // the speaker answers, and the level must be what we asked
            Ok(()) => match sp.room_volume(&m.player) {
                Ok(now) if now != to => Err(msg!("scene-failed-volume-stayed", room = room.as_str(), now = now, to = to)),
                _ => Ok(if to == asked { msg!("scene-did-volume", room = room.as_str(), level = to) } else { msg!("scene-did-volume-limited", room = room.as_str(), level = to, asked = asked) }),
            },
        };
        match said {
            Ok(line) => r.done.push(line),
            Err(why) => {
                stopped = true;
                r.failed.push(why);
                let rest: Vec<Player> = sets[i + 1..].iter().map(|m| m.player.clone()).collect();
                if !rest.is_empty() {
                    r.not_done.push(msg!("scene-volumes-not-set", count = (rest.len() as i64), rooms = say_rooms(&rest)));
                }
                break;
            }
        }
    }
    for m in plan.members.iter().filter(|m| m.volume == Vol::Fixed) {
        r.left.push(msg!("scene-fixed", room = clean_text(&m.player.room)));
    }
    if stopped {
        let mut steps = vec![];
        if plan.members.iter().any(|m| !m.sound.is_empty()) {
            steps.push("sound");
        }
        if plan.members.len() > 1 {
            steps.push("group");
        }
        if plan.favourite.is_some() {
            steps.push("music");
        }
        if !steps.is_empty() {
            r.not_done.push(not_tried(&steps, msg!("scene-why-volumes", command = "sonostune undo")));
        }
        return r;
    }
    // 2. the sound: a room that fails is named, and the rest carries on
    if let Some(p) = &plan.profile {
        for m in plan.members.iter().filter(|m| !m.sound.is_empty()) {
            let room = clean_text(&m.player.room);
            let bad: Vec<String> = m.sound.iter().filter_map(|&(s, v)| m.sp.write(s, v).err().map(|e| msg!("control-write-failed", name = s.name(), why = e.to_string()))).collect();
            if bad.is_empty() {
                r.done.push(msg!("scene-did-sound", room = room.as_str(), profile = p.as_str()));
            } else {
                r.failed.push(msg!("scene-failed-sound", room = room.as_str(), profile = p.as_str(), why = bad.join("; ")));
            }
        }
    }
    // 3. the group
    let mut group_ok = true;
    if plan.members.len() > 1 {
        if plan.lead_leaves {
            match retry(|| sp.leave_room(&lead)) {
                Ok(()) => r.done.push(msg!("scene-did-left", room = clean_text(&lead.room))),
                Err(e) => {
                    group_ok = false;
                    r.failed.push(msg!("scene-failed-leave", room = clean_text(&lead.room), why = e.to_string()));
                }
            }
        }
        // a room that leads others joins last: its followers are moved first
        let mut order: Vec<&Member> = plan.members.iter().filter(|m| m.joins).collect();
        order.sort_by_key(|m| m.follows.is_none());
        if group_ok {
            for m in order {
                let room = clean_text(&m.player.room);
                let joined = retry(|| sp.join_room(&m.player, &lead.uuid)).and_then(|()| match sp.coordinator_of(&m.player.uuid) {
                    Ok(c) if c == lead.uuid => Ok(()),
                    Ok(_) => Err(msg!("regroup-stayed").into()),
                    Err(e) => Err(e),
                });
                match joined {
                    Ok(()) => r.done.push(msg!("scene-did-joined", room = room.as_str(), lead = clean_text(&lead.room))),
                    Err(e) => {
                        group_ok = false;
                        r.failed.push(msg!("scene-failed-join", room = room.as_str(), lead = clean_text(&lead.room), why = e.to_string()));
                    }
                }
            }
        } else {
            let rest: Vec<Player> = plan.members.iter().filter(|m| m.joins).map(|m| m.player.clone()).collect();
            if !rest.is_empty() {
                r.not_done.push(msg!("scene-not-joined", count = (rest.len() as i64), rooms = say_rooms(&rest)));
            }
        }
    }
    // 4. the music, only when the volumes are set and the rooms play together
    if let Some(entry) = &plan.favourite {
        let title = clean_text(&entry.title);
        if !group_ok {
            r.not_done.push(not_tried(&["music"], msg!("scene-why-group", command = "sonostune undo")));
        } else {
            let lead_room = clean_text(&lead.room);
            match favourites::start(&*plan.members[0].sp, entry, agreed) {
                Ok(Started::Playing) => {
                    r.done.push(msg!("scene-did-started", title = title.as_str(), room = lead_room.as_str()));
                    r.started = Some(title.clone());
                }
                Ok(Started::Replaces(_)) => r.asks = Some(msg!("scene-queue-asks", title = title.as_str(), room = lead_room.as_str(), flag = "--yes")),
                Err(e) => r.failed.push(msg!("scene-failed-start", title = title.as_str(), room = lead_room.as_str(), why = e.to_string())),
            }
        }
    }
    if r.started.is_some() && r.undoable {
        let mut step = step;
        step.started = r.started.clone();
        let _ = store.save_scene_undo(&step);
    }
    r
}

/// Run a scene: the plan, then the steps. An error is a plan that does not hold (nothing changed); a report that is not
/// `ok` says what was done and what was not.
pub fn run_named(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, anyway: bool, agreed: bool) -> R<Report> {
    let plan = plan(sp, open, store, name, anyway)?;
    Ok(run(sp, store, plan, agreed))
}

/// What the report says as a result: a sentence, or an error that lists what is missing.
pub fn finish(report: &Report) -> R<String> {
    if report.ok() { Ok(report.text()) } else { Err(Coded::boxed(Code::PartlyDone, report.text())) }
}

/// Is there a scene step that `undo` for this room takes back? Not when the room has a newer step of its own.
pub fn can_undo(store: &dyn Store, uuid: &str) -> bool {
    let Ok(Some(step)) = store.load_scene_undo() else { return false };
    step.rooms.iter().any(|r| r.uuid == uuid) && matches!(store.load_undo(uuid), Ok(None)) && matches!(store.load_group_undo(uuid), Ok(None))
}

/// Put back what the last scene changed, in one step: the volumes, the sound and the groups, each room only when it is still
/// as the scene left it. What played is not put back.
pub fn undo(sp: &dyn Speaker, open: Open, store: &dyn Store) -> R<String> {
    let step = store.load_scene_undo()?.ok_or_else(|| Coded::boxed(Code::NothingToUndo, msg!("control-nothing-to-undo", room = clean_text(&sp.player().room))))?;
    let cant_see = || failed(msg!("scene-cant-see-rooms", room = clean_text(&sp.player().room)));
    let house = sp.layout_rooms().map_err(|_| cant_see())?;
    let find = |uuid: &str| house.iter().find(|p| p.uuid == uuid).cloned();
    let mut done: Vec<String> = Vec::new();
    let mut left: Vec<String> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    // volumes and sound
    for b in &step.rooms {
        let room = b.room.as_str();
        let Some(p) = find(&b.uuid) else {
            left.push(msg!("scene-undo-gone", room = room));
            continue;
        };
        if let Some((was, set)) = b.volume {
            match sp.room_volume(&p) {
                Ok(now) if now == set && was != set => match sp.set_room_volume(&p, was) {
                    Ok(()) => done.push(msg!("scene-undo-volume", room = room, level = was)),
                    Err(e) => bad.push(msg!("scene-undo-failed-volume", room = room, why = e.to_string())),
                },
                Ok(now) if now == was || now == set => {}
                Ok(now) => left.push(msg!("scene-undo-volume-moved", room = room, level = now)),
                Err(e) => bad.push(msg!("scene-undo-failed-volume", room = room, why = e.to_string())),
            }
        }
        if !b.wrote.is_empty() {
            let speaker = open(p.clone());
            match speaker.read() {
                Err(e) => bad.push(msg!("scene-undo-failed-sound", room = room, why = e.to_string())),
                Ok(now) => {
                    let mut put = Vec::new();
                    let mut moved = false;
                    for (s, wrote) in &b.wrote {
                        let before = b.sound.iter().find(|(k, _)| k == s).map(|(_, v)| *v);
                        let (Some(before), Some(cur)) = (before, now.value(*s).map(|v| v.plain())) else { continue };
                        if cur == *wrote && before != *wrote {
                            put.push((*s, before));
                        } else if cur != before && cur != *wrote {
                            moved = true;
                        }
                    }
                    let failures: Vec<String> = put.iter().filter_map(|&(s, v)| speaker.write(s, v).err().map(|e| msg!("control-write-failed", name = s.name(), why = e.to_string()))).collect();
                    if !failures.is_empty() {
                        bad.push(msg!("scene-undo-failed-sound", room = room, why = failures.join("; ")));
                    } else if !put.is_empty() {
                        done.push(msg!("scene-undo-sound", room = room));
                    }
                    if moved {
                        left.push(msg!("scene-undo-sound-moved", room = room));
                    }
                }
            }
        }
    }
    // the groups: the rooms that joined go back first, then the room that led goes back to the group it followed
    if let Some(lead) = &step.lead {
        let mut lead_busy = false;
        for b in step.rooms.iter().filter(|b| b.uuid != *lead) {
            let Some(old) = &b.followed else { continue };
            let Some(p) = find(&b.uuid) else { continue };
            let room = b.room.as_str();
            match sp.coordinator_of(&b.uuid) {
                Ok(c) if c == *lead => {
                    let back = match old {
                        Some(k) if find(k).is_some() => retry(|| sp.join_room(&p, k)),
                        _ => retry(|| sp.leave_room(&p)),
                    };
                    match back {
                        Ok(()) => done.push(msg!("scene-undo-group", room = room)),
                        Err(e) => {
                            lead_busy = true;
                            bad.push(msg!("scene-undo-failed-group", room = room, why = e.to_string()));
                        }
                    }
                }
                Ok(_) => left.push(msg!("scene-undo-group-moved", room = room)),
                Err(e) => bad.push(msg!("scene-undo-failed-group", room = room, why = e.to_string())),
            }
        }
        if let (Some(k), Some(lp), Some(b)) = (&step.lead_followed, find(lead), step.rooms.iter().find(|b| b.uuid == *lead)) {
            let room = b.room.as_str();
            // it goes back only when nobody plays under it any more
            let mut under = lead_busy;
            for y in house.iter().filter(|y| y.uuid != *lead) {
                if sp.coordinator_of(&y.uuid).is_ok_and(|c| c == *lead) {
                    under = true;
                }
            }
            if under {
                left.push(msg!("scene-undo-lead-busy", room = room));
            } else if find(k).is_none() {
                left.push(msg!("scene-undo-gone", room = room));
            } else {
                match retry(|| sp.join_room(&lp, k)) {
                    Ok(()) => done.push(msg!("scene-undo-group", room = room)),
                    Err(e) => bad.push(msg!("scene-undo-failed-group", room = room, why = e.to_string())),
                }
            }
        }
    }
    // the step is used up whatever came of it: a second try would act on a house that has changed again
    store.clear_scene_undo();
    let mut lines = vec![if bad.is_empty() { msg!("scene-undone", name = step.name.as_str()) } else { msg!("scene-undone-partly", name = step.name.as_str()) }];
    if done.is_empty() && bad.is_empty() && left.is_empty() {
        lines.push(format!("  {}", msg!("scene-undo-nothing")));
    }
    lines.extend(done.iter().chain(&left).chain(&bad).map(|l| format!("  {l}")));
    if let Some(title) = &step.started {
        lines.push(msg!("scene-undo-music", title = clean_text(title)));
    }
    let text = lines.join("\n");
    if bad.is_empty() { Ok(text) } else { Err(Coded::boxed(Code::PartlyDone, text)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::coded::code_of;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::library::Kind;
    use crate::domain::Value;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    fn player(room: &str, uuid: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: uuid.into(), room: room.into() }
    }

    /// Three rooms, each alone: Kitchen (the room we talk to), Living Room and Office, at 10, 15 and 30.
    struct House {
        sp: Arc<FakeSpeaker>,
        k: Player,
        l: Player,
        o: Player,
        living: Arc<FakeSpeaker>,
        office: Arc<FakeSpeaker>,
        store: MemStore,
    }

    impl House {
        fn new() -> House {
            let (k, l, o) = (player("Kitchen", "RINCON_K", 1), player("Living Room", "RINCON_L", 2), player("Office", "RINCON_O", 3));
            let sp = Arc::new(FakeSpeaker::with_player(k.clone()));
            let (living, office) = (Arc::new(FakeSpeaker::with_player(l.clone())), Arc::new(FakeSpeaker::with_player(o.clone())));
            // the other rooms play music, not the TV
            living.plays_session("x-rincon-queue:RINCON_L#0");
            office.plays_session("x-rincon-queue:RINCON_O#0");
            sp.set_layout_rooms(vec![k.clone(), l.clone(), o.clone()]);
            for (p, v) in [(&k, 10), (&l, 15), (&o, 30)] {
                sp.set_room_volume(p, v).unwrap();
            }
            House { sp, k, l, o, living, office, store: MemStore::default() }
        }
        fn open(&self) -> impl Fn(Player) -> Box<dyn QueueSpeaker> + '_ {
            |p| match p.uuid.as_str() {
                "RINCON_L" => Box::new(self.living.clone()),
                "RINCON_O" => Box::new(self.office.clone()),
                _ => Box::new(self.sp.clone()),
            }
        }
        /// Kitchen and Living Room together at 20 and 25, Kitchen leading.
        fn dinner(&self, profile: Option<&str>, favourite: Option<&str>) {
            let rooms = vec![
                SceneRoom { uuid: self.k.uuid.clone(), room: "Kitchen".into(), volume: Some(20) },
                SceneRoom { uuid: self.l.uuid.clone(), room: "Living Room".into(), volume: Some(25) },
            ];
            self.store.save_scenes(&[Scene { name: "Dinner".into(), rooms, profile: profile.map(str::to_string), favourite: favourite.map(str::to_string) }]).unwrap();
        }
        fn plan(&self, anyway: bool) -> R<Plan> {
            plan(&self.sp, &self.open(), &self.store, "Dinner", anyway)
        }
        fn run(&self) -> Report {
            run(&self.sp, &self.store, self.plan(false).unwrap(), false)
        }
        fn lead_of(&self, p: &Player) -> String {
            self.sp.coordinator_of(&p.uuid).unwrap()
        }
        fn undo(&self) -> R<String> {
            undo(&self.sp, &self.open(), &self.store)
        }
    }

    fn jazz() -> Entry {
        Entry { id: "FV:2/1".into(), title: "Jazz".into(), uri: "x-sonosapi-stream:s1?sid=254&flags=8224&sn=0".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Radio, ..Default::default() }
    }

    // saving

    #[test]
    fn save_keeps_the_group_with_its_lead_first_and_each_volume() {
        let h = House::new();
        h.sp.group_at(&h.l, &[(&h.l, 25), (&h.k, 20)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        let said = save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).unwrap();
        let all = h.store.load_scenes().unwrap();
        assert_eq!(all.len(), 1);
        let rooms: Vec<(&str, Option<i64>)> = all[0].rooms.iter().map(|r| (r.uuid.as_str(), r.volume)).collect();
        assert_eq!(rooms, [("RINCON_L", Some(25)), ("RINCON_K", Some(20))], "the Office is not in the group and the lead comes first");
        assert!(said.contains("Dinner"), "{said}");
    }

    #[test]
    fn save_with_the_same_name_replaces_it_and_says_so() {
        let h = House::new();
        let first = save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).unwrap();
        let second = save(&h.sp, &h.open(), &h.store, "dinner", &Keep::default()).unwrap();
        assert_ne!(first, second);
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
    }

    #[test]
    fn a_room_with_a_fixed_volume_keeps_no_volume() {
        let h = House::new();
        h.sp.group_at(&h.k, &[(&h.k, 10), (&h.l, 15)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        h.sp.fix_volume_of("RINCON_L");
        save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).unwrap();
        let volumes: Vec<Option<i64>> = h.store.load_scenes().unwrap()[0].rooms.iter().map(|r| r.volume).collect();
        assert_eq!(volumes, [Some(10), None]);
    }

    #[test]
    fn a_damaged_list_stops_a_save_before_any_speaker_is_asked() {
        let h = House::new();
        h.store.fail_scene_loads.store(true, Ordering::SeqCst);
        assert!(save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).is_err());
        h.store.fail_scene_loads.store(false, Ordering::SeqCst);
        assert!(h.store.load_scenes().unwrap().is_empty());
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn a_failed_write_of_the_list_is_an_error() {
        let h = House::new();
        h.store.fail_scene_saves.store(true, Ordering::SeqCst);
        assert!(save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).is_err());
    }

    #[test]
    fn a_name_that_is_not_allowed_is_refused() {
        let h = House::new();
        for bad in ["", "   ", "a\nb", &"x".repeat(scene::MAX_NAME + 1)] {
            assert!(save(&h.sp, &h.open(), &h.store, bad, &Keep::default()).is_err(), "{bad:?}");
        }
        assert!(h.store.load_scenes().unwrap().is_empty());
    }

    #[test]
    fn a_profile_that_does_not_exist_is_refused_and_nothing_is_kept() {
        let h = House::new();
        let keep = Keep { profile: Some("Nope".into()), ..Keep::default() };
        assert!(save(&h.sp, &h.open(), &h.store, "Dinner", &keep).is_err());
        assert!(h.store.load_scenes().unwrap().is_empty());
        let keep = Keep { profile: Some("Music".into()), ..Keep::default() };
        save(&h.sp, &h.open(), &h.store, "Dinner", &keep).unwrap();
        assert_eq!(h.store.load_scenes().unwrap()[0].profile.as_deref(), Some("Music"));
    }

    #[test]
    fn sound_saves_the_rooms_sound_as_a_profile_named_like_the_scene() {
        let h = House::new();
        let keep = Keep { sound: true, ..Keep::default() };
        save(&h.sp, &h.open(), &h.store, "Dinner", &keep).unwrap();
        assert_eq!(h.store.load_scenes().unwrap()[0].profile.as_deref(), Some("Dinner"));
        assert!(h.store.saved_profiles().iter().any(|p| p == "Dinner"));
        // a second time the profile exists: it is not written over
        let again = save(&h.sp, &h.open(), &h.store, "Dinner", &keep).unwrap_err();
        assert_eq!(code_of(&*again), Code::Failed);
    }

    #[test]
    fn a_favourite_is_kept_by_its_title() {
        let h = House::new();
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        let keep = Keep { favourite: Some("jazz".into()), ..Keep::default() };
        save(&h.sp, &h.open(), &h.store, "Dinner", &keep).unwrap();
        assert_eq!(h.store.load_scenes().unwrap()[0].favourite.as_deref(), Some("Jazz"));
        let keep = Keep { favourite: Some("Polka".into()), ..Keep::default() };
        assert!(save(&h.sp, &h.open(), &h.store, "Polka", &keep).is_err());
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
    }

    #[test]
    fn a_house_that_cannot_be_read_saves_nothing() {
        let h = House::new();
        h.sp.no_layout();
        assert!(save(&h.sp, &h.open(), &h.store, "Dinner", &Keep::default()).is_err());
        assert!(h.store.load_scenes().unwrap().is_empty());
    }

    // listing and removing

    #[test]
    fn show_and_remove_name_a_scene_that_is_not_there() {
        let h = House::new();
        h.dinner(None, None);
        assert!(show(&h.store, "dinner").unwrap().contains("Kitchen"));
        let e = show(&h.store, "Breakfast").unwrap_err().to_string();
        assert!(e.contains("Dinner"), "the saved names are offered: {e}");
        assert!(remove(&h.store, "Breakfast").is_err());
        remove(&h.store, "DINNER").unwrap();
        assert!(list(&h.store).unwrap().is_empty());
    }

    // the plan

    #[test]
    fn a_room_that_is_gone_is_named_and_nothing_is_changed() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.o.clone()]);
        let e = h.plan(false).err().unwrap();
        assert_eq!(code_of(&*e), Code::NoSuchRoom);
        assert!(e.to_string().contains("Living Room"), "{e}");
        assert!(h.sp.changes().iter().all(|c| !c.contains("joins")));
    }

    #[test]
    fn a_renamed_room_is_still_found_by_its_unit() {
        let h = House::new();
        h.dinner(None, None);
        let renamed = Player { room: "Lounge".into(), ..h.l.clone() };
        h.sp.set_layout_rooms(vec![h.k.clone(), renamed, h.o.clone()]);
        assert!(h.plan(false).is_ok());
    }

    #[test]
    fn a_room_that_does_not_answer_stops_the_plan() {
        let h = House::new();
        h.dinner(None, None);
        h.living.fail_reads(true);
        let e = h.plan(false).err().unwrap();
        assert_eq!(code_of(&*e), Code::NoSpeaker);
        assert!(e.to_string().contains("Living Room"), "{e}");
    }

    #[test]
    fn a_room_that_shows_the_tv_is_not_taken_along_without_a_word() {
        let h = House::new();
        h.dinner(None, None);
        let tv = h.l.tv_uri();
        h.living.plays_session(&tv);
        let e = h.plan(false).err().unwrap();
        assert!(e.to_string().contains("--anyway"), "{e}");
        assert!(h.plan(true).is_ok());
    }

    #[test]
    fn a_room_that_leads_rooms_outside_the_scene_is_not_taken_apart() {
        let h = House::new();
        h.dinner(None, None);
        // the Office follows the Living Room, which the scene wants to move under the Kitchen
        h.sp.group_at(&h.l, &[(&h.l, 15), (&h.o, 30)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        let e = h.plan(false).err().unwrap();
        assert!(e.to_string().contains("Office"), "{e}");
    }

    #[test]
    fn a_volume_limit_caps_the_volume_and_the_plan_says_so() {
        let h = House::new();
        h.dinner(None, None);
        h.store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: "RINCON_L".into(), room: "Living Room".into(), level: 20 }]).unwrap();
        let plan = h.plan(false).unwrap();
        assert!(plan.text().contains("20"), "{}", plan.text());
        let r = run(&h.sp, &h.store, plan, false);
        assert!(r.ok(), "{}", r.text());
        assert_eq!(h.sp.volume_of("RINCON_L"), 20);
        assert_eq!(h.sp.volume_of("RINCON_K"), 20);
    }

    #[test]
    fn a_fixed_volume_is_skipped_with_a_line() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.fix_volume_of("RINCON_L");
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert_eq!(h.sp.volume_of("RINCON_L"), 15, "a fixed volume stays");
        assert_eq!(r.left.len(), 1);
        assert!(r.left[0].contains("Living Room"));
    }

    // running

    #[test]
    fn running_a_scene_sets_the_volumes_joins_the_rooms_and_starts_the_music() {
        let h = House::new();
        h.dinner(Some("Music"), Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25));
        assert_eq!(h.lead_of(&h.l), "RINCON_K");
        assert_eq!(h.lead_of(&h.o), "RINCON_O", "the Office is not in the scene");
        assert_eq!(r.started.as_deref(), Some("Jazz"));
        assert_eq!(h.living.read().unwrap().sub, 3, "the Music profile is on each room");
        assert!(r.undoable);
        assert!(h.store.load_scene_undo().unwrap().is_some());
        // the volumes were set before the Living Room joined
        assert_eq!(h.sp.volume_at_join("RINCON_L"), [25]);
    }

    #[test]
    fn a_volume_that_cannot_be_set_stops_everything_and_nothing_plays() {
        let h = House::new();
        h.dinner(Some("Music"), Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        h.sp.fail_volume_of("RINCON_L");
        let r = h.run();
        assert!(!r.ok());
        assert_eq!(r.started, None);
        assert_eq!(h.lead_of(&h.l), "RINCON_L", "nobody joined");
        assert_eq!(h.living.read().unwrap().sub, 4, "the sound was not written");
        assert!(!r.failed.is_empty() && !r.not_done.is_empty());
        let e = finish(&r).unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
    }

    #[test]
    fn a_volume_that_stays_where_it_was_counts_as_failed() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        h.sp.stick_volume(true);
        let r = h.run();
        assert!(!r.failed.is_empty(), "{}", r.text());
        assert_eq!(r.started, None);
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
    }

    #[test]
    fn a_room_whose_sound_fails_is_named_and_the_rest_carries_on() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        h.living.fail_writes_of(Setting::Sub);
        let r = h.run();
        assert!(!r.ok());
        assert!(r.failed.iter().any(|f| f.contains("Living Room")), "{}", r.text());
        assert_eq!(h.sp.read().unwrap().sub, 3, "the Kitchen got its sound");
        assert_eq!(h.lead_of(&h.l), "RINCON_K", "the rooms still joined");
    }

    #[test]
    fn a_room_that_cannot_join_is_named_and_no_music_starts() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        h.sp.fail_join(true);
        let r = h.run();
        assert!(!r.ok());
        assert!(r.failed.iter().any(|f| f.contains("Living Room")), "{}", r.text());
        assert_eq!(r.started, None);
        assert_eq!(h.sp.volume_of("RINCON_L"), 25, "the volumes were set first");
        assert!(r.not_done.iter().any(|n| n.contains("sonostune undo")), "{}", r.text());
    }

    #[test]
    fn a_lead_that_cannot_leave_its_group_stops_the_joins() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.group_at(&h.o, &[(&h.o, 30), (&h.k, 10)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        h.sp.fail_leave_room(true);
        let r = h.run();
        assert!(!r.ok());
        assert_eq!(h.lead_of(&h.l), "RINCON_L", "nobody joined a room that is still in another group");
        assert_eq!(r.started, None);
    }

    #[test]
    fn a_favourite_that_would_replace_the_queue_waits_for_a_yes() {
        let h = House::new();
        h.dinner(None, Some("Playlist"));
        let list = Entry { id: "SQ:1".into(), title: "Playlist".into(), uri: "file:///jukebox/1.m3u".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Playlist, ..Default::default() };
        h.sp.put_library(favourites::FAVOURITES, vec![list]);
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        let r = h.run();
        assert!(r.asks.is_some(), "{}", r.text());
        assert!(!r.ok());
        assert_eq!(h.sp.queue_size().unwrap(), 1, "the queue is kept");
        assert_eq!(h.lead_of(&h.l), "RINCON_K", "the rest was done");
    }

    #[test]
    fn when_the_undo_step_cannot_be_kept_the_run_says_so() {
        let h = House::new();
        h.dinner(None, None);
        h.store.fail_scene_undo_saves.store(true, Ordering::SeqCst);
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert!(!r.undoable);
        assert!(r.no_undo.is_some());
        assert!(h.store.load_scene_undo().unwrap().is_none());
    }

    #[test]
    fn a_scene_clears_the_older_steps_of_its_rooms() {
        let h = House::new();
        h.dinner(None, None);
        h.store.save_undo_marked("RINCON_L", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        assert!(h.store.load_undo("RINCON_L").unwrap().is_some());
        h.run();
        assert!(h.store.load_undo("RINCON_L").unwrap().is_none());
        assert!(can_undo(&h.store, "RINCON_L"));
        assert!(!can_undo(&h.store, "RINCON_O"), "the Office is not in the scene");
    }

    // undo

    #[test]
    fn undo_puts_back_the_volumes_the_sound_and_the_group_in_one_step() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        assert!(h.run().ok());
        let said = h.undo().unwrap();
        assert!(said.contains("Kitchen") || said.contains("Living Room"), "{said}");
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
        assert_eq!(h.living.read().unwrap().sub, 4);
        assert_eq!(h.sp.read().unwrap().sub, 4);
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
        assert!(h.store.load_scene_undo().unwrap().is_none(), "one step, taken");
        assert_eq!(code_of(&*h.undo().unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn undo_leaves_what_changed_since_and_says_so() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        assert!(h.run().ok());
        h.sp.set_room_volume(&h.l, 40).unwrap();
        h.sp.write(Setting::Sub, Value::Level(1)).unwrap();
        let said = h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_L"), 40, "someone set it since");
        assert_eq!(h.sp.read().unwrap().sub, 1);
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
        assert!(said.contains("Living Room"), "{said}");
    }

    #[test]
    fn undo_names_a_room_that_is_gone_and_puts_back_the_rest() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        h.sp.set_layout_rooms(vec![h.k.clone(), h.o.clone()]);
        let said = h.undo().unwrap();
        assert!(said.contains("Living Room"), "{said}");
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn undo_says_that_music_is_not_put_back() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        assert!(h.run().ok());
        let said = h.undo().unwrap();
        assert!(said.contains("Jazz"), "{said}");
    }

    #[test]
    fn a_group_move_that_fails_in_undo_is_an_error_that_keeps_the_rest() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        h.sp.fail_leave_room(true);
        let e = h.undo().unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        assert_eq!(h.sp.volume_of("RINCON_K"), 10, "the volumes went back");
    }

    #[test]
    fn undo_without_a_step_says_there_is_nothing() {
        let h = House::new();
        assert_eq!(code_of(&*h.undo().unwrap_err()), Code::NothingToUndo);
    }

    #[test]
    fn run_named_reports_a_scene_that_does_not_exist() {
        let h = House::new();
        assert!(run_named(&h.sp, &h.open(), &h.store, "Nope", false, false).is_err());
    }
}
