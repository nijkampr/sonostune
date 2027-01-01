//! Scenes: a name that puts rooms together, sets how loud each one is, applies a sound profile and, if wanted, starts a
//! favourite. Everything is kept on this computer; no Sonos account is involved.
//!
//! Running a scene is a plan first, then steps. The plan reads everything and changes nothing: every room must be there and
//! answer, the volume limits are applied, a fixed volume is left out with a line, a room that shows the TV is not taken along
//! unless the person said so, and a room that leads other rooms is not taken apart. Only when the plan holds do the steps start,
//! in this order:
//!
//! 1. the volumes, before the rooms join and before the music (a failure stops here: nothing after it is tried). A room that
//!    already plays gets louder at once; the plan says so. A muted room stays muted,
//! 2. the sound profile (a room that fails is named; the rest carries on),
//! 3. the group (a room that fails to join is named; the rest carries on),
//! 4. the favourite, only when the volumes and the group went through.
//!
//! The way back is saved before anything changes: when it can't be saved, nothing is changed. What the steps changed is kept as one undo step (`undo` takes it back): the volumes, the sound and the groups, as far as
//! each room is still as the scene left it. What played before, and what the scene started, can't be put back.
//! A scene only ever changes grouping. Which speakers form one set (a stereo pair, a sub, surrounds) is never touched.

use super::coded::{code_of, Code, Coded, Worded};
use super::control;
use super::favourites::{self, Agreed, Started};
use super::grouping::names;
use super::regroup::{self, quoted};
use super::ports::{locked_change, LockOutcome, QueueSpeaker, Speaker, Store};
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
pub(crate) const LIST: &str = "scenes";
/// The same for the undo step of the last scene.
const UNDO: &str = "scene-undo";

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

/// Who reads what a run says. The command line names commands and options; the window and the phone have buttons, so their words
/// never name a command, an option or a file (see `scene_window`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    #[default]
    Command,
    Window,
}

/// Why a plan stops before anything is changed. Found by type, never by words: the window asks about the first two (they are allowed
/// with "anyway") and says what to do for the others, in its own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Rooms that show the TV would lose its sound by joining a group.
    Tv { rooms: Vec<String> },
    /// The first room shows the TV, and the favourite would replace it.
    TvLead { room: String, title: String },
    /// A room of the scene leads rooms that are not in it.
    RoomLeads { room: String, others: Vec<String> },
    /// The first room leads rooms that are not in the scene.
    LeadHasOthers { room: String, others: Vec<String> },
}

/// A plan that stops, with the scene it was for.
#[derive(Debug)]
pub struct Stopped {
    pub name: String,
    pub why: Why,
}

fn ungroup_command(room: &str) -> String {
    format!("sonostune {} ungroup", regroup::option("--room", room))
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let anyway = regroup::line("sonostune scene run", &clean_text(&self.name), "--anyway", quoted);
        f.write_str(&match &self.why {
            Why::Tv { rooms } => msg!("scene-tv", count = (rooms.len() as i64), rooms = names(rooms), command = anyway),
            Why::TvLead { room, title } => msg!("scene-tv-lead", room = room.as_str(), title = title.as_str(), command = anyway),
            Why::RoomLeads { room, others } => msg!("scene-room-leads", room = room.as_str(), others = names(others), command = ungroup_command(room)),
            Why::LeadHasOthers { room, others } => {
                let command = others.iter().map(|y| ungroup_command(y)).collect::<Vec<_>>().join(" and ");
                msg!("scene-lead-has-others", room = room.as_str(), others = names(others), command = command)
            }
        })
    }
}

impl std::error::Error for Stopped {}

impl Stopped {
    /// The two stops that the person can allow ("anyway"): the window asks about them first.
    pub fn needs_yes(&self) -> bool {
        matches!(self.why, Why::Tv { .. } | Why::TvLead { .. })
    }

    /// The same in the words of the window and the phone: what happens and what to do, with no command.
    pub fn window_text(&self) -> String {
        match &self.why {
            Why::Tv { rooms } => msg!("window-scene-stop-tv", count = (rooms.len() as i64), rooms = names(rooms)),
            Why::TvLead { room, title } => msg!("window-scene-stop-tv-lead", room = room.as_str(), title = title.as_str()),
            Why::RoomLeads { room, others } => msg!("window-scene-stop-room-leads", room = room.as_str(), others = names(others)),
            Why::LeadHasOthers { room, others } => msg!("window-scene-stop-lead-has-others", room = room.as_str(), others = names(others)),
        }
    }
}

fn stop(name: &str, why: Why) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(Stopped { name: name.to_string(), why })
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

/// What a scene holds, without its name (the window shows the name above it).
pub fn holds(s: &Scene) -> String {
    let rooms = list_and(&s.rooms.iter().map(room_in_words).collect::<Vec<_>>());
    let mut out = msg!("scene-holds", count = (s.rooms.len() as i64), rooms = rooms);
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
    Ok(scene::find(&all, name).ok_or_else(|| none_called(&all, name))?.clone())
}

/// One scene in words.
pub fn show(store: &dyn Store, name: &str) -> R<String> {
    Ok(describe(&get(store, name)?))
}

/// No scene has this name: the command line names the ones there are (or the command that saves one), the window says it is gone.
fn none_called(all: &[Scene], name: &str) -> Box<dyn std::error::Error + Send + Sync> {
    let command_line = if all.is_empty() {
        msg!("scene-none-saved", name = clean_text(name), command = "sonostune scene save <name>")
    } else {
        msg!("scene-none-called", name = clean_text(name), scenes = names(&all.iter().map(|s| s.name.clone()).collect::<Vec<_>>()))
    };
    Worded::boxed(Code::Failed, command_line, msg!("window-scene-gone", name = clean_text(name)))
}

/// The favourite a scene keeps, by its whole title. Never by a part of it or as a number: when the favourite is gone,
/// another one must not start in its place.
fn favourite_called<'a>(entries: &'a [Entry], title: &str, scene: &str) -> R<&'a Entry> {
    let same = |fits: &dyn Fn(&str) -> bool| entries.iter().filter(|e| fits(clean_text(&e.title).trim())).collect::<Vec<_>>();
    let title = title.trim();
    let mut found = same(&|t| t == title);
    if found.is_empty() {
        found = same(&|t| t.to_lowercase() == title.to_lowercase());
    }
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(failed(msg!("scene-favourite-gone", title = title, name = scene))),
        _ => Err(failed(msg!("scene-favourite-twice", title = title, name = scene))),
    }
}

/// Take a scene away. Nothing on a speaker changes.
pub fn remove(store: &dyn Store, name: &str) -> R<String> {
    locked_change(store, LIST, || {
        let all = store.load_scenes()?;
        let (rest, had) = scene::without(&all, name);
        if !had {
            return Err(none_called(&all, name));
        }
        let was = scene::find(&all, name).map_or_else(|| clean_text(name), |s| s.name.clone());
        store.save_scenes(&rest)?;
        Ok(msg!("scene-removed", name = was.as_str()))
    })
}

/// Save what the house does now as a scene: the group of the room `sp` talks to (the room that leads first), how loud each
/// room is, and what `keep` says. A room with a fixed volume keeps no volume. A scene with that name is replaced.
pub fn save(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, keep: &Keep) -> R<String> {
    save_in(sp, open, store, name, keep, Voice::Command)
}

/// `save`, saying it in the window's words (no command to run it) when `voice` asks.
pub fn save_in(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, keep: &Keep, voice: Voice) -> R<String> {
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
            // a profile saved before 0.6.0 with only a volume, the light or the lock sets nothing any more: a scene with it would never change the sound
            if control::profile_sound(store, p)?.is_empty() {
                let profile = p.trim();
                return Err(Worded::boxed(Code::Failed, msg!("scene-save-profile-unused", profile = profile, option = "--profile"), msg!("window-scene-save-profile-unused", profile = profile)));
            }
            Some(p.trim().to_string())
        }
        (None, true) => {
            let worded = |command_line: String, window: String| Worded::boxed(Code::Failed, command_line, window);
            profile::check_name(&name).map_err(|_| worded(msg!("scene-sound-name", name = name.as_str(), sound = "--sound", profile = "--profile"), msg!("window-scene-sound-name", name = name.as_str())))?;
            if store.saved_profiles().iter().any(|p| p.eq_ignore_ascii_case(&name)) {
                return Err(worded(msg!("scene-sound-exists", name = name.as_str(), sound = "--sound", profile = "--profile"), msg!("window-scene-sound-exists", name = name.as_str())));
            }
            Some(name.clone())
        }
        (None, false) => None,
    };
    let favourite = match &keep.favourite {
        Some(query) => {
            let entries = favourites::favourites(&*open(lead.clone())).map_err(|e| failed(msg!("scene-cant-read-favourites", why = e.to_string())))?;
            let title = clean_text(&library::pick(&entries, "favourite", query).map_err(|e| Worded::boxed(Code::Failed, e, msg!("window-scene-save-favourite-gone")))?.title);
            // a title that two favourites share would stop every run, so it is said now
            favourite_called(&entries, &title, &name)?;
            Some(title)
        }
        None => None,
    };
    let made = Scene { name: name.clone(), rooms, profile, favourite };
    // the sound is saved as a profile only now that everything else is known to work
    let replaced = locked_change(store, LIST, || {
        let all = store.load_scenes()?;
        let replaced = scene::find(&all, &name).is_some();
        // a list that is full is found out before a profile is written for it
        if !replaced && all.len() >= scene::MAX_SCENES {
            let command_line = msg!("scene-too-many", most = (scene::MAX_SCENES as i64), command = "sonostune scene remove <name>");
            return Err(Worded::boxed(Code::Failed, command_line, msg!("window-scene-too-many", most = (scene::MAX_SCENES as i64))));
        }
        let next = scene::with(&all, made.clone()).map_err(failed)?;
        if keep.sound && keep.profile.is_none() {
            control::save_profile(sp, store, &name)?;
        }
        store.save_scenes(&next)?;
        Ok(replaced)
    })?;
    let said = describe(&made);
    Ok(match (replaced, voice) {
        (true, _) => msg!("scene-replaced", description = said),
        (false, Voice::Window) => msg!("window-scene-saved", description = said),
        (false, Voice::Command) => msg!("scene-saved", description = said, command = regroup::line("sonostune scene run", &made.name, "", quoted)),
    })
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
    /// It plays now, and it is already in the group of the first room.
    with_lead: bool,
    /// It plays now.
    playing: bool,
    /// It is muted now.
    muted: bool,
    /// The settings of the profile this room supports.
    sound: Sound,
}

