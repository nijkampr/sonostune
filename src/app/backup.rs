//! Back up the whole system and put it back (#122).
//!
//! A backup reads every room, the profiles, the alarms, the pins, the automatic rules and the scenes into one text
//! (domain/backup.rs). Putting it back is two steps: `plan` reads and changes nothing, and says room by room what
//! would change; `apply` writes it, only after the person agreed. Settings are written room by room, then alarms, then
//! the local files, then groups. The first failure stops everything: what was written is put back, newest first,
//! except groups (put back last, and joining a group can start sound) and a profile that was new (there is no way
//! to delete one). The report names what was written, what was put back, what stayed and what was not tried.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use super::alarms::Row;
use super::ports::{locked_change, AlarmClock, BackupFiles, LockOutcome, Speaker, Store};
use crate::domain::alarm::{Alarm, Recurrence, CHIME};
use crate::domain::auto::AutoFile;
use crate::domain::backup::{self, AlarmEntry, Backup, Grouping, Has, RoomEntry, RulesEntry};
use crate::domain::note::Job;
use crate::domain::scene::{self, Scene, SceneRoom};
use crate::domain::now::clean_text;
use crate::domain::{Setting, Sound, Value};
use crate::i18n::{list_comma, msg};
use crate::R;

/// The file a backup goes to when no name is given.
pub const DEFAULT_FILE: &str = "sonostune-backup.txt";

/// A backup that was made, and what could not be read for it.
#[derive(Debug)]
pub struct Taken {
    pub backup: Backup,
    /// A sentence for each part that could not be read and so is not in the backup.
    pub problems: Vec<String>,
}

/// Read everything there is to back up. A room or a part that can't be read is left out and named in `problems`; only
/// when no room can be read at all is it an error. `at` is the time now, in seconds since 1970.
pub fn take(rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store, at: u64) -> R<Taken> {
    let mut problems = Vec::new();
    let mut b = Backup { created: at, ..Backup::default() };
    let mut groups_ok = true;
    for sp in rooms {
        let p = sp.player();
        // a room with no name we can show is still a room: its id stands for it
        let name = Some(clean_text(&p.room)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean_text(&p.uuid));
        let st = match sp.read() {
            Ok(st) => st,
            Err(_) => {
                problems.push(msg!("backup-room-unread", room = name));
                continue;
            }
        };
        let group = match rooms.first().map(|a| a.coordinator_of(&p.uuid)) {
            Some(Ok(lead)) if lead != p.uuid => Grouping::Follows(lead),
            Some(Ok(_)) => Grouping::Alone,
            _ => {
                groups_ok = false;
                Grouping::Unknown
            }
        };
        let mut settings: Sound = st.sound().into_iter().filter(|(s, _)| *s != Setting::TvVolume).collect();
        // An automatic rule in force has put its own values in the room. The backup keeps the sound from before the rule,
        // which sonostune holds in its note to put back, for each setting still at the value the rule left. A measurement
        // changes things too: that is said, because its values can't be told apart.
        if let Ok(Some(note)) = store.load_note(&p.uuid) {
            match note.job {
                Job::Auto { before, wrote, .. } => {
                    for (s, original) in before {
                        if let Some(slot) = settings.iter_mut().find(|(k, v)| *k == s && wrote.iter().any(|(w, left)| *w == s && left == v)) {
                            slot.1 = original;
                        }
                    }
                }
                Job::Measure(_) => problems.push(msg!("backup-room-measuring", room = name.as_str())),
                // a fade moves the volume on purpose, so what it reads now is temporary too
                Job::Fade(_) => problems.push(msg!("backup-room-fading", room = name.as_str())),
                // an announcement has raised the volume and may have changed the source for a moment
                Job::Announce(_) => problems.push(msg!("backup-room-announcing", room = name.as_str())),
            }
        }
        // read only: a failed read leaves it out, as the groups are. Not an empty room: its layout could not be read now, so
        // the backup does not hold it, and that is said now
        let layout = match sp.channels().ok().and_then(|c| c.seats_for(&p.uuid)) {
            Some(seats) => seats,
            None => {
                problems.push(msg!("backup-layout-unread", room = name.as_str()));
                Vec::new()
            }
        };
        b.rooms.push(RoomEntry {
            id: p.uuid.clone(),
            name,
            model: clean_text(&st.model),
            has: Has { sub: st.caps.sub, surrounds: st.caps.surrounds, height: st.caps.height, tv: st.caps.tv, amp: st.crossover.is_some() },
            settings,
            group,
            layout,
        });
    }
    if b.rooms.is_empty() {
        return Err(msg!("backup-no-rooms").into());
    }
    if !groups_ok {
        problems.push(msg!("backup-groups-unread"));
    }
    let mut names = store.saved_profiles();
    names.sort();
    for name in names {
        // a name the file could not hold and read back (a profile file written by hand) is left out and said
        if crate::domain::profile::check_name(&name).is_err() {
            problems.push(msg!("backup-profile-unread", name = clean_text(&name)));
            continue;
        }
        match store.load_profile(&name) {
            Ok(Some(sound)) => b.profiles.push((name, sound.into_iter().filter(|(s, _)| *s != Setting::TvVolume).collect())),
            _ => problems.push(msg!("backup-profile-unread", name = name)),
        }
    }
    // the own version of a built-in profile: one that can't be read is left out and said, never kept as the original
    for key in store.changed_built_ins() {
        match store.load_profile(&key) {
            Ok(Some(sound)) => b.built_ins.push((key, sound.into_iter().filter(|(s, _)| *s != Setting::TvVolume).collect())),
            _ => problems.push(msg!("backup-profile-unread", name = key)),
        }
    }
    match clock.alarms() {
        Ok(list) => {
            let mut odd = list.unreadable;
            for a in list.alarms {
                // a schedule we don't know can't be put back as it was
                if matches!(Recurrence::from_speaker(&a.recurrence), Recurrence::Other(_)) {
                    odd += 1;
                    continue;
                }
                let chime = a.program_uri == CHIME;
                // the music of an alarm is only kept as words: its description can hold account data
                let plays = if chime { String::new() } else { clean_text(&a.plays()) };
                let entry = AlarmEntry {
                    room: a.room_uuid.clone(),
                    start: a.start.clone(),
                    duration: a.duration.clone(),
                    recurrence: a.recurrence.clone(),
                    enabled: a.enabled,
                    play_mode: a.play_mode.clone(),
                    volume: a.volume.clone(),
                    include_linked: a.include_linked.clone(),
                    chime,
                    plays,
                };
                // an alarm that the file could not hold and read back is not written
                if backup::alarm_ok(&entry) {
                    b.alarms.push(entry);
                } else {
                    odd += 1;
                }
            }
            if odd > 0 {
                problems.push(msg!("backup-alarms-odd", count = (odd as i64)));
            }
        }
        Err(_) => problems.push(msg!("backup-alarms-unread")),
    }
    match store.load_pins() {
        Ok(pins) => b.pins = Some(pins),
        Err(_) => problems.push(msg!("backup-pins-unread")),
    }
    match store.load_auto() {
        Ok(file) => {
            let rules = RulesEntry::of(&file);
            // a rule is never cut to fit: one that is too long to keep whole is left out with the rest, and so are more rules than a
            // backup file reads back
            if rules.lines.len() > backup::MAX_RULES {
                problems.push(msg!("backup-rules-too-many", max = (backup::MAX_RULES as i64)));
            } else if rules.lines.iter().all(|l| backup::rule_fits(l)) {
                b.rules = Some(rules);
            } else {
                problems.push(msg!("backup-rules-unread"));
            }
        }
        Err(_) => problems.push(msg!("backup-rules-unread")),
    }
    // scenes that can't be read are left out and said, never kept as "no scenes". One that can't be kept whole is left out and said by name.
    match store.load_scenes() {
        Ok(list) => {
            let mut kept = Vec::new();
            for s in list {
                if backup::scene_fits(&s) {
                    kept.push(backup::scene_kept(&s));
                } else {
                    problems.push(msg!("backup-scene-unread", name = clean_text(&s.name)));
                }
            }
            b.scenes = Some(kept);
        }
        Err(e) => problems.push(msg!("backup-scenes-unread", why = e.to_string())),
    }
    Ok(Taken { backup: b, problems })
}

/// Is this the file a backup goes to when no name is given?
pub fn is_default(path: &Path) -> bool {
    path == Path::new(DEFAULT_FILE)
}

/// Write a backup to a new file. A file that is already there is never replaced.
pub fn save(files: &dyn BackupFiles, path: &Path, b: &Backup) -> R<()> {
    let text = backup::encode(b);
    // a file that could not be read back is never written
    backup::decode(&text)?;
    files.write_new(path, &text)
}

/// Read a backup file. Nothing is changed.
pub fn load(files: &dyn BackupFiles, path: &Path) -> R<Backup> {
    Ok(backup::decode(&files.read(path)?)?)
}

/// Why a room of the backup is not put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skip {
    /// Nothing with that id is on the network now.
    Gone,
    /// A room with the same name is there, but it is another speaker.
    Replaced,
    /// The speaker with that id is another model now.
    OtherModel { was: String, now: String },
    /// It is there but could not be read.
    Unreadable,
}

/// One thing to write. The plan is a list of these, in the order they are written.
#[derive(Clone, Debug)]
enum Step {
    Set { room: usize, name: String, setting: Setting, from: Value, to: Value },
    Alarm { name: String, alarm: Alarm, plays: String },
    Profile { name: String, sound: Sound, old: Option<Sound> },
    Pins { to: Vec<String>, old: Vec<String> },
    Rules { to: AutoFile, old: AutoFile },
    /// The scenes of the backup go into the list: new names are added, the same name is replaced, the others stay. Worked out again under
    /// the list's lock when it is written; `here` is the list the preview was made from, and `merge` is what the preview says. `names` are
    /// the rooms that are here, (unit id, name): the preview names a room of a scene by what is here, because that room is the one that changes.
    Scenes { from: Vec<Scene>, here: Vec<Scene>, merge: SceneMerge, names: Vec<(String, String)> },
    Join { room: usize, name: String, lead_room: usize, lead_name: String },
    Leave { room: usize, name: String },
}

impl Step {
    /// The step in a few words, for the preview and for the report of a stop.
    fn words(&self) -> String {
        match self {
            // two offs that keep another level: the words would say "from off to off"
            Step::Set { name, setting, from, to, .. } if from.level_differs(*to) => msg!("backup-line-speech-level", room = name.as_str(), name = setting.name()),
            Step::Set { name, setting, from, to, .. } => msg!("backup-line-set", room = name.as_str(), name = setting.name(), from = setting.shown(*from), to = setting.shown(*to)),
            Step::Alarm { name, alarm, plays } => {
                let summary = Row { alarm: alarm.clone(), room: Some(name.clone()), with: Vec::new(), soft: None }.summary();
                if plays.is_empty() {
                    msg!("backup-line-alarm", summary = summary)
                } else {
                    msg!("backup-line-alarm-chime", summary = summary, plays = plays.as_str())
                }
            }
            Step::Profile { name, old, .. } if crate::domain::profile::built_in_key(name).is_some() => {
                if old.is_some() {
                    msg!("backup-line-own-replace", name = name.as_str())
                } else {
                    msg!("backup-line-own-add", name = name.as_str())
                }
            }
            Step::Profile { name, old, .. } => {
                if old.is_some() {
                    msg!("backup-line-profile-replace", name = name.as_str())
                } else {
                    msg!("backup-line-profile-add", name = name.as_str())
                }
            }
            Step::Pins { to, .. } => msg!("backup-line-pins", rooms = if to.is_empty() { msg!("backup-none") } else { list_comma(to) }),
            Step::Rules { to, old } => msg!("backup-line-rules", count = (to.rules.len() as i64), old = (old.rules.len() as i64)),
            Step::Scenes { merge, .. } => msg!("backup-line-scenes", added = (merge.added.len() as i64), changed = (merge.changed.len() as i64)),
            Step::Join { name, lead_name, .. } => msg!("backup-line-join", room = name.as_str(), lead = lead_name.as_str()),
            Step::Leave { name, .. } => msg!("backup-line-leave", room = name.as_str()),
        }
    }
}

impl Step {
    /// What the step puts in, for the lines under it in the preview: the values of a profile and the lines of the rules.
    fn detail(&self) -> Vec<String> {
        match self {
            Step::Profile { sound, old, .. } => {
                // a profile made before 0.6.0 may hold a volume, the status light or the touch lock: applying it ignores them, so the
                // preview does not list them as if they change
                let used = |sound: &Sound| sound.iter().filter(|(s, _)| crate::domain::share::is_shared(*s)).map(|(s, v)| s.describe(*v)).collect::<Vec<_>>();
                let mut lines = Vec::new();
                if let Some(old) = old {
                    let now = used(old);
                    lines.push(if now.is_empty() { msg!("backup-detail-sets-now-unused") } else { msg!("backup-detail-sets-now", sets = list_comma(&now)) });
                }
                let from = used(sound);
                lines.push(if from.is_empty() { msg!("backup-detail-sets-unused") } else { msg!("backup-detail-sets", sets = list_comma(&from)) });
                lines
            }
            Step::Rules { to, old } => {
                let lines = |f: &AutoFile| f.rules.iter().map(|r| r.to_line()).chain(f.unread.iter().cloned()).collect::<Vec<_>>();
                let mut all = Vec::new();
                if !old.rules.is_empty() || !old.unread.is_empty() {
                    all.push(msg!("backup-detail-rules-now"));
                    all.extend(lines(old));
                    all.push(msg!("backup-detail-rules-from"));
                }
                all.extend(lines(to));
                all
            }
            Step::Scenes { merge, names, .. } => {
                let mut lines = Vec::new();
                // what each scene does, in the words of the scenes list: the file can come from somebody else, so nothing is left to the names
                for s in &merge.added {
                    lines.push(msg!("backup-detail-scene-added", scene = super::scene::describe(&shown(s, names))));
                }
                for (now, from) in &merge.changed {
                    lines.push(msg!("backup-detail-scene-now", scene = super::scene::describe(&shown(now, names))));
                    lines.push(msg!("backup-detail-scene-changed", scene = super::scene::describe(&shown(from, names))));
                }
                if !merge.stay.is_empty() {
                    lines.push(msg!("backup-detail-scenes-stay", names = list_comma(&merge.stay)));
                }
                lines
            }
            _ => Vec::new(),
        }
    }
}

/// What putting a backup back would change. Making one reads and changes nothing.
#[derive(Debug, Default)]
pub struct Plan {
    steps: Vec<Step>,
    /// Rooms of the backup that are not put back, and why.
    pub skipped: Vec<(String, Skip)>,
    /// Per room, the settings the room doesn't have.
    left_out: Vec<(String, Vec<String>)>,
    /// Alarms that are already there.
    alarms_present: usize,
    /// Alarms not put back, because their room is not.
    alarms_unplaced: Vec<String>,
    /// Things that could not be checked.
    warnings: Vec<String>,
    /// Per room, that its speakers do not do the same jobs as in the backup. Only said: a restore never changes this.
    layout_notes: Vec<String>,
    /// How many rooms the backup has.
    rooms_in_backup: usize,
    /// Why nothing may be written: automatic profiles hold a value in a room of the plan.
    refused: Option<String>,
    /// The indexes (in the rooms the plan was made with) of the rooms of the plan, checked again before writing.
    rooms_here: Vec<usize>,
    /// The backup had automatic profiles on and they are off now: the restore leaves the switch as it is.
    rules_were_on: bool,
}

impl Plan {
    /// Is there nothing to write? Rooms that are skipped don't count: they say so, and nothing is asked.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Is every room of the backup skipped? Then this is most likely the wrong house or the speakers are off, and
    /// nothing is written, not even the profiles, pinned rooms and rules.
    pub fn nothing_restorable(&self) -> bool {
        self.rooms_in_backup > 0 && self.skipped.len() == self.rooms_in_backup
    }

    /// Is there something to write, and may it be written?
    pub fn can_apply(&self) -> bool {
        !self.steps.is_empty() && !self.nothing_restorable() && self.refused.is_none()
    }

    /// The reason nothing may be written, when a room of the plan has a note of an automatic rule. A rule that
    /// writes at the same time would be undone by the restore, or undo it.
    pub fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// How many things would be written.
    pub fn count(&self) -> usize {
        self.steps.len()
    }

