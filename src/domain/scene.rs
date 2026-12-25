//! Scenes: one name that puts rooms together, sets how loud each one is, applies a sound profile and, if wanted, starts a
//! favourite. Pure: the rules for a scene's name and the lines of the file that keeps them.
//!
//! A room is kept by its unit id, so a renamed room still works and two rooms with one name don't mix; its name is kept
//! only for messages. The first room leads the group. Only grouping is ever changed: which speakers form one set (a
//! stereo pair, a sub, surrounds) is not touched, because a scene names rooms and a room is a set.
//!
//! The file is plain text, one block per scene:
//!
//! ~~~text
//! sonostune-scenes 1
//! scene   Dinner
//! room   RINCON_A   25   Living Room
//! room   RINCON_B   20   Kitchen
//! profile   music
//! favourite   Jazz
//! end
//! ~~~
//!
//! The volume of a room is a number, or "-" for a room whose volume is fixed (it is left alone when the scene runs). The
//! last line is "end", so a file that was cut short is noticed.

use super::now::clean_text;
use super::profile::Sound;
use crate::i18n::msg;

/// The first word of the file.
pub const MAGIC: &str = "sonostune-scenes";
/// The version of this format. A file with a higher number is from a newer sonostune and is never written over.
pub const VERSION: u32 = 1;
/// Scenes kept at most. A house has a handful; this only stops a broken file from growing.
pub const MAX_SCENES: usize = 50;
/// Rooms in one scene at most.
pub const MAX_ROOMS: usize = 16;
/// The longest name, in characters.
pub const MAX_NAME: usize = 40;
/// A real file is a few kilobytes. A bigger one is not ours.
pub const MAX_BYTES: u64 = 64 * 1024;

/// One room of a scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRoom {
    /// The unit id of the room's main player.
    pub uuid: String,
    /// The room's name when the scene was saved, for messages only.
    pub room: String,
    /// How loud the room is made, 0 to 100. None: the room has a fixed volume, or none was kept.
    pub volume: Option<i64>,
}

/// A scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub name: String,
    /// The rooms, the one that leads the group first.
    pub rooms: Vec<SceneRoom>,
    /// The name of a sound profile (built in or saved), applied to every room.
    pub profile: Option<String>,
    /// The title of a Sonos favourite, started in the room that leads.
    pub favourite: Option<String>,
}

impl Scene {
    /// The room that leads the group.
    pub fn lead(&self) -> Option<&SceneRoom> {
        self.rooms.first()
    }
}

/// Why a file can't be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Damaged {
    /// This line (counted from 1) isn't something we wrote.
    Line(usize),
    /// A newer sonostune wrote it.
    Newer(u32),
}

/// What a person typed as a scene's name, cleaned: one to 40 characters with no control characters.
pub fn check_name(raw: &str) -> Result<String, String> {
    let name = clean_text(raw);
    if name.is_empty() || name.chars().count() > MAX_NAME || name.contains('\t') || raw.chars().any(char::is_control) {
        return Err(msg!("scene-name-bad", name = clean_text(raw), most = (MAX_NAME as i64)));
    }
    Ok(name)
}

/// Do two names say the same scene? Capitals don't matter.
pub fn same(a: &str, b: &str) -> bool {
    clean_text(a).to_lowercase() == clean_text(b).to_lowercase()
}

/// The scene called `name`.
pub fn find<'a>(list: &'a [Scene], name: &str) -> Option<&'a Scene> {
    list.iter().find(|s| same(&s.name, name))
}

/// The list with this scene saved: one with the same name is replaced where it was, a new one goes last.
/// Err when the list is full.
pub fn with(list: &[Scene], scene: Scene) -> Result<Vec<Scene>, String> {
    let mut out = list.to_vec();
    match out.iter().position(|s| same(&s.name, &scene.name)) {
        Some(i) => out[i] = scene,
        None if out.len() >= MAX_SCENES => return Err(msg!("scene-too-many", most = (MAX_SCENES as i64), command = "sonostune scene remove <name>")),
        None => out.push(scene),
    }
    Ok(out)
}

/// The list without the scene called `name`, and whether there was one.
pub fn without(list: &[Scene], name: &str) -> (Vec<Scene>, bool) {
    let out: Vec<Scene> = list.iter().filter(|s| !same(&s.name, name)).cloned().collect();
    let had = out.len() != list.len();
    (out, had)
}

