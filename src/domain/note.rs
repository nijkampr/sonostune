//! The note kept while a use case has changed someone's speaker: what the speaker had, and what
//! we set it to. If sonostune is killed halfway, the note is what lets the next start put things
//! back, and only the things that still look like ours. No I/O in here: the text format, strict
//! reading, and the decision of what to put back.

use serde::{Deserialize, Serialize};

use super::{Media, Player, Setting, Sound, State, Trueplay, Value};

/// The most a note may hold (bytes). A bigger file is not one of ours.
pub const MAX_NOTE: u64 = 256 * 1024;

/// How a room was grouped before it left, so the group can be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// The room followed this room's group.
    Follows(Player),
    /// The room led its group; these rooms followed it.
    Leads(Vec<Player>),
}

/// What a measurement changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    /// The volume before.
    pub volume: i64,
    /// The volume the noise plays at.
    pub set_volume: i64,
    /// Was Trueplay on before?
    pub trueplay: bool,
    /// The source before, when it was read (it is read after the room left its group).
    pub media: Option<Media>,
    /// Where to go back to when the source before can't be used.
    pub fallback: String,
    /// How the addresses of our own noise start (the killed run's, not this run's).
    pub ours: Option<String>,
    /// The group the room left, if it was in one.
    pub group: Option<Layout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Measure(Box<Measure>),
    /// Automatic profiles: the settings they touched with the value before the first switch,
    /// and the value they left in each.
    Auto { before: Sound, wrote: Sound },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The room's Sonos unit id.
    pub room: String,
    /// The room's name, for words to a person.
    pub name: String,
    pub job: Job,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WirePlayer {
    address: String,
    uuid: String,
    room: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum WireGroup {
    Follows { lead: WirePlayer },
    Leads { members: Vec<WirePlayer> },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "lowercase")]
enum WireJob {
    Measure {
        volume: i64,
        set_volume: i64,
        trueplay: bool,
        media: Option<(String, String)>,
        fallback: String,
        ours: Option<String>,
        group: Option<WireGroup>,
    },
    Auto {
        before: Vec<(String, String)>,
        wrote: Vec<(String, String)>,
    },
}

#[derive(Serialize, Deserialize)]
struct Wire {
    version: u32,
    room: String,
    name: String,
    #[serde(flatten)]
    job: WireJob,
}

fn wire_player(p: &Player) -> WirePlayer {
    WirePlayer { address: p.address.clone(), uuid: p.uuid.clone(), room: p.room.clone() }
}

fn player(w: WirePlayer) -> Player {
    Player { address: w.address, uuid: w.uuid, room: w.room }
}

fn wire_sound(s: &Sound) -> Vec<(String, String)> {
    s.iter().map(|(k, v)| (k.key().to_string(), v.text())).collect()
}

/// Every entry must make sense: one that doesn't makes the whole note unusable, so part of it is never applied.
fn sound(w: Vec<(String, String)>) -> Result<Sound, String> {
    w.into_iter()
        .map(|(k, v)| {
            let s = Setting::from_key(&k).ok_or_else(|| format!("it names a setting we don't know ({k})"))?;
            let value = s.parse(&v).map_err(|_| format!("it holds a value that makes no sense ({k}={v})"))?;
            Ok((s, value))
        })
        .collect()
}

impl Note {
    pub fn to_text(&self) -> String {
        let job = match &self.job {
            Job::Measure(m) => WireJob::Measure {
                volume: m.volume,
                set_volume: m.set_volume,
                trueplay: m.trueplay,
                media: m.media.as_ref().map(|x| (x.uri.clone(), x.meta.clone())),
                fallback: m.fallback.clone(),
                ours: m.ours.clone(),
                group: m.group.as_ref().map(|l| match l {
                    Layout::Follows(p) => WireGroup::Follows { lead: wire_player(p) },
                    Layout::Leads(ms) => WireGroup::Leads { members: ms.iter().map(wire_player).collect() },
                }),
            },
            Job::Auto { before, wrote } => WireJob::Auto { before: wire_sound(before), wrote: wire_sound(wrote) },
        };
        serde_json::to_string_pretty(&Wire { version: 1, room: self.room.clone(), name: self.name.clone(), job }).unwrap_or_default() + "\n"
    }