    /// The preview, one line per change, room by room, and then what is left out and why.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        lines.extend(self.refused.clone());
        if self.rules_were_on && self.steps.iter().any(|s| matches!(s, Step::Rules { .. })) {
            lines.push(msg!("backup-rules-were-on"));
        }
        for step in &self.steps {
            lines.push(format!("  {}", step.words()));
            lines.extend(step.detail().into_iter().map(|d| format!("      {d}")));
        }
        if self.steps.iter().any(|s| matches!(s, Step::Join { .. })) {
            lines.push(msg!("backup-join-may-skip"));
        }
        for (room, left) in &self.left_out {
            lines.push(msg!("backup-left-out", room = room.as_str(), settings = list_comma(left)));
        }
        lines.extend(self.layout_notes.iter().cloned());
        for (room, why) in &self.skipped {
            let room = room.as_str();
            lines.push(match why {
                Skip::Gone => msg!("backup-skip-gone", room = room),
                Skip::Replaced => msg!("backup-skip-replaced", room = room),
                Skip::OtherModel { was, now } => msg!("backup-skip-model", room = room, was = was.as_str(), now = now.as_str()),
                Skip::Unreadable => msg!("backup-skip-unreadable", room = room),
            });
        }
        if self.alarms_present > 0 {
            lines.push(msg!("backup-alarms-present", count = (self.alarms_present as i64)));
        }
        for a in &self.alarms_unplaced {
            lines.push(a.clone());
        }
        lines.extend(self.warnings.iter().cloned());
        if self.nothing_restorable() {
            lines.push(msg!("backup-nothing-restorable", command = "sonostune rooms"));
        } else if self.steps.is_empty() && self.skipped.is_empty() && self.alarms_unplaced.is_empty() && self.warnings.is_empty() && self.left_out.is_empty() && self.layout_notes.is_empty() {
            lines.push(msg!("backup-nothing-to-change"));
        } else if self.steps.is_empty() {
            lines.push(msg!("backup-nothing-else-to-change"));
        }
        lines.push(msg!("backup-no-tuning"));
        lines.join("\n")
    }
}

/// Read what is there now and say what putting `b` back would change. Nothing is written, anywhere.
/// Rooms are matched by their unit id, which a factory reset keeps, never by name.
pub fn plan(b: &Backup, rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store) -> Plan {
    let mut plan = Plan { rooms_in_backup: b.rooms.len(), ..Plan::default() };
    // the rooms of the backup that are here and can be put back: (index in rooms, entry)
    let mut here: Vec<(usize, &RoomEntry)> = Vec::new();
    let mut sets = Vec::new();
    for entry in &b.rooms {
        let name = clean_text(&entry.name);
        let Some(index) = rooms.iter().position(|sp| sp.player().uuid == entry.id) else {
            let same_name = rooms.iter().any(|sp| clean_text(&sp.player().room).eq_ignore_ascii_case(&name));
            plan.skipped.push((name, if same_name { Skip::Replaced } else { Skip::Gone }));
            continue;
        };
        let Ok(st) = rooms[index].read() else {
            plan.skipped.push((name, Skip::Unreadable));
            continue;
        };
        let now = clean_text(&st.model);
        if !now.is_empty() && !entry.model.is_empty() && !now.eq_ignore_ascii_case(&entry.model) {
            plan.skipped.push((name, Skip::OtherModel { was: entry.model.clone(), now }));
            continue;
        }
        let mut left = Vec::new();
        for s in Setting::ALL {
            let Some((_, to)) = entry.settings.iter().find(|(have, _)| *have == s) else { continue };
            if !st.supports(s) {
                left.push(s.name());
                continue;
            }
            // a volume is never put above the room's ceiling, so the preview says the volume that will be written (a
            // ceiling that can't be read is left for the write, which stops there)
            let to = match (s, *to) {
                (Setting::Volume, Value::Level(v)) => Value::Level(crate::domain::ceiling::capped(v, super::ceiling::standing(store, &entry.id).ok().flatten())),
                (_, to) => to,
            };
            match st.value(s) {
                Some(from) if from != to || matches!((from, to), (Value::Speech(a), Value::Speech(b)) if a.keeps_other_level(b)) => sets.push(Step::Set { room: index, name: name.clone(), setting: s, from, to }),
                _ => {}
            }
        }
        // which speaker does which job is only compared: nothing here ever writes it, and a difference does not stop a restore
        if !entry.layout.is_empty() {
            // no map is the main unit alone; a map that cannot be read, or a read that fails, says nothing
            if let Some(now) = rooms[index].channels().ok().and_then(|c| c.seats_for(&entry.id)) {
                let differences = crate::domain::channels::compare_in_room(&entry.id, &now, &entry.layout);
                plan.layout_notes.extend(crate::domain::channels::restore_note(&name, &differences));
            }
        }
        if !left.is_empty() {
            plan.left_out.push((name, left));
        }
        here.push((index, entry));
    }
    plan.steps.extend(sets);
    plan_alarms(&mut plan, b, rooms, &here, clock);
    plan_local(&mut plan, b, store, &rooms.iter().map(|sp| (sp.player().uuid.clone(), clean_text(&sp.player().room))).collect::<Vec<_>>());
    plan_groups(&mut plan, rooms, &here);
    // Automatic profiles that hold a value in a room are not in step with a restore: it would write over the rule's
    // value, and the rule's put-back would then write over the restore. The CLI can't see another process's loop, but it can
    // see the note the loop keeps while it holds a value.
    plan.rooms_here = here.iter().map(|(i, _)| *i).collect();
    plan.refused = rule_note_in(&plan.rooms_here, rooms, store);
    plan
}

/// The refusal when a note is pending in one of these rooms, else nothing. A note means something changed the
/// speaker and has not put it back (a rule, a measurement, a fade, an announcement): a restore would write over it, and
/// the put-back would then write over the restore. A note that can't be read counts as pending.
fn rule_note_in(here: &[usize], rooms: &[&dyn Speaker], store: &dyn Store) -> Option<String> {
    here.iter().find_map(|&i| {
        let sp = rooms.get(i)?;
        let name = Some(clean_text(&sp.player().room)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean_text(&sp.player().uuid));
        match store.load_note(&sp.player().uuid) {
            Ok(None) => None,
            Ok(Some(note)) if matches!(note.job, Job::Auto { .. }) => Some(msg!("backup-rules-running", room = name)),
            _ => {
                let command = format!("sonostune recover {}", super::regroup::option("--room", &name));
                Some(msg!("backup-note-pending", room = name, command = command))
            }
        }
    })
}

/// Hold the lock of every room the plan writes to, in one order so two restores can't wait on each other. A room that
/// something else holds (a measurement, a fade, a loop) refuses the restore before anything is written.
fn lock_rooms(plan: &Plan, rooms: &[&dyn Speaker], store: &dyn Store) -> Result<Vec<Box<dyn Send>>, String> {
    let mut each: Vec<(String, String)> = plan.rooms_here.iter().filter_map(|&i| rooms.get(i)).map(|sp| (sp.player().uuid.clone(), clean_text(&sp.player().room))).collect();
    each.sort();
    each.dedup();
    let mut held = Vec::new();
    for (uuid, room) in each {
        let name = Some(room).filter(|n| !n.is_empty()).unwrap_or_else(|| clean_text(&uuid));
        match super::service::lock_for_job(store, &uuid) {
            Ok(LockOutcome::Got(lock)) => held.push(lock),
            Ok(_) => return Err(msg!("backup-room-busy", room = name)),
            Err(e) => return Err(msg!("backup-room-cant-lock", room = name, why = e.to_string())),
        }
    }
    Ok(held)
}

fn plan_alarms(plan: &mut Plan, b: &Backup, rooms: &[&dyn Speaker], here: &[(usize, &RoomEntry)], clock: &dyn AlarmClock) {
    if b.alarms.is_empty() {
        return;
    }
    let Ok(now) = clock.alarms() else {
        plan.warnings.push(msg!("backup-alarms-unchecked"));
        return;
    };
    for a in &b.alarms {
        let Some(&(index, entry)) = here.iter().find(|(_, e)| e.id == a.room) else {
            let room = b.rooms.iter().find(|r| r.id == a.room).map(|r| clean_text(&r.name)).unwrap_or_else(super::alarms::other_room);
            plan.alarms_unplaced.push(msg!("backup-alarm-unplaced", time = a.start.as_str(), room = room));
            continue;
        };
        // the same alarm is already there: restoring twice must not ring twice
        // every field counts: a changed alarm is a different alarm. The music only counts when the backup has the chime
        if now.alarms.iter().any(|c| {
            c.room_uuid == a.room
                && c.start == a.start
                && c.duration == a.duration
                && c.recurrence == a.recurrence
                && c.enabled == a.enabled
                && c.play_mode == a.play_mode
                && c.volume == a.volume
                && c.include_linked == a.include_linked
                && (!a.chime || c.program_uri == CHIME)
        }) {
            plan.alarms_present += 1;
            continue;
        }
        let alarm = Alarm {
            id: String::new(),
            start: a.start.clone(),
            duration: a.duration.clone(),
            recurrence: a.recurrence.clone(),
            enabled: a.enabled,
            room_uuid: rooms[index].player().uuid.clone(),
            program_uri: CHIME.into(),
            program_meta: String::new(),
            play_mode: a.play_mode.clone(),
            volume: a.volume.clone(),
            include_linked: a.include_linked.clone(),
        };
        plan.steps.push(Step::Alarm { name: clean_text(&entry.name), alarm, plays: if a.chime { String::new() } else if a.plays.is_empty() { msg!("backup-plays-unknown") } else { a.plays.clone() } });
    }
}

fn plan_local(plan: &mut Plan, b: &Backup, store: &dyn Store, names: &[(String, String)]) {
    plan_local_on(plan, b, store, names, cfg!(windows));
}

/// `windows`: whether a file named like a device can't be made. Apart so a test can say it on any system.
fn plan_local_on(plan: &mut Plan, b: &Backup, store: &dyn Store, names: &[(String, String)], windows: bool) {
    for (name, sound) in b.profiles.iter().chain(&b.built_ins) {
        // a backup from a Mac or Linux may hold a name Windows keeps for devices: that one is left out and said, the rest comes back
        if windows && crate::domain::profile::is_device_name(name) {
            plan.warnings.push(msg!("backup-profile-windows", name = name.as_str()));
            continue;
        }
        match store.load_profile(name) {
            Ok(Some(have)) if have == *sound => {}
            Ok(old) => plan.steps.push(Step::Profile { name: name.clone(), sound: sound.clone(), old }),
            Err(_) => plan.warnings.push(msg!("backup-profile-unchecked", name = name.as_str())),
        }
    }
    // pins that were not read for the backup are left alone, never read as "no pins"
    if let Some(pins) = &b.pins {
        match store.load_pins() {
            Ok(old) if old != *pins => plan.steps.push(Step::Pins { to: pins.clone(), old }),
            Ok(_) => {}
            Err(_) => plan.warnings.push(msg!("backup-pins-unchecked")),
        }
    }
    if let Some(rules) = &b.rules {
        match store.load_auto() {
            Ok(old) => {
                let mut to = rules.file();
                // the switch is not ours to turn: the rules are written, the switch stays as it is
                plan.rules_were_on = to.on && !old.on;
                to.on = old.on;
                if to.to_text() != old.to_text() {
                    plan.steps.push(Step::Rules { to, old });
                }
            }
            Err(_) => plan.warnings.push(msg!("backup-rules-unchecked")),
        }
    }
    // scenes of a file from before scenes were kept, or that could not be read for it, are left alone
    if let Some(scenes) = &b.scenes {
        match store.load_scenes() {
            Ok(here) => match merge_scenes(&here, scenes) {
                // too big for the file is said now, as too many is: it would only fail at the yes
                Ok(merge) if (!merge.added.is_empty() || !merge.changed.is_empty()) && scene::to_text(&merge.to).len() as u64 > scene::MAX_BYTES => {
                    plan.warnings.push(msg!("backup-scenes-big", kb = ((scene::MAX_BYTES / 1024) as i64)))
                }
                Ok(merge) if !merge.added.is_empty() || !merge.changed.is_empty() => {
                    plan.steps.push(Step::Scenes { from: scenes.clone(), here, merge, names: names.to_vec() })
                }
                Ok(_) => {}
                Err(_) => plan.warnings.push(msg!("backup-scenes-full", max = (scene::MAX_SCENES as i64))),
            },
            Err(e) => plan.warnings.push(msg!("backup-scenes-unchecked", why = e.to_string())),
        }
    }
}

/// A scene as the preview says it: the rooms with the name of the room that is here under that unit id (the file's name is only a
/// label, and the unit id is what changes), and every text clean, because the file may come from somebody else.
fn shown(s: &Scene, names: &[(String, String)]) -> Scene {
    let rooms = s.rooms.iter().map(|r| SceneRoom { uuid: r.uuid.clone(), room: names.iter().find(|(id, _)| *id == r.uuid).map_or_else(|| clean_text(&r.room), |(_, n)| n.clone()), volume: r.volume }).collect();
    Scene { name: clean_text(&s.name), rooms, profile: s.profile.as_deref().map(clean_text), favourite: s.favourite.as_deref().map(clean_text) }
}

/// What the scenes of a backup do to the list here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SceneMerge {
    /// The whole list as it would be kept.
    to: Vec<Scene>,
    /// The scenes that are new here.
    added: Vec<Scene>,
    /// The scenes that are here with something else, and are replaced: (the one here now, the one from the backup).
    changed: Vec<(Scene, Scene)>,
    /// Names that are left as they are: the same in both, and the ones only here (a restore never removes a scene).
    stay: Vec<String>,
}

/// Put the scenes of a backup into the list here, as profiles are put back: a name that is new is added, the same name (capitals don't
/// matter) is replaced where it was, and a scene the backup does not have is left alone. Err when the list would be too long.
fn merge_scenes(here: &[Scene], from: &[Scene]) -> Result<SceneMerge, String> {
    let (mut to, mut added, mut changed) = (here.to_vec(), Vec::new(), Vec::new());
    for s in from {
        match scene::find(&to, &s.name) {
            Some(have) if backup::scene_kept(have) == *s => {}
            Some(have) => {
                let have = have.clone();
                to = scene::with(&to, s.clone())?;
                changed.push((have, s.clone()));
            }
            None => {
                to = scene::with(&to, s.clone())?;
                added.push(s.clone());
            }
        }
    }
    let stay = to.iter().filter(|s| !added.iter().any(|a| scene::same(&a.name, &s.name)) && !changed.iter().any(|(_, c)| scene::same(&c.name, &s.name))).map(|s| s.name.clone()).collect();
    Ok(SceneMerge { to, added, changed, stay })
}

fn plan_groups(plan: &mut Plan, rooms: &[&dyn Speaker], here: &[(usize, &RoomEntry)]) {
    if here.iter().all(|(_, e)| e.group == Grouping::Unknown) {
        return;
    }
    let Some(anchor) = rooms.first() else { return };
    let mut moves = Vec::new();
    for &(index, entry) in here {
        let uuid = &rooms[index].player().uuid;
        let Ok(now) = anchor.coordinator_of(uuid) else {
            plan.warnings.push(msg!("backup-groups-unchecked", room = clean_text(&entry.name)));
            continue;
        };
        let name = clean_text(&entry.name);
        match &entry.group {
            Grouping::Unknown => {}
            Grouping::Alone => {
                if now != *uuid {
                    moves.push(Step::Leave { room: index, name });
                }
            }
            Grouping::Follows(lead) if *lead != now => match here.iter().find(|(_, e)| e.id == *lead) {
                Some(&(lead_room, l)) => moves.push(Step::Join { room: index, name, lead_room, lead_name: clean_text(&l.name) }),
                None => plan.warnings.push(msg!("backup-group-lead-missing", room = name)),
            },
            Grouping::Follows(_) => {}
        }
    }
    // A lead that has to join another room first can't be joined yet: its group would not be the one asked for. That
    // join is left for the next run, and said.
    let joining: Vec<usize> = moves.iter().filter_map(|m| if let Step::Join { room, .. } = m { Some(*room) } else { None }).collect();
    let (moves, later): (Vec<Step>, Vec<Step>) = moves.into_iter().partition(|m| !matches!(m, Step::Join { lead_room, .. } if joining.contains(lead_room)));
    for m in later {
        if let Step::Join { name, lead_name, .. } = m {
            plan.warnings.push(msg!("backup-group-lead-moves", room = name, lead = lead_name));
        }
    }
    let mut moves = moves;
    // leaving first: a room that still follows another group is not joined to a new one
    moves.sort_by_key(|m| matches!(m, Step::Join { .. }));
    plan.steps.extend(moves);
}