/// Why the sound of a profile is not changed in some rooms.
#[derive(Clone, Debug, PartialEq)]
enum Unused {
    /// The profile holds only a volume, the light or the lock, which a profile no longer sets.
    Empty,
    /// The speakers of these rooms have none of its settings.
    Rooms(Vec<Player>),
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
    /// The profile sets no sound: it holds nothing that is used any more, or these rooms have none of its settings.
    unused: Option<Unused>,
    /// Who the words are for.
    voice: Voice,
    /// Rooms that show the TV and join a group (only a plan made with "anyway" holds them: without it the plan stops).
    tv_rooms: Vec<String>,
    /// The room and the title, when the first room shows the TV and the favourite would replace it (the same).
    tv_lead: Option<(String, String)>,
}

impl Plan {
    pub fn name(&self) -> &str {
        &self.scene.name
    }

    fn lead(&self) -> &Member {
        &self.members[0]
    }

    /// The rooms that show the TV and would lose its sound by joining the group.
    pub fn tv_rooms(&self) -> &[String] {
        &self.tv_rooms
    }

    /// The room that shows the TV and the favourite that would replace it.
    pub fn tv_lead(&self) -> Option<&(String, String)> {
        self.tv_lead.as_ref()
    }

    /// The favourite that would start, by title.
    pub fn favourite_title(&self) -> Option<String> {
        self.favourite.as_ref().map(|f| clean_text(&f.title))
    }

    /// What starting the favourite would throw away: a favourite that goes into the queue replaces the songs in it. Nothing is changed;
    /// the queue is only counted.
    pub fn replaces_queue(&self) -> Option<super::queue::Replacing> {
        self.favourite.as_ref().filter(|e| e.how() == library::How::Queue)?;
        let lead = self.lead();
        let tracks = lead.sp.queue_size().ok().filter(|n| *n > 0)?;
        Some(super::queue::Replacing { room: clean_text(&lead.player.room), tracks })
    }

    /// Nothing at all would change.
    pub fn is_empty(&self) -> bool {
        !self.lead_leaves && self.favourite.is_none() && self.members.iter().all(|m| !m.joins && matches!(m.volume, Vol::Fixed | Vol::Keep) && m.sound.is_empty())
    }

    /// The sentence that says the scene leaves the sound as it is (for a profile that sets nothing, or in rooms that have none of its settings).
    fn unused_line(&self) -> Option<String> {
        let profile = self.profile.as_deref()?;
        Some(match self.unused.as_ref()? {
            Unused::Empty => msg!("scene-profile-unused", profile = profile),
            Unused::Rooms(rooms) => msg!("scene-profile-unsupported", profile = profile, count = (rooms.len() as i64), rooms = say_rooms(rooms)),
        })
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
        let louder: Vec<Player> = self.members.iter().filter(|m| m.playing && !m.muted && matches!((&m.volume, m.was), (Vol::Set { to, .. }, Some(was)) if *to > was)).map(|m| m.player.clone()).collect();
        if !louder.is_empty() {
            lines.push(msg!("scene-plan-loud", count = (louder.len() as i64), rooms = say_rooms(&louder)));
        }
        let muted: Vec<Player> = self.members.iter().filter(|m| m.muted && matches!(m.volume, Vol::Set { .. })).map(|m| m.player.clone()).collect();
        if !muted.is_empty() {
            lines.push(msg!("scene-plan-muted", count = (muted.len() as i64), rooms = say_rooms(&muted)));
        }
        if let Some(p) = &self.profile {
            let rooms: Vec<Player> = self.members.iter().filter(|m| !m.sound.is_empty()).map(|m| m.player.clone()).collect();
            if !rooms.is_empty() {
                lines.push(msg!("scene-plan-profile", profile = p.as_str(), rooms = say_rooms(&rooms)));
            }
        }
        lines.extend(self.unused_line());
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
    plan_as(sp, open, store, name, anyway, Voice::Command)
}

/// The same, with the words of `voice` for what the steps will say.
pub fn plan_as(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, anyway: bool, voice: Voice) -> R<Plan> {
    let all = store.load_scenes()?;
    let made = scene::find(&all, name).ok_or_else(|| none_called(&all, name))?.clone();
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
    let profile_empty = sound.as_ref().is_some_and(|s| s.is_empty());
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
        let (playing, muted) = (state.transport == "PLAYING", state.mute);
        let with_lead = follows.as_deref() == Some(lead_uuid.as_str());
        members.push(Member { player: p.clone(), sp: room, state, volume, was, follows, joins: false, with_lead, playing, muted, sound });
    }
    if !silent.is_empty() {
        return Err(Coded::boxed(Code::NoSpeaker, msg!("scene-rooms-silent", name = made.name.as_str(), count = (silent.len() as i64), rooms = say_rooms(&silent))));
    }
    // the first room leads the group, and what it plays is heard by every room that follows it: rooms outside the scene would play along
    if members.len() > 1 || made.favourite.is_some() {
        let mut outside: Vec<Player> = Vec::new();
        for y in house.iter().filter(|y| y.uuid != lead_uuid && !in_scene(&y.uuid)) {
            if coordinator(&y.uuid)? == lead_uuid {
                outside.push(y.clone());
            }
        }
        if !outside.is_empty() {
            return Err(stop(&made.name, Why::LeadHasOthers { room: clean_text(&members[0].player.room), others: outside.iter().map(|y| clean_text(&y.room)).collect() }));
        }
    }
    // a favourite replaces what the first room plays, and that can be the TV
    let mut tv_lead = None;
    if let Some(title) = &made.favourite {
        if members[0].sp.media().is_ok_and(|m| is_tv(&m.uri)) {
            let room = clean_text(&members[0].player.room);
            if !anyway {
                return Err(stop(&made.name, Why::TvLead { room, title: title.clone() }));
            }
            tv_lead = Some((room, title.clone()));
        }
    }
    let mut tv_rooms: Vec<String> = Vec::new();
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
                return Err(stop(&made.name, Why::RoomLeads { room: clean_text(&m.player.room), others: others.iter().map(|y| clean_text(&y.room)).collect() }));
            }
            m.joins = true;
            if m.sp.media().is_ok_and(|m| is_tv(&m.uri)) {
                moved_tv.push(m.player.clone());
            }
        }
        tv_rooms = moved_tv.iter().map(|p| p.room.clone()).collect();
        if !tv_rooms.is_empty() && !anyway {
            return Err(stop(&made.name, Why::Tv { rooms: tv_rooms }));
        }
    }
    let favourite = match &made.favourite {
        Some(title) => {
            let entries = favourites::favourites(&*members[0].sp).map_err(|e| failed(msg!("scene-cant-read-favourites", why = e.to_string())))?;
            Some(favourite_called(&entries, title, &made.name)?.clone())
        }
        None => None,
    };
    let profile = made.profile.clone();
    let unused = if profile_empty {
        Some(Unused::Empty)
    } else {
        let lacking: Vec<Player> = members.iter().filter(|m| profile.is_some() && m.sound.is_empty()).map(|m| m.player.clone()).collect();
        (!lacking.is_empty()).then_some(Unused::Rooms(lacking))
    };
    Ok(Plan { scene: made, members, lead_leaves, lead_followed, favourite, profile, unused, voice, tv_rooms, tv_lead })
}

/// What running a scene came to, room by room.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    /// What was changed.
    pub done: Vec<String>,
    /// What was left alone on purpose (a fixed volume, or the sound when the profile sets nothing).
    pub left: Vec<String>,
    /// What went wrong, one sentence each.
    pub failed: Vec<String>,
    /// What was not tried because an earlier step failed.
    pub not_done: Vec<String>,
    /// The title of the favourite that started.
    pub started: Option<String>,
    /// A sentence for the favourite that was not started because it would replace the queue.
    pub asks: Option<String>,
    /// The command that takes this run back, when there is one: it names a room that `undo` works for.
    pub undo_command: Option<String>,
}

impl Report {
    /// Everything that was asked was done.
    pub fn ok(&self) -> bool {
        self.failed.is_empty() && self.not_done.is_empty() && self.asks.is_none()
    }

    /// There is something to undo.
    pub fn undoable(&self) -> bool {
        self.undo_command.is_some()
    }

    /// The report in the words of the window: the same lines, and no command to type (the window has an Undo button for it).
    pub fn window_text(&self) -> String {
        let mut lines = vec![if self.ok() { msg!("scene-on", name = self.name.as_str()) } else { msg!("scene-partly-on", name = self.name.as_str()) }];
        for line in self.done.iter().chain(&self.left).chain(&self.failed).chain(&self.not_done).chain(&self.asks) {
            lines.push(format!("  {line}"));
        }
        if self.undoable() {
            lines.push(msg!("window-scene-undo-hint"));
        }
        lines.join("\n")
    }