fn one_line(s: &str) -> String {
    clean_text(s).replace('\t', " ")
}

/// The text of the file.
pub fn to_text(list: &[Scene]) -> String {
    let mut out = format!("{MAGIC} {VERSION}\n");
    for s in list {
        out += &format!("scene\t{}\n", one_line(&s.name));
        for r in &s.rooms {
            let volume = r.volume.map_or("-".to_string(), |v| v.to_string());
            out += &format!("room\t{}\t{volume}\t{}\n", one_line(&r.uuid), one_line(&r.room));
        }
        if let Some(p) = &s.profile {
            out += &format!("profile\t{}\n", one_line(p));
        }
        if let Some(f) = &s.favourite {
            out += &format!("favourite\t{}\n", one_line(f));
        }
        out += "end\n";
    }
    out
}

/// The scenes from the file. Anything that isn't ours is an error with its line number (counted from 1), so a damaged file
/// is never read as "no scenes" and then written over.
pub fn from_text(text: &str) -> Result<Vec<Scene>, Damaged> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().enumerate();
    let Some((_, head)) = lines.next() else { return Err(Damaged::Line(1)) };
    let mut words = head.split(' ');
    if words.next() != Some(MAGIC) {
        return Err(Damaged::Line(1));
    }
    match words.next().and_then(|v| v.trim().parse::<u32>().ok()) {
        Some(v) if v > VERSION => return Err(Damaged::Newer(v)),
        Some(_) => {}
        None => return Err(Damaged::Line(1)),
    }
    let mut out: Vec<Scene> = Vec::new();
    let mut open: Option<Scene> = None;
    let mut last = 1;
    for (i, line) in lines {
        last = i + 1;
        let bad = Damaged::Line(i + 1);
        if line.trim().is_empty() {
            continue;
        }
        let mut f = line.split('\t');
        match (f.next(), open.as_mut()) {
            (Some("scene"), None) => {
                let name = f.next().filter(|n| f.next().is_none() && check_name(n).is_ok_and(|c| c == *n)).ok_or(bad)?;
                if find(&out, name).is_some() || out.len() >= MAX_SCENES {
                    return Err(Damaged::Line(i + 1));
                }
                open = Some(Scene { name: name.to_string(), rooms: Vec::new(), profile: None, favourite: None });
            }
            (Some("room"), Some(s)) => {
                let (Some(uuid), Some(volume), Some(room)) = (f.next(), f.next(), f.next()) else { return Err(bad) };
                let volume = match volume {
                    "-" => None,
                    n => Some(n.parse::<i64>().ok().filter(|n| (0..=100).contains(n)).ok_or(Damaged::Line(i + 1))?),
                };
                if uuid.is_empty() || uuid.len() > 64 || s.rooms.iter().any(|r| r.uuid == uuid) || s.rooms.len() >= MAX_ROOMS {
                    return Err(bad);
                }
                s.rooms.push(SceneRoom { uuid: uuid.to_string(), room: clean_text(room), volume });
            }
            (Some("profile"), Some(s)) if s.profile.is_none() => s.profile = Some(f.next().filter(|p| !p.is_empty()).ok_or(bad)?.to_string()),
            (Some("favourite"), Some(s)) if s.favourite.is_none() => s.favourite = Some(f.next().filter(|p| !p.is_empty()).ok_or(bad)?.to_string()),
            (Some("end"), Some(_)) => {
                let s = open.take().ok_or(Damaged::Line(i + 1))?;
                if s.rooms.is_empty() {
                    return Err(bad);
                }
                out.push(s);
            }
            _ => return Err(bad),
        }
    }
    // a scene with no "end" is a file that was cut short
    if open.is_some() {
        return Err(Damaged::Line(last + 1));
    }
    Ok(out)
}

/// What a scene undo remembers of one room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Before {
    pub uuid: String,
    pub room: String,
    /// The volume before, and the one the scene put there. None: the scene did not touch the volume.
    pub volume: Option<(i64, i64)>,
    /// The sound before, and what the scene wrote (only the settings it changed).
    pub sound: Sound,
    pub wrote: Sound,
    /// Where the room was in the layout before: the unit id of the room it followed, or None when it led (or was alone).
    /// Only kept for a room the scene moved.
    pub followed: Option<Option<String>>,
}