/// What happened when a plan was written.
#[derive(Debug, Default)]
pub struct Report {
    /// Written, and still so.
    pub written: Vec<String>,
    /// Written (or tried), then put back as it was, because a later step failed or the restore was stopped.
    pub put_back: Vec<String>,
    /// Written, and could not be put back (or not put back on purpose).
    pub stuck: Vec<String>,
    /// What to do about a step in `stuck`, a whole sentence each, shown on a line of its own (never joined into a list).
    pub help: Vec<String>,
    /// Not tried, because an earlier step failed.
    pub not_done: Vec<String>,
    /// A room that was not joined to a room that was playing then, with what to type to do it by hand.
    pub skipped: Vec<String>,
    /// The step that failed and what the speaker or the disk said.
    pub failed: Option<String>,
    /// It stopped before the first write, so nothing was changed at all. Only set when that is certain: a step that failed may have done half.
    pub untouched: bool,
    /// Things to say after a restore that worked.
    pub notes: Vec<String>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.failed.is_none()
    }

    /// The whole story in a few sentences.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        match &self.failed {
            None => lines.push(msg!("backup-restored", count = (self.written.len() as i64))),
            Some(failed) => {
                lines.push(if self.untouched { msg!("backup-failed-untouched", step = failed.as_str()) } else { msg!("backup-failed", step = failed.as_str()) });
                if !self.put_back.is_empty() {
                    lines.push(msg!("backup-failed-put-back", steps = list_short(&self.put_back)));
                }
                if !self.stuck.is_empty() {
                    lines.push(msg!("backup-failed-stuck", steps = list_short(&self.stuck)));
                    lines.extend(self.help.iter().cloned());
                }
                if !self.not_done.is_empty() {
                    lines.push(msg!("backup-failed-not-done", steps = list_short(&self.not_done)));
                }
            }
        }
        lines.extend(self.skipped.iter().cloned());
        if self.failed.is_none() {
            lines.extend(self.notes.iter().cloned());
        }
        if self.failed.is_some() {
            lines.push(msg!("backup-failed-next", command = "sonostune restore"));
        }
        lines.join("\n")
    }
}

/// The first few, then how many more.
fn list_short(items: &[String]) -> String {
    const SHOWN: usize = 6;
    let mut shown: Vec<String> = items.iter().take(SHOWN).cloned().collect();
    if items.len() > SHOWN {
        shown.push(msg!("backup-and-more", count = ((items.len() - SHOWN) as i64)));
    }
    list_comma(&shown)
}

/// The room a step is for. Only fails when the rooms are not the ones the plan was made with.
fn room_at<'a>(rooms: &[&'a dyn Speaker], index: usize) -> R<&'a dyn Speaker> {
    rooms.get(index).copied().ok_or_else(|| msg!("backup-room-changed").into())
}

/// Ctrl-C for a restore. The first press stops it and everything written is put back. A second press while that goes
/// on must not end the program (the put-back would never run and rooms would stay half changed): it only says so.
/// A second press before anything was written may leave at once, because there is nothing to put back.
#[derive(Debug, Default)]
pub struct Stopper {
    /// Set while something else owns the rooms (a measurement): nothing is written then, and what was is put back.
    block: Option<std::sync::Arc<AtomicBool>>,
    /// Set when the person leaves the app (the phone): the same as a stop, with its own words.
    left: Option<std::sync::Arc<AtomicBool>>,
    stop: AtomicBool,
    presses: AtomicU8,
    wrote: AtomicBool,
}

/// What a press of Ctrl-C should do.
#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    /// The first press: stop, and put back.
    Stopping,
    /// A later press while written things are being put back: say so, and keep waiting.
    StillPuttingBack,
    /// A later press before anything was written: leave now.
    Leave,
}

impl Stopper {
    pub fn press(&self) -> Press {
        self.stop.store(true, Ordering::SeqCst);
        if self.presses.fetch_add(1, Ordering::SeqCst) == 0 {
            Press::Stopping
        } else if self.wrote.load(Ordering::SeqCst) {
            Press::StillPuttingBack
        } else {
            Press::Leave
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// A stopper that also holds still while `flag` is set, checked before every step.
    pub fn blocked_by(flag: std::sync::Arc<AtomicBool>) -> Stopper {
        Stopper { block: Some(flag), ..Stopper::default() }
    }

    /// The same stopper, which also stops when `flag` is set (the person left the app, see `leave.rs`): nothing more is written, and what was
    /// is put back.
    pub fn left_by(mut self, flag: std::sync::Arc<AtomicBool>) -> Stopper {
        self.left = Some(flag);
        self
    }

    pub(crate) fn left(&self) -> bool {
        self.left.as_ref().is_some_and(|f| f.load(Ordering::SeqCst))
    }

    pub(crate) fn blocked(&self) -> bool {
        self.block.as_ref().is_some_and(|f| f.load(Ordering::SeqCst))
    }

    /// Stop what is running, without it being a Ctrl-C press (the window closes).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// A step is about to write: from here on, leaving would leave things half done.
    fn note_write(&self) {
        self.wrote.store(true, Ordering::SeqCst);
    }

    /// Has anything been written (or tried) yet?
    pub fn has_written(&self) -> bool {
        self.wrote.load(Ordering::SeqCst)
    }
}

/// What can be undone about a step that was written.
enum Undo {
    Set { room: usize, setting: Setting, from: Value },
    /// The number the speaker gave, which is empty when it gave none. Then the alarm is looked for in the list again: what was made
    /// (as sent) and the numbers that were there before it.
    Alarm { id: String, made: Box<Alarm>, before: Option<Vec<String>> },
    Profile { name: String, old: Option<Sound> },
    Pins(Vec<String>),
    Rules(AutoFile),
    /// The list as it was, and as the restore wrote it.
    Scenes { old: Vec<Scene>, wrote: Vec<Scene> },
    /// Not put back, on purpose.
    Group,
}

/// Holds what has been written. If the restore is cut short in a way that never reaches the end of `apply` (a panic),
/// dropping it puts the speakers and files back, the same as a failure does.
struct Guard<'a> {
    log: Vec<(String, Undo)>,
    /// The step that is writing right now. It may fail halfway, or panic halfway, so it is put back too.
    attempt: Option<(String, Undo)>,
    rooms: &'a [&'a dyn Speaker],
    clock: &'a dyn AlarmClock,
    store: &'a dyn Store,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if self.log.is_empty() && self.attempt.is_none() {
            return;
        }
        let log = std::mem::take(&mut self.log);
        let attempt = self.attempt.take();
        let (rooms, clock, store) = (self.rooms, self.clock, self.store);
        // a second panic while unwinding would abort the program: the put-back is tried, and its own panic is let go
        // each part on its own, so a panic putting back the cut off step does not stop the rest being put back
        if let Some((_, undo)) = attempt {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| undo_attempt(undo, rooms)));
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| roll_back(&mut Report::default(), log, rooms, clock, store)));
    }
}

/// Put back a step that was cut off: true when it worked.
fn undo_attempt(undo: Undo, rooms: &[&dyn Speaker]) -> bool {
    match undo {
        Undo::Set { room, setting, from } => room_at(rooms, room).and_then(|sp| sp.write(setting, from)).is_ok(),
        _ => false,
    }
}

/// The room that really leads the group `rooms[room]` is in, asked fresh of the first room (any speaker reports the
/// whole layout). It may be another room than the one the backup names, which can follow a playing room itself.
fn real_lead(rooms: &[&dyn Speaker], room: usize) -> R<usize> {
    let uuid = &room_at(rooms, room)?.player().uuid;
    let lead = room_at(rooms, 0)?.coordinator_of(uuid)?;
    if lead == *uuid {
        return Ok(room);
    }
    rooms.iter().position(|r| r.player().uuid == lead).ok_or_else(|| msg!("backup-room-changed").into())
}

/// Is the room playing, or can't we tell? A room that plays makes sound when another joins it.
fn plays(sp: &dyn Speaker) -> bool {
    sp.transport().map_or(true, |t| !matches!(t.as_str(), "STOPPED" | "PAUSED_PLAYBACK" | "NO_MEDIA_PRESENT"))
}

/// Write a plan. Run it only after the person agreed to what `plan.text()` said, with the same `rooms` the plan was
/// made with. It stops at the first failure, when `stop` is set (Ctrl-C) and when it panics: what was written is put back,
/// newest first (see the top of this file). A step that failed halfway is put back too, to what was read before it.
/// A room is not joined to a room that is playing then, because that would start sound: it is named in the report.
pub fn apply(plan: &Plan, rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store, stop: &Stopper) -> Report {
    let mut report = Report::default();
    if let Some(why) = plan.refused() {
        report.failed = Some(why.to_string());
        report.untouched = true;
        return report;
    }
    // The rooms are held until the restore is done (and put back), so nothing else changes them meanwhile. This comes
    // before the guard: the guard puts things back when it is dropped, and that must happen under the locks.
    let _locks = match lock_rooms(plan, rooms, store) {
        Ok(held) => held,
        Err(why) => {
            report.failed = Some(why);
            report.untouched = true;
            return report;
        }
    };
    // a note may have been left since the preview, in the time the person took to say yes
    if let Some(why) = rule_note_in(&plan.rooms_here, rooms, store) {
        report.failed = Some(why);
        report.untouched = true;
        return report;
    }
    // the scenes are looked at once more before anything is written: the step that writes them comes after the others, and a scene
    // that changed since the preview must stop the restore with nothing written (the step looks again under the list's lock)
    if let Some(step @ Step::Scenes { from, here, .. }) = plan.steps.iter().find(|s| matches!(s, Step::Scenes { .. })) {
        let why = match store.load_scenes() {
            Ok(now) => scene_moved(&now, from, here),
            Err(e) => Some(e.to_string()),
        };
        if let Some(why) = why {
            report.failed = Some(msg!("backup-step-failed", step = step.words(), why = why));
            report.untouched = true;
            return report;
        }
    }
    // said again with the result: the preview may be long gone
    report.notes.extend(plan.layout_notes.iter().cloned());
    let mut guard = Guard { log: Vec::new(), attempt: None, rooms, clock, store };
    // a room's sound read fresh before the first write to it (the preview may be minutes old): `undo` and the
    // put-back use it. A room that can't be read is put back to what the plan saw.
    let mut fresh: Vec<(usize, Option<crate::domain::State>)> = Vec::new();
    for (i, step) in plan.steps.iter().enumerate() {
        let said = step.words();
        // Marked before the check: a second Ctrl-C that comes between the check and the write must wait, not leave.
        stop.note_write();
        // looked at once: a press during the step below is not a stop before it
        let halted = if stop.stopped() {
            Some(msg!("backup-stopped"))
        } else if stop.left() {
            Some(msg!("backup-left"))
        } else if stop.blocked() {
            Some(msg!("backup-blocked"))
        } else {
            None
        };
        // this step was not tried
        let before = halted.is_some();
        let outcome: R<Option<Undo>> = if let Some(why) = halted {
            Err(why.into())
        } else {
            (|| match step {
                Step::Set { room, setting, from, to, .. } => {
                    let sp = room_at(rooms, *room)?;
                    if !fresh.iter().any(|(r, _)| r == room) {
                        let st = sp.read().ok();
                        if let Some(st) = &st {
                            super::control::keep_undo(store, &sp.player().uuid, Some(&st.sound()));
                        }
                        fresh.push((*room, st));
                    }
                    let before = fresh.iter().find(|(r, _)| r == room).and_then(|(_, st)| st.as_ref()).and_then(|st| st.value(*setting)).unwrap_or(*from);
                    // kept in the guard before the write: a write that fails or panics halfway is put back too
                    guard.attempt = Some((said.clone(), Undo::Set { room: *room, setting: *setting, from: before }));
                    // the same cap again, for a ceiling set since the preview (a ceiling that can't be read stops the step)
                    let to = match (*setting, *to) {
                        (Setting::Volume, Value::Level(v)) => Value::Level(crate::domain::ceiling::capped(v, super::ceiling::standing(store, &sp.player().uuid)?)),
                        (_, to) => to,
                    };
                    sp.write(*setting, to)?;
                    Ok(guard.attempt.take().map(|(_, undo)| undo))
                }
                Step::Alarm { alarm, .. } => {
                    // the numbers there now, in case the speaker makes the alarm and does not say its number (a list that is not whole says nothing)
                    let before = clock.alarms().ok().filter(|l| l.unreadable == 0).map(|l| l.alarms.into_iter().map(|a| a.id).collect());
                    Ok(Some(Undo::Alarm { id: clock.create(alarm)?, made: Box::new(alarm.clone()), before }))
                }
                Step::Profile { name, sound, old } => {
                    store.save_profile(name, sound)?;
                    Ok(Some(Undo::Profile { name: name.clone(), old: old.clone() }))
                }
                Step::Pins { to, old } => {
                    // under the same lock as a pin or unpin, so a restore never lands in the middle of one
                    super::ports::locked_change(store, super::rooms::PINS, || store.save_pins(to))?;
                    Ok(Some(Undo::Pins(old.clone())))
                }
                Step::Rules { to, old } => {
                    // read again, under the file's lock: a rule edited by hand since the preview is what is put back on a
                    // failure, and its switch is the one kept. If it can't be read, what the preview saw stands.
                    let now = super::ports::change_auto_from(store, Some(old.clone()), |file| {
                        let now = file.clone();
                        let on = file.on;
                        *file = to.clone();
                        file.on = on;
                        Ok((now, true))
                    })?;
                    Ok(Some(Undo::Rules(now)))
                }
                Step::Scenes { from, here, .. } => {
                    // read again, under the list's lock: a scene saved since the preview is kept, and a list that can't be read is not written over.
                    // The yes was for the scenes the preview named as they were then: one of those that is different now is not replaced unasked
                    let done = locked_change(store, super::scene::LIST, || {
                        let now = store.load_scenes()?;
                        if let Some(why) = scene_moved(&now, from, here) {
                            return Err(why.into());
                        }
                        let merge = merge_scenes(&now, from)?;
                        if merge.to == now {
                            return Ok(None);
                        }
                        store.save_scenes(&merge.to)?;
                        Ok(Some(Undo::Scenes { old: now, wrote: merge.to }))
                    })?;
                    Ok(done)
                }
                Step::Join { room, name, lead_room, lead_name } => {
                    // the group's real leader plays or can't be told: joining would start sound
                    let leader = real_lead(rooms, *lead_room).ok().filter(|i| !plays(rooms[*i]));
                    let Some(leader) = leader else {
                        let command = super::regroup::line(&format!("sonostune {} group", super::regroup::option("--room", name)), lead_name, "", super::regroup::shell_word);
                        report.skipped.push(msg!("backup-join-skipped", room = name.as_str(), lead = lead_name.as_str(), command = command));
                        return Ok(None);
                    };
                    room_at(rooms, *room)?.join(&rooms[leader].player().uuid)?;
                    Ok(Some(Undo::Group))
                }
                Step::Leave { room, .. } => {
                    room_at(rooms, *room)?.leave()?;
                    Ok(Some(Undo::Group))
                }
            })()
        };
        match outcome {
            Ok(Some(undo)) => guard.log.push((said, undo)),
            Ok(None) => {}
            Err(e) => {
                report.failed = Some(if before || stop.stopped() { e.to_string() } else { msg!("backup-step-failed", step = said.as_str(), why = e.to_string()) });
                report.untouched = before && guard.log.is_empty();
                report.not_done = plan.steps[i + 1..].iter().map(Step::words).collect();
                if before || stop.stopped() {
                    report.not_done.insert(0, said.clone());
                }
                // the step that failed may have changed something before it failed: it is put back first, and named only
                // when that worked (a speaker that said no to the write usually says no to this too, and nothing was changed)
                let half = guard.attempt.take().and_then(|(said, undo)| undo_attempt(undo, rooms).then_some(said));
                let log = std::mem::take(&mut guard.log);
                roll_back(&mut report, log, rooms, clock, store);
                report.put_back.extend(half);
                return report;
            }
        }
    }
    report.written = std::mem::take(&mut guard.log).into_iter().map(|(said, _)| said).collect();
    if plan.rules_were_on && plan.steps.iter().any(|s| matches!(s, Step::Rules { .. })) {
        report.notes.push(msg!("backup-rules-were-on"));
    }
    report
}

/// Is a scene the preview named different now? The yes was for the scenes as the preview saw them (`here`): one of those that is
/// saved or changed since is not replaced unasked, and one that is deleted since is not brought back unasked. The words say which one.
fn scene_moved(now: &[Scene], from: &[Scene], here: &[Scene]) -> Option<String> {
    if let Some(s) = from.iter().find(|s| scene::find(now, &s.name).is_some_and(|n| scene::find(here, &s.name) != Some(n) && backup::scene_kept(n) != **s)) {
        return Some(msg!("backup-scene-changed-since", name = s.name.as_str()));
    }
    from.iter().find(|s| scene::find(here, &s.name).is_some() && scene::find(now, &s.name).is_none()).map(|s| msg!("backup-scene-gone-since", name = s.name.as_str()))
}