    /// The report in words.
    pub fn text(&self) -> String {
        let mut lines = vec![if self.ok() { msg!("scene-on", name = self.name.as_str()) } else { msg!("scene-partly-on", name = self.name.as_str()) }];
        for line in self.done.iter().chain(&self.left).chain(&self.failed).chain(&self.not_done).chain(&self.asks) {
            lines.push(format!("  {line}"));
        }
        let mut out = lines.join("\n");
        if let Some(command) = &self.undo_command {
            out += &format!("\n{}", msg!("scene-undo-hint", command = command.as_str()));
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

/// What the plan is going to change, as an undo step. It is saved before anything changes, so that a run that is stopped halfway
/// still has its way back.
fn intended(plan: &Plan) -> Step {
    let lead = &plan.lead().player;
    Step {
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
    }
}

/// An undo step with nothing in it yet: each change that really happened is written into it.
fn nothing_done(plan: &Plan) -> Step {
    Step {
        name: plan.scene.name.clone(),
        lead: (plan.members.len() > 1).then(|| plan.lead().player.uuid.clone()),
        lead_followed: None,
        started: None,
        rooms: plan.members.iter().map(|m| Before { uuid: m.player.uuid.clone(), room: clean_text(&m.player.room), volume: None, sound: Vec::new(), wrote: Vec::new(), followed: None }).collect(),
    }
}

fn value_of(sound: &Sound, s: Setting) -> Option<crate::domain::Value> {
    sound.iter().find(|(k, _)| *k == s).map(|(_, v)| *v)
}

/// The same scene run again: what is still as the earlier run left it keeps the value from before that run, so that one undo
/// goes back to before the first run. What somebody changed in between counts from where it is now. Another scene starts afresh.
///
/// A scene saved again with fewer rooms: what the earlier run changed in a room that is no longer in it stays in the step, so
/// undo still puts it back. Its group can only be put back when the same room led both times: the second list says which rooms
/// could not be kept that way.
fn carry(old: Option<&Step>, mut new: Step, plan: &Plan) -> (Step, Vec<String>) {
    let Some(old) = old.filter(|o| o.name.eq_ignore_ascii_case(&new.name)) else { return (new, Vec::new()) };
    let same_lead = old.lead == new.lead;
    for b in &mut new.rooms {
        let Some(o) = old.rooms.iter().find(|o| o.uuid == b.uuid) else { continue };
        b.volume = match (o.volume, b.volume) {
            (Some((was, set)), Some((now, to))) if now == set => Some((was, to)),
            (Some(o), None) => Some(o),
            (_, n) => n,
        };
        let mut sound: Sound = Vec::new();
        for &(s, now) in &b.sound {
            sound.push((s, match (value_of(&o.sound, s), value_of(&o.wrote, s)) {
                (Some(before), Some(wrote)) if wrote == now => before,
                _ => now,
            }));
        }
        for &(s, v) in &o.sound {
            if value_of(&sound, s).is_none() {
                sound.push((s, v));
                if let (Some(w), None) = (value_of(&o.wrote, s), value_of(&b.wrote, s)) {
                    b.wrote.push((s, w));
                }
            }
        }
        b.sound = sound;
        if b.followed.is_none() && same_lead && plan.members.iter().any(|m| m.player.uuid == b.uuid && m.with_lead) {
            b.followed = o.followed.clone();
        }
    }
    let mut lost: Vec<String> = Vec::new();
    // a room in both whose old group can't be kept, because the lead is not the same any more
    if !same_lead {
        for b in new.rooms.iter().filter(|b| b.followed.is_none()) {
            if old.rooms.iter().any(|o| o.uuid == b.uuid && o.followed.is_some()) {
                lost.push(b.room.clone());
            }
        }
    }
    if new.lead_followed.is_none() && same_lead && !plan.lead_leaves && plan.lead_followed.is_none() {
        new.lead_followed = old.lead_followed.clone();
    } else if old.lead_followed.is_some() && new.lead_followed.is_none() {
        if let Some(b) = old.lead.as_ref().and_then(|l| old.rooms.iter().find(|o| o.uuid == *l)) {
            lost.push(b.room.clone());
        }
    }
    if new.started.is_none() {
        new.started = old.started.clone();
    }
    let dropped: Vec<&Before> = old.rooms.iter().filter(|o| !new.rooms.iter().any(|b| b.uuid == o.uuid)).collect();
    for o in dropped {
        let mut kept = o.clone();
        if !same_lead && kept.followed.take().is_some() {
            lost.push(o.room.clone());
        }
        let nothing_left = kept.volume.is_none() && kept.wrote.is_empty() && kept.followed.is_none();
        if nothing_left {
            continue;
        }
        if new.rooms.len() >= scene::MAX_ROOMS {
            if !lost.contains(&o.room) {
                lost.push(o.room.clone());
            }
            continue;
        }
        new.rooms.push(kept);
    }
    lost.sort();
    lost.dedup();
    (new, lost)
}

/// What a run that stopped says about undo: the command only when this run changed something. Otherwise `undo` would take back
/// an earlier scene. `back` is the command for a room of this run.
fn way_back(changed: bool, back: &str, voice: Voice) -> String {
    match (changed, voice) {
        (true, Voice::Command) => msg!("scene-why-undo", command = back),
        (true, Voice::Window) => msg!("window-scene-why-undo"),
        (false, _) => msg!("scene-why-unchanged"),
    }
}

fn way_back_failed(r: &mut Report, e: Box<dyn std::error::Error>, voice: Voice) {
    // a busy lock is another copy at work, not a folder that can't be written to
    if e.downcast_ref::<super::ports::ListBusy>().is_some() {
        r.failed.push(if voice == Voice::Window { msg!("window-scene-no-undo-busy") } else { msg!("scene-no-undo-busy") });
    } else {
        r.failed.push(msg!("scene-no-undo", why = e.to_string()));
    }
}

/// What to type to take back the saved scene step from a room. `undo` looks at the room it is asked for, so the room is named.
fn undo_command_for(room: &str) -> String {
    format!("sonostune {} undo", regroup::option("--room", &clean_text(room)))
}

/// The room that `undo` takes the saved scene step back from: the room we talk to when it counts, else the first room of the
/// step that is still there and has no newer step of its own. None when there is no such room.
fn undo_room(sp: &dyn Speaker, store: &dyn Store) -> Option<String> {
    undo_player(sp, store).map(|p| p.room)
}

/// The same room as a player: the window opens its speaker and takes the step back from there.
pub fn undo_player(sp: &dyn Speaker, store: &dyn Store) -> Option<Player> {
    let step = store.load_scene_undo().ok()??;
    let own = sp.player();
    if step.rooms.iter().any(|b| b.uuid == own.uuid) && can_undo(store, &own.uuid) {
        return Some(own.clone());
    }
    let house = sp.layout_rooms().ok()?;
    step.rooms.iter().find_map(|b| house.iter().find(|p| p.uuid == b.uuid && can_undo(store, &p.uuid))).cloned()
}

/// `undo`: the scene's step when the room is in it and has no newer step of its own, else the room's own step. A room with
/// nothing of its own, while a scene step waits for other rooms, is told so and given the command; the scene is not undone by it.
pub fn undo_or_own(sp: &dyn Speaker, open: Open, store: &dyn Store) -> R<String> {
    if can_undo(store, &sp.player().uuid) {
        return undo(sp, open, store);
    }
    let e = match control::undo(sp, store) {
        Err(e) if code_of(&*e) == Code::NothingToUndo => e,
        other => return other,
    };
    let (Some(room), Ok(Some(step))) = (undo_room(sp, store), store.load_scene_undo()) else { return Err(e) };
    Err(Coded::boxed(Code::NothingToUndo, msg!("scene-undo-elsewhere", room = clean_text(&sp.player().room), name = step.name.as_str(), command = undo_command_for(&room))))
}

/// The rooms of a scene and, for as long as the guard lives, the grouping lock: what every command that changes a room takes
/// (a room that is busy with a measurement, a soft alarm or a hold is refused with a sentence, before anything changes). The
/// rooms are taken in one order (by unit id) and the grouping lock after them, as the automatic rules do, and every wait has
/// an end, so two commands can't wait on each other for ever.
fn hold(store: &dyn Store, rooms: &[(String, String)]) -> R<Vec<Box<dyn Send>>> {
    let mut sorted = rooms.to_vec();
    sorted.sort();
    sorted.dedup_by(|a, b| a.0 == b.0);
    let mut held = Vec::new();
    for (uuid, room) in sorted {
        match super::service::lock_for_job(store, &uuid) {
            Ok(LockOutcome::Got(lock)) => held.push(lock),
            Ok(_) => return Err(failed(msg!("scene-room-busy", room = room.as_str()))),
            Err(e) => return Err(failed(msg!("scene-cant-lock", why = e.to_string()))),
        }
    }
    match super::auto::grouping_lock(store) {
        Ok(Some(lock)) => held.push(lock),
        Ok(None) => return Err(failed(msg!("scene-grouping-busy"))),
        Err(e) => return Err(failed(msg!("scene-cant-lock", why = e.to_string()))),
    }
    Ok(held)
}

/// Make the plan happen. `agreed` says the person allows a favourite that replaces the queue. The rooms are held by the caller.
fn execute(sp: &dyn Speaker, store: &dyn Store, plan: Plan, agreed: Agreed) -> Report {
    let mut r = Report { name: plan.scene.name.clone(), ..Report::default() };
    // the way back is kept first: when it can't be kept, nothing is changed
    let kept = locked_change(store, UNDO, || {
        let old = store.load_scene_undo()?;
        store.save_scene_undo(&carry(old.as_ref(), intended(&plan), &plan).0)?;
        Ok(old)
    });
    let old = match kept {
        Ok(old) => old,
        Err(e) => {
            way_back_failed(&mut r, e, plan.voice);
            return r;
        }
    };
    let mut did = nothing_done(&plan);
    let mut changed = false;
    // every room of the plan is in the step that is saved, and a run that changed something clears their own steps
    let back = undo_command_for(&plan.members.iter().find(|m| m.player.uuid == sp.player().uuid).unwrap_or(&plan.members[0]).player.room);
    apply(sp, &plan, agreed, &back, &mut r, &mut did, &mut changed);
    // what was really done replaces what was meant; a run that changed nothing leaves the step it found
    let mut lost: Vec<String> = Vec::new();
    let saved = locked_change(store, UNDO, || {
        if changed {
            let (step, gone) = carry(old.as_ref(), did, &plan);
            lost = gone;
            store.save_scene_undo(&step)
        } else if let Some(o) = &old {
            store.save_scene_undo(o)
        } else {
            store.clear_scene_undo();
            Ok(())
        }
    });
    if let (Err(e), false) = (&saved, changed) {
        // the step of this run stays, though nothing was done
        r.left.push(msg!("scene-undo-maybe-more", why = e.to_string()));
    }
    if changed {
        // the scene is now the latest change of these rooms: an older step of a room would undo something else
        for m in &plan.members {
            store.clear_undo(&m.player.uuid);
            store.clear_group_undo(&m.player.uuid);
        }
        // the step that is really saved decides what is offered: with a failed second save it is the one made before the run
        r.undo_command = undo_player(sp, store).map(|p| undo_command_for(&p.room));
        if let Err(e) = &saved {
            r.left.push(msg!("scene-undo-maybe-more", why = e.to_string()));
        }
        if !lost.is_empty() {
            r.left.push(msg!("scene-undo-lost-group", count = (lost.len() as i64), rooms = names(&lost)));
        }
    }
    r
}

/// The steps of a run, in order. `did` and `changed` say what really happened.
fn apply(sp: &dyn Speaker, plan: &Plan, agreed: Agreed, back: &str, r: &mut Report, did: &mut Step, changed: &mut bool) {
    let lead = plan.lead().player.clone();
    let at = |did: &mut Step, uuid: &str| did.rooms.iter().position(|b| b.uuid == uuid);
    // 1. the volumes, before anything can play
    let mut stopped = false;
    let sets: Vec<&Member> = plan.members.iter().filter(|m| matches!(m.volume, Vol::Set { .. })).collect();
    for (i, m) in sets.iter().enumerate() {
        let Vol::Set { to, asked } = m.volume else { continue };
        let room = clean_text(&m.player.room);
        let set = sp.set_room_volume(&m.player, to);
        // a write that answered with an error can still have landed (a time-out): unless the room reads as it was, it counts as changed
        let landed = match (&set, m.was) {
            (Ok(()), Some(_)) => true,
            (Err(_), Some(was)) => sp.room_volume(&m.player).map_or(true, |now| now != was),
            _ => false,
        };
        if let (true, Some(was), Some(n)) = (landed, m.was, at(did, &m.player.uuid)) {
            did.rooms[n].volume = Some((was, to));
            *changed |= was != to || set.is_err();
        }
        let said = match set {
            Err(e) => Err(msg!("scene-failed-volume", room = room.as_str(), why = e.to_string())),
            // the speaker answers, and the level must be what we asked
            Ok(()) => match sp.room_volume(&m.player) {
                Ok(now) if now != to => Err(msg!("scene-failed-volume-stayed", room = room.as_str(), now = now, to = to)),
                _ => Ok(if to == asked { msg!("scene-did-volume", room = room.as_str(), level = to) } else { msg!("scene-did-volume-limited", room = room.as_str(), level = to, asked = asked) }),
            },
        };
        match said {
            Ok(line) => {
                r.done.push(line);
                if m.muted {
                    r.left.push(msg!("scene-left-muted", room = room.as_str()));
                }
            }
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
            r.not_done.push(not_tried(&steps, format!("{} {}", msg!("scene-why-volumes"), way_back(*changed, back, plan.voice))));
        }
        return;
    }
    // 2. the sound: a room that fails is named, and the rest carries on
    r.left.extend(plan.unused_line());
    if let Some(p) = &plan.profile {
        for m in plan.members.iter().filter(|m| !m.sound.is_empty()) {
            let room = clean_text(&m.player.room);
            let mut bad: Vec<String> = Vec::new();
            let mut unsure: Vec<(Setting, crate::domain::Value)> = Vec::new();
            let note = |did: &mut Step, changed: &mut bool, s: Setting, v: crate::domain::Value| {
                if let (Some(before), Some(n)) = (m.state.value(s), at(did, &m.player.uuid)) {
                    did.rooms[n].sound.push((s, before.plain()));
                    did.rooms[n].wrote.push((s, v.plain()));
                    *changed |= before.plain() != v.plain();
                }
            };
            for &(s, v) in &m.sound {
                match m.sp.write(s, v) {
                    Ok(()) => note(did, changed, s, v),
                    Err(e) => {
                        unsure.push((s, v));
                        bad.push(msg!("control-write-failed", name = s.name(), why = e.to_string()));
                    }
                }
            }
            // a write that answered with an error can still have landed: read the room once, and what is not as it was counts as changed
            if !unsure.is_empty() {
                let now = m.sp.read().ok();
                for (s, v) in unsure {
                    let as_before = now.as_ref().is_some_and(|n| n.value(s).map(|x| x.plain()) == m.state.value(s).map(|x| x.plain()));
                    if !as_before {
                        note(did, changed, s, v);
                        *changed = true;
                    }
                }
            }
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
                Ok(()) => {
                    did.lead_followed = plan.lead_followed.clone();
                    *changed = true;
                    r.done.push(msg!("scene-did-left", room = clean_text(&lead.room)));
                }
                Err(e) => {
                    // it may have left all the same: it counts as moved when it leads itself now, or when that can't be told
                    if sp.coordinator_of(&lead.uuid).map_or(true, |c| c == lead.uuid) {
                        did.lead_followed = plan.lead_followed.clone();
                        *changed = true;
                    }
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
                    Ok(()) => {
                        if let Some(n) = at(did, &m.player.uuid) {
                            did.rooms[n].followed = Some(m.follows.clone());
                        }
                        *changed = true;
                        r.done.push(msg!("scene-did-joined", room = room.as_str(), lead = clean_text(&lead.room)));
                    }
                    Err(e) => {
                        // it may have joined all the same: it counts as moved when it is under the lead now, or when that can't be told
                        if sp.coordinator_of(&m.player.uuid).map_or(true, |c| c == lead.uuid) {
                            if let Some(n) = at(did, &m.player.uuid) {
                                did.rooms[n].followed = Some(m.follows.clone());
                            }
                            *changed = true;
                        }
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
            r.not_done.push(not_tried(&["music"], format!("{} {}", msg!("scene-why-group"), way_back(*changed, back, plan.voice))));
        } else {
            let lead_room = clean_text(&lead.room);
            match favourites::start_if(&*plan.members[0].sp, entry, agreed) {
                Ok(Ok(Started::Playing)) => {
                    r.done.push(msg!("scene-did-started", title = title.as_str(), room = lead_room.as_str()));
                    r.started = Some(title.clone());
                    did.started = Some(title);
                    *changed = true;
                }
                // songs came into the queue after the yes: it is left alone. The rest of the run is done and stays, and Undo takes it back
                Ok(Err(now)) => r.asks = Some(msg!("window-scene-queue-changed", title = title.as_str(), room = lead_room.as_str(), count = (now.tracks as i64))),
                Ok(Ok(Started::Replaces(_))) => r.asks = Some(if plan.voice == Voice::Window { msg!("window-scene-queue-asks", title = title.as_str(), room = lead_room.as_str()) } else { msg!("scene-queue-asks", title = title.as_str(), room = lead_room.as_str(), flag = "--yes") }),
                Err(e) => r.failed.push(msg!("scene-failed-start", title = title.as_str(), room = lead_room.as_str(), why = e.to_string())),
            }
        }
    }
}

/// Run a scene: hold the rooms, the plan, then the steps. `agreed` is a yes typed with the command (`--yes`): it is a yes to replacing
/// the queue whatever it holds, since no number was shown with it and nothing here can know what the person had in mind. The window
/// asks with the number and says yes to that number only (`run_if`). An error is a plan that does not hold (nothing changed); a report that is not
/// `ok` says what was done and what was not.
pub fn run_named(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, anyway: bool, agreed: bool) -> R<Report> {
    run_as(sp, open, store, name, anyway, agreed, Voice::Command)
}

/// The same, with the words of `voice`.
pub fn run_as(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, anyway: bool, agreed: bool, voice: Voice) -> R<Report> {
    match run_if(sp, open, store, name, (anyway, agreed.into()), voice, &|_| true)? {
        Ok(report) => Ok(report),
        Err(_) => Err(failed(msg!("scene-changed"))),
    }
}

/// The same, when `may` says yes to the plan. It is asked with the rooms held and nothing changed yet, so what it sees is what is done.
/// When it says no the plan comes back and nothing was changed.
pub fn run_if(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, (anyway, agreed): (bool, Agreed), voice: Voice, may: &dyn Fn(&Plan) -> bool) -> R<Result<Report, Box<Plan>>> {
    let rooms: Vec<(String, String)> = get(store, name)?.rooms.iter().map(|r| (r.uuid.clone(), clean_text(&r.room))).collect();
    let _held = hold(store, &rooms)?;
    // the plan is read with the rooms held: what it sees is what the steps act on, and no undo can use up a step in between
    let plan = plan_as(sp, open, store, name, anyway, voice)?;
    if plan.members.iter().any(|m| !rooms.iter().any(|(u, _)| *u == m.player.uuid)) {
        return Err(failed(if voice == Voice::Window { msg!("window-scene-changed") } else { msg!("scene-changed") }));
    }
    if !may(&plan) {
        return Ok(Err(Box::new(plan)));
    }
    Ok(Ok(execute(sp, store, plan, agreed)))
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
///
/// The step is not cleared before it acts. What went back, and what somebody changed since, leaves the step; what failed stays in
/// it, so the next `undo` tries only that again. A crash halfway leaves the whole step, and trying again is safe: a part that
/// is already back is left alone, like a part that somebody changed since.
pub fn undo(sp: &dyn Speaker, open: Open, store: &dyn Store) -> R<String> {
    undo_as(sp, open, store, Voice::Command)
}

/// The same, with the words of `voice`.
pub fn undo_as(sp: &dyn Speaker, open: Open, store: &dyn Store, voice: Voice) -> R<String> {
    let window = voice == Voice::Window;
    let nothing = || Coded::boxed(Code::NothingToUndo, msg!("control-nothing-to-undo", room = clean_text(&sp.player().room)));
    let first = store.load_scene_undo()?.ok_or_else(nothing)?;
    let rooms: Vec<(String, String)> = first.rooms.iter().map(|b| (b.uuid.clone(), b.room.clone())).collect();
    let _held = hold(store, &rooms)?;
    // read again with the rooms held: another undo may have used the step meanwhile
    let step = store.load_scene_undo()?.ok_or_else(nothing)?;
    // each room goes back under its own limit, and a limit that can't be read stops it before anything is written
    let ceilings = super::ceiling::all(store)?;
    if step.rooms.iter().any(|b| !rooms.iter().any(|(u, _)| *u == b.uuid)) {
        return Err(failed(if window { msg!("window-scene-changed") } else { msg!("scene-changed") }));
    }
    let cant_see = || failed(msg!("scene-cant-see-rooms", room = clean_text(&sp.player().room)));
    let house = sp.layout_rooms().map_err(|_| cant_see())?;
    let find = |uuid: &str| house.iter().find(|p| p.uuid == uuid).cloned();
    let mut done: Vec<String> = Vec::new();
    let mut left: Vec<String> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    // what failed, and stays in the step
    let mut keep_volume: Vec<String> = Vec::new();
    let mut keep_sound: Vec<(String, Setting)> = Vec::new();
    let mut keep_group: Vec<String> = Vec::new();
    let mut keep_lead = false;
    // `undo` looks at the room it is asked for: name this one, so that it finds the step from anywhere
    let command = undo_command_for(&sp.player().room);
    let command = command.as_str();
    // volumes and sound
    for b in &step.rooms {
        let room = b.room.as_str();
        let Some(p) = find(&b.uuid) else {
            if b.volume.is_some() || !b.wrote.is_empty() || b.followed.is_some() {
                left.push(msg!("scene-undo-gone", room = room));
            }
            continue;
        };
        if let Some((was, set)) = b.volume {
            // a room goes back to its saved volume, or to its limit when that is lower now
            let back = ceiling::capped(was, ceiling::of(&ceilings, &b.uuid));
            let mut failed_volume = |why: String| {
                keep_volume.push(b.uuid.clone());
                bad.push(if window { msg!("window-scene-undo-failed-volume", room = room, level = back, why = why) } else { msg!("scene-undo-failed-volume", room = room, level = back, why = why, command = command) });
            };
            let said = || if back == was { msg!("scene-undo-volume", room = room, level = back) } else { msg!("scene-undo-volume-limited", room = room, level = back, was = was) };
            match sp.room_volume(&p) {
                Ok(now) if now == set && was != set && back == now => done.push(said()),
                Ok(now) if now == set && was != set => match sp.set_room_volume(&p, back) {
                    Ok(()) => done.push(said()),
                    Err(e) => failed_volume(e.to_string()),
                },
                // a volume that an earlier undo held at the limit is back too
                Ok(now) if now == was || now == set || now == back => {}
                Ok(now) => left.push(msg!("scene-undo-volume-moved", room = room, level = now)),
                Err(e) => failed_volume(e.to_string()),
            }
        }
        if !b.wrote.is_empty() {
            let speaker = open(p.clone());
            match speaker.read() {
                Err(e) => {
                    keep_sound.extend(b.wrote.iter().map(|(s, _)| (b.uuid.clone(), *s)));
                    bad.push(if window { msg!("window-scene-undo-failed-sound", room = room, why = e.to_string()) } else { msg!("scene-undo-failed-sound", room = room, why = e.to_string(), command = command) });
                }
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
                    let mut failures: Vec<String> = Vec::new();
                    for &(s, v) in &put {
                        if let Err(e) = speaker.write(s, v) {
                            keep_sound.push((b.uuid.clone(), s));
                            failures.push(msg!("control-write-failed", name = s.name(), why = e.to_string()));
                        }
                    }
                    if !failures.is_empty() {
                        bad.push(if window { msg!("window-scene-undo-failed-sound", room = room, why = failures.join("; ")) } else { msg!("scene-undo-failed-sound", room = room, why = failures.join("; "), command = command) });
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
                            keep_group.push(b.uuid.clone());
                            bad.push(if window { msg!("window-scene-undo-failed-group", room = room, why = e.to_string()) } else { msg!("scene-undo-failed-group", room = room, why = e.to_string(), command = command) });
                        }
                    }
                }
                Ok(_) => left.push(msg!("scene-undo-group-moved", room = room)),
                Err(e) => {
                    keep_group.push(b.uuid.clone());
                    bad.push(if window { msg!("window-scene-undo-failed-group", room = room, why = e.to_string()) } else { msg!("scene-undo-failed-group", room = room, why = e.to_string(), command = command) });
                }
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
                // a room that failed to go back is tried again, and then this one goes too
                keep_lead = lead_busy;
                left.push(msg!("scene-undo-lead-busy", room = room));
            } else if find(k).is_none() {
                left.push(msg!("scene-undo-gone", room = room));
            } else {
                match retry(|| sp.join_room(&lp, k)) {
                    Ok(()) => done.push(msg!("scene-undo-group", room = room)),
                    Err(e) => {
                        keep_lead = true;
                        bad.push(if window { msg!("window-scene-undo-failed-group", room = room, why = e.to_string()) } else { msg!("scene-undo-failed-group", room = room, why = e.to_string(), command = command) });
                    }
                }
            }
        }
    }
    // what is left to do stays as the step; nothing left, and the step goes. Only the step this undo started from is touched.
    let rest = Step {
        name: step.name.clone(),
        lead: step.lead.clone(),
        lead_followed: step.lead_followed.clone().filter(|_| keep_lead),
        started: step.started.clone(),
        rooms: step
            .rooms
            .iter()
            .map(|b| Before {
                uuid: b.uuid.clone(),
                room: b.room.clone(),
                volume: b.volume.filter(|_| keep_volume.contains(&b.uuid)),
                sound: b.sound.iter().filter(|(s, _)| keep_sound.contains(&(b.uuid.clone(), *s))).cloned().collect(),
                wrote: b.wrote.iter().filter(|(s, _)| keep_sound.contains(&(b.uuid.clone(), *s))).cloned().collect(),
                followed: b.followed.clone().filter(|_| keep_group.contains(&b.uuid)),
            })
            .collect(),
    };
    let nothing_kept = bad.is_empty();
    let _ = locked_change(store, UNDO, || {
        if matches!(store.load_scene_undo(), Ok(Some(ref now)) if *now == step) {
            if nothing_kept {
                store.clear_scene_undo();
            } else {
                store.save_scene_undo(&rest)?;
            }
        }
        Ok(())
    });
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
            sp.plays_session("x-rincon-queue:RINCON_K#0");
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
            run_named(&self.sp, &self.open(), &self.store, "Dinner", false, false).unwrap()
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

    /// A name with a control character or a line break (a scenes file written by hand) is cleaned in what we print.
    #[test]
    fn a_stop_names_the_scene_without_control_characters() {
        for why in [Why::Tv { rooms: vec!["Den".into()] }, Why::TvLead { room: "Den".into(), title: "Jazz".into() }] {
            let said = Stopped { name: "Dinner\u{1b}[2J\nsonostune undo".into(), why }.to_string();
            assert!(!said.chars().any(char::is_control), "{said:?}");
            assert!(said.contains(&regroup::line("sonostune scene run", "Dinner[2Jsonostune undo", "--anyway", quoted)), "{said}");
        }
    }

    /// The commands we print for a scene hold its name so that a shell and the program read it back as it is.
    #[test]
    fn the_commands_for_a_scene_with_an_awkward_name_can_be_pasted() {
        for name in ["-x", "a b", "$HOME", "=x"] {
            let h = House::new();
            let said = save(&h.sp, &h.open(), &h.store, name, &Keep::default()).unwrap();
            let run = regroup::line("sonostune scene run", name, "", quoted);
            assert!(said.contains(&run), "{run} in: {said}");
            let anyway = regroup::line("sonostune scene run", name, "--anyway", quoted);
            for why in [Why::Tv { rooms: vec!["Den".into()] }, Why::TvLead { room: "Den".into(), title: "Jazz".into() }] {
                let said = Stopped { name: name.into(), why }.to_string();
                assert!(said.contains(&anyway), "{anyway} in: {said}");
            }
        }
    }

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
    fn a_favourite_that_is_gone_never_starts_another_one() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        let titled = |t: &str| Entry { title: t.into(), ..jazz() };
        let run = || run_named(&h.sp, &h.open(), &h.store, "Dinner", true, true).map(|r| r.started).map_err(|e| control::window_text(&*e));
        // a title that only holds the name, or a list with something in that place, is not it
        for other in [vec![titled("Jazz Classics")], vec![titled("Radio 2")], vec![]] {
            h.sp.put_library(favourites::FAVOURITES, other);
            let e = run().unwrap_err();
            assert_eq!(e, msg!("scene-favourite-gone", title = "Jazz", name = "Dinner"));
        }
        h.sp.put_library(favourites::FAVOURITES, vec![titled("Jazz"), titled("Jazz")]);
        assert_eq!(run().unwrap_err(), msg!("scene-favourite-twice", title = "Jazz", name = "Dinner"));
        // the same letters in the same case win from another case
        h.sp.put_library(favourites::FAVOURITES, vec![titled("JAZZ"), titled("Jazz")]);
        assert_eq!(run().unwrap().as_deref(), Some("Jazz"));
        // a title that is a number is a title
        h.dinner(None, Some("2"));
        h.sp.put_library(favourites::FAVOURITES, vec![titled("2"), titled("Other")]);
        assert_eq!(run().unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn saving_a_favourite_that_is_gone_or_there_twice_stops_and_saves_nothing() {
        let h = House::new();
        let titled = |t: &str| Entry { title: t.into(), ..jazz() };
        let save = |favourite: &str| save_in(&h.sp, &h.open(), &h.store, "Late", &Keep { favourite: Some(favourite.into()), ..Keep::default() }, Voice::Window).map_err(|e| control::window_text(&*e)).unwrap_err();
        h.sp.put_library(favourites::FAVOURITES, vec![titled("Radio 2")]);
        assert_eq!(save("Jazz"), msg!("window-scene-save-favourite-gone"));
        h.sp.put_library(favourites::FAVOURITES, vec![titled("Jazz"), titled("Jazz")]);
        assert_eq!(save("1"), msg!("scene-favourite-twice", title = "Jazz", name = "Late"));
        assert!(h.store.load_scenes().unwrap().is_empty());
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
        let r = h.run();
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
        assert!(r.undoable());
        assert!(h.store.load_scene_undo().unwrap().is_some());
        // the volumes were set before the Living Room joined
        assert_eq!(h.sp.volume_at_join("RINCON_L"), [25]);
    }

    #[test]
    fn a_scene_profile_from_an_older_version_leaves_its_volume_light_and_lock_out_and_the_scene_volume_stays() {
        let h = House::new();
        h.store.save_profile("Old", &vec![(Setting::Volume, Value::Level(90)), (Setting::Light, Value::On(true)), (Setting::Lock, Value::On(true)), (Setting::Sub, Value::Level(3))]).unwrap();
        h.dinner(Some("Old"), None);
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25), "the scene's own volumes");
        assert_eq!(h.living.read().unwrap().sub, 3);
        for room in [&h.sp, &h.living] {
            assert!(!room.writes().contains(&Setting::Light) && !room.writes().contains(&Setting::Lock) && room.values_written(Setting::Volume).iter().all(|v| *v != Value::Level(90)), "{:?}", room.writes());
        }
    }

    fn old_profile(h: &House) {
        h.store.save_profile("Old", &vec![(Setting::Volume, Value::Level(90)), (Setting::Light, Value::On(true)), (Setting::Lock, Value::On(true))]).unwrap();
    }

    #[test]
    fn saving_with_a_profile_that_holds_nothing_used_any_more_is_refused_and_nothing_is_kept() {
        let h = House::new();
        old_profile(&h);
        let keep = Keep { profile: Some("Old".into()), ..Keep::default() };
        let e = save(&h.sp, &h.open(), &h.store, "Dinner", &keep).unwrap_err();
        assert_eq!(code_of(&*e), Code::Failed);
        assert_eq!(e.to_string(), msg!("scene-save-profile-unused", profile = "Old", option = "--profile"));
        let e = save_in(&h.sp, &h.open(), &h.store, "Dinner", &keep, Voice::Window).unwrap_err();
        assert_eq!(control::window_text(&*e), msg!("window-scene-save-profile-unused", profile = "Old"));
        assert!(!control::window_text(&*e).contains("--profile"));
        assert!(h.store.load_scenes().unwrap().is_empty());
        // the room's own sound is untouched by this
        save(&h.sp, &h.open(), &h.store, "Dinner", &Keep { sound: true, ..Keep::default() }).unwrap();
    }

    #[test]
    fn a_scene_with_an_empty_profile_does_the_rest_and_says_once_the_sound_was_not_changed() {
        let h = House::new();
        old_profile(&h);
        h.dinner(Some("Old"), None);
        let said = msg!("scene-profile-unused", profile = "Old");
        let plan = h.plan(false).unwrap();
        assert_eq!(plan.text().matches(&said).count(), 1, "{}", plan.text());
        assert!(!plan.text().contains("is applied to"));
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert!(r.failed.is_empty() && r.not_done.is_empty());
        assert_eq!(r.left, vec![said.clone()]);
        assert_eq!(r.text().matches(&said).count(), 1);
        assert_eq!(r.window_text().matches(&said).count(), 1);
        assert!(!r.done.iter().any(|l| l.contains("sound profile")), "{:?}", r.done);
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25));
        assert_eq!(h.lead_of(&h.l), "RINCON_K");
        assert!(r.undoable());
        assert!(finish(&r).is_ok());
    }

    #[test]
    fn a_profile_that_a_room_has_no_setting_for_names_that_room_and_the_others_get_it() {
        let mut h = House::new();
        h.living = Arc::new(FakeSpeaker::with_player(h.l.clone()).without_height());
        h.living.plays_session("x-rincon-queue:RINCON_L#0");
        h.store.save_profile("Tall", &vec![(Setting::Height, Value::Level(5))]).unwrap();
        h.dinner(Some("Tall"), None);
        let said = msg!("scene-profile-unsupported", profile = "Tall", count = 1_i64, rooms = "Living Room");
        assert_eq!(h.plan(false).unwrap().text().matches(&said).count(), 1);
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert_eq!(r.left, vec![said]);
        assert_eq!(r.done.iter().filter(|l| l.contains("sound profile")).count(), 1, "{:?}", r.done);
        assert!(r.done.iter().any(|l| l.contains("Kitchen") && l.contains("sound profile")));
    }

    #[test]
    fn a_profile_every_room_lacks_names_them_all_and_the_run_changes_no_sound() {
        let mut h = House::new();
        h.sp = Arc::new(FakeSpeaker::with_player(h.k.clone()).without_height());
        h.sp.plays_session("x-rincon-queue:RINCON_K#0");
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        h.living = Arc::new(FakeSpeaker::with_player(h.l.clone()).without_height());
        h.living.plays_session("x-rincon-queue:RINCON_L#0");
        h.store.save_profile("Tall", &vec![(Setting::Height, Value::Level(5))]).unwrap();
        h.dinner(Some("Tall"), None);
        let said = msg!("scene-profile-unsupported", profile = "Tall", count = 2_i64, rooms = "Kitchen and Living Room");
        let text = h.plan(false).unwrap().text();
        assert!(text.contains(&said), "{text}");
        let r = h.run();
        assert!(r.left.contains(&said), "{:?}", r.left);
        assert!(r.ok() && !r.done.iter().any(|l| l.contains("sound profile")));
    }

    #[test]
    fn a_scene_that_changes_nothing_but_has_an_empty_profile_keeps_the_step_and_offers_no_undo() {
        let h = House::new();
        old_profile(&h);
        h.dinner(None, None);
        assert!(h.run().ok());
        let mut all = h.store.load_scenes().unwrap();
        all.push(Scene { name: "Same".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }], profile: Some("Old".into()), favourite: None });
        h.store.save_scenes(&all).unwrap();
        let r = run_named(&h.sp, &h.open(), &h.store, "Same", false, false).unwrap();
        assert!(r.ok() && !r.undoable(), "{}", r.text());
        assert_eq!(r.left, vec![msg!("scene-profile-unused", profile = "Old")]);
        assert!(!r.text().contains("undo") && !r.window_text().contains(&msg!("window-scene-undo-hint")));
        assert_eq!(h.store.load_scene_undo().unwrap().unwrap().name, "Dinner");
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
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
    fn a_run_that_stops_at_the_volumes_says_nothing_about_a_profile_it_never_came_to() {
        let h = House::new();
        old_profile(&h);
        h.dinner(Some("Old"), None);
        h.sp.fail_volume_of("RINCON_L");
        let r = h.run();
        assert!(!r.failed.is_empty(), "{}", r.text());
        assert!(r.left.is_empty(), "{:?}", r.left);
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
        assert!(r.not_done.iter().any(|n| n.contains(" undo")), "{}", r.text());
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
    fn when_the_undo_step_cannot_be_kept_nothing_is_changed() {
        let h = House::new();
        h.dinner(None, None);
        h.store.fail_scene_undo_saves.store(true, Ordering::SeqCst);
        let r = h.run();
        assert!(!r.ok(), "{}", r.text());
        assert!(!r.undoable());
        assert!(r.failed.iter().any(|f| f.contains("Nothing was changed")), "{}", r.text());
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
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

    fn ceilings_of(h: &House, k: Option<i64>, l: Option<i64>) {
        use crate::domain::ceiling::with;
        let list = with(&with(&[], &h.k.uuid, &h.k.room, k), &h.l.uuid, &h.l.room, l);
        h.store.save_ceilings(&list).unwrap();
    }

    #[test]
    fn undo_holds_each_room_under_a_ceiling_set_since_and_says_what_it_did() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        ceilings_of(&h, Some(6), Some(8));
        let said = h.undo().unwrap();
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (6, 8), "{said}");
        assert!(said.contains("volume 6") && said.contains("volume 8") && !said.contains("volume 10") && !said.contains("volume 15"), "the real volume is said: {said}");
        assert!(said.contains("limit"), "{said}");
        assert!(h.store.load_scene_undo().unwrap().is_none(), "a room that is held lower is back: the step goes");
        // a ceiling above the saved volume changes nothing
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        ceilings_of(&h, Some(50), None);
        let said = h.undo().unwrap();
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
        assert!(!said.contains("limit"), "{said}");
    }