/// Everything the last scene changed, to put back in one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    /// The unit id of the room that led the group the scene made, when it made one.
    pub lead: Option<String>,
    /// The lead's place before: the unit id of the room it followed.
    pub lead_followed: Option<String>,
    /// The title of the favourite the scene started. What played before it can't be put back.
    pub started: Option<String>,
    pub rooms: Vec<Before>,
}

/// The step as text. Settings use their own key and value text.
pub fn step_to_text(s: &Step) -> String {
    let sound = |label: &str, sound: &Sound| -> String { sound.iter().map(|(k, v)| format!("{label}\t{}\t{}\n", k.key(), v.text())).collect() };
    let mut out = format!("sonostune-scene-undo {VERSION}\nname\t{}\n", one_line(&s.name));
    if let Some(l) = &s.lead {
        out += &format!("lead\t{}\n", one_line(l));
    }
    if let Some(l) = &s.lead_followed {
        out += &format!("lead-followed\t{}\n", one_line(l));
    }
    if let Some(t) = &s.started {
        out += &format!("started\t{}\n", one_line(t));
    }
    for r in &s.rooms {
        out += &format!("room\t{}\t{}\n", one_line(&r.uuid), one_line(&r.room));
        if let Some((was, set)) = r.volume {
            out += &format!("volume\t{was}\t{set}\n");
        }
        if let Some(f) = &r.followed {
            out += &format!("followed\t{}\n", f.as_deref().map_or(String::new(), one_line));
        }
        out += &sound("before", &r.sound);
        out += &sound("wrote", &r.wrote);
    }
    out + "end\n"
}