/// The number of the alarm a restore made: the one the speaker said, or, when it said none, the one alarm in the list that was not there
/// before and is what was sent. None in any doubt (no list from before, a list that can't be read, no match or more than one).
fn alarm_number(said: String, made: &Alarm, before: Option<Vec<String>>, clock: &dyn AlarmClock) -> Option<String> {
    if !said.is_empty() {
        return Some(said);
    }
    let before = before?;
    let now = clock.alarms().ok().filter(|l| l.unreadable == 0)?;
    let mut new = now.alarms.into_iter().filter(|a| !before.contains(&a.id) && Alarm { id: String::new(), ..a.clone() } == Alarm { id: String::new(), ..made.clone() });
    let found = new.next()?;
    new.next().is_none().then_some(found.id)
}

/// Undo what was written, newest first. A group is left as it is: joining one can start sound, and so can
/// leaving it, so it is named instead.
fn roll_back(report: &mut Report, log: Vec<(String, Undo)>, rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store) {
    for (said, undo) in log.into_iter().rev() {
        let back: R<bool> = match undo {
            Undo::Set { room, setting, from } => room_at(rooms, room).and_then(|sp| sp.write(setting, from)).map(|_| true),
            Undo::Alarm { id, made, before } => match alarm_number(id, &made, before, clock) {
                Some(id) => clock.destroy(&id).map(|_| true),
                // a request to take away "" would ask the speaker for something that does not exist: the alarm is named instead
                None => {
                    report.help.push(msg!("backup-alarm-no-number", step = said.as_str(), list = "sonostune alarm list", remove = "sonostune alarm remove <number>"));
                    report.stuck.push(said);
                    continue;
                }
            },
            Undo::Profile { old: Some(old), name } => store.save_profile(&name, &old).map(|_| true),
            // the own version of a built-in profile that was new is taken away again: the original is back
            Undo::Profile { old: None, name } if crate::domain::profile::built_in_key(&name).is_some() => store.remove_profile(&name).map(|_| true),
            // a profile that was new is left: it is harmless, and `remove` takes it away when the person wants
            Undo::Profile { old: None, .. } => Ok(false),
            Undo::Pins(old) => super::ports::locked_change(store, super::rooms::PINS, || store.save_pins(&old)).map(|_| true),
            Undo::Rules(old) => super::ports::change_auto_from(store, Some(old.clone()), |file| {
                *file = old;
                Ok(((), true))
            })
            .map(|_| true),
            // only while the list is still as the restore wrote it: a scene saved or removed since is not written over, and the step is named
            Undo::Scenes { old, wrote } => locked_change(store, super::scene::LIST, || {
                if store.load_scenes()? != wrote {
                    return Ok(false);
                }
                store.save_scenes(&old)?;
                Ok(true)
            }),
            Undo::Group => Ok(false),
        };
        match back {
            Ok(true) => report.put_back.push(said),
            Ok(false) | Err(_) => report.stuck.push(said),
        }
    }
    report.put_back.reverse();
    report.stuck.reverse();
    report.help.reverse();
}