    #[test]
    fn undo_writes_nothing_when_the_ceilings_cannot_be_read_and_keeps_the_step() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        assert!(h.run().ok());
        let (writes, levels) = (h.sp.writes().len(), (h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")));
        h.store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(h.undo().is_err());
        assert_eq!((h.sp.writes().len(), (h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L"))), (writes, levels), "nothing was written");
        assert_eq!(h.lead_of(&h.l), "RINCON_K", "the groups are left too");
        assert!(h.store.load_scene_undo().unwrap().is_some(), "the step is kept");
        h.store.fail_ceiling_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        h.undo().unwrap();
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
    }

    #[test]
    fn a_volume_that_undo_held_lower_is_not_taken_for_a_change_by_hand_when_undo_is_tried_again() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        ceilings_of(&h, Some(6), None);
        // the write lands at 6 but answers with an error, so the step keeps the Kitchen
        h.sp.error_after_landing("volume");
        assert!(h.undo().is_err());
        h.sp.answer_again();
        assert_eq!(h.sp.volume_of("RINCON_K"), 6);
        assert!(h.store.load_scene_undo().unwrap().is_some());
        let said = h.undo().unwrap();
        assert!(!said.contains("changed since"), "{said}");
        assert_eq!(h.sp.volume_of("RINCON_K"), 6);
        assert!(h.store.load_scene_undo().unwrap().is_none(), "it is back: the step goes");
    }

    #[test]
    fn undo_of_a_room_that_was_above_its_limit_before_the_scene_leaves_it_at_the_limit() {
        let h = House::new();
        h.sp.set_room_volume(&h.l, 30).unwrap();
        ceilings_of(&h, None, Some(12));
        h.dinner(None, None);
        assert!(h.run().ok());
        assert_eq!(h.sp.volume_of("RINCON_L"), 12);
        let said = h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_L"), 12, "never back above the limit: {said}");
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
        assert!(h.store.load_scene_undo().unwrap().is_none());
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

    // review round 1

    fn playlist(h: &House) {
        let list = Entry { id: "SQ:1".into(), title: "Playlist".into(), uri: "file:///jukebox/1.m3u".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Playlist, ..Default::default() };
        h.sp.put_library(favourites::FAVOURITES, vec![list]);
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
    }

    #[test]
    fn running_a_scene_twice_still_undoes_back_to_before_the_first_run() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        assert!(h.run().ok());
        assert!(h.run().ok());
        h.undo().unwrap();
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
        assert_eq!(h.living.read().unwrap().sub, 4);
        assert_eq!(h.sp.read().unwrap().sub, 4);
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
    }

    #[test]
    fn asking_and_then_running_with_yes_still_undoes_back_to_before_the_first_run() {
        let h = House::new();
        h.dinner(None, Some("Playlist"));
        playlist(&h);
        assert!(h.run().asks.is_some());
        let again = run_named(&h.sp, &h.open(), &h.store, "Dinner", false, true).unwrap();
        assert!(again.ok(), "{}", again.text());
        assert!(again.started.is_some(), "{}", again.text());
        let said = h.undo().unwrap();
        assert!(!said.contains("Nothing needed to change"), "{said}");
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
    }

    /// `--yes` names no number, so it is a yes to the queue as it is when the favourite starts (the window's yes is to a number).
    #[test]
    fn a_yes_typed_with_the_command_replaces_the_queue_whatever_it_holds_by_then() {
        let h = House::new();
        h.dinner(None, Some("Playlist"));
        playlist(&h);
        let sp = Arc::downgrade(&h.sp);
        h.sp.after_step(move |step| {
            if step == "volume" {
                sp.upgrade().unwrap().add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://b".into(), meta: String::new() }).unwrap();
            }
        });
        let r = run_named(&h.sp, &h.open(), &h.store, "Dinner", false, true).unwrap();
        assert!(r.ok() && r.started.is_some(), "{}", r.text());
    }

    #[test]
    fn a_room_changed_by_hand_between_two_runs_is_put_back_to_the_value_of_then() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        h.sp.set_room_volume(&h.l, 40).unwrap();
        assert!(h.run().ok());
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10, "the Kitchen goes back to before the first run");
        assert_eq!(h.sp.volume_of("RINCON_L"), 40, "the Living Room goes back to where it was before the second run");
    }

    #[test]
    fn a_different_scene_writes_its_own_step() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        let mut all = h.store.load_scenes().unwrap();
        all.push(Scene { name: "Late".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(5) }], profile: None, favourite: None });
        h.store.save_scenes(&all).unwrap();
        assert!(run_named(&h.sp, &h.open(), &h.store, "Late", false, false).unwrap().ok());
        assert_eq!(h.store.load_scene_undo().unwrap().unwrap().name, "Late");
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 20, "back to where Dinner left it");
    }

    #[test]
    fn a_run_that_changes_nothing_keeps_the_step_of_before() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        // a scene that asks for what the house already is
        let mut all = h.store.load_scenes().unwrap();
        all.push(Scene { name: "Same".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }], profile: None, favourite: None });
        h.store.save_scenes(&all).unwrap();
        let r = run_named(&h.sp, &h.open(), &h.store, "Same", false, false).unwrap();
        assert!(!r.undoable(), "{}", r.text());
        assert_eq!(h.store.load_scene_undo().unwrap().unwrap().name, "Dinner");
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_lead_that_leads_rooms_outside_the_scene_is_refused_and_they_are_named() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.group_at(&h.k, &[(&h.k, 10), (&h.o, 30)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        for anyway in [false, true] {
            let e = h.plan(anyway).err().unwrap();
            assert!(e.to_string().contains("Office") && e.to_string().contains("ungroup"), "{e}");
        }
    }

    #[test]
    fn a_lead_that_shows_the_tv_keeps_it_unless_the_person_says_so() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        h.sp.plays_session(&h.k.tv_uri());
        let e = h.plan(false).err().unwrap();
        assert!(e.to_string().contains("Kitchen") && e.to_string().contains("--anyway"), "{e}");
        assert!(h.plan(true).is_ok());
        // without a favourite the TV sound is not replaced
        h.dinner(None, None);
        assert!(h.plan(false).is_ok());
    }

    #[test]
    fn a_room_that_never_joined_is_not_said_to_have_moved() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        h.sp.fail_join(true);
        assert!(!h.run().ok());
        let said = h.undo().unwrap();
        assert!(!said.contains("another group") && !said.contains("is back where it was"), "{said}");
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
    }

    #[test]
    fn undo_leaves_a_room_that_somebody_regrouped_since() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        h.sp.group_at(&h.o, &[(&h.o, 30), (&h.l, 25)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        let said = h.undo().unwrap();
        assert_eq!(h.lead_of(&h.l), "RINCON_O", "it stays where somebody put it");
        assert!(said.contains("another group"), "{said}");
    }

    #[test]
    fn a_run_whose_first_change_fails_keeps_the_older_steps_of_its_rooms() {
        let h = House::new();
        h.dinner(None, None);
        h.store.save_undo_marked("RINCON_L", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        h.sp.fail_volume_of("RINCON_K");
        assert!(!h.run().ok());
        assert!(h.store.load_undo("RINCON_L").unwrap().is_some());
        assert!(h.store.load_scene_undo().unwrap().is_none(), "nothing changed, so there is no step");
    }

    #[test]
    fn the_plan_says_when_a_playing_room_gets_louder_at_once_and_a_muted_room_stays_muted() {
        let h = House::new();
        h.dinner(None, None);
        let text = h.plan(false).unwrap().text();
        assert!(text.contains("at once") && text.contains("Living Room"), "{text}");
        // a room that is not playing is not named
        h.living.stop_playing();
        assert!(!h.plan(false).unwrap().text().contains("Living Room already plays"), "{}", h.plan(false).unwrap().text());
        // a muted room stays muted
        h.living.set_room_mute(&h.l, true).unwrap();
        let plan = h.plan(false).unwrap();
        assert!(plan.text().contains("muted"), "{}", plan.text());
        let r = h.run();
        assert!(r.left.iter().any(|l| l.contains("muted")), "{}", r.text());
        assert!(h.living.muted("RINCON_L"));
    }

    #[test]
    fn a_full_list_leaves_no_profile_behind_when_sound_is_saved() {
        let h = House::new();
        let many: Vec<Scene> = (0..scene::MAX_SCENES).map(|i| Scene { name: format!("S{i}"), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(5) }], profile: None, favourite: None }).collect();
        h.store.save_scenes(&many).unwrap();
        let keep = Keep { sound: true, ..Keep::default() };
        assert!(save(&h.sp, &h.open(), &h.store, "Extra", &keep).is_err());
        assert!(!h.store.saved_profiles().iter().any(|p| p == "Extra"));
    }

    // a write that answers with an error can still have landed

    #[test]
    fn a_volume_that_lands_and_answers_with_an_error_can_still_be_undone() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.error_after_landing("volume");
        let r = h.run();
        h.sp.answer_again();
        assert!(!r.ok());
        assert_eq!(h.sp.volume_of("RINCON_K"), 20, "it did land");
        assert!(r.undoable(), "{}", r.text());
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_sound_write_that_lands_and_answers_with_an_error_can_still_be_undone() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        h.living.error_after_landing("write");
        let r = h.run();
        h.living.answer_again();
        assert!(r.failed.iter().any(|f| f.contains("Living Room")), "{}", r.text());
        assert_eq!(h.living.read().unwrap().sub, 3, "it did land");
        h.undo().unwrap();
        assert_eq!(h.living.read().unwrap().sub, 4);
    }

    #[test]
    fn a_join_that_lands_and_answers_with_an_error_can_still_be_undone() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.error_after_landing("join");
        assert!(!h.run().ok());
        h.sp.answer_again();
        assert_eq!(h.lead_of(&h.l), "RINCON_K", "it did land");
        h.undo().unwrap();
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
    }

    #[test]
    fn a_leave_that_lands_and_answers_with_an_error_can_still_be_undone() {
        let h = House::new();
        h.dinner(None, None);
        h.sp.group_at(&h.o, &[(&h.o, 30), (&h.k, 10)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        h.sp.error_after_landing("leave");
        assert!(!h.run().ok());
        h.sp.answer_again();
        assert_eq!(h.lead_of(&h.k), "RINCON_K", "it did leave");
        h.undo().unwrap();
        assert_eq!(h.lead_of(&h.k), "RINCON_O");
    }

    // review round 2

    fn changes_of_rooms(h: &House) -> Vec<String> {
        let mut all = h.sp.changes();
        all.extend(h.living.changes());
        all.extend(h.office.changes());
        all
    }

    #[test]
    fn a_run_that_changed_nothing_does_not_offer_undo() {
        let h = House::new();
        h.dinner(None, Some("Jazz"));
        h.sp.put_library(favourites::FAVOURITES, vec![jazz()]);
        // the volumes are as the scene wants them, and the join fails: nothing changed
        h.sp.set_room_volume(&h.k, 20).unwrap();
        h.sp.set_room_volume(&h.l, 25).unwrap();
        h.sp.fail_join(true);
        // an earlier scene has a step: `undo` would take that one back
        let earlier = Step { name: "Earlier".into(), lead: None, lead_followed: None, started: None, rooms: vec![Before { uuid: "RINCON_O".into(), room: "Office".into(), volume: Some((5, 30)), sound: Vec::new(), wrote: Vec::new(), followed: None }] };
        h.store.save_scene_undo(&earlier).unwrap();
        let r = h.run();
        assert!(!r.ok() && !r.undoable(), "{}", r.text());
        assert!(!r.text().contains(" undo"), "{}", r.text());
        assert!(r.not_done.iter().any(|n| n.contains("Nothing was changed")), "{}", r.text());
        assert_eq!(h.store.load_scene_undo().unwrap().unwrap().name, "Earlier");
    }

    #[test]
    fn a_stop_at_the_first_volume_does_not_offer_undo_but_a_stop_after_a_change_does() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        h.sp.fail_volume_of("RINCON_K");
        let r = h.run();
        assert!(!r.ok() && !r.undoable());
        assert!(!r.text().contains(" undo") && r.text().contains("Nothing was changed"), "{}", r.text());
        h.sp.heal_volume_of("RINCON_K");
        h.sp.fail_volume_of("RINCON_L");
        let r = h.run();
        assert!(r.undoable() && r.text().contains(" undo"), "{}", r.text());
    }

    #[test]
    fn undo_that_fails_keeps_what_failed_and_a_second_undo_tries_only_that() {
        let h = House::new();
        h.dinner(Some("Music"), None);
        assert!(h.run().ok());
        h.sp.fail_volume_of("RINCON_K");
        h.living.fail_writes_of(Setting::Sub);
        h.sp.fail_leave_room(true);
        let e = h.undo().unwrap_err();
        assert_eq!(code_of(&*e), Code::PartlyDone);
        let said = e.to_string();
        for room in ["Kitchen", "Living Room"] {
            assert!(said.contains(room), "{said}");
        }
        assert!(said.matches("sonostune --room").count() >= 3 && said.contains(" undo"), "every failure says what to do: {said}");
        let kept = h.store.load_scene_undo().unwrap().expect("the step stays");
        let k = kept.rooms.iter().find(|b| b.uuid == "RINCON_K").unwrap();
        assert_eq!((k.volume, k.followed.clone()), (Some((10, 20)), None), "the Kitchen volume is kept");
        let l = kept.rooms.iter().find(|b| b.uuid == "RINCON_L").unwrap();
        assert!(l.volume.is_none() && l.followed.is_some() && !l.wrote.is_empty(), "the Living Room keeps its group and sound");
        assert_eq!(h.sp.volume_of("RINCON_L"), 15, "its volume went back");
        // what is back stays alone: somebody sets the Living Room volume again
        h.sp.set_room_volume(&h.l, 33).unwrap();
        h.sp.heal_volume_of("RINCON_K");
        h.sp.fail_leave_room(false);
        h.living.clear_write_failures();
        let said = h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
        assert_eq!(h.sp.volume_of("RINCON_L"), 33, "not touched again");
        assert_eq!(h.lead_of(&h.l), "RINCON_L");
        assert_eq!(h.living.read().unwrap().sub, 4);
        assert!(!said.contains("is back at volume 15"), "{said}");
        assert!(h.store.load_scene_undo().unwrap().is_none(), "all back: the step goes");
    }

    #[test]
    fn a_busy_room_refuses_a_run_and_an_undo_before_anything_changes() {
        let h = House::new();
        h.dinner(None, None);
        let busy = h.store.lock_raw("RINCON_L").unwrap().got().unwrap();
        let e = run_named(&h.sp, &h.open(), &h.store, "Dinner", false, false).err().unwrap();
        assert!(e.to_string().contains("Living Room") && e.to_string().contains("busy"), "{e}");
        assert!(changes_of_rooms(&h).is_empty(), "nothing changed");
        assert!(h.store.lock_raw("RINCON_K").unwrap().got().is_some(), "the room that was taken first is let go again");
        drop(busy);
        assert!(h.run().ok());
        let busy = h.store.lock_raw("RINCON_K").unwrap().got().unwrap();
        let e = h.undo().unwrap_err();
        assert!(e.to_string().contains("Kitchen") && e.to_string().contains("busy"), "{e}");
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25));
        assert!(h.store.load_scene_undo().unwrap().is_some());
        drop(busy);
        h.undo().unwrap();
    }

    #[test]
    fn rooms_are_held_in_one_order_and_the_grouping_lock_is_taken() {
        let h = House::new();
        h.dinner(None, None);
        let moving = h.store.lock_raw("grouping").unwrap().got().unwrap();
        let e = run_named(&h.sp, &h.open(), &h.store, "Dinner", false, false).err().unwrap();
        assert!(e.to_string().contains("moving rooms"), "{e}");
        assert!(changes_of_rooms(&h).is_empty());
        assert!(h.store.lock_raw("RINCON_K").unwrap().got().is_some() && h.store.lock_raw("RINCON_L").unwrap().got().is_some(), "the rooms are let go again");
        drop(moving);
        // the locks are let go when the run is over
        assert!(h.run().ok());
        assert!(h.store.lock_raw("grouping").unwrap().got().is_some() && h.store.lock_raw("RINCON_K").unwrap().got().is_some());
    }

    #[test]
    fn a_scene_saved_again_with_fewer_rooms_still_undoes_what_the_dropped_room_got() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        // the Living Room leaves the group by hand, and the scene is saved again without it
        h.sp.leave_room(&h.l).unwrap();
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        h.store.save_scenes(&[Scene { name: "Dinner".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(22) }, SceneRoom { uuid: "RINCON_O".into(), room: "Office".into(), volume: Some(30) }], profile: None, favourite: None }]).unwrap();
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        let step = h.store.load_scene_undo().unwrap().unwrap();
        assert!(step.rooms.iter().any(|b| b.uuid == "RINCON_L"), "the dropped room stays in the step");
        h.undo().unwrap();
        assert_eq!(h.sp.volume_of("RINCON_L"), 15, "the dropped room goes back");
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_group_that_cannot_be_kept_after_a_new_lead_is_said() {
        let h = House::new();
        h.dinner(None, None);
        assert!(h.run().ok());
        // saved again with the Living Room alone: it leads now, so the earlier group of the Living Room can't be kept
        h.store.save_scenes(&[Scene { name: "Dinner".into(), rooms: vec![SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: Some(12) }], profile: None, favourite: None }]).unwrap();
        let r = h.run();
        assert!(r.left.iter().any(|l| l.contains("Living Room") && l.contains("can't put")), "{}", r.text());
    }

    #[test]
    fn a_room_that_keeps_its_volume_above_its_limit_is_left_alone_and_a_set_volume_never_goes_up_to_it() {
        let h = House::new();
        // the Living Room keeps its volume in the scene, and is above its limit
        h.store.save_scenes(&[Scene { name: "Dinner".into(), rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: None }], profile: None, favourite: None }]).unwrap();
        h.store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: "RINCON_L".into(), room: "Living Room".into(), level: 10 }]).unwrap();
        let r = h.run();
        assert!(r.ok(), "{}", r.text());
        assert_eq!(h.sp.volume_of("RINCON_L"), 15, "neither made louder nor lowered");
        assert!(!changes_of_rooms(&h).iter().any(|c| c.contains("RINCON_L") && c.to_lowercase().contains("volume")), "{:?}", changes_of_rooms(&h));
        // a volume the scene sets is held at the limit, which is below where the room is now
        h.dinner(None, None);
        h.store.save_ceilings(&[crate::domain::ceiling::Ceiling { uuid: "RINCON_L".into(), room: "Living Room".into(), level: 10 }]).unwrap();
        h.sp.set_room_volume(&h.l, 30).unwrap();
        assert!(h.run().ok());
        assert_eq!(h.sp.volume_of("RINCON_L"), 10);
    }

    // review round 4: the command that is offered works for the room it names

    /// The command a text tells a person to type: the words after "type" up to the full stop that ends the sentence.
    fn typed(text: &str) -> String {
        let at = text.to_lowercase().find("type ").unwrap_or_else(|| panic!("no command in: {text}"));
        text[at + 5..].split(". ").next().unwrap().trim_end_matches('.').to_string()
    }

    /// Run the command a text names against the house, the way `main` does: the room it names, resolved by name, then `undo`.
    fn do_typed(h: &House, command: &str) -> R<String> {
        let room = crate::ui::cli::room_of_undo_command(command).unwrap_or_else(|| panic!("not an undo command: {command}")).expect("it names a room");
        let sp = match room.as_str() {
            "Kitchen" => h.sp.clone(),
            "Living Room" => h.living.clone(),
            "Office" => h.office.clone(),
            other => panic!("no such room {other}"),
        };
        undo_or_own(&sp, &h.open(), &h.store)
    }

    /// The speakers of the fake house don't share state: after a run from the Office, the other two see what it did.
    fn mirror(h: &House) {
        for sp in [&h.sp, &h.living] {
            for p in [&h.k, &h.l, &h.o] {
                sp.set_room_volume(p, h.office.volume_of(&p.uuid)).unwrap();
            }
        }
    }

    fn lay_out(h: &House) {
        for sp in [&h.living, &h.office] {
            sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        }
        for p in [&h.k, &h.l, &h.o] {
            h.office.set_room_volume(p, h.sp.volume_of(&p.uuid)).unwrap();
        }
    }

    #[test]
    fn the_command_a_run_from_a_room_outside_the_scene_offers_undoes_it() {
        let h = House::new();
        lay_out(&h);
        h.dinner(None, None);
        // the person's usual room is the Office, which the scene does not touch
        let r = run_named(&h.office, &h.open(), &h.store, "Dinner", false, false).unwrap();
        assert!(r.ok() && r.undoable(), "{}", r.text());
        mirror(&h);
        let command = typed(&r.text());
        assert!(command.contains("--room") && command.ends_with(" undo"), "{command}");
        // the bare command the old text offered finds nothing from the Office
        assert_eq!(code_of(&*undo_or_own(&h.office, &h.open(), &h.store).unwrap_err()), Code::NothingToUndo);
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25));
        do_typed(&h, &command).unwrap();
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (10, 15));
    }

    #[test]
    fn a_stopped_run_names_a_room_that_works_too() {
        let h = House::new();
        lay_out(&h);
        h.dinner(Some("Music"), None);
        h.office.fail_volume_of("RINCON_L");
        let r = run_named(&h.office, &h.open(), &h.store, "Dinner", false, false).unwrap();
        let why = r.not_done.iter().find(|n| n.contains("--room")).unwrap_or_else(|| panic!("{}", r.text()));
        mirror(&h);
        do_typed(&h, &typed(why)).unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_bare_undo_in_a_room_with_nothing_of_its_own_says_the_scene_can_be_undone_and_does_not_undo_it() {
        let h = House::new();
        lay_out(&h);
        h.dinner(None, None);
        assert!(run_named(&h.office, &h.open(), &h.store, "Dinner", false, false).unwrap().ok());
        mirror(&h);
        let e = undo_or_own(&h.office, &h.open(), &h.store).unwrap_err();
        assert_eq!(code_of(&*e), Code::NothingToUndo);
        let said = e.to_string();
        assert!(said.contains("Dinner") && said.contains("Office"), "{said}");
        assert_eq!((h.sp.volume_of("RINCON_K"), h.sp.volume_of("RINCON_L")), (20, 25), "nothing was undone");
        assert!(h.store.load_scene_undo().unwrap().is_some());
        do_typed(&h, &typed(&said)).unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
        // with no scene step, it is the plain answer
        let plain = undo_or_own(&h.office, &h.open(), &h.store).unwrap_err().to_string();
        assert!(!plain.contains("Dinner") && !plain.contains("--room"), "{plain}");
    }

    #[test]
    fn a_room_with_a_newer_step_of_its_own_or_one_that_is_gone_is_not_the_room_to_name() {
        let h = House::new();
        lay_out(&h);
        h.dinner(None, None);
        assert!(run_named(&h.office, &h.open(), &h.store, "Dinner", false, false).unwrap().ok());
        mirror(&h);
        assert_eq!(undo_room(&h.office, &h.store).as_deref(), Some("Kitchen"));
        // the Kitchen was changed after the scene: its own step comes first, so `undo` there is not the scene
        h.store.save_undo_marked("RINCON_K", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        assert_eq!(undo_room(&h.office, &h.store).as_deref(), Some("Living Room"));
        let said = undo_or_own(&h.office, &h.open(), &h.store).unwrap_err().to_string();
        assert!(said.contains("Living Room") && !said.contains(&crate::app::regroup::shell_word("Kitchen")), "{said}");
        do_typed(&h, &typed(&said)).unwrap();
        assert_eq!(h.living.volume_of("RINCON_L"), 15);
        // the Living Room is gone and the Kitchen has a step of its own: no room is left
        h.dinner(None, None);
        assert!(run_named(&h.office, &h.open(), &h.store, "Dinner", false, false).unwrap().ok());
        h.store.save_undo_marked("RINCON_K", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        h.office.set_layout_rooms(vec![h.k.clone(), h.o.clone()]);
        assert_eq!(undo_room(&h.office, &h.store), None);
        let plain = undo_or_own(&h.office, &h.open(), &h.store).unwrap_err().to_string();
        assert!(!plain.contains("Dinner"), "no way to undo is offered: {plain}");
    }

    #[test]
    fn a_run_whose_rooms_all_have_newer_steps_offers_no_undo() {
        let h = House::new();
        h.dinner(None, None);
        // the room we talk to has a step of its own saved while the run was going: the run clears it, then the other room is named
        let r = h.run();
        assert_eq!(typed(&r.text()), format!("sonostune --room {} undo", crate::app::regroup::shell_word("Kitchen")));
        assert_eq!(undo_room(&h.sp, &h.store).as_deref(), Some("Kitchen"));
        h.store.save_undo_marked("RINCON_K", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        h.store.save_undo_marked("RINCON_L", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        assert_eq!(undo_room(&h.sp, &h.store), None);
    }

    #[test]
    fn a_second_save_that_fails_says_that_undo_may_say_more_than_was_done() {
        let h = House::new();
        h.dinner(None, None);
        h.store.fail_scene_undo_saves_from.store(2, Ordering::SeqCst);
        let r = h.run();
        assert!(r.ok(), "the run itself was done: {}", r.text());
        assert!(r.left.iter().any(|l| l.contains("Undo may list changes that never happened")), "{}", r.text());
        assert_eq!(h.sp.volume_of("RINCON_K"), 20);
        // the step from before the run is there, so undo still works
        assert!(r.undoable());
        do_typed(&h, &typed(&r.text())).unwrap();
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }

    #[test]
    fn a_busy_undo_lock_says_another_copy_is_busy_not_that_the_folder_is_wrong() {
        let h = House::new();
        h.dinner(None, None);
        let _held = match h.store.lock_raw(UNDO).unwrap() {
            LockOutcome::Got(lock) => lock,
            _ => panic!("the lock should be free"),
        };
        let r = h.run();
        assert!(!r.ok());
        let said = r.failed.join(" ");
        assert!(said.contains("Another copy of sonostune is busy") && !said.contains("settings folder"), "{said}");
        assert!(said.contains("Nothing was changed"), "{said}");
        assert_eq!(h.sp.volume_of("RINCON_K"), 10);
    }
}