    /// Strict: anything that isn't exactly a note we wrote is an error that says why.
    pub fn from_text(text: &str) -> Result<Note, String> {
        let w: Wire = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("it isn't a note sonostune wrote ({e})"))?;
        if w.version != 1 {
            return Err(format!("it is from a different version of sonostune (note version {})", w.version));
        }
        if w.room.is_empty() {
            return Err("it doesn't say which room it is for".into());
        }
        let job = match w.job {
            WireJob::Measure { volume, set_volume, trueplay, media, fallback, ours, group } => Job::Measure(Box::new(Measure {
                volume,
                set_volume,
                trueplay,
                media: media.map(|(uri, meta)| Media { uri, meta }),
                fallback,
                ours,
                group: group.map(|g| match g {
                    WireGroup::Follows { lead } => Layout::Follows(player(lead)),
                    WireGroup::Leads { members } => Layout::Leads(members.into_iter().map(player).collect()),
                }),
            })),
            WireJob::Auto { before, wrote } => Job::Auto { before: sound(before)?, wrote: sound(wrote)? },
        };
        Ok(Note { room: w.room, name: w.name, job })
    }
}

/// What to do about the sound settings after a run ended halfway.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SoundPlan {
    /// Still what we set: put back to the value before.
    pub write: Sound,
    /// Not what we set and not what it was: someone changed it since. The value found.
    pub theirs: Vec<(Setting, Value)>,
}

/// A setting that still has the value we left in it goes back to what it was. One that has
/// another value was changed since, and is left alone.
pub fn plan_sound(before: &Sound, wrote: &Sound, now: &State) -> SoundPlan {
    let mut plan = SoundPlan::default();
    for &(s, was) in before {
        let Some(cur) = now.value(s) else { continue };
        if cur == was {
            continue;
        }
        if wrote.iter().any(|&(w, v)| w == s && v == cur) {
            plan.write.push((s, was));
        } else {
            plan.theirs.push((s, cur));
        }
    }
    plan
}

/// What to do about a measurement that ended halfway.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MeasurePlan {
    pub volume: Option<i64>,
    pub trueplay: Option<bool>,
    /// The speaker is still on our noise: stop it and go back to the source before.
    pub source: bool,
    /// The room is still alone: put the group back.
    pub group: bool,
    /// Things that changed since and are left alone, in words.
    pub theirs: Vec<String>,
}

/// Is the group whole already? Rooms are told apart by name, as the speaker reports them.
fn intact(layout: &Layout, mates: &[String]) -> bool {
    match layout {
        Layout::Follows(lead) => mates.contains(&lead.room),
        Layout::Leads(members) => members.iter().all(|p| mates.contains(&p.room)),
    }
}