/// A plan with one step to write, for a window test that needs a question that can be answered yes (tests).
#[cfg(test)]
pub fn plan_to_write_for_a_test() -> Plan {
    use crate::app::fakes::{FakeSpeaker, MemStore};
    let sp = FakeSpeaker::with_player(crate::domain::Player { address: "192.0.2.9".into(), uuid: "RINCON_T".into(), room: "Test room".into() });
    let store = MemStore::default();
    let taken = take(&[&sp], &sp, &store, 1).unwrap();
    sp.edit(|s| s.volume = 10);
    plan(&taken.backup, &[&sp], &sp, &store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemFiles, MemStore};
    use crate::domain::alarm::{Alarm, TimeOfDay};
    use crate::domain::backup::{decode, encode};
    use crate::domain::{Player, Setting, Speech, Value};

    fn apply_now(p: &Plan, rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store) -> Report {
        apply(p, rooms, clock, store, &Stopper::default())
    }

    fn player(name: &str, id: &str) -> Player {
        Player { address: format!("192.0.2.{}", id.len() + name.len()), uuid: id.into(), room: name.into() }
    }

    fn living() -> FakeSpeaker {
        FakeSpeaker::with_player(player("Living room", "RINCON_L")).with_model("Sonos Arc").stopped()
    }

    fn kitchen() -> FakeSpeaker {
        FakeSpeaker::with_player(player("Kitchen", "RINCON_K")).with_model("Sonos Five").without_surrounds_or_sub()
    }

    fn alarm_at(h: u8, m: u8, room: &str, volume: u8) -> Alarm {
        Alarm { id: "5".into(), ..Alarm::new(TimeOfDay { hour: h, minute: m }, &Recurrence::Weekdays, room, volume) }
    }

    /// The house as it was when the backup was made.
    fn made() -> (Backup, MemStore) {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        l.edit(|s| (s.volume, s.sub, s.night, s.bass) = (33, 2, true, -1));
        k.edit(|s| (s.volume, s.treble) = (20, 3));
        store.save_profile("evening", &vec![(Setting::Bass, Value::Level(2)), (Setting::Night, Value::On(true))]).unwrap();
        store.save_pins(&["Kitchen".to_string()]).unwrap();
        store.save_auto(&AutoFile::from_text("switch on\ntv 22:00-07:00 late")).unwrap();
        l.put_alarm(alarm_at(7, 30, "RINCON_L", 25));
        l.set_coordinator("RINCON_K", "RINCON_L");
        let taken = take(&[&l, &k], &l, &store, 1_000).unwrap();
        assert!(taken.problems.is_empty(), "{:?}", taken.problems);
        (taken.backup, store)
    }

    /// The same two rooms after a factory reset, and a folder with nothing in it.
    fn wrecked() -> (FakeSpeaker, FakeSpeaker, MemStore) {
        let (l, k) = (living(), kitchen());
        l.edit(|s| (s.volume, s.sub, s.night, s.bass) = (50, -3, false, 4));
        k.edit(|s| (s.volume, s.treble, s.bass) = (5, -2, 3));
        (l, k, MemStore::default())
    }

    #[test]
    fn the_plan_for_a_window_test_has_something_to_write() {
        assert!(plan_to_write_for_a_test().can_apply());
    }

    #[test]
    fn a_backup_survives_a_trip_through_its_text() {
        let (b, _) = made();
        assert_eq!(decode(&encode(&b)).unwrap(), b);
        assert_eq!(b.rooms.len(), 2);
        assert_eq!(b.rooms[1].group, Grouping::Follows("RINCON_L".into()));
        assert!(b.rooms[0].has.sub && !b.rooms[1].has.sub);
    }

    #[test]
    fn a_whole_system_comes_back_in_a_round_trip_and_a_second_restore_adds_no_alarm_twice() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let b = decode(&encode(&b)).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(!p.is_empty() && p.skipped.is_empty(), "{}", p.text());
        let text = p.text();
        assert!(text.contains("Living room") && text.contains("Kitchen") && text.contains("Automatic rules") && text.contains("Pinned rooms become: Kitchen"), "{text}");
        assert!(text.contains("Kitchen joins Living room") && text.contains("Add the profile 'evening'") && text.contains("Trueplay tuning is not part of a backup"), "{text}");
        // looking changed nothing
        assert!(l.writes().is_empty() && k.writes().is_empty() && l.stored_alarms().is_empty() && l.alarm_calls().is_empty() && k.changes().is_empty());
        assert!(store.load_pins().unwrap().is_empty() && store.saved_profiles().is_empty() && store.load_auto().unwrap().rules.is_empty());

        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok(), "{}", report.text());
        let (l0, k0) = (living(), kitchen());
        l0.edit(|s| (s.volume, s.sub, s.night, s.bass) = (33, 2, true, -1));
        k0.edit(|s| (s.volume, s.treble) = (20, 3));
        assert_eq!(l.state().sound(), l0.state().sound());
        assert_eq!(k.state().sound(), k0.state().sound());
        assert_eq!(l.stored_alarms().len(), 1);
        assert_eq!((l.stored_alarms()[0].start.as_str(), l.stored_alarms()[0].program_uri.as_str(), l.stored_alarms()[0].volume.as_str()), ("07:30:00", CHIME, "25"));
        assert_eq!(store.load_pins().unwrap(), ["Kitchen"]);
        assert_eq!(store.load_profile("evening").unwrap().unwrap().len(), 2);
        let rules = store.load_auto().unwrap();
        assert!(!rules.on && rules.rules.len() == 1, "the rules come back, the switch stays off");
        assert_eq!(k.changes(), ["join RINCON_L"]);
        // each room kept its sound from before for undo
        assert!(store.load_undo("RINCON_L").unwrap().is_some());

        // again: only the group is left to do (the first room answers for the layout, and it never changed), and the alarm is not made twice
        let again = plan(&b, &rooms, &l, &store);
        assert_eq!(again.count(), 1, "{}", again.text());
        assert!(again.text().contains("Alarms that are already there are left alone: 1"), "{}", again.text());
        let before = l.writes().len();
        assert!(apply_now(&again, &rooms, &l, &store).is_ok());
        assert_eq!(l.writes().len(), before);
        assert_eq!(l.stored_alarms().len(), 1);
    }

    #[test]
    fn a_room_that_is_gone_is_skipped_and_named_with_its_alarms() {
        let (mut b, _) = made();
        b.alarms.push(crate::domain::backup::AlarmEntry { room: "RINCON_K".into(), start: "06:00:00".into(), duration: "01:00:00".into(), recurrence: "DAILY".into(), enabled: true, play_mode: "NORMAL".into(), volume: "10".into(), include_linked: "0".into(), chime: true, plays: String::new() });
        let (l, _k, store) = wrecked();
        let p = plan(&b, &[&l], &l, &store);
        assert_eq!(p.skipped, [("Kitchen".to_string(), Skip::Gone)]);
        let text = p.text();
        assert!(text.contains("Kitchen: not on the network now") && text.contains("The alarm at 06:00:00 in Kitchen is not put back"), "{text}");
        assert!(text.contains("Living room"), "the room that is there is still planned: {text}");
        assert!(apply_now(&p, &[&l], &l, &store).is_ok());
        assert_eq!(l.state().volume, 33);
        // the alarm of the room that is there is made, the other is not
        assert_eq!(l.stored_alarms().len(), 1);
    }

    #[test]
    fn other_hardware_and_a_different_speaker_with_the_same_name_are_skipped_and_nothing_is_written_there() {
        let (b, _) = made();
        let store = MemStore::default();
        let l = living();
        // the kitchen's id now belongs to another model; the "Kitchen" that is here has another id
        let other_model = FakeSpeaker::with_player(player("Kitchen", "RINCON_K")).with_model("Sonos One");
        let p = plan(&b, &[&l, &other_model], &l, &store);
        assert!(matches!(&p.skipped[0], (room, Skip::OtherModel { was, now }) if room == "Kitchen" && was == "Sonos Five" && now == "Sonos One"), "{:?}", p.skipped);
        assert!(p.text().contains("the backup is of a Sonos Five, but it is a Sonos One now"), "{}", p.text());
        let replaced = FakeSpeaker::with_player(player("kitchen", "RINCON_NEW")).with_model("Sonos Five");
        let p2 = plan(&b, &[&l, &replaced], &l, &store);
        assert_eq!(p2.skipped, [("Kitchen".to_string(), Skip::Replaced)]);
        assert!(p2.text().contains("it is a different speaker"));
        assert!(apply_now(&p2, &[&l, &replaced], &l, &store).is_ok());
        assert!(replaced.writes().is_empty() && other_model.writes().is_empty());
        // an unread model is not a reason to skip
        let unnamed = FakeSpeaker::with_player(player("Kitchen", "RINCON_K")).without_surrounds_or_sub();
        assert!(plan(&b, &[&l, &unnamed], &l, &store).skipped.is_empty());
    }

    #[test]
    fn a_room_that_lost_its_sub_gets_what_it_has_and_the_sub_is_named() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        l.edit(|s| {
            s.caps.sub = false;
            s.sub = 0;
        });
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.text().contains("Living room: left out, because this room doesn't have them: sub"), "{}", p.text());
        assert!(apply_now(&p, &rooms, &l, &store).is_ok());
        assert!(!l.writes().contains(&Setting::Sub));
        assert_eq!((l.state().volume, l.state().bass, l.state().night), (33, -1, true));
    }

    #[test]
    fn a_refusal_puts_back_what_was_written_and_says_what_was_not_tried() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        k.fail_writes_of(Setting::Treble);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!((l.state().sound(), k.state().sound()), was, "everything written before the refusal is back");
        assert!(l.stored_alarms().is_empty() && store.load_pins().unwrap().is_empty() && store.saved_profiles().is_empty() && k.changes().is_empty());
        assert!(!report.put_back.is_empty() && report.stuck.is_empty() && !report.not_done.is_empty());
        let text = report.text();
        assert!(text.contains("Stopped halfway: Kitchen: treble") && text.contains("failed") && text.contains("put back as they were") && text.contains("Not tried") && text.contains("sonostune restore"), "{text}");
    }

    #[test]
    fn a_backup_with_an_old_profile_that_holds_a_volume_restores_it_as_it_is_and_applying_it_writes_no_volume() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let old = vec![(Setting::Volume, Value::Level(80)), (Setting::Bass, Value::Level(2))];
        store.save_profile("evening", &old).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1_000).unwrap();
        let b = decode(&encode(&taken.backup)).unwrap();
        let (l2, k2, fresh) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l2, &k2];
        let report = apply_now(&plan(&b, &rooms, &l2, &fresh), &rooms, &l2, &fresh);
        assert!(report.is_ok(), "{}", report.text());
        assert_eq!(fresh.load_profile("evening").unwrap(), Some(old), "the old file is not rewritten");
        let volume = l2.state().volume;
        let before = l2.writes().len();
        crate::app::control::apply_profile(&l2, &fresh, "evening").unwrap();
        assert_eq!(l2.state().volume, volume);
        assert!(!l2.writes()[before..].contains(&Setting::Volume));
    }

    #[test]
    fn your_own_version_of_a_built_in_profile_is_kept_and_put_back_and_a_failed_restore_takes_a_new_one_away_again() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        store.save_profile("Music", &vec![(Setting::Bass, Value::Level(4))]).unwrap();
        store.save_profile("evening", &vec![(Setting::Bass, Value::Level(2))]).unwrap();
        store.save_pins(&["Kitchen".to_string()]).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1_000).unwrap();
        assert!(taken.problems.is_empty(), "{:?}", taken.problems);
        assert_eq!(taken.backup.built_ins, [("music".to_string(), vec![(Setting::Bass, Value::Level(4))])]);
        assert_eq!(taken.backup.profiles.len(), 1, "it is not one of the saved profiles");
        let b = decode(&encode(&taken.backup)).unwrap();

        // a folder with nothing: the restore gives music your sound again, and says so in the preview
        let (l2, k2, fresh) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l2, &k2];
        let p = plan(&b, &rooms, &l2, &fresh);
        assert!(p.text().contains("Give 'music' your own sound from the backup"), "{}", p.text());
        assert!(fresh.changed_built_ins().is_empty(), "looking changes nothing");
        let report = apply_now(&p, &rooms, &l2, &fresh);
        assert!(report.is_ok(), "{}", report.text());
        assert_eq!(fresh.load_profile("MUSIC").unwrap(), Some(vec![(Setting::Bass, Value::Level(4))]));
        assert!(fresh.saved_profiles().contains(&"evening".to_string()) && !fresh.saved_profiles().contains(&"music".to_string()));
        // the same restore again has nothing to change in it
        assert!(!plan(&b, &rooms, &l2, &fresh).text().contains("music"));
        // another own sound is replaced, and the preview says so
        fresh.save_profile("music", &vec![(Setting::Bass, Value::Level(-2))]).unwrap();
        assert!(plan(&b, &rooms, &l2, &fresh).text().contains("Replace your own sound for 'music' with the one in the backup"));

        // a step that fails later takes the new own version away again: the original is back
        let (l3, k3, again) = wrecked();
        let rooms3: [&dyn Speaker; 2] = [&l3, &k3];
        let p3 = plan(&b, &rooms3, &l3, &again);
        again.fail_pin_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let report = apply_now(&p3, &rooms3, &l3, &again);
        assert!(!report.is_ok());
        assert!(again.changed_built_ins().is_empty(), "the original sound of music is back");
        assert!(report.stuck.iter().all(|s| !s.contains("music")), "{:?}", report.stuck);
    }

    #[test]
    fn an_own_version_that_cannot_be_read_is_left_out_of_the_backup_and_said() {
        let (l, store) = (living(), MemStore::default());
        store.save_profile("music", &vec![(Setting::Bass, Value::Level(4))]).unwrap();
        store.damage_own_profile("music");
        let taken = take(&[&l], &l, &store, 1_000).unwrap();
        assert!(taken.backup.built_ins.is_empty());
        assert!(taken.problems.iter().any(|p| p.contains("music") && p.contains("could not be read")), "{:?}", taken.problems);
    }

    #[test]
    fn a_failure_after_the_alarms_destroys_them_restores_the_old_files_and_names_what_stays() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_pins(&["Den".to_string()]).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        // the profile and the alarm are written before the pins, which fail
        store.fail_pin_saves.store(true, std::sync::atomic::Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.stored_alarms().is_empty(), "the alarm that was made is gone again");
        assert_eq!(l.alarm_calls(), ["create", "destroy 1"]);
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
        // a new profile can't be deleted: it stays, and is said
        assert_eq!(report.stuck.len(), 1, "{:?}", report.stuck);
        assert!(report.stuck[0].contains("evening") && report.text().contains("check these by hand"), "{}", report.text());
        assert!(report.not_done.iter().any(|s| s.contains("joins")), "{:?}", report.not_done);
        assert!(k.changes().is_empty());
    }

    #[test]
    fn a_restore_writes_the_pins_and_puts_them_back_only_with_their_lock() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_pins(&["Den".to_string()]).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        // another program is changing the pins and does not let go
        let held = match store.lock_raw(super::super::rooms::PINS).unwrap() {
            crate::app::ports::LockOutcome::Got(lock) => lock,
            _ => panic!("the lock should be free"),
        };
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.failed.is_some(), "{}", report.text());
        assert_eq!(store.load_pins().unwrap(), ["Den"], "nothing is written over the other program's list");
        // the same for the way back: it is not done, and that is said
        let mut report = Report::default();
        roll_back(&mut report, vec![("the pins".into(), Undo::Pins(vec!["Attic".into()]))], &rooms, &l, &store);
        assert_eq!((report.stuck.len(), report.put_back.len()), (1, 0), "{report:?}");
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
        drop(held);
        let mut report = Report::default();
        roll_back(&mut report, vec![("the pins".into(), Undo::Pins(vec!["Attic".into()]))], &rooms, &l, &store);
        assert_eq!((report.stuck.len(), report.put_back.len()), (0, 1), "{report:?}");
        assert_eq!(store.load_pins().unwrap(), ["Attic"]);
    }

    #[test]
    fn a_restore_puts_the_scenes_back_only_with_their_lock() {
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let (old, wrote) = (vec![scene("Garden", 10)], vec![scene("Garden", 10), scene("Dinner", 25)]);
        store.save_scenes(&wrote).unwrap();
        // another program is changing the scenes and does not let go
        let held = match store.lock_raw(super::super::scene::LIST).unwrap() {
            crate::app::ports::LockOutcome::Got(lock) => lock,
            _ => panic!("the lock should be free"),
        };
        let mut report = Report::default();
        roll_back(&mut report, vec![("Scenes".into(), Undo::Scenes { old: old.clone(), wrote: wrote.clone() })], &rooms, &l, &store);
        assert_eq!((report.stuck.len(), report.put_back.len()), (1, 0), "{report:?}");
        assert_eq!(store.load_scenes().unwrap(), wrote, "nothing is written over the other program's list");
        drop(held);
        let mut report = Report::default();
        roll_back(&mut report, vec![("Scenes".into(), Undo::Scenes { old: old.clone(), wrote })], &rooms, &l, &store);
        assert_eq!((report.stuck.len(), report.put_back.len()), (0, 1), "{report:?}");
        assert_eq!(store.load_scenes().unwrap(), old);
    }

    #[test]
    fn an_alarm_the_speaker_gave_no_number_is_found_in_the_list_and_taken_away_only_when_it_is_the_one() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        l.hide_new_alarm_number(true);
        k.fail_join(true);
        // the alarm is made, then the group step fails: exactly one new alarm that is what we wrote
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert!(l.stored_alarms().is_empty(), "the one new alarm that matches is taken away: {:?}", l.alarm_calls());
        assert_eq!(l.alarm_calls(), ["create", "destroy 1"]);
        assert!(report.put_back.iter().any(|s| s.contains("Add the alarm")), "{report:?}");
    }

    #[test]
    fn an_alarm_with_no_number_that_cannot_be_told_apart_is_not_asked_for_by_an_empty_number_and_is_named() {
        let (b, _) = made();
        let rooms_of = || wrecked();
        // two new alarms that look the same: in doubt, nothing is taken away
        let (l, k, store) = rooms_of();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        l.hide_new_alarm_number(true);
        k.fail_join(true);
        let twin = match &p.steps.iter().find(|s| matches!(s, Step::Alarm { .. })) {
            Some(Step::Alarm { alarm, .. }) => alarm.clone(),
            _ => panic!("the plan has an alarm"),
        };
        let racing = crate::app::fakes::Racing::after_create(&l, || {
            l.create(&twin).unwrap();
        });
        let report = apply_now(&p, &rooms, &racing, &store);
        assert!(!report.is_ok());
        assert_eq!(l.stored_alarms().len(), 2, "nothing was taken away: {:?}", l.alarm_calls());
        assert!(!l.alarm_calls().iter().any(|c| c.starts_with("destroy")), "{:?}", l.alarm_calls());
        assert!(report.help.iter().any(|s| s.contains("Sonos app") && s.contains("alarm remove") && s.contains("07:30")), "{:?}", report.stuck);
        // the step is in the list and the sentence has a line of its own: a sentence is never an item of the list
        let text = report.text();
        assert!(report.stuck.iter().any(|s| s.contains("07:30")) && !text.contains(".,") && text.lines().any(|l| l.starts_with("The alarm was added")), "{text}");
        assert!(report.text().contains("check these by hand"), "{}", report.text());
        // the list can't be read after: the same
        let (l, k, store) = rooms_of();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        l.hide_new_alarm_number(true);
        k.fail_join(true);
        let racing = crate::app::fakes::Racing::after_create(&l, || l.refuse_alarms(true));
        let report = apply_now(&p, &rooms, &racing, &store);
        assert!(!l.alarm_calls().iter().any(|c| c.starts_with("destroy")), "{:?}", l.alarm_calls());
        assert!(report.help.iter().any(|s| s.contains("Sonos app")), "{report:?}");
    }

    #[test]
    fn an_alarm_with_no_number_is_taken_away_only_after_two_whole_lists_and_never_when_it_was_there_before() {
        let (b, _) = made();
        // (the list before the create can't be read whole, the list after it can't, what happens)
        for (unreadable_before, unreadable_after) in [(1, 0), (0, 1), (1, 1)] {
            let (l, k, store) = wrecked();
            let rooms: [&dyn Speaker; 2] = [&l, &k];
            let p = plan(&b, &rooms, &l, &store);
            l.hide_new_alarm_number(true);
            k.fail_join(true);
            l.set_unreadable(unreadable_before);
            let racing = crate::app::fakes::Racing::after_create(&l, || l.set_unreadable(unreadable_after));
            let report = apply_now(&p, &rooms, &racing, &store);
            assert!(!report.is_ok());
            assert!(!l.alarm_calls().iter().any(|c| c.starts_with("destroy")), "{unreadable_before}/{unreadable_after}: {:?}", l.alarm_calls());
            assert_eq!(l.stored_alarms().len(), 1, "the alarm stays");
            assert!(report.help.iter().any(|s| s.contains("Sonos app") && s.contains("07:30")), "{unreadable_before}/{unreadable_after}: {report:?}");
        }
        // an alarm that was there before and looks exactly like what we wrote is never the one that is taken away, even when it is the only match
        let l = living();
        let made_alarm = Alarm { id: String::new(), ..alarm_at(7, 30, "RINCON_L", 25) };
        l.put_alarm(Alarm { id: "5".into(), ..made_alarm.clone() });
        assert_eq!(alarm_number(String::new(), &made_alarm, Some(vec!["5".into()]), &l), None);
        assert_eq!(alarm_number(String::new(), &made_alarm, Some(vec![]), &l), Some("5".into()), "the same list, not there before: that is the one");
        assert_eq!(alarm_number("9".into(), &made_alarm, None, &l), Some("9".into()), "a number the speaker said is used as it is");
    }

    #[test]
    fn an_alarm_with_no_number_that_is_not_what_we_wrote_is_never_taken_away() {
        let (b, _) = made();
        // after the create, the only new alarm in the list is not ours: the person's own, a different time, or ours stored with one field different
        type Change = Box<dyn Fn(&mut Vec<Alarm>) + Send + Sync>;
        let cases: [(&str, Change); 2] = [
            ("another time", Box::new(|list| *list = vec![alarm_at(9, 0, "RINCON_L", 25)])),
            ("one field", Box::new(|list| list.iter_mut().for_each(|a| a.volume = "26".into()))),
        ];
        for (name, change) in cases {
            let (l, k, store) = wrecked();
            let rooms: [&dyn Speaker; 2] = [&l, &k];
            let p = plan(&b, &rooms, &l, &store);
            l.hide_new_alarm_number(true);
            k.fail_join(true);
            let racing = crate::app::fakes::Racing::after_create(&l, || l.edit_alarms(|list| change(list)));
            let report = apply_now(&p, &rooms, &racing, &store);
            assert!(!report.is_ok());
            assert!(!l.alarm_calls().iter().any(|c| c.starts_with("destroy")), "{name}: {:?}", l.alarm_calls());
            assert_eq!(l.stored_alarms().len(), 1, "{name}: the person's alarm is still there");
            assert!(report.help.iter().any(|s| s.contains("Sonos app") && s.contains("07:30")), "{name}: {report:?}");
        }
    }

    #[test]
    fn an_alarm_refused_by_the_speaker_stops_the_restore_and_puts_the_settings_back() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = l.state().sound();
        let p = plan(&b, &rooms, &l, &store);
        l.refuse_alarm_changes(true);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.text().contains("Add the alarm"), "{}", report.text());
        assert_eq!(l.state().sound(), was);
        assert!(store.saved_profiles().is_empty());
    }

    #[test]
    fn a_group_that_will_not_join_stops_the_restore_and_the_settings_go_back_but_no_group_is_touched_again() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        k.fail_join(true);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(k.changes().is_empty());
        // the profile saved before the group stays and is named
        assert!(report.stuck.iter().any(|s| s.contains("evening")));
    }

    #[test]
    fn making_the_plan_and_saying_no_change_nothing_anywhere() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_pins(&["Den".to_string()]).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let (sl, sk) = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        let _ = p.text();
        drop(p);
        assert_eq!((l.state().sound(), k.state().sound()), (sl, sk));
        assert!(l.writes().is_empty() && k.writes().is_empty() && l.alarm_calls().is_empty() && l.changes().is_empty() && k.changes().is_empty());
        assert_eq!(store.load_pins().unwrap(), ["Den"]);
        assert!(store.saved_profiles().is_empty() && store.load_undo("RINCON_L").unwrap().is_none());
    }

    #[test]
    fn a_house_that_already_matches_has_nothing_to_change() {
        let (b, store) = made();
        let (l, k) = (living(), kitchen());
        l.edit(|s| (s.volume, s.sub, s.night, s.bass) = (33, 2, true, -1));
        k.edit(|s| (s.volume, s.treble) = (20, 3));
        l.put_alarm(alarm_at(7, 30, "RINCON_L", 25));
        l.set_coordinator("RINCON_K", "RINCON_L");
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.is_empty(), "{}", p.text());
        assert!(p.text().contains("Nothing to change"));
    }

    #[test]
    fn no_account_data_goes_in_the_file() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let meta = "<DIDL-Lite><item id=\"x\"><dc:title>Rise &amp; Shine</dc:title><desc>SA_RINCON519_SECRETTOKEN</desc></item></DIDL-Lite>";
        l.put_alarm(Alarm { program_uri: "x-sonosapi-hls-static:abc?sid=204&sn=7&token=SECRET123".into(), program_meta: meta.into(), ..alarm_at(6, 45, "RINCON_L", 12) });
        let taken = take(&[&l, &k], &l, &store, 5).unwrap();
        let text = encode(&taken.backup);
        for forbidden in ["SECRET", "SA_RINCON", "x-sonosapi", "DIDL", "token", "sid=", "http"] {
            assert!(!text.contains(forbidden), "{forbidden} in:\n{text}");
        }
        assert!(text.contains("chime = no") && text.contains("plays = Rise & Shine"), "{text}");
        // put back, it is a chime alarm, and the person is told to set the music again
        let (l2, k2) = (living(), kitchen());
        let p = plan(&decode(&text).unwrap(), &[&l2, &k2], &l2, &store);
        assert!(p.text().contains("It played Rise & Shine") && p.text().contains("Sonos chime"), "{}", p.text());
        assert!(apply_now(&p, &[&l2, &k2], &l2, &store).is_ok());
        let made = &l2.stored_alarms()[0];
        assert_eq!((made.program_uri.as_str(), made.program_meta.as_str()), (CHIME, ""));
    }

    #[test]
    fn a_room_that_cannot_be_read_is_named_and_left_out_and_no_rooms_is_an_error() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        k.fail_reads(true);
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.backup.rooms.len(), 1);
        assert_eq!(taken.problems.len(), 1);
        assert!(taken.problems[0].contains("Kitchen could not be read"), "{:?}", taken.problems);
        l.fail_reads(true);
        let err = take(&[&l, &k], &l, &store, 1).unwrap_err().to_string();
        assert!(err.contains("No room could be read"), "{err}");
    }

    #[test]
    fn what_cannot_be_read_is_left_out_with_a_sentence_and_unknown_groups_are_never_undone() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        l.fail_coordinator(true);
        l.refuse_alarms(true);
        store.fail_pin_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        store.fail_auto_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.problems.len(), 4, "{:?}", taken.problems);
        assert!(taken.backup.rooms.iter().all(|r| r.group == Grouping::Unknown) && taken.backup.rules.is_none() && taken.backup.pins.is_none());
        // a restore of that, onto rooms that are grouped now, leaves the groups alone
        let (l2, k2) = (living(), kitchen());
        l2.set_coordinator("RINCON_K", "RINCON_L");
        let p = plan(&decode(&encode(&taken.backup)).unwrap(), &[&l2, &k2], &l2, &MemStore::default());
        assert!(!p.text().contains("leaves its group") && !p.text().contains("joins"), "{}", p.text());
        // and pins that could not be read are not "no pins": the pins a person has now stay
        let keep = MemStore::default();
        keep.save_pins(&["Den".to_string()]).unwrap();
        keep.save_auto(&AutoFile::from_text("switch on\nany 21:00-23:00 late")).unwrap();
        let p = plan(&decode(&encode(&taken.backup)).unwrap(), &[&l2, &k2], &l2, &keep);
        assert!(!p.text().contains("Pinned rooms") && !p.text().contains("Automatic rules"), "{}", p.text());
        assert!(apply_now(&p, &[&l2, &k2], &l2, &keep).is_ok());
        assert_eq!(keep.load_pins().unwrap(), ["Den"]);
        assert_eq!(keep.load_auto().unwrap().rules.len(), 1);
    }

    #[test]
    fn what_a_real_speaker_can_send_never_makes_a_file_that_cannot_be_read() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        // an alarm with an empty volume, and one with a word the file can't hold
        l.put_alarm(Alarm { volume: String::new(), ..alarm_at(7, 0, "RINCON_L", 20) });
        l.put_alarm(Alarm { id: "6".into(), play_mode: "SHUFFLE NOREPEAT".into(), ..alarm_at(8, 0, "RINCON_L", 20) });
        l.put_alarm(Alarm { id: "7".into(), ..alarm_at(9, 0, "RINCON_L", 20) });
        // a rule that names many rooms, longer than a name may be
        let long = format!("any 06:55-07:30 +lead {}", (0..12).map(|i| format!("Room number {i}")).collect::<Vec<_>>().join(", "));
        assert!(long.chars().count() > 150);
        store.save_auto(&AutoFile::from_text(&long)).unwrap();
        // a room with no name
        let nameless = FakeSpeaker::with_player(player("", "RINCON_Z"));
        let taken = take(&[&l, &k, &nameless], &l, &store, 9).unwrap();
        let text = encode(&taken.backup);
        let again = decode(&text).expect("what take writes can be read");
        assert_eq!(again, taken.backup);
        assert_eq!(taken.backup.alarms.len(), 1, "only the alarm the file can hold");
        assert!(taken.problems.iter().any(|p| p.contains("left out of the backup: 2")), "{:?}", taken.problems);
        assert_eq!(again.rules.unwrap().lines[0], AutoFile::from_text(&long).rules[0].to_line(), "the rule is whole");
        assert_eq!(again.rooms[2].name, "RINCON_Z");
        // and a backup that could not be read back is never written
        let files = MemFiles::default();
        let mut broken = taken.backup.clone();
        broken.alarms[0].volume = "loud".into();
        assert!(save(&files, Path::new("b.txt"), &broken).is_err());
        assert!(files.get("b.txt").is_none());
    }

    #[test]
    fn more_rules_than_a_backup_holds_are_left_out_and_said_not_refused_as_damaged() {
        let (l, store) = (living(), MemStore::default());
        let many = (0..=backup::MAX_RULES).map(|i| format!("any {:02}:{:02}-23:59 late", i / 60, i % 60)).collect::<Vec<_>>().join("\n");
        store.save_auto(&AutoFile::from_text(&many)).unwrap();
        assert_eq!(store.load_auto().unwrap().rules.len(), backup::MAX_RULES + 1, "the rules are all kept");
        let taken = take(&[&l], &l, &store, 9).unwrap();
        assert!(taken.backup.rules.is_none());
        assert!(taken.problems.iter().any(|p| p.contains("more than 500 automatic rules")), "{:?}", taken.problems);
        let files = MemFiles::default();
        save(&files, Path::new("b.txt"), &taken.backup).expect("a backup without the rules is written");
        // the most that fit still go in
        store.save_auto(&AutoFile::from_text(&many.lines().take(backup::MAX_RULES).collect::<Vec<_>>().join("\n"))).unwrap();
        let taken = take(&[&l], &l, &store, 9).unwrap();
        assert_eq!(taken.backup.rules.as_ref().unwrap().lines.len(), backup::MAX_RULES);
        save(&files, Path::new("c.txt"), &taken.backup).unwrap();
    }

    #[test]
    fn a_profile_named_like_a_windows_device_comes_back_on_a_mac_and_is_left_out_and_said_on_windows() {
        let (mut b, store) = made();
        b.profiles.push(("aux".into(), vec![(Setting::Bass, Value::Level(1))]));
        let steps = |windows: bool| {
            let mut plan = Plan::default();
            plan_local_on(&mut plan, &b, &store, &[], windows);
            plan
        };
        let mac = steps(false);
        assert!(mac.steps.iter().any(|s| matches!(s, Step::Profile { name, .. } if name == "aux")) && mac.warnings.is_empty(), "{:?}", mac.warnings);
        let win = steps(true);
        assert!(!win.steps.iter().any(|s| matches!(s, Step::Profile { name, .. } if name == "aux")));
        assert_eq!(win.warnings.len(), 1);
        assert!(win.warnings[0].contains("'aux'") && win.warnings[0].contains("Windows keeps that name") && win.warnings[0].contains("Everything else"), "{:?}", win.warnings);
        assert_eq!(win.steps.len(), mac.steps.len() - 1, "the other profile, the pins and the rules are still planned");
        // taking a backup on a Mac keeps such a profile (it was made before the name was refused)
        store.save_profile("nul", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        let (l, k) = (living(), kitchen());
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.backup.profiles.iter().any(|(n, _)| n == "nul"), !cfg!(windows), "{:?}", taken.problems);
    }

    #[test]
    fn a_profile_with_a_name_the_file_cannot_hold_is_left_out_and_said() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        store.save_profile("a/b", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        store.save_profile("fine one", &vec![(Setting::Bass, Value::Level(1))]).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.backup.profiles.len(), 1);
        assert!(taken.problems[0].contains("'a/b'"), "{:?}", taken.problems);
        assert!(decode(&encode(&taken.backup)).is_ok());
    }

    #[test]
    fn every_change_of_the_volume_shows_with_its_old_and_new_value() {
        let (mut b, _) = made();
        b.rooms[0].settings.iter_mut().find(|(s, _)| *s == Setting::Volume).unwrap().1 = Value::Level(80);
        let (l, k, store) = wrecked();
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.text().contains("Living room: volume from 50 to 80"), "{}", p.text());
    }

    #[test]
    fn a_restore_puts_back_the_speech_level_kept_while_off_even_when_the_room_is_off_too() {
        let (mut b, _) = made();
        let speech = |b: &mut Backup, v: Speech| match b.rooms[0].settings.iter_mut().find(|(s, _)| *s == Setting::Speech) {
            Some(slot) => slot.1 = Value::Speech(v),
            None => b.rooms[0].settings.push((Setting::Speech, Value::Speech(v))),
        };
        let (l, k, store) = wrecked();
        l.edit(|s| s.speech = Speech::OffAt(2));
        speech(&mut b, Speech::OffAt(4));
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.steps.iter().any(|s| matches!(s, Step::Set { setting: Setting::Speech, .. })), "{}", p.text());
        assert!(p.text().contains("Living room: speech enhancement stays off, and gets back the level the backup kept"), "{}", p.text());
        assert!(!p.text().contains("from off to off") && !p.text().contains("off:"), "{}", p.text());
        // a backup that says plain off has no level to put back
        speech(&mut b, Speech::Off);
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(!p.steps.iter().any(|s| matches!(s, Step::Set { setting: Setting::Speech, .. })), "{}", p.text());
    }

    #[test]
    fn the_preview_lists_the_rules_and_the_values_of_a_profile() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let text = plan(&b, &[&l, &k], &l, &store).text();
        assert!(text.contains("      tv 22:00-07:00 late"), "{text}");
        assert!(text.contains("From the backup:") && text.contains("bass") && text.contains("+2"), "{text}");
    }

    #[test]
    fn the_preview_leaves_out_what_an_old_profile_holds_and_no_profile_uses_any_more() {
        let old = vec![(Setting::Volume, Value::Level(80)), (Setting::Bass, Value::Level(2)), (Setting::Light, Value::On(false)), (Setting::Lock, Value::On(true))];
        let step = Step::Profile { name: "evening".into(), sound: old.clone(), old: Some(old.clone()) };
        let text = step.detail().join("\n");
        assert!(text.contains("bass") && !text.contains("volume") && !text.contains("80"), "{text}");
        // nothing left: it says so, and does not print an empty list
        let only_volume = vec![(Setting::Volume, Value::Level(80))];
        let step = Step::Profile { name: "evening".into(), sound: only_volume.clone(), old: None };
        let text = step.detail().join("\n");
        assert!(text.contains("Nothing in it is used any more") && !text.contains("80") && !text.contains("From the backup"), "{text}");
    }

    #[test]
    fn a_room_is_not_joined_to_a_room_that_is_playing_and_it_is_named_with_what_to_type() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        l.edit(|s| s.transport = "PLAYING".into());
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.text().contains("is not joined to a room that is playing"), "{}", p.text());
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok());
        assert!(k.changes().is_empty(), "no join: that would start sound in the kitchen");
        let text = report.text();
        assert!(text.contains("Kitchen was not joined to Living room because Living room's group is playing") && text.contains(&format!("sonostune --room {} group {}", crate::app::regroup::shell_word("Kitchen"), crate::app::regroup::shell_word("Living room"))), "{text}");
        // a lead that is stopped or paused can be joined, and one that can't say is treated as playing
        assert!(!super::plays(&living()));
        l.edit(|s| s.transport = "PAUSED_PLAYBACK".into());
        assert!(!super::plays(&l));
        l.edit(|s| s.transport = "TRANSITIONING".into());
        assert!(super::plays(&l));
    }

    #[test]
    fn the_second_press_waits_when_things_are_being_put_back_and_leaves_when_nothing_was_written() {
        use super::{Press, Stopper};
        let before = Stopper::default();
        assert_eq!(before.press(), Press::Stopping);
        assert_eq!(before.press(), Press::Leave, "nothing was written: leaving loses nothing");
        // so the first press must not promise a wait that only comes once something is written
        assert!(crate::i18n::msg!("cli-restore-stopping").contains("while things are being put back"));
        let writing = Stopper::default();
        assert!(!writing.has_written());
        writing.note_write();
        assert_eq!(writing.press(), Press::Stopping);
        assert_eq!(writing.press(), Press::StillPuttingBack, "leaving now would leave rooms half changed");
        assert_eq!(writing.press(), Press::StillPuttingBack, "and so would every press after it");
        assert!(writing.stopped());
    }

    #[test]
    fn a_room_with_a_rule_note_refuses_the_restore_and_nothing_is_written() {
        use crate::domain::note::{Job, Note};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        store
            .save_note(&Note { room: "RINCON_K".into(), name: "Kitchen".into(), since: 1, job: Job::Auto { before: vec![(Setting::Bass, Value::Level(1))], wrote: vec![(Setting::Bass, Value::Level(3))], group: None, played: None } })
            .unwrap();
        let p = plan(&b, &rooms, &l, &store);
        assert!(!p.can_apply(), "{}", p.text());
        assert!(p.refused().unwrap().contains("Automatic profiles have changed the sound of Kitchen"), "{}", p.text());
        assert!(p.text().starts_with("Automatic profiles"), "the preview says it first: {}", p.text());
        // even a plan that is applied anyway writes nothing
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.text().contains("Turn automatic profiles off"), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && k.writes().is_empty() && store.saved_profiles().is_empty());
    }

    #[test]
    fn a_note_of_any_job_in_a_room_refuses_the_restore_even_when_it_came_after_the_preview() {
        use crate::domain::note::{Fade, Job, Note};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        // the preview was made while the room was free; a fade left its note in the time the person took to say yes
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.can_apply(), "{}", p.text());
        store.save_note(&Note { room: "RINCON_K".into(), name: "Kitchen".into(), since: 1, job: Job::Fade(Fade { before: 20, low: 0, high: 20, started: false, restore: true }) }).unwrap();
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.text().contains("Something that was cut short has left Kitchen changed") && report.text().contains(&format!("sonostune recover --room {}", crate::app::regroup::shell_word("Kitchen"))), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && k.writes().is_empty() && l.stored_alarms().is_empty() && store.saved_profiles().is_empty());
        // and a preview made with the note there says so up front
        assert!(plan(&b, &rooms, &l, &store).refused().unwrap().contains("Kitchen"));
        // a note that can't be read is pending too
        store.clear_note("RINCON_K").unwrap();
        store.fail_note_reads.store(true, std::sync::atomic::Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && l.writes().is_empty() && k.writes().is_empty(), "{}", report.text());
    }

    #[test]
    fn the_background_service_is_asked_for_the_rooms_and_gets_them_back() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let (report, seen) = crate::app::service::with_service_standing_in(&store, &["RINCON_L", "RINCON_K"], || apply_now(&p, &rooms, &l, &store));
        assert!(report.is_ok(), "{}", report.text());
        assert!(seen.asked && seen.took_back);
    }

    #[test]
    fn a_room_that_something_else_holds_refuses_the_restore_and_the_locks_are_let_go_after() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let was = (l.state().sound(), k.state().sound());
        {
            // a measurement or a fade in the kitchen
            let _busy = store.lock_auto("RINCON_K").unwrap().got().expect("free");
            let report = apply_now(&p, &rooms, &l, &store);
            assert!(!report.is_ok() && report.text().contains("Kitchen is busy right now"), "{}", report.text());
            assert_eq!((l.state().sound(), k.state().sound()), was);
            assert!(l.writes().is_empty() && k.writes().is_empty() && l.stored_alarms().is_empty());
            assert!(store.lock_auto("RINCON_L").unwrap().got().is_some(), "the living room's lock was not kept by the refused restore");
        }
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok(), "{}", report.text());
        assert!(store.lock_auto("RINCON_L").unwrap().got().is_some() && store.lock_auto("RINCON_K").unwrap().got().is_some(), "both are free again");
    }

    fn ceiling_after_preview(store: &MemStore) {
        store.save_ceilings(&crate::domain::ceiling::with(&[], "RINCON_L", "Living room", Some(25))).unwrap();
    }

    #[test]
    fn a_restored_volume_stays_under_the_rooms_ceiling() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        // the backup has the living room at 33 and the kitchen at 20
        store.save_ceilings(&crate::domain::ceiling::with(&store.load_ceilings().unwrap(), "RINCON_L", "Living room", Some(25))).unwrap();
        let p = plan(&b, &rooms, &l, &store);
        let text = p.text();
        assert!(text.contains("Living room: volume from 50 to 25") && text.contains("Kitchen: volume from 5 to 20"), "the preview says what will be written: {text}");
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok(), "{}", report.text());
        assert_eq!((l.state().volume, k.state().volume), (25, 20), "the ceiling holds in one room and not in the other");
        // a ceiling set after the preview holds too: the write caps again
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.text().contains("Living room: volume from 50 to 33"), "{}", p.text());
        ceiling_after_preview(&store);
        assert!(apply_now(&p, &rooms, &l, &store).is_ok());
        assert_eq!(l.state().volume, 25);
        // a ceiling file that can't be read stops the step: nothing is written under a ceiling we can't see
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        store.fail_ceiling_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok(), "{}", report.text());
        assert_eq!((l.state().volume, k.state().volume), (50, 5));
    }

    #[test]
    fn a_rule_note_for_a_room_that_is_not_in_the_plan_does_not_refuse() {
        use crate::domain::note::{Job, Note};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store
            .save_note(&Note { room: "RINCON_OTHER".into(), name: "Den".into(), since: 1, job: Job::Auto { before: vec![(Setting::Bass, Value::Level(1))], wrote: vec![(Setting::Bass, Value::Level(3))], group: None, played: None } })
            .unwrap();
        assert!(plan(&b, &[&l, &k], &l, &store).can_apply());
    }

    #[test]
    fn a_stopper_that_is_blocked_writes_nothing_and_puts_back_what_was_written() {
        use std::sync::{atomic::AtomicBool, Arc};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        let flag = Arc::new(AtomicBool::new(true));
        let report = apply(&p, &rooms, &l, &store, &Stopper::blocked_by(flag.clone()));
        assert!(!report.is_ok() && report.untouched && report.text().starts_with("Stopped before anything was changed: A measurement started, so the restore stopped."), "{}", report.text());
        assert_eq!(report.not_done.len(), p.steps.len(), "the first step was not tried either: {:?}", report.not_done);
        // the same when the person left the app before the first step
        let report = apply(&p, &rooms, &l, &store, &Stopper::default().left_by(flag.clone()));
        assert!(report.untouched && report.text().starts_with("Stopped before anything was changed: You left the app"), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && store.saved_profiles().is_empty());
        // not blocked: it goes through
        flag.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(apply(&p, &rooms, &l, &store, &Stopper::blocked_by(flag)).is_ok());
    }

    #[test]
    fn a_restore_whose_person_left_the_app_writes_nothing_more_and_puts_back_what_it_wrote() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        // left before the first write
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let report = apply(&p, &rooms, &l, &store, &Stopper::blocked_by(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))).left_by(flag.clone()));
        assert!(!report.is_ok() && report.text().contains("You left the app"), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && store.saved_profiles().is_empty() && store.load_pins().unwrap().is_empty());
        // left after the first write: what was written is put back
        let after = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let set = after.clone();
        l.on_write(move || set.store(true, std::sync::atomic::Ordering::SeqCst));
        let report = apply(&p, &rooms, &l, &store, &Stopper::default().left_by(after));
        assert!(!report.is_ok() && report.text().contains("You left the app"), "{}", report.text());
        assert!(!l.writes().is_empty(), "something was written before the person left");
        assert_eq!((l.state().sound(), k.state().sound()), was, "everything written was put back");
        assert!(store.saved_profiles().is_empty() && store.load_pins().unwrap().is_empty() && store.load_auto().unwrap().rules.is_empty());
        // not left: it goes through
        flag.store(false, std::sync::atomic::Ordering::SeqCst);
        l.on_write(|| {});
        assert!(apply(&p, &rooms, &l, &store, &Stopper::default().left_by(flag)).is_ok());
    }

    #[test]
    fn the_first_write_is_marked_before_the_stop_is_checked_so_a_press_in_between_waits() {
        use super::{Press, Stopper};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let stop = Stopper::default();
        assert_eq!(stop.press(), Press::Stopping);
        let _ = apply(&p, &rooms, &l, &store, &stop);
        assert!(stop.has_written(), "marked before the check, so a second press never leaves in between");
        assert_eq!(stop.press(), Press::StillPuttingBack);
    }

    #[test]
    fn the_preview_shows_the_rules_you_have_now_above_the_ones_from_the_backup() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_auto(&AutoFile::from_text("switch on\nmusic 08:00-09:00 morning")).unwrap();
        let text = plan(&b, &[&l, &k], &l, &store).text();
        let (now, from) = (text.find("Your rules now, which are replaced:").unwrap(), text.find("Rules from the backup:").unwrap());
        assert!(now < from && text.find("music 08:00-09:00 morning").unwrap() < from && text.find("tv 22:00-07:00 late").unwrap() > from, "{text}");
    }

    #[test]
    fn a_panic_after_a_write_took_effect_puts_that_write_back_too() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        // the speaker takes the treble and then the program panics: that step is not in the finished list yet
        k.panic_after_writing(Setting::Treble);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| apply_now(&p, &rooms, &l, &store)));
        assert!(caught.is_err(), "the panic goes on");
        assert_eq!(k.state().sound(), was.1, "the half written treble is back too");
        assert_eq!(l.state().sound(), was.0);
    }

    #[test]
    fn a_profile_that_exists_shows_its_values_now_next_to_the_backup_ones() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_profile("evening", &vec![(Setting::Bass, Value::Level(-4))]).unwrap();
        let text = plan(&b, &[&l, &k], &l, &store).text();
        assert!(text.contains("It has now:") && text.contains("-4") && text.contains("From the backup:") && text.contains("+2"), "{text}");
    }

    #[test]
    fn a_room_is_not_joined_when_the_group_it_would_join_really_plays_even_if_the_named_lead_is_stopped() {
        let (b, _) = made();
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let mut b = b;
        // the living room is stopped, but it follows the kitchen, which plays: joining it joins the kitchen's group
        b.rooms[0].group = Grouping::Unknown;
        l.set_coordinator("RINCON_L", "RINCON_K");
        k.edit(|s| s.transport = "PLAYING".into());
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok());
        assert!(k.changes().is_empty() && l.changes().is_empty(), "no join: the group plays");
        assert!(report.text().contains("Kitchen was not joined to Living room"), "{}", report.text());
    }

    #[test]
    fn an_alarm_that_differs_in_any_field_is_not_the_one_already_there() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        // same time and room, but another volume
        l.put_alarm(alarm_at(7, 30, "RINCON_L", 10));
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(!p.text().contains("already there"), "{}", p.text());
        assert!(apply_now(&p, &rooms, &l, &store).is_ok());
        assert_eq!(l.stored_alarms().len(), 2, "the changed alarm stays and the backup's alarm is added");
    }

    #[test]
    fn a_room_whose_lead_must_join_another_room_first_is_left_for_the_next_run_and_said() {
        let mut b = made().0;
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let den = FakeSpeaker::with_player(player("Den", "RINCON_D")).with_model("Sonos Five").without_surrounds_or_sub().stopped();
        let mut entry = b.rooms[1].clone();
        (entry.id, entry.name) = ("RINCON_D".into(), "Den".into());
        // the kitchen follows the den, and the den follows the living room: the den has to join first
        b.rooms[0].group = Grouping::Unknown;
        b.rooms[1].group = Grouping::Follows("RINCON_D".into());
        entry.group = Grouping::Follows("RINCON_L".into());
        b.rooms.push(entry);
        let rooms: [&dyn Speaker; 3] = [&l, &k, &den];
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.text().contains("Den joins Living room") && !p.text().contains("Kitchen joins Den"), "{}", p.text());
        assert!(p.text().contains("Kitchen") && p.text().contains("Den has to join another room first"), "{}", p.text());
        assert!(apply_now(&p, &rooms, &l, &store).is_ok());
        assert!(k.changes().is_empty(), "the kitchen waits for the next run");
        assert_eq!(den.changes().len(), 1);
    }

    #[test]
    fn a_panic_in_the_middle_puts_everything_back() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        // only the kitchen's volume differs, so the living room has nothing that panics
        l.edit(|s| s.volume = 33);
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        k.panic_on_volume(true);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| apply_now(&p, &rooms, &l, &store)));
        assert!(caught.is_err(), "the panic goes on");
        assert_eq!(l.state().sound(), was.0, "the living room is back as it was");
        assert!(l.stored_alarms().is_empty() && store.load_pins().unwrap().is_empty());
    }

    #[test]
    fn stopping_it_puts_back_what_was_written_and_does_not_go_on() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        let stop = Stopper::default();
        stop.press();
        let report = apply(&p, &rooms, &l, &store, &stop);
        assert!(!report.is_ok() && report.text().contains("You stopped the restore"), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && store.saved_profiles().is_empty());
    }

    #[test]
    fn a_write_that_failed_halfway_is_put_back_to_what_was_read_before() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        // the speaker takes the write and then answers with an error
        k.fail_after_writing(Setting::Treble);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!(k.state().treble, -2, "the treble the failed write changed is back");
        assert!(report.put_back.iter().any(|s| s.contains("treble")), "{:?}", report.put_back);
    }

    #[test]
    fn a_house_where_no_room_of_the_backup_is_there_restores_nothing() {
        let (b, store) = made();
        let (other, _) = (FakeSpeaker::with_player(player("Den", "RINCON_D")), 0);
        let p = plan(&b, &[&other], &other, &store);
        assert!(p.nothing_restorable() && !p.can_apply());
        assert!(p.text().contains("None of the rooms in this backup can be used") && p.text().contains("sonostune rooms"), "{}", p.text());
    }

    #[test]
    fn an_automatic_rule_in_force_does_not_leak_its_values_into_the_backup() {
        use crate::domain::note::{Job, Note};
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        // the rule switched bass to 5 and treble to 4; before it they were -1 and 0. Someone then moved the treble to 2.
        l.edit(|s| (s.bass, s.treble) = (5, 2));
        store
            .save_note(&Note { room: "RINCON_L".into(), name: "Living room".into(), since: 1, job: Job::Auto { before: vec![(Setting::Bass, Value::Level(-1)), (Setting::Treble, Value::Level(0))], wrote: vec![(Setting::Bass, Value::Level(5)), (Setting::Treble, Value::Level(4))], group: None, played: None } })
            .unwrap();
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        let room = &taken.backup.rooms[0];
        let get = |s: Setting| room.settings.iter().find(|(k, _)| *k == s).unwrap().1;
        assert_eq!(get(Setting::Bass), Value::Level(-1), "the sound from before the rule");
        assert_eq!(get(Setting::Treble), Value::Level(2), "a change made since is kept");
    }

    #[test]
    fn a_room_that_is_being_measured_is_said() {
        use crate::domain::note::Note;
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let measure = crate::domain::note::Measure { volume: 30, set_volume: 20, change: crate::domain::Change::trueplay(), was: Value::On(true), null: false, media: None, named: None, open_setting: false, only_setting: false, fallback: String::new(), ours: None, group: None };
        store.save_note(&Note { room: "RINCON_L".into(), name: "Living room".into(), since: 1, job: crate::domain::note::Job::Measure(Box::new(measure)) }).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert!(taken.problems.iter().any(|p| p.contains("is being measured")), "{:?}", taken.problems);
    }

    #[test]
    fn nothing_to_change_is_not_said_when_rooms_were_skipped() {
        let (b, store) = made();
        let l = living();
        let p = plan(&b, &[&l], &l, &store);
        let text = p.text();
        assert!(text.contains("Kitchen: not on the network now"), "{text}");
        assert!(!text.contains("Everything is already as it is"), "{text}");
    }

    #[test]
    fn the_rules_are_written_but_the_automatic_switch_is_left_as_it_is_and_said() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        assert!(b.rules.as_ref().unwrap().on, "the backup had automatic profiles on");
        store.save_auto(&AutoFile::from_text("switch off\nany 01:00-02:00 late")).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.text().contains("The backup had automatic profiles on") && p.text().contains("Turn them on yourself"), "{}", p.text());
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok() && report.text().contains("Turn them on yourself"), "{}", report.text());
        let after = store.load_auto().unwrap();
        assert!(!after.on, "the switch stays off");
        assert!(after.to_text().contains("tv 22:00-07:00 late") && !after.to_text().contains("01:00-02:00"), "the rules are the backup's: {}", after.to_text());
        // the switch was on already: nothing to say, and it stays on
        let store2 = MemStore::default();
        store2.save_auto(&AutoFile::from_text("switch on\nany 01:00-02:00 late")).unwrap();
        let q = plan(&b, &rooms, &l, &store2);
        assert!(!q.text().contains("Turn them on yourself"), "{}", q.text());
        assert!(apply_now(&q, &rooms, &l, &store2).is_ok() && store2.load_auto().unwrap().on);
    }

    #[test]
    fn the_rules_are_not_written_while_another_sonostune_has_the_rules_file() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        store.foreign.lock().unwrap().push(crate::app::ports::AUTO_LIST.to_string());
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok(), "{}", report.text());
        assert!(store.load_auto().unwrap().rules.is_empty(), "nothing was written");
    }

    #[test]
    fn rules_edited_by_hand_after_the_preview_are_the_ones_put_back_on_a_failure_and_keep_their_switch() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        store.save_auto(&AutoFile::from_text("switch off\nany 01:00-02:00 late")).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        // the person edits the rules in a terminal while the dialog is open, and switches them on
        let edited = AutoFile::from_text("switch on\nany 03:00-04:00 late");
        store.save_auto(&edited).unwrap();
        // the group step fails after the rules were written, so the rules are rolled back
        k.fail_join(true);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok(), "{}", report.text());
        assert_eq!(store.load_auto().unwrap().to_text(), edited.to_text(), "the edit is back, not the rules the preview saw");
        // and a restore that works keeps the switch as it is now
        let (l2, k2, store2) = wrecked();
        store2.save_auto(&AutoFile::from_text("switch off\nany 01:00-02:00 late")).unwrap();
        let rooms2: [&dyn Speaker; 2] = [&l2, &k2];
        let p2 = plan(&b, &rooms2, &l2, &store2);
        store2.save_auto(&edited).unwrap();
        assert!(apply_now(&p2, &rooms2, &l2, &store2).is_ok());
        let after = store2.load_auto().unwrap();
        assert!(after.on && after.to_text().contains("tv 22:00-07:00 late"), "{}", after.to_text());
    }

    #[test]
    fn a_note_that_appears_between_the_plan_and_the_write_refuses_and_writes_nothing() {
        use crate::domain::note::{Job, Note};
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let was = (l.state().sound(), k.state().sound());
        let p = plan(&b, &rooms, &l, &store);
        assert!(p.can_apply() && p.refused().is_none());
        // a rule takes the living room while the dialog is open
        store
            .save_note(&Note { room: "RINCON_L".into(), name: "Living room".into(), since: 1, job: Job::Auto { before: vec![(Setting::Bass, Value::Level(1))], wrote: vec![(Setting::Bass, Value::Level(3))], group: None, played: None } })
            .unwrap();
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.text().contains("Automatic profiles have changed the sound of Living room"), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(l.writes().is_empty() && k.writes().is_empty() && store.saved_profiles().is_empty() && store.load_pins().unwrap().is_empty());
    }

    #[test]
    fn rooms_leave_their_group_before_others_join() {
        let mut b = made().0;
        // the living room and the kitchen swap places: the kitchen leads and the living room follows it
        b.rooms[0].group = Grouping::Follows("RINCON_K".into());
        b.rooms[1].group = Grouping::Alone;
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        l.set_coordinator("RINCON_K", "RINCON_L");
        let p = plan(&b, &[&l, &k], &l, &store);
        let text = p.text();
        let (leave, join) = (text.find("Kitchen leaves its group").unwrap(), text.find("Living room joins Kitchen").unwrap());
        assert!(leave < join, "{text}");
    }

    #[test]
    fn a_room_changed_since_the_preview_is_put_back_to_what_it_was_when_the_write_began() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        // someone turns the kitchen's bass up while the dialog is open
        k.edit(|s| s.bass = 9);
        k.fail_writes_of(Setting::Treble);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!(k.state().bass, 9, "put back to what it was when the write began, not to what the preview saw");
    }

    #[test]
    fn a_room_that_has_to_leave_its_group_leaves_it() {
        let (b, _) = made();
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        // in the backup the living room led and the kitchen followed; now the living room follows the kitchen
        l.set_coordinator("RINCON_L", "RINCON_K");
        l.edit(|s| (s.volume, s.sub, s.night, s.bass) = (33, 2, true, -1));
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.text().contains("Living room leaves its group"), "{}", p.text());
        assert!(apply_now(&p, &[&l, &k], &l, &store).is_ok());
        assert_eq!(l.changes(), ["leave"]);
    }

    #[test]
    fn a_backup_is_saved_to_a_new_file_and_never_over_one() {
        let (b, _) = made();
        let files = MemFiles::default();
        let path = Path::new("sonostune-backup.txt");
        save(&files, path, &b).unwrap();
        assert_eq!(load(&files, path).unwrap(), b);
        let taken = files.get("sonostune-backup.txt").unwrap();
        let err = save(&files, path, &Backup::default()).unwrap_err().to_string();
        assert!(err.contains("There is already a file called sonostune-backup.txt") && err.contains("Pick another name"), "{err}");
        assert_eq!(files.get("sonostune-backup.txt").unwrap(), taken, "the first file is untouched");
        assert!(load(&files, Path::new("nope.txt")).unwrap_err().to_string().contains("Couldn't read nope.txt"));
        files.put("junk.txt", "hello");
        assert!(load(&files, Path::new("junk.txt")).unwrap_err().to_string().contains("isn't a sonostune backup"));
        assert!(is_default(path) && !is_default(Path::new("other.txt")));
    }

    fn scene(name: &str, vol: i64) -> Scene {
        Scene { name: name.into(), rooms: vec![crate::domain::scene::SceneRoom { uuid: "RINCON_L".into(), room: "Living room".into(), volume: Some(vol) }], profile: Some("music".into()), favourite: None }
    }

    /// `made()` with scenes taken too: Dinner and Quiet.
    fn made_with_scenes() -> Backup {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        store.save_scenes(&[scene("Dinner", 25), scene("Quiet", 5)]).unwrap();
        l.set_coordinator("RINCON_K", "RINCON_L");
        let taken = take(&[&l, &k], &l, &store, 1_000).unwrap();
        assert!(taken.problems.is_empty(), "{:?}", taken.problems);
        taken.backup
    }

    #[test]
    fn scenes_are_in_the_backup_with_their_rooms_and_a_house_with_none_says_so() {
        let b = made_with_scenes();
        assert_eq!(b.scenes, Some(vec![scene("Dinner", 25), scene("Quiet", 5)]));
        assert_eq!(decode(&encode(&b)).unwrap(), b);
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        assert_eq!(take(&[&l, &k], &l, &store, 1).unwrap().backup.scenes, Some(Vec::new()), "no scenes is said, not left out");
    }

    #[test]
    fn scenes_that_cannot_be_read_or_kept_whole_are_a_problem_and_never_no_scenes() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        store.save_scenes(&[scene("Dinner", 25)]).unwrap();
        store.fail_scene_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.backup.scenes, None);
        assert!(taken.problems.iter().any(|p| p.contains("scenes could not be read")), "{:?}", taken.problems);
        assert!(!encode(&taken.backup).contains("[scenes]"));
        // one scene that does not fit is named; the others are kept
        store.fail_scene_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        let long = Scene { favourite: Some("x".repeat(200)), ..scene("Long", 5) };
        store.save_scenes(&[scene("Dinner", 25), long]).unwrap();
        let taken = take(&[&l, &k], &l, &store, 1).unwrap();
        assert_eq!(taken.backup.scenes, Some(vec![scene("Dinner", 25)]));
        assert!(taken.problems.iter().any(|p| p.contains("'Long'")), "{:?}", taken.problems);
        assert!(decode(&encode(&taken.backup)).is_ok());
    }

    #[test]
    fn the_preview_says_which_scenes_are_added_replaced_and_stay_and_nothing_is_written_by_looking() {
        let b = made_with_scenes();
        let (l, k, store) = wrecked();
        // here: Dinner differs, Quiet is the same, Garden only exists here
        store.save_scenes(&[scene("dinner", 40), scene("Quiet", 5), scene("Garden", 10)]).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let mut b = b;
        b.scenes.as_mut().unwrap().push(scene("Party", 60));
        let p = plan(&b, &rooms, &l, &store);
        let text = p.text();
        assert!(text.contains("Scenes: add 1, replace 1") && text.contains("New here: Party: Living room at 60.") && text.contains("Replaced by the one in the backup: Dinner: Living room at 25.") && text.contains("You have now: dinner: Living room at 40.") && text.contains("Left as they are: Quiet, Garden"), "{text}");
        assert_eq!(store.load_scenes().unwrap().len(), 3, "looking changed nothing");
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.is_ok(), "{}", report.text());
        let now = store.load_scenes().unwrap();
        // replaced where it was, new last, the one only here still there
        assert_eq!(now.iter().map(|s| (s.name.as_str(), s.rooms[0].volume)).collect::<Vec<_>>(), [("Dinner", Some(25)), ("Quiet", Some(5)), ("Garden", Some(10)), ("Party", Some(60))]);
        // again: nothing to do for the scenes
        assert!(!plan(&b, &rooms, &l, &store).text().contains("Scenes:"));
    }

    /// A file from somebody else: the scene of the same name as an own one, every room loud, a favourite that starts, and the id of
    /// the living room under the name Garage. The person has to see all of it before the yes.
    fn hostile() -> Scene {
        let room = |uuid: &str, name: &str| crate::domain::scene::SceneRoom { uuid: uuid.into(), room: name.into(), volume: Some(100) };
        Scene { name: "Dinner".into(), rooms: vec![room("RINCON_L", "Garage"), room("RINCON_K", "Kitchen")], profile: Some("music".into()), favourite: Some("Loud Radio".into()) }
    }

    #[test]
    fn the_preview_shows_what_a_scene_from_the_file_does_and_what_it_replaces() {
        let (l, k, store) = wrecked();
        store.save_scenes(&[scene("Dinner", 20), scene("Garden", 10)]).unwrap();
        let mut b = made_with_scenes();
        b.scenes = Some(vec![hostile(), scene("Garden", 10)]);
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let text = plan(&b, &rooms, &l, &store).text();
        assert!(text.contains("Scenes: add 0, replace 1"), "{text}");
        assert!(text.contains("Replaced by the one in the backup: Dinner: Living room at 100 and Kitchen at 100 play together. Sound profile: music. Favourite: Loud Radio."), "{text}");
        assert!(text.contains("You have now: Dinner: Living room at 20. Sound profile: music."), "{text}");
        assert!(!text.contains("Garage"), "the room that changes is the one that is here: {text}");
        assert!(text.contains("Left as they are: Garden"), "{text}");
        let nl = crate::i18n::tests::in_language("nl", || plan(&b, &rooms, &l, &store).text());
        assert!(nl.contains("Vervangen door die uit de back-up: Dinner: Living room op 100") && nl.contains("Je hebt nu: Dinner:") && !nl.contains("Garage"), "{nl}");
        // a room that is not here keeps the name the file gives it, and a scene that is new says what it does too
        b.scenes = Some(vec![Scene { name: "Party".into(), rooms: vec![crate::domain::scene::SceneRoom { uuid: "RINCON_GONE".into(), room: "Barn".into(), volume: None }], profile: None, favourite: Some("Jazz".into()) }]);
        let text = plan(&b, &rooms, &l, &store).text();
        assert!(text.contains("New here: Party: Barn (volume fixed). Favourite: Jazz."), "{text}");
    }

    #[test]
    fn fifty_scenes_in_the_preview_are_all_there_with_one_line_each_for_new_ones_and_two_for_replaced_ones() {
        let (l, k, store) = wrecked();
        let here: Vec<Scene> = (0..25).map(|i| scene(&format!("Own{i}"), 20)).collect();
        store.save_scenes(&here).unwrap();
        let from: Vec<Scene> = (0..25).map(|i| scene(&format!("Own{i}"), 100)).chain((0..25).map(|i| scene(&format!("New{i}"), 100))).collect();
        let mut b = made_with_scenes();
        b.scenes = Some(from);
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let text = p.text();
        for i in 0..25 {
            assert!(text.contains(&format!("New here: New{i}: Living room at 100.")), "New{i} left out");
            assert!(text.contains(&format!("Replaced by the one in the backup: Own{i}: Living room at 100.")) && text.contains(&format!("You have now: Own{i}: Living room at 20.")), "Own{i} left out");
        }
        // 25 new, 50 for the replaced, the count line and the notes: no cap anywhere
        assert!(text.lines().filter(|l| l.contains("Living room at")).count() >= 75, "{text}");
    }

    #[test]
    fn scenes_that_would_make_the_list_bigger_than_the_file_may_be_are_said_at_the_preview() {
        let (l, k, store) = wrecked();
        let fat = |name: String| Scene {
            name,
            rooms: (0..crate::domain::scene::MAX_ROOMS).map(|i| crate::domain::scene::SceneRoom { uuid: format!("{i:0>60}"), room: "R".repeat(40), volume: Some(5) }).collect(),
            profile: None,
            favourite: None,
        };
        let mut b = made_with_scenes();
        b.scenes = Some((0..40).map(|i| fat(format!("Fat{i}"))).collect());
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let text = p.text();
        assert!(text.contains("bigger than 64 KB") && !text.contains("Scenes: add"), "{text}");
        assert!(!p.steps.iter().any(|s| matches!(s, Step::Scenes { .. })));
        // a list that still fits is not refused
        b.scenes = Some((0..5).map(|i| fat(format!("Fat{i}"))).collect());
        assert!(plan(&b, &rooms, &l, &store).text().contains("Scenes: add 5"));
    }

    #[test]
    fn a_backup_from_before_scenes_and_a_backup_with_none_never_touch_the_scenes_here() {
        let (mut b, _) = made();
        let (l, k, store) = wrecked();
        store.save_scenes(&[scene("Garden", 10)]).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        for scenes in [None, Some(Vec::new())] {
            b.scenes = scenes;
            let p = plan(&b, &rooms, &l, &store);
            assert!(!p.text().contains("Scenes:"), "{}", p.text());
            assert!(apply_now(&p, &rooms, &l, &store).is_ok());
            assert_eq!(store.load_scenes().unwrap(), [scene("Garden", 10)]);
        }
    }

    #[test]
    fn scenes_that_would_not_fit_next_to_the_ones_here_are_said_and_left_alone() {
        let b = made_with_scenes();
        let (l, k, store) = wrecked();
        let full: Vec<Scene> = (0..crate::domain::scene::MAX_SCENES).map(|i| scene(&format!("S{i}"), 1)).collect();
        store.save_scenes(&full).unwrap();
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.text().contains("more than 50 scenes") && !p.text().contains("Scenes: add"), "{}", p.text());
        // a list that can't be read is not written over
        store.fail_scene_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(p.text().contains("scenes you have now could not be checked"), "{}", p.text());
    }

    #[test]
    fn a_failed_restore_puts_the_scenes_back_and_a_scene_saved_since_is_not_written_over() {
        let b = made_with_scenes();
        let (l, k, store) = wrecked();
        let was = vec![scene("Garden", 10), scene("Dinner", 40)];
        store.save_scenes(&was).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        // the scenes are written before the group step, which fails
        k.fail_join(true);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok());
        assert_eq!(store.load_scenes().unwrap(), was, "{}", report.text());
        assert!(report.put_back.iter().any(|s| s.contains("Scenes")), "{:?}", report.put_back);
        // the same, but the person saves a scene in a terminal after the restore wrote: that list is kept and the step is named
        let (l, k, store) = wrecked();
        store.save_scenes(&was).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let mut guard = Guard { log: Vec::new(), attempt: None, rooms: &rooms, clock: &l, store: &store };
        let wrote = merge_scenes(&was, b.scenes.as_ref().unwrap()).unwrap().to;
        store.save_scenes(&wrote).unwrap();
        guard.log.push(("Scenes".into(), Undo::Scenes { old: was.clone(), wrote: wrote.clone() }));
        let mut other = wrote.clone();
        other.push(scene("Mine", 1));
        store.save_scenes(&other).unwrap();
        let mut report = Report::default();
        roll_back(&mut report, std::mem::take(&mut guard.log), &rooms, &l, &store);
        assert_eq!(store.load_scenes().unwrap(), other, "a scene saved since stays");
        assert_eq!(report.stuck, ["Scenes"]);
        drop(p);
    }

    #[test]
    fn a_scene_with_a_long_room_name_is_the_same_as_its_shorter_copy_in_the_backup() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let mut long = scene("Dinner", 25);
        long.rooms[0].room = "L".repeat(60);
        store.save_scenes(std::slice::from_ref(&long)).unwrap();
        let b = take(&[&l, &k], &l, &store, 1).unwrap().backup;
        let p = plan(&b, &[&l, &k], &l, &store);
        assert!(!p.text().contains("Scenes:"), "nothing to replace: {}", p.text());
    }

    #[test]
    fn a_scene_saved_or_changed_after_the_preview_is_not_replaced_unasked() {
        let b = made_with_scenes();
        // (at the preview, after it, does the restore go on)
        for (before, after, goes_on) in [
            (vec![], vec![scene("dinner", 40)], false),
            (vec![scene("Dinner", 40)], vec![scene("Dinner", 41)], false),
            (vec![scene("Dinner", 40)], vec![scene("Dinner", 40), scene("Mine", 1)], true),
            (vec![scene("Dinner", 40)], vec![scene("Dinner", 25)], true),
            (vec![scene("Dinner", 40)], vec![], false),
        ] {
            let (l, k, store) = wrecked();
            store.save_scenes(&before).unwrap();
            let rooms: [&dyn Speaker; 2] = [&l, &k];
            let p = plan(&b, &rooms, &l, &store);
            store.save_scenes(&after).unwrap();
            let report = apply_now(&p, &rooms, &l, &store);
            assert_eq!(report.is_ok(), goes_on, "{after:?}: {}", report.text());
            let now = store.load_scenes().unwrap();
            if goes_on {
                assert!(now.contains(&scene("Dinner", 25)) && now.contains(&scene("Quiet", 5)), "{now:?}");
                assert_eq!(now.contains(&scene("Mine", 1)), after.contains(&scene("Mine", 1)));
            } else {
                assert_eq!(now, after);
                // looked at before the first write: nothing was written, so nothing is put back and the rooms are as they were
                assert!(report.put_back.is_empty() && report.stuck.is_empty() && report.written.is_empty(), "{report:?}");
                assert_eq!((l.read().unwrap().volume, k.read().unwrap().volume), (50, 5));
                assert!(l.stored_alarms().is_empty() && store.load_profile("evening").unwrap().is_none() && l.alarm_calls().is_empty(), "{:?}", l.alarm_calls());
                let words = if after.is_empty() { "'Dinner' was deleted" } else { "'Dinner' was saved or changed" };
                assert!(report.text().contains(words), "{}", report.text());
            }
        }
    }

    #[test]
    fn a_scene_changed_or_deleted_during_the_restore_puts_back_what_was_written() {
        let (mut b, _) = made();
        b.scenes = made_with_scenes().scenes;
        // (the list at the preview, the list when it changes in the middle of the restore, the words)
        for (before, during, words) in [
            (vec![], vec![scene("Dinner", 40)], "'Dinner' was saved or changed"),
            (vec![scene("Dinner", 40)], vec![scene("Dinner", 41)], "'Dinner' was saved or changed"),
            (vec![scene("Dinner", 40)], vec![], "'Dinner' was deleted"),
        ] {
            let (l, k, store) = wrecked();
            store.save_scenes(&before).unwrap();
            let rooms: [&dyn Speaker; 2] = [&l, &k];
            let p = plan(&b, &rooms, &l, &store);
            assert!(p.steps.iter().any(|s| matches!(s, Step::Scenes { .. })));
            // the person changes the scenes in a terminal right after the alarm is made: the first look has passed by then
            let racing = crate::app::fakes::Racing::after_create(&l, || store.save_scenes(&during).unwrap());
            let report = apply_now(&p, &rooms, &racing, &store);
            assert!(!report.is_ok() && report.text().contains(words), "{}", report.text());
            assert_eq!(store.load_scenes().unwrap(), during, "their change stays");
            // what was written before the scenes is back
            assert_eq!((l.read().unwrap().volume, k.read().unwrap().volume), (50, 5));
            assert!(l.stored_alarms().is_empty(), "the added alarm is taken away");
            assert_eq!(store.load_pins().unwrap(), Vec::<String>::new());
            assert_eq!(store.load_auto().unwrap().to_text(), MemStore::default().load_auto().unwrap().to_text(), "the rules are back");
            let said = |list: &[String], what: &str| list.iter().any(|s| s.contains(what));
            assert!(said(&report.put_back, "Add the alarm"), "{report:?}");
            // a new profile is left (harmless) and named
            assert!(said(&report.stuck, "evening"), "{report:?}");
        }
    }

    #[test]
    fn a_scene_looked_at_before_the_first_write_that_cannot_be_read_stops_the_restore_with_nothing_written() {
        let (mut b, _) = made();
        b.scenes = made_with_scenes().scenes;
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        store.fail_scene_loads.store(true, Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && report.put_back.is_empty() && report.stuck.is_empty(), "{report:?}");
        assert_eq!(l.read().unwrap().volume, 50);
        assert!(report.untouched && report.text().starts_with("Stopped before anything was changed: "), "{}", report.text());
    }

    #[test]
    fn a_restore_says_nothing_was_changed_only_when_that_is_sure() {
        let (b, _) = made();
        let first = |report: &Report| report.text().lines().next().unwrap_or_default().to_string();
        // stopped before the first step
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let stop = Stopper::default();
        stop.press();
        let report = apply(&p, &rooms, &l, &store, &stop);
        assert!(report.untouched && first(&report).starts_with("Stopped before anything was changed: You stopped"), "{}", report.text());
        assert_eq!(l.read().unwrap().volume, 50);
        // a room that something else holds: refused before the first step
        store.fail_locks.store(true, Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(report.untouched && first(&report).starts_with("Stopped before anything was changed: "), "{}", report.text());
        store.fail_locks.store(false, Ordering::SeqCst);
        // the first write fails: it may have done half, so that is not said, also when nothing could be named
        l.fail_all_writes(true);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok() && !report.untouched && first(&report).starts_with("Stopped halfway: "), "{}", report.text());
        // stopped during the first write, whether that write then works or fails: something was written, or may have been
        for fails in [false, true] {
            let (l, k, store) = wrecked();
            l.fail_all_writes(fails);
            let stop = std::sync::Arc::new(Stopper::default());
            let pressed = stop.clone();
            l.on_write(move || pressed.stop());
            let rooms: [&dyn Speaker; 2] = [&l, &k];
            let report = apply(&plan(&b, &rooms, &l, &store), &rooms, &l, &store, &stop);
            assert!(!report.is_ok() && !report.untouched && first(&report).starts_with("Stopped halfway: "), "{fails}: {}", report.text());
        }
    }

    #[test]
    fn a_panic_or_a_drop_of_the_guard_puts_the_scenes_back() {
        let (l, k, store) = wrecked();
        let was = vec![scene("Garden", 10)];
        store.save_scenes(&was).unwrap();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let wrote = vec![scene("Garden", 10), scene("Dinner", 25)];
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut guard = Guard { log: Vec::new(), attempt: None, rooms: &rooms, clock: &l, store: &store };
            store.save_scenes(&wrote).unwrap();
            guard.log.push(("Scenes".into(), Undo::Scenes { old: was.clone(), wrote: wrote.clone() }));
            panic!("a bug after the scenes were written");
        }));
        assert!(caught.is_err());
        assert_eq!(store.load_scenes().unwrap(), was);
    }

    #[test]
    fn a_stopped_or_blocked_restore_leaves_the_scenes_and_a_list_in_use_or_damaged_stops_the_restore() {
        let b = made_with_scenes();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let stop = Stopper::default();
        stop.press();
        assert!(!apply(&p, &rooms, &l, &store, &stop).is_ok());
        assert!(store.load_scenes().unwrap().is_empty());
        let flag = std::sync::Arc::new(AtomicBool::new(true));
        assert!(!apply(&p, &rooms, &l, &store, &Stopper::blocked_by(flag)).is_ok());
        assert!(store.load_scenes().unwrap().is_empty());
        // another sonostune holds the list: the step fails, and what was written before it is put back
        store.foreign.lock().unwrap().push(super::super::scene::LIST.to_string());
        let was = (l.state().sound(), k.state().sound());
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok(), "{}", report.text());
        assert_eq!((l.state().sound(), k.state().sound()), was);
        assert!(store.load_scenes().unwrap().is_empty());
        store.foreign.lock().unwrap().clear();
        // a list that went damaged after the preview is not written over
        store.fail_scene_loads.store(true, std::sync::atomic::Ordering::SeqCst);
        let report = apply_now(&p, &rooms, &l, &store);
        assert!(!report.is_ok(), "{}", report.text());
        store.fail_scene_loads.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(store.load_scenes().unwrap().is_empty());
        assert_eq!((l.state().sound(), k.state().sound()), was);
    }

    #[test]
    fn a_scene_naming_a_room_that_is_not_here_is_restored_as_it_is_and_no_address_or_token_is_in_the_file() {
        let (l, k, store) = (living(), kitchen(), MemStore::default());
        let away = Scene { rooms: vec![crate::domain::scene::SceneRoom { uuid: "RINCON_GONE".into(), room: "Garage".into(), volume: None }], favourite: Some("Jazz".into()), ..scene("Away", 1) };
        store.save_scenes(std::slice::from_ref(&away)).unwrap();
        let text = encode(&take(&[&l, &k], &l, &store, 1).unwrap().backup);
        for forbidden in ["192.", "http", "token", "SECRET"] {
            assert!(!text.contains(forbidden), "{forbidden} in:\n{text}");
        }
        let (l2, k2, store2) = wrecked();
        let p = plan(&decode(&text).unwrap(), &[&l2, &k2], &l2, &store2);
        assert!(apply_now(&p, &[&l2, &k2], &l2, &store2).is_ok());
        assert_eq!(store2.load_scenes().unwrap(), [away]);
    }

    #[test]
    fn the_report_of_a_whole_restore_counts_what_was_written() {
        let (b, _) = made();
        let (l, k, store) = wrecked();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let p = plan(&b, &rooms, &l, &store);
        let n = p.count();
        let report = apply_now(&p, &rooms, &l, &store);
        assert_eq!(report.written.len(), n);
        assert_eq!(report.text(), format!("Done. Changes written: {n}.\nThe backup had automatic profiles on. The switch is left as it is now. Turn them on yourself if you want them."));
    }
}