/// The step from its text. None when it isn't one of ours (it is then never acted on).
pub fn step_from_text(text: &str) -> Option<Step> {
    use super::setting::Setting;
    let mut lines = text.lines();
    let head = lines.next()?;
    if head != format!("sonostune-scene-undo {VERSION}") {
        return None;
    }
    let mut step = Step { name: String::new(), lead: None, lead_followed: None, started: None, rooms: Vec::new() };
    let mut ended = false;
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match (f.as_slice(), step.rooms.last_mut()) {
            (["name", n], _) => step.name = n.to_string(),
            (["lead", l], _) => step.lead = Some(l.to_string()),
            (["lead-followed", l], _) => step.lead_followed = Some(l.to_string()),
            (["started", t], _) => step.started = Some(t.to_string()),
            (["room", uuid, room], _) => step.rooms.push(Before { uuid: uuid.to_string(), room: room.to_string(), volume: None, sound: Vec::new(), wrote: Vec::new(), followed: None }),
            (["volume", was, set], Some(r)) => r.volume = Some((was.parse().ok()?, set.parse().ok()?)),
            (["followed", f], Some(r)) => r.followed = Some(if f.is_empty() { None } else { Some(f.to_string()) }),
            (["before", key, value], Some(r)) => {
                let s = Setting::from_key(key)?;
                r.sound.push((s, s.parse(value).ok()?));
            }
            (["wrote", key, value], Some(r)) => {
                let s = Setting::from_key(key)?;
                r.wrote.push((s, s.parse(value).ok()?));
            }
            (["end"], _) => ended = true,
            _ => return None,
        }
    }
    (ended && !step.rooms.is_empty() && step.rooms.len() <= MAX_ROOMS).then_some(step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setting::{Setting, Value};

    fn room(uuid: &str, name: &str, volume: Option<i64>) -> SceneRoom {
        SceneRoom { uuid: uuid.into(), room: name.into(), volume }
    }

    fn dinner() -> Scene {
        Scene { name: "Dinner".into(), rooms: vec![room("RINCON_A", "Living Room", Some(25)), room("RINCON_B", "Kitchen", Some(20))], profile: Some("music".into()), favourite: Some("Jazz".into()) }
    }

    #[test]
    fn a_scene_is_read_back_as_it_was_written() {
        let fixed = Scene { name: "Quiet".into(), rooms: vec![room("RINCON_C", "Den", None)], profile: None, favourite: None };
        let list = vec![dinner(), fixed];
        assert_eq!(from_text(&to_text(&list)).unwrap(), list);
        assert_eq!(from_text(&to_text(&[])).unwrap(), Vec::new());
    }

    #[test]
    fn a_name_is_one_to_forty_characters_without_control_characters() {
        assert_eq!(check_name("  Dinner ").unwrap(), "Dinner");
        assert_eq!(check_name("Etenstijd").unwrap(), "Etenstijd");
        for bad in ["", "   ", "a\tb", "a\nb", &"x".repeat(41)] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        assert!(check_name(&"x".repeat(40)).is_ok());
    }

    #[test]
    fn capitals_do_not_make_another_scene_and_a_resave_keeps_the_place() {
        let list = with(&[], dinner()).unwrap();
        let other = Scene { name: "Late".into(), ..dinner() };
        let list = with(&list, other).unwrap();
        let again = with(&list, Scene { name: "dinner".into(), favourite: None, ..dinner() }).unwrap();
        assert_eq!(again.len(), 2);
        assert_eq!(again[0].name, "dinner");
        assert!(again[0].favourite.is_none());
        assert!(find(&again, "DINNER").is_some() && find(&again, "Brunch").is_none());
        let (rest, had) = without(&again, "LATE");
        assert!(had && rest.len() == 1);
        assert!(!without(&rest, "late").1);
    }

    #[test]
    fn a_full_list_takes_no_new_scene_but_still_replaces_one() {
        let list: Vec<Scene> = (0..MAX_SCENES).map(|i| Scene { name: format!("S{i}"), ..dinner() }).collect();
        assert!(with(&list, Scene { name: "New".into(), ..dinner() }).is_err());
        assert!(with(&list, Scene { name: "s3".into(), ..dinner() }).is_ok());
    }

    #[test]
    fn a_file_that_is_not_ours_is_an_error_with_its_line_never_an_empty_list() {
        let good = to_text(&[dinner()]);
        assert_eq!(from_text("").unwrap_err(), Damaged::Line(1));
        assert_eq!(from_text("hello\n").unwrap_err(), Damaged::Line(1));
        assert_eq!(from_text("sonostune-scenes x\n").unwrap_err(), Damaged::Line(1));
        assert_eq!(from_text("sonostune-scenes 2\n").unwrap_err(), Damaged::Newer(2));
        // cut short: no "end"
        let cut = good.strip_suffix("end\n").unwrap();
        assert!(matches!(from_text(cut), Err(Damaged::Line(_))));
        for (from, to, line) in [
            ("room\tRINCON_A\t25", "room\tRINCON_A\t125", 3),
            ("room\tRINCON_A\t25", "room\tRINCON_A\tloud", 3),
            ("room\tRINCON_B\t20", "room\tRINCON_A\t20", 4),
            ("profile\tmusic", "profile\t", 5),
            ("favourite\tJazz", "colour\tred", 6),
        ] {
            assert_eq!(from_text(&good.replace(from, to)).unwrap_err(), Damaged::Line(line), "{to}");
        }
        // a scene with no room, and the same name twice
        assert!(from_text("sonostune-scenes 1\nscene\tA\nend\n").is_err());
        let twice = format!("{good}{}", good.lines().skip(1).collect::<Vec<_>>().join("\n") + "\n");
        assert!(from_text(&twice).is_err());
    }

    #[test]
    fn a_room_limit_and_a_name_with_a_tab_are_refused_when_reading() {
        let mut text = String::from("sonostune-scenes 1\nscene\tBig\n");
        for i in 0..=MAX_ROOMS {
            text += &format!("room\tR{i}\t10\tRoom {i}\n");
        }
        assert!(from_text(&(text + "end\n")).is_err());
    }

    #[test]
    fn the_undo_step_is_read_back_and_a_cut_or_foreign_text_is_not() {
        let step = Step {
            name: "Dinner".into(),
            lead: Some("RINCON_A".into()),
            lead_followed: Some("RINCON_Z".into()),
            started: Some("Jazz".into()),
            rooms: vec![
                Before { uuid: "RINCON_A".into(), room: "Living Room".into(), volume: Some((30, 25)), sound: vec![(Setting::Bass, Value::Level(2))], wrote: vec![(Setting::Bass, Value::Level(0))], followed: Some(Some("RINCON_Z".into())) },
                Before { uuid: "RINCON_B".into(), room: "Kitchen".into(), volume: None, sound: Vec::new(), wrote: Vec::new(), followed: Some(None) },
            ],
        };
        let text = step_to_text(&step);
        assert_eq!(step_from_text(&text), Some(step));
        assert_eq!(step_from_text(text.strip_suffix("end\n").unwrap()), None);
        assert_eq!(step_from_text("nonsense"), None);
        assert_eq!(step_from_text(&text.replace("bass", "bogus")), None);
    }
}