/// Only what still looks like ours is put back. The volume is ours while it is the noise volume; the source
/// while it is our noise; Trueplay (which the run switches both ways) while either of those still is.
pub fn plan_measure(m: &Measure, now: &State, uri: &str) -> MeasurePlan {
    let mut plan = MeasurePlan::default();
    let vol_ours = now.volume == m.set_volume;
    let src_ours = m.ours.as_deref().is_some_and(|o| !o.is_empty() && uri.starts_with(o));
    if vol_ours && m.set_volume != m.volume {
        plan.volume = Some(m.volume);
    } else if now.volume != m.volume {
        plan.theirs.push(format!("the volume is {} (the measurement used {}, it was {})", now.volume, m.set_volume, m.volume));
    }
    let tp_now = match now.trueplay {
        Trueplay::On => Some(true),
        Trueplay::Off => Some(false),
        Trueplay::NotTuned => None,
    };
    if let Some(on) = tp_now.filter(|on| *on != m.trueplay) {
        if vol_ours || src_ours {
            plan.trueplay = Some(m.trueplay);
        } else {
            plan.theirs.push(format!("Trueplay is {}, and it was {}", if on { "on" } else { "off" }, if m.trueplay { "on" } else { "off" }));
        }
    }
    plan.source = src_ours;
    if let Some(l) = &m.group {
        if now.grouped_with.is_empty() {
            plan.group = true;
        } else if !intact(l, &now.grouped_with) {
            plan.theirs.push(format!("the room is grouped with {} now", now.grouped_with.join(" and ")));
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    fn measure() -> Measure {
        Measure {
            volume: 33,
            set_volume: 20,
            trueplay: true,
            media: Some(Media { uri: "x-sonos-htastream:RINCON_A:spdif".into(), meta: "<DIDL-Lite a=\"1\">\n\t&amp;</DIDL-Lite>".into() }),
            fallback: "x-rincon-queue:RINCON_A#0".into(),
            ours: Some("http://192.0.2.5:4000/".into()),
            group: Some(Layout::Leads(vec![p("Kitchen", "RINCON_K")])),
        }
    }

    fn state(volume: i64, trueplay: Trueplay, mates: &[&str]) -> State {
        State { volume, trueplay, grouped_with: mates.iter().map(|s| s.to_string()).collect(), ..State::default() }
    }

    const NOISE: &str = "http://192.0.2.5:4000/abc/pink.wav";

    #[test]
    fn a_note_survives_the_text_it_is_kept_in() {
        let measure = Note { room: "RINCON_A".into(), name: "Living Room".into(), job: Job::Measure(Box::new(measure())) };
        assert_eq!(Note::from_text(&measure.to_text()), Ok(measure));
        let auto = Note { room: "RINCON_A".into(), name: "Den".into(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))] } };
        assert_eq!(Note::from_text(&auto.to_text()), Ok(auto));
    }

    #[test]
    fn a_broken_note_is_refused_whole() {
        let good = Note { room: "R".into(), name: "Den".into(), job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))] } }.to_text();
        for bad in [
            "".to_string(),
            "not a note".to_string(),
            "{}".to_string(),
            good.replace("\"version\": 1", "\"version\": 2"),
            good.replace("\"sub\"", "\"sofa\""),
            good.replace("\"4\"", "\"loud\""),
            good.replace("\"R\"", "\"\""),
            good[..good.len() / 2].to_string(),
        ] {
            assert!(Note::from_text(&bad).is_err(), "should be refused: {bad}");
        }
    }

    #[test]
    fn what_is_still_ours_is_put_back() {
        let plan = plan_measure(&measure(), &state(20, Trueplay::Off, &[]), NOISE);
        assert_eq!(plan, MeasurePlan { volume: Some(33), trueplay: Some(true), source: true, group: true, theirs: vec![] });
    }

    #[test]
    fn a_volume_changed_since_is_left_alone_and_reported() {
        let plan = plan_measure(&measure(), &state(41, Trueplay::On, &[]), NOISE);
        assert_eq!(plan.volume, None);
        assert!(plan.source && plan.theirs.len() == 1 && plan.theirs[0].contains("41"), "{plan:?}");
    }

    #[test]
    fn trueplay_is_only_ours_while_the_volume_or_the_source_is() {
        let m = measure();
        // the volume is no longer ours but the noise still plays: ours
        assert_eq!(plan_measure(&m, &state(50, Trueplay::Off, &[]), NOISE).trueplay, Some(true));
        // the volume is ours but the source is not
        assert_eq!(plan_measure(&m, &state(20, Trueplay::Off, &[]), "x-sonos-htastream:RINCON_A:spdif").trueplay, Some(true));
        // neither: someone changed it since
        let plan = plan_measure(&m, &state(50, Trueplay::Off, &[]), "x-sonos-htastream:RINCON_A:spdif");
        assert_eq!(plan.trueplay, None);
        assert!(plan.theirs.iter().any(|t| t.contains("Trueplay")), "{plan:?}");
    }

    #[test]
    fn a_speaker_that_is_back_already_needs_nothing() {
        let plan = plan_measure(&measure(), &state(33, Trueplay::On, &["Kitchen"]), "x-sonos-htastream:RINCON_A:spdif");
        assert_eq!(plan, MeasurePlan::default());
    }

    #[test]
    fn a_group_that_changed_is_left_alone() {
        let plan = plan_measure(&measure(), &state(33, Trueplay::On, &["Bedroom"]), "x-sonos-htastream:RINCON_A:spdif");
        assert!(!plan.group && plan.theirs.len() == 1 && plan.theirs[0].contains("Bedroom"), "{plan:?}");
    }

    #[test]
    fn without_an_address_for_our_noise_the_source_is_never_called_ours() {
        let m = Measure { ours: None, ..measure() };
        assert!(!plan_measure(&m, &state(20, Trueplay::On, &[]), NOISE).source);
        let m = Measure { ours: Some(String::new()), ..measure() };
        assert!(!plan_measure(&m, &state(20, Trueplay::On, &[]), NOISE).source, "an empty start matches everything");
    }

    #[test]
    fn sound_settings_go_back_only_while_they_still_have_our_value() {
        let before = vec![(Setting::Sub, Value::Level(4)), (Setting::Bass, Value::Level(1)), (Setting::Treble, Value::Level(0))];
        let wrote = vec![(Setting::Sub, Value::Level(0)), (Setting::Bass, Value::Level(3)), (Setting::Treble, Value::Level(2))];
        let now = State { sub: 0, bass: 7, treble: 0, ..State::default() };
        let plan = plan_sound(&before, &wrote, &now);
        assert_eq!(plan.write, vec![(Setting::Sub, Value::Level(4))]);
        assert_eq!(plan.theirs, vec![(Setting::Bass, Value::Level(7))]);
    }
}
