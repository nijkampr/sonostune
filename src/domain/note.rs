//! The note kept while a use case has changed someone's speaker: what the speaker had, and what
//! we set it to. If sonostune is killed halfway, the note is what lets the next start put things
//! back, and only the things that still look like ours. No I/O in here: the text format, strict
//! reading, and the decision of what to put back.

use serde::{Deserialize, Serialize};

use std::time::Duration;

use super::{Change, Media, Player, Setting, Sound, State, Value};
use crate::i18n::{list_and, list_comma, msg};

/// The most a note may hold (bytes). A bigger file is not one of ours.
pub const MAX_NOTE: u64 = 256 * 1024;

/// A note older than this (seconds) is only reported: the speaker has moved on, and what we would put back is a guess.
pub const STALE_AFTER: u64 = 24 * 60 * 60;

/// A fade is only put back from a note younger than this (seconds): a fade lasts minutes, so a fade note that is hours old
/// means the room has been used since. Music is not paused and a volume is not written from it; the person is told.
pub const FADE_FRESH: u64 = 6 * 60 * 60;

/// A group is only put back from a note younger than this (seconds): rooms get regrouped all the time.
pub const GROUP_FRESH: u64 = 60 * 60;

/// How far ahead of our clock a note may be dated before it is not believed (seconds).
pub const CLOCK_SLACK: u64 = 5 * 60;

/// How a room was grouped before it left, so the group can be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// The room followed this room's group.
    Follows(Player),
    /// The room led its group; these rooms followed it.
    Leads(Vec<Player>),
}

/// A room a rule moved into the group of this room, and the room it followed before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub room: Player,
    /// The room that led its group before; none when it played on its own.
    pub back: Option<Player>,
}

/// What a rule did to the groups, so it can be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupJob {
    /// How this room was grouped before; none when it played alone.
    pub was: Option<Layout>,
    /// This room joined another group (a join rule), so it leaves again to be put back.
    pub joined: bool,
    /// Rooms moved into this room's group (a lead rule).
    pub moved: Vec<Moved>,
    /// Who this room reads as grouped with after the change, by name. While that is still so, the grouping is ours.
    pub ours: Vec<String>,
}

/// What a measurement changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    /// The volume before.
    pub volume: i64,
    /// The volume the noise plays at.
    pub set_volume: i64,
    /// The setting the run switches, and the two values it switches between.
    pub change: Change,
    /// What that setting was before.
    pub was: Value,
    /// A test without a change: nothing was switched, so `was` is only a placeholder and is never written back.
    pub null: bool,
    /// The source before, as far as a note keeps it: the TV, a line-in or the queue, by address alone (the speaker's own
    /// description of it is never kept, because it can hold account details). A note written by 0.4.0 may still hold the
    /// whole of any source, and uses it.
    pub media: Option<Media>,
    /// What the source before was, in a word, when a note can't keep it (a radio station, a music service): it is said
    /// after a kill, and not started again.
    pub named: Option<String>,
    /// Where to go back to when the source before can't be used.
    pub fallback: String,
    /// How the addresses of our own noise start (the killed run's, not this run's).
    pub ours: Option<String>,
    /// The group the room left, if it was in one.
    pub group: Option<Layout>,
    /// The measured setting could not be read when it was put back: it is ours while it has one of its two values, whatever
    /// the volume and the source say now (they may be back already). Saved before anything is put back.
    pub open_setting: bool,
    /// Everything else is back: only the measured setting is open (see `left_open`). Volume, source and group are not
    /// looked at again, so what the person did to them since is never touched.
    pub only_setting: bool,
}

impl Measure {
    /// The same note with the setting marked open, to be saved before the put-back starts.
    pub fn with_setting_open(&self) -> Measure {
        Measure { open_setting: true, ..self.clone() }
    }

    /// What is left of the note once everything but the setting is back: the setting, what it was and the two values
    /// the run switched between. `since` stays on the note around it, so the day limit still counts from the start.
    pub fn left_open(&self) -> Measure {
        Measure { media: None, named: None, ours: None, group: None, open_setting: true, only_setting: true, ..self.clone() }
    }
}

/// What a fade changed: the volume the person had, and the range the fade moves the volume in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fade {
    /// The volume before.
    pub before: i64,
    /// The quietest and the loudest the fade sets. A volume inside this range may be the fade's own.
    pub low: i64,
    pub high: i64,
    /// The fade started the music (a fade in on a speaker that was stopped), so a fade that is killed pauses it again.
    pub started: bool,
    /// The volume goes back to `before` when the fade does not get to the end. Not for a fade in on music that was playing.
    pub restore: bool,
}

/// A room whose volume an announcement raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised {
    pub room: Player,
    pub was: i64,
    pub set: i64,
}

/// Where a room goes back to after an announcement, as far as a note may keep it. The speaker's own description of
/// the music (the `meta`) is never kept: it can hold account data. Only the TV, a line-in and the queue are
/// kept, because they can be started again from their address alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    /// Start this address again. A queue also goes back to its track and to how far in it was (seconds).
    Source { uri: String, track: Option<usize>, position: Option<u64> },
    /// Something a note can't start again (a radio station, a music service, a web stream): only what kind it was.
    Named(String),
    /// Nothing was loaded.
    Nothing,
}

/// What an announcement changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announce {
    /// The rooms whose volume was raised, with what they had.
    pub volumes: Vec<Raised>,
    /// How the addresses of our own file start, to know whether the speaker still plays the announcement.
    pub ours: Option<String>,
    pub back: Back,
    /// It was playing before, so it plays again.
    pub playing: bool,
}

/// What of the source before a note may keep. `kind` is the word for what it was, used when the address can't be kept.
pub fn back_of(media: &Media, kind: &str, track: Option<usize>, position: Option<Duration>) -> Back {
    let low = media.uri.trim().to_ascii_lowercase();
    if low.is_empty() {
        Back::Nothing
    } else if low.starts_with("x-sonos-htastream:") || low.starts_with("x-rincon-stream:") {
        Back::Source { uri: media.uri.trim().to_string(), track: None, position: None }
    } else if low.starts_with("x-rincon-queue:") {
        Back::Source { uri: media.uri.trim().to_string(), track, position: position.map(|p| p.as_secs()) }
    } else {
        Back::Named(kind.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Measure(Box<Measure>),
    /// A fade up or down.
    Fade(Fade),
    /// An announcement: the volume it raised and the source it covered.
    Announce(Box<Announce>),
    /// Automatic profiles: the settings they touched with the value before the first switch,
    /// and the value they left in each.
    /// A rule that groups rooms adds what it did to the group.
    /// A clock rule that started music adds the digest of what it started (see `music_digest`).
    Auto { before: Sound, wrote: Sound, group: Option<GroupJob>, played: Option<String> },
}

/// What a note keeps to know the music a rule started when it sees it again: sixteen letters and digits made from the
/// address before its "?", never the address, and never anything a favourite carries (the part after the "?" holds the
/// service and the account). Made the same way when the note is written and when it is read, in every version.
pub fn music_digest(uri: &str) -> String {
    let base = uri.split('?').next().unwrap_or_default().trim().to_ascii_lowercase();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in base.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn is_digest(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The room's Sonos unit id.
    pub room: String,
    /// The room's name, for words to a person.
    pub name: String,
    /// When it was written (seconds since 1970).
    pub since: u64,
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
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum WireGroup {
    Follows { lead: WirePlayer },
    Leads { members: Vec<WirePlayer> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireMoved {
    room: WirePlayer,
    back: Option<WirePlayer>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireGroupJob {
    was: Option<WireGroup>,
    joined: bool,
    moved: Vec<WireMoved>,
    ours: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireChange {
    key: String,
    was: String,
    first: String,
    second: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum WireJob {
    Measure {
        volume: i64,
        set_volume: i64,
        /// Trueplay before. Only for a run that switches Trueplay: the form of the first notes, which stay readable.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trueplay: Option<bool>,
        /// The setting a run switches, when it is not Trueplay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        setting: Option<Box<WireChange>>,
        /// A test without a change. Absent in older notes, which were never null runs.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        null: bool,
        media: Option<(String, String)>,
        /// What played, when a note can't keep it. Left out when there is none, so a note reads as before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        named: Option<String>,
        fallback: String,
        ours: Option<String>,
        group: Option<WireGroup>,
        /// See `Measure::open_setting` and `only_setting`. Left out when false, so a note reads as before.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        open: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        only: bool,
    },
    Fade {
        before: i64,
        low: i64,
        high: i64,
        #[serde(default)]
        started: bool,
        #[serde(default = "yes")]
        restore: bool,
    },
    Announce {
        volumes: Vec<WireRaised>,
        ours: Option<String>,
        back: WireBack,
        playing: bool,
    },
    Auto {
        before: Vec<(String, String)>,
        wrote: Vec<(String, String)>,
        // left out when there is none, so a note without a group reads the same as before
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<WireGroupJob>,
        /// The music a rule started, as a digest. Left out when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        played: Option<String>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRaised {
    room: WirePlayer,
    was: i64,
    set: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum WireBack {
    Source { uri: String, track: Option<usize>, position: Option<u64> },
    Named { what: String },
    Nothing {},
}

// no flatten here: it would silently switch off deny_unknown_fields
fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    version: u32,
    room: String,
    name: String,
    since: u64,
    job: WireJob,
}

fn wire_player(p: &Player) -> WirePlayer {
    WirePlayer { address: p.address.clone(), uuid: p.uuid.clone(), room: p.room.clone() }
}

fn player(w: WirePlayer) -> Player {
    Player { address: w.address, uuid: w.uuid, room: w.room }
}

fn wire_layout(l: &Layout) -> WireGroup {
    match l {
        Layout::Follows(p) => WireGroup::Follows { lead: wire_player(p) },
        Layout::Leads(ms) => WireGroup::Leads { members: ms.iter().map(wire_player).collect() },
    }
}

fn layout(g: WireGroup) -> Layout {
    match g {
        WireGroup::Follows { lead } => Layout::Follows(player(lead)),
        WireGroup::Leads { members } => Layout::Leads(members.into_iter().map(player).collect()),
    }
}

fn wire_sound(s: &Sound) -> Vec<(String, String)> {
    s.iter().map(|(k, v)| (k.key().to_string(), v.kept_text())).collect()
}

/// What a note says was measured: Trueplay (the first notes) or a setting with two values. Exactly one of the two, and
/// every value exactly as we would have written it: a hand-edited number is refused, never pulled into range.
fn measured(trueplay: Option<bool>, setting: Option<WireChange>) -> Result<(Change, Value), String> {
    match (trueplay, setting) {
        (Some(on), None) => Ok((Change::trueplay(), Value::On(on))),
        (None, Some(w)) => {
            let s = Setting::from_key(&w.key).ok_or_else(|| msg!("note-bad-setting", key = w.key.as_str()))?;
            let strict = |raw: &str| match s.parse(raw) {
                Ok(v) if v.text() == raw => Ok(v),
                _ => Err(msg!("note-bad-value", key = w.key.as_str(), value = raw)),
            };
            // what the speaker held before may keep a speech level; the two values measured are what a person could type
            let was = match s.parse_kept(&w.was) {
                Ok(v) if v.kept_text() == w.was => v,
                _ => return Err(msg!("note-bad-value", key = w.key.as_str(), value = w.was.as_str())),
            };
            let (first, second) = (strict(&w.first)?, strict(&w.second)?);
            let change = Change { setting: s, first, second };
            match change.problem() {
                Some(why) => Err(msg!("note-bad-measured", why = why)),
                None => Ok((change, was)),
            }
        }
        _ => Err(msg!("note-no-measured")),
    }
}

/// Every entry must make sense: one that doesn't makes the whole note unusable, so part of it is never applied.
fn sound(w: Vec<(String, String)>) -> Result<Sound, String> {
    w.into_iter()
        .map(|(k, v)| {
            let s = Setting::from_key(&k).ok_or_else(|| msg!("note-bad-setting", key = k.as_str()))?;
            let value = s.parse_kept(&v).map_err(|_| msg!("note-bad-value", key = k.as_str(), value = v.as_str()))?;
            Ok((s, value))
        })
        .collect()
}

/// A word for what an address plays, for a note that can't keep the address: "Radio", the name of a music service.
pub fn kind_of(uri: &str) -> String {
    super::Session::of(uri).map_or_else(|| super::now::Source::classify(uri, None).word(), |s| s.word())
}

/// Only the addresses `back_of` keeps.
fn keepable(uri: &str) -> bool {
    let low = uri.trim().to_ascii_lowercase();
    ["x-sonos-htastream:", "x-rincon-stream:", "x-rincon-queue:"].iter().any(|p| low.starts_with(p))
}

impl Note {
    pub fn to_text(&self) -> String {
        let job = match &self.job {
            Job::Measure(m) => WireJob::Measure {
                volume: m.volume,
                set_volume: m.set_volume,
                trueplay: m.change.is_trueplay().then(|| m.was == Value::On(true)),
                setting: (!m.change.is_trueplay()).then(|| Box::new(WireChange { key: m.change.setting.key().into(), was: m.was.text(), first: m.change.first.text(), second: m.change.second.text() })),
                null: m.null,
                // never the speaker's description of the music, and only the addresses an announcement note keeps
                media: m.media.as_ref().filter(|x| keepable(&x.uri)).map(|x| (x.uri.clone(), String::new())),
                named: m.named.clone().or_else(|| m.media.as_ref().filter(|x| !keepable(&x.uri) && !x.uri.trim().is_empty()).map(|x| kind_of(&x.uri))),
                fallback: m.fallback.clone(),
                ours: m.ours.clone(),
                group: m.group.as_ref().map(wire_layout),
                open: m.open_setting,
                only: m.only_setting,
            },
            Job::Fade(f) => WireJob::Fade { before: f.before, low: f.low, high: f.high, started: f.started, restore: f.restore },
            Job::Announce(a) => WireJob::Announce {
                volumes: a.volumes.iter().map(|r| WireRaised { room: wire_player(&r.room), was: r.was, set: r.set }).collect(),
                ours: a.ours.clone(),
                back: match &a.back {
                    Back::Source { uri, track, position } => WireBack::Source { uri: uri.clone(), track: *track, position: *position },
                    Back::Named(what) => WireBack::Named { what: what.clone() },
                    Back::Nothing => WireBack::Nothing {},
                },
                playing: a.playing,
            },
            Job::Auto { before, wrote, group, played } => WireJob::Auto {
                played: played.clone(),
                before: wire_sound(before),
                wrote: wire_sound(wrote),
                group: group.as_ref().map(|g| WireGroupJob {
                    was: g.was.as_ref().map(wire_layout),
                    joined: g.joined,
                    moved: g.moved.iter().map(|m| WireMoved { room: wire_player(&m.room), back: m.back.as_ref().map(wire_player) }).collect(),
                    ours: g.ours.clone(),
                }),
            },
        };
        serde_json::to_string_pretty(&Wire { version: 1, room: self.room.clone(), name: self.name.clone(), since: self.since, job }).unwrap_or_default() + "\n"
    }

    /// Strict: anything that isn't exactly a note we wrote is an error that says why.
    pub fn from_text(text: &str) -> Result<Note, String> {
        let w: Wire = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| msg!("note-not-ours", why = e.to_string()))?;
        if w.version != 1 {
            return Err(msg!("note-other-version", version = (w.version as i64)));
        }
        if w.room.is_empty() {
            return Err(msg!("note-no-room"));
        }
        let job = match w.job {
            WireJob::Measure { volume, set_volume, .. } if !(0..=100).contains(&volume) || !(0..=100).contains(&set_volume) => {
                // a hand-edited number is never clamped into something we would then write to the speaker
                return Err(msg!("note-bad-volume", volume = volume, set_volume = set_volume));
            }
            WireJob::Measure { volume, set_volume, trueplay, setting, null, media, named, fallback, ours, group, open, only } => {
                let (change, was) = measured(trueplay, setting.map(|w| *w))?;
                Job::Measure(Box::new(Measure {
                volume,
                set_volume,
                change,
                was,
                null,
                media: media.map(|(uri, meta)| Media { uri, meta }),
                named,
                fallback,
                ours,
                group: group.map(layout),
                open_setting: open || only,
                only_setting: only,
            }))
            }
            WireJob::Fade { before, low, high, started, restore } => {
                // a hand-edited number is never clamped into something we would then write to the speaker
                if ![before, low, high].iter().all(|v| (0..=100).contains(v)) || low > high {
                    return Err(msg!("note-bad-fade", before = before, low = low, high = high));
                }
                Job::Fade(Fade { before, low, high, started, restore })
            }
            WireJob::Announce { volumes, .. } if volumes.iter().any(|r| !(0..=100).contains(&r.was) || !(0..=100).contains(&r.set)) => {
                return Err(msg!("note-bad-announce-volume"));
            }
            WireJob::Announce { back: WireBack::Source { uri, track, .. }, .. } if !keepable(&uri) || track == Some(0) => {
                // an address we would not have written is never sent to a speaker
                return Err(msg!("note-bad-announce-source"));
            }
            WireJob::Announce { volumes, ours, back, playing } => Job::Announce(Box::new(Announce {
                volumes: volumes.into_iter().map(|r| Raised { room: player(r.room), was: r.was, set: r.set }).collect(),
                ours,
                back: match back {
                    WireBack::Source { uri, track, position } => Back::Source { uri, track, position },
                    WireBack::Named { what } => Back::Named(what),
                    WireBack::Nothing {} => Back::Nothing,
                },
                playing,
            })),
            WireJob::Auto { played: Some(p), .. } if !is_digest(&p) => return Err(msg!("note-bad-music")),
            WireJob::Auto { before, wrote, group, played } => Job::Auto {
                played,
                before: sound(before)?,
                wrote: sound(wrote)?,
                group: group.map(|g| GroupJob {
                    was: g.was.map(layout),
                    joined: g.joined,
                    moved: g.moved.into_iter().map(|m| Moved { room: player(m.room), back: m.back.map(player) }).collect(),
                    ours: g.ours,
                }),
            },
        };
        Ok(Note { room: w.room, name: w.name, since: w.since, job })
    }

    /// How old it is at `now`, in seconds. Nothing for a note dated further ahead than a clock may be off.
    pub fn age(&self, now: u64) -> Result<u64, String> {
        if self.since > now.saturating_add(CLOCK_SLACK) {
            return Err(msg!("note-future"));
        }
        Ok(now.saturating_sub(self.since))
    }

    /// What the note says the speaker had, in words, for when it is only reported.
    pub fn held(&self) -> String {
        match &self.job {
            Job::Measure(m) => {
                let mut parts = vec![msg!("note-held-volume", volume = m.volume)];
                // a test without a change switched nothing: its setting is only a placeholder
                if !m.null {
                    parts.push(msg!("note-held-setting", name = m.change.setting.name(), value = m.change.shown(m.was)));
                }
                if let Some(x) = &m.media {
                    parts.push(msg!("note-held-source", label = super::player::plain_label_after(&x.uri)));
                } else if let Some(what) = &m.named {
                    parts.push(msg!("note-held-source", label = super::now::clean_text(what)));
                }
                match &m.group {
                    Some(Layout::Follows(p)) => parts.push(msg!("note-held-follows", room = p.room.as_str())),
                    Some(Layout::Leads(ms)) => parts.push(msg!("note-held-leads", rooms = list_and(&ms.iter().map(|p| p.room.clone()).collect::<Vec<_>>()))),
                    None => {}
                }
                list_comma(&parts)
            }
            Job::Fade(f) => msg!("note-held-volume", volume = f.before),
            Job::Announce(a) => {
                let mut parts: Vec<String> = a.volumes.iter().map(|r| msg!("note-held-announce-volume", room = r.room.room.as_str(), volume = r.was)).collect();
                match &a.back {
                    Back::Source { uri, .. } => parts.push(msg!("note-held-source", label = super::player::label_after_word(uri))),
                    Back::Named(what) => parts.push(msg!("note-held-source", label = what.as_str())),
                    Back::Nothing => {}
                }
                if parts.is_empty() {
                    parts.push(msg!("note-held-announce"));
                }
                list_comma(&parts)
            }
            Job::Auto { before, group, played, .. } => {
                let mut parts: Vec<String> = before.iter().map(|&(s, v)| msg!("note-held-setting", name = s.name(), value = v.shown())).collect();
                if played.is_some() {
                    parts.push(msg!("note-held-music"));
                }
                if let Some(g) = group {
                    match &g.was {
                        Some(Layout::Follows(p)) => parts.push(msg!("note-held-follows", room = p.room.as_str())),
                        Some(Layout::Leads(ms)) => parts.push(msg!("note-held-leads", rooms = list_and(&ms.iter().map(|p| p.room.clone()).collect::<Vec<_>>()))),
                        None => parts.push(msg!("note-held-alone")),
                    }
                    parts.push(msg!("note-held-ruled", rooms = list_and(&g.ours)));
                }
                list_comma(&parts)
            }
        }
    }
}

/// Is a room's group young enough to put back?
pub fn group_fresh(age: u64) -> bool {
    age <= GROUP_FRESH
}

/// What to do about the sound settings after a run ended halfway.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SoundPlan {
    /// Still what we set: put back to the value before.
    pub write: Sound,
    /// Not what we set and not what it was: someone changed it since. The value found.
    pub theirs: Vec<(Setting, Value)>,
    /// The speaker has it and could not say what it is now. Not put back and not given up: the note stays.
    pub unread: Vec<Setting>,
}

/// A setting that still has the value we left in it goes back to what it was. One that has
/// another value was changed since, and is left alone.
pub fn plan_sound(before: &Sound, wrote: &Sound, now: &State) -> SoundPlan {
    let mut plan = SoundPlan::default();
    for &(s, was) in before {
        let Some(cur) = now.value(s) else {
            // a read that failed is not a setting the speaker does not have: that one is let go, this one is tried again
            if now.unread.contains(&s) {
                plan.unread.push(s);
            }
            continue;
        };
        // Speech off in both is "the same", unless the speaker keeps another level than before. That level is ours to put
        // back when it is the one we wrote (the switch went off and the level did not follow), and theirs otherwise.
        let differs = cur.level_differs(was);
        let left_behind = differs && wrote.iter().any(|&(w, v)| w == s && cur.level_left_behind(was, v));
        if cur == was && !differs {
            continue;
        }
        if left_behind || (!differs && wrote.iter().any(|&(w, v)| w == s && v == cur)) {
            plan.write.push((s, was));
        } else {
            plan.theirs.push((s, cur));
        }
    }
    plan
}

/// What to do about a fade that ended halfway.
#[derive(Debug, PartialEq, Eq)]
pub enum FadePlan {
    /// The volume is where the person had it already.
    Fine,
    /// The volume is somewhere the fade took it: put it back to this.
    Write(i64),
    /// The volume is somewhere the fade would not have set it: someone changed it since. The value found.
    Theirs(i64),
}

/// Only a volume inside the range the fade moved in can be the fade's own; any other was set by someone since.
pub fn plan_fade(f: &Fade, now: i64) -> FadePlan {
    if now == f.before || !f.restore {
        FadePlan::Fine
    } else if (f.low..=f.high).contains(&now) {
        FadePlan::Write(f.before)
    } else {
        FadePlan::Theirs(now)
    }
}

/// What to do about a group a rule made, after the run ended halfway.
#[derive(Debug, PartialEq, Eq)]
pub enum GroupPlan {
    /// The room still plays with the rooms the rule left it with: take the rooms out and put the old group back.
    Undo,
    /// The room is back with the group it had before (a kill came before the change, or someone put it back): nothing to do.
    Back,
    /// It is grouped some other way: someone changed it since, so it is left alone.
    Theirs,
}

/// The same rooms, whatever the order and the capitals.
fn same_rooms(a: &[String], b: &[String]) -> bool {
    let key = |l: &[String]| {
        let mut k: Vec<String> = l.iter().map(|n| n.trim().to_lowercase()).collect();
        k.sort();
        k
    };
    key(a) == key(b)
}

/// Is a group ours to take apart? Only while the room plays with the rooms the rule left it with. `mates` are the
/// names it reads as grouped with now.
pub fn plan_group(g: &GroupJob, mates: &[String]) -> GroupPlan {
    if same_rooms(mates, &g.ours) {
        return GroupPlan::Undo;
    }
    let back = match &g.was {
        None => mates.is_empty(),
        Some(l) => layout_intact(l, mates),
    };
    if back {
        GroupPlan::Back
    } else {
        GroupPlan::Theirs
    }
}

/// What to do about an announcement that ended halfway.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AnnouncePlan {
    /// Rooms still at the volume we set: back to what they had.
    pub volumes: Vec<(Player, i64)>,
    /// The speaker still plays our announcement: put the source back.
    pub source: bool,
    /// Things that changed since and are left alone, in words.
    pub theirs: Vec<String>,
}

/// Only what still looks like ours is put back. `now` is the volume each raised room reads at now (none: it
/// could not be read, and it is left as it is). `uri` is what the speaker holds now.
pub fn plan_announce(a: &Announce, now: &[(Player, Option<i64>)], uri: &str) -> AnnouncePlan {
    let mut plan = AnnouncePlan::default();
    for r in &a.volumes {
        match now.iter().find(|(p, _)| p.uuid == r.room.uuid).and_then(|(_, v)| *v) {
            Some(v) if v == r.set && r.set != r.was => plan.volumes.push((r.room.clone(), r.was)),
            Some(v) if v != r.was => plan.theirs.push(msg!("note-theirs-announce-volume", room = r.room.room.as_str(), now = v, was = r.was)),
            _ => {}
        }
    }
    plan.source = a.ours.as_deref().is_some_and(|o| !o.is_empty() && uri.starts_with(o));
    plan
}

/// What to do about a measurement that ended halfway.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MeasurePlan {
    pub volume: Option<i64>,
    /// The measured setting is still ours: put back to this.
    pub setting: Option<Value>,
    /// The speaker is still on our noise: stop it and go back to the source before.
    pub source: bool,
    /// The room is still alone: put the group back.
    pub group: bool,
    /// The room layout could not be read, so it is not known whether the room is alone: nothing is joined or left, and the
    /// note stays so the next start looks again.
    pub group_unread: bool,
    /// Things that changed since and are left alone, in words.
    pub theirs: Vec<String>,
    /// The measured setting could not be read, so what it is now is not known: the note stays and it is tried again.
    pub unread: Option<Setting>,
}

/// Is the group whole already? Rooms are told apart by name, as the speaker reports them.
pub fn layout_intact(layout: &Layout, mates: &[String]) -> bool {
    match layout {
        Layout::Follows(lead) => mates.contains(&lead.room),
        Layout::Leads(members) => members.iter().all(|p| mates.contains(&p.room)),
    }
}

/// A note that holds only the measured setting: read, and put back only while it still has one of the two values the run
/// switched between. Another value is the person's choice. A setting that can't be read is kept open.
fn plan_setting_only(m: &Measure, now: &State) -> MeasurePlan {
    let mut plan = MeasurePlan::default();
    if now.unread.contains(&m.change.setting) {
        plan.unread = Some(m.change.setting);
    } else if let Some(cur) = now.value(m.change.setting).filter(|c| *c != m.was) {
        if cur == m.change.first || cur == m.change.second {
            plan.setting = Some(m.was);
        } else {
            plan.theirs.push(msg!("note-theirs-setting", name = m.change.setting.name(), now = m.change.shown(cur), was = m.change.shown(m.was)));
        }
    }
    plan
}

/// Only what still looks like ours is put back. The volume is ours while it is the noise volume; the source
/// while it is our noise; the measured setting (which the run switches between two values) while it has one of
/// those two values and either of the other two still is ours.
pub fn plan_measure(m: &Measure, now: &State, uri: &str, age: u64) -> MeasurePlan {
    let mut plan = MeasurePlan::default();
    if m.only_setting {
        return plan_setting_only(m, now);
    }
    let vol_ours = now.volume == m.set_volume;
    let src_ours = m.ours.as_deref().is_some_and(|o| !o.is_empty() && uri.starts_with(o));
    if vol_ours && m.set_volume != m.volume {
        plan.volume = Some(m.volume);
    } else if now.volume != m.volume {
        plan.theirs.push(msg!("note-theirs-volume", now = now.volume, used = m.set_volume, was = m.volume));
    }
    // a test without a change never switched the setting, so there is nothing of ours to put back
    if !m.null && now.unread.contains(&m.change.setting) {
        plan.unread = Some(m.change.setting);
    }
    if let Some(cur) = now.value(m.change.setting).filter(|c| *c != m.was && !m.null) {
        if (cur == m.change.first || cur == m.change.second) && (m.open_setting || vol_ours || src_ours) {
            plan.setting = Some(m.was);
        } else {
            plan.theirs.push(msg!("note-theirs-setting", name = m.change.setting.name(), now = m.change.shown(cur), was = m.change.shown(m.was)));
        }
    }
    plan.source = src_ours;
    if let Some(l) = &m.group {
        if now.layout_unread {
            plan.group_unread = true;
        } else if now.grouped_with.is_empty() && !group_fresh(age) {
            plan.theirs.push(msg!("note-theirs-group-old"));
        } else if now.grouped_with.is_empty() {
            plan.group = true;
        } else if !layout_intact(l, &now.grouped_with) {
            plan.theirs.push(msg!("note-theirs-grouped", rooms = list_and(&now.grouped_with)));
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

    fn announce() -> Announce {
        Announce {
            volumes: vec![Raised { room: p("Kitchen", "RINCON_K"), was: 15, set: 45 }],
            ours: Some("http://192.0.2.5:4000/".into()),
            back: Back::Source { uri: "x-rincon-queue:RINCON_A#0".into(), track: Some(3), position: Some(95) },
            playing: true,
        }
    }

    fn announce_note(a: Announce) -> Note {
        Note { room: "RINCON_A".into(), name: "Den".into(), since: 1_700_000_000, job: Job::Announce(Box::new(a)) }
    }

    #[test]
    fn an_announcement_note_reads_back_the_same() {
        let n = announce_note(announce());
        assert_eq!(Note::from_text(&n.to_text()).unwrap(), n);
        for back in [Back::Named("Radio".into()), Back::Nothing] {
            let n = announce_note(Announce { back, ..announce() });
            assert_eq!(Note::from_text(&n.to_text()).unwrap(), n);
        }
    }

    #[test]
    fn only_the_tv_a_line_in_and_the_queue_are_kept_and_never_the_description() {
        let media = |uri: &str| Media { uri: uri.into(), meta: "<DIDL-Lite>SECRET</DIDL-Lite>".into() };
        let kept = |uri: &str| back_of(&media(uri), "Radio", Some(2), Some(Duration::from_secs(9)));
        assert_eq!(kept("x-sonos-htastream:RINCON_A:spdif"), Back::Source { uri: "x-sonos-htastream:RINCON_A:spdif".into(), track: None, position: None });
        assert_eq!(kept("x-rincon-stream:RINCON_A"), Back::Source { uri: "x-rincon-stream:RINCON_A".into(), track: None, position: None });
        assert_eq!(kept("x-rincon-queue:RINCON_A#0"), Back::Source { uri: "x-rincon-queue:RINCON_A#0".into(), track: Some(2), position: Some(9) });
        for uri in ["x-sonosapi-stream:s1?sid=254&sn=7", "x-sonos-spotify:spotify%3atrack%3a1?sid=9&sn=3", "http://radio.example/live"] {
            assert_eq!(kept(uri), Back::Named("Radio".into()), "{uri} is named, not kept");
        }
        assert_eq!(kept(""), Back::Nothing);
        let text = announce_note(Announce { back: kept("x-sonosapi-stream:s1?sid=254&sn=7"), ..announce() }).to_text();
        assert!(!text.contains("sid=") && !text.contains("SECRET") && !text.contains("meta"), "{text}");
    }

    #[test]
    fn an_announcement_note_with_a_made_up_volume_or_address_is_refused() {
        let text = announce_note(announce()).to_text();
        let bad_volume = text.replace("\"set\": 45", "\"set\": 450");
        assert!(Note::from_text(&bad_volume).unwrap_err().contains("not between 0 and 100"));
        let bad_address = text.replace("x-rincon-queue:RINCON_A#0", "http://evil.example/x");
        assert!(Note::from_text(&bad_address).unwrap_err().contains("would not have kept"));
        let track_zero = text.replace("\"track\": 3", "\"track\": 0");
        assert!(Note::from_text(&track_zero).is_err());
    }

    #[test]
    fn what_to_put_back_after_an_announcement_is_only_what_is_still_ours() {
        let a = announce();
        let kitchen = a.volumes[0].room.clone();
        let plan = plan_announce(&a, &[(kitchen.clone(), Some(45))], "http://192.0.2.5:4000/doorbell.mp3");
        assert_eq!((plan.volumes.clone(), plan.source, plan.theirs.len()), (vec![(kitchen.clone(), 15)], true, 0));
        let plan = plan_announce(&a, &[(kitchen.clone(), Some(30))], "x-rincon-queue:RINCON_A#0");
        assert!(plan.volumes.is_empty() && !plan.source && plan.theirs.len() == 1, "{plan:?}");
        let plan = plan_announce(&a, &[(kitchen.clone(), Some(15))], "x-rincon-queue:RINCON_A#0");
        assert_eq!(plan, AnnouncePlan::default(), "nothing was changed yet: nothing to do");
        let plan = plan_announce(&a, &[(kitchen, None)], "");
        assert_eq!(plan, AnnouncePlan::default(), "a volume that can't be read is left alone");
    }

    fn measure() -> Measure {
        Measure {
            volume: 33,
            set_volume: 20,
            change: Change::trueplay(),
            was: Value::On(true),
            null: false,
            media: Some(Media { uri: "x-sonos-htastream:RINCON_A:spdif".into(), meta: String::new() }),
            named: None,
            open_setting: false,
            only_setting: false,
            fallback: "x-rincon-queue:RINCON_A#0".into(),
            ours: Some("http://192.0.2.5:4000/".into()),
            group: Some(Layout::Leads(vec![p("Kitchen", "RINCON_K")])),
        }
    }

    use crate::domain::Trueplay;

    fn state(volume: i64, trueplay: Trueplay, mates: &[&str]) -> State {
        State { volume, trueplay, grouped_with: mates.iter().map(|s| s.to_string()).collect(), ..State::default() }
    }

    const NOISE: &str = "http://192.0.2.5:4000/abc/pink.wav";

    #[test]
    fn a_note_survives_the_text_it_is_kept_in() {
        let measure = Note { room: "RINCON_A".into(), name: "Living Room".into(), since: 1_700_000_000, job: Job::Measure(Box::new(measure())) };
        assert_eq!(Note::from_text(&measure.to_text()), Ok(measure));
        let auto = Note { room: "RINCON_A".into(), name: "Den".into(), since: 1_700_000_000, job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))], group: None, played: None } };
        assert_eq!(Note::from_text(&auto.to_text()), Ok(auto));
    }

    #[test]
    fn a_fade_note_survives_its_text_and_refuses_numbers_that_make_no_sense() {
        let fade = Note { room: "RINCON_A".into(), name: "Den".into(), since: 1_700_000_000, job: Job::Fade(Fade { before: 33, low: 0, high: 33, started: true, restore: true }) };
        assert_eq!(Note::from_text(&fade.to_text()), Ok(fade.clone()));
        assert_eq!(fade.held(), "the volume was 33");
        let text = fade.to_text();
        for bad in [text.replace("\"before\": 33", "\"before\": 101"), text.replace("\"low\": 0", "\"low\": -1"), text.replace("\"high\": 33", "\"high\": 255"), text.replace("\"low\": 0", "\"low\": 40")] {
            let e = Note::from_text(&bad).unwrap_err();
            assert!(e.contains("outside 0 to 100"), "{bad}: {e}");
        }
    }

    #[test]
    fn only_a_volume_the_fade_could_have_set_is_put_back() {
        let f = Fade { before: 30, low: 0, high: 30, started: false, restore: true };
        assert_eq!(plan_fade(&f, 30), FadePlan::Fine);
        assert_eq!(plan_fade(&f, 12), FadePlan::Write(30));
        assert_eq!(plan_fade(&f, 0), FadePlan::Write(30));
        assert_eq!(plan_fade(&f, 31), FadePlan::Theirs(31));
        // a fade in to a quieter volume than the one before: the volume before is outside the range and is already right
        let up = Fade { before: 40, low: 0, high: 20, started: false, restore: true };
        assert_eq!(plan_fade(&up, 40), FadePlan::Fine);
        assert_eq!(plan_fade(&up, 15), FadePlan::Write(40));
        assert_eq!(plan_fade(&up, 25), FadePlan::Theirs(25));
        // a fade in on music that was playing has nothing to go back to
        let climbed = Fade { before: 10, low: 10, high: 30, started: false, restore: false };
        assert_eq!(plan_fade(&climbed, 20), FadePlan::Fine);
    }

    #[test]
    fn a_broken_note_is_refused_whole() {
        let good = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))], group: None, played: None } }.to_text();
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
        let plan = plan_measure(&measure(), &state(20, Trueplay::Off, &[]), NOISE, 0);
        assert_eq!(plan, MeasurePlan { volume: Some(33), setting: Some(Value::On(true)), source: true, group: true, group_unread: false, theirs: vec![], unread: None });
    }

    #[test]
    fn a_test_without_a_change_never_writes_its_placeholder_back() {
        // the room was tuned after the killed run began: the placeholder is not what it had, so it is never written
        let m = Measure { null: true, ..measure() };
        let plan = plan_measure(&m, &state(20, Trueplay::Off, &[]), NOISE, 0);
        assert_eq!(plan.setting, None);
        assert!(plan.theirs.is_empty(), "{plan:?}");
        assert!(plan.volume.is_some() && plan.source, "the volume and the source still go back: {plan:?}");
        // the mark survives the file, and a note without it (an older one) is not a null run
        let text = Note { room: "RINCON_A".into(), name: "Room".into(), since: 1, job: Job::Measure(Box::new(m)) }.to_text();
        assert!(text.contains("\"null\": true"), "{text}");
        let Job::Measure(back) = Note::from_text(&text).unwrap().job else { panic!("measure") };
        assert!(back.null);
        let older = Note { room: "RINCON_A".into(), name: "Room".into(), since: 1, job: Job::Measure(Box::new(measure())) }.to_text();
        assert!(!older.contains("null"), "{older}");
        let Job::Measure(back) = Note::from_text(&older).unwrap().job else { panic!("measure") };
        assert!(!back.null);
    }

    #[test]
    fn a_held_note_for_a_test_without_a_change_does_not_name_the_placeholder() {
        let held = |null| Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(Measure { null, ..measure() })) }.held();
        assert!(held(false).contains("Trueplay"), "{}", held(false));
        assert!(!held(true).contains("Trueplay") && held(true).contains("33"), "{}", held(true));
    }

    #[test]
    fn a_volume_changed_since_is_left_alone_and_reported() {
        let plan = plan_measure(&measure(), &state(41, Trueplay::On, &[]), NOISE, 0);
        assert_eq!(plan.volume, None);
        assert!(plan.source && plan.theirs.len() == 1 && plan.theirs[0].contains("41"), "{plan:?}");
    }

    #[test]
    fn trueplay_is_only_ours_while_the_volume_or_the_source_is() {
        let m = measure();
        // the volume is no longer ours but the noise still plays: ours
        assert_eq!(plan_measure(&m, &state(50, Trueplay::Off, &[]), NOISE, 0).setting, Some(Value::On(true)));
        // the volume is ours but the source is not
        assert_eq!(plan_measure(&m, &state(20, Trueplay::Off, &[]), "x-sonos-htastream:RINCON_A:spdif", 0).setting, Some(Value::On(true)));
        // neither: someone changed it since
        let plan = plan_measure(&m, &state(50, Trueplay::Off, &[]), "x-sonos-htastream:RINCON_A:spdif", 0);
        assert_eq!(plan.setting, None);
        assert!(plan.theirs.iter().any(|t| t.contains("Trueplay")), "{plan:?}");
    }

    #[test]
    fn a_speaker_that_is_back_already_needs_nothing() {
        let plan = plan_measure(&measure(), &state(33, Trueplay::On, &["Kitchen"]), "x-sonos-htastream:RINCON_A:spdif", 0);
        assert_eq!(plan, MeasurePlan::default());
    }

    #[test]
    fn a_group_that_changed_is_left_alone() {
        let plan = plan_measure(&measure(), &state(33, Trueplay::On, &["Bedroom"]), "x-sonos-htastream:RINCON_A:spdif", 0);
        assert!(!plan.group && plan.theirs.len() == 1 && plan.theirs[0].contains("Bedroom"), "{plan:?}");
    }

    #[test]
    fn without_an_address_for_our_noise_the_source_is_never_called_ours() {
        let m = Measure { ours: None, ..measure() };
        assert!(!plan_measure(&m, &state(20, Trueplay::On, &[]), NOISE, 0).source);
        let m = Measure { ours: Some(String::new()), ..measure() };
        assert!(!plan_measure(&m, &state(20, Trueplay::On, &[]), NOISE, 0).source, "an empty start matches everything");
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

    #[test]
    fn a_field_we_do_not_know_makes_the_note_unusable() {
        let m = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(measure())) }.to_text();
        assert!(Note::from_text(&m).is_ok());
        // at the top, in the job, and in a player of the group
        for bad in [m.replacen("\"version\": 1,", "\"version\": 1,\n  \"extra\": 1,", 1), m.replacen("\"volume\": 33,", "\"volume\": 33,\n    \"loud\": true,", 1), m.replacen("\"uuid\":", "\"sneaky\": 1,\n          \"uuid\":", 1)] {
            let e = Note::from_text(&bad).unwrap_err();
            assert!(e.contains("unknown field"), "{e}");
        }
    }

    #[test]
    fn a_hand_edited_volume_out_of_range_is_not_clamped_but_refused() {
        let good = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(measure())) }.to_text();
        for (from, to) in [("\"volume\": 33", "\"volume\": 101"), ("\"volume\": 33", "\"volume\": -1"), ("\"set_volume\": 20", "\"set_volume\": 255")] {
            let e = Note::from_text(&good.replace(from, to)).unwrap_err();
            assert!(e.contains("outside 0 to 100"), "{e}");
        }
    }

    #[test]
    fn age_is_counted_and_a_note_from_the_future_is_not_believed() {
        let n = Note { room: "R".into(), name: "Den".into(), since: 1_000, job: Job::Auto { before: vec![], wrote: vec![], group: None, played: None } };
        assert_eq!(n.age(1_600), Ok(600));
        assert_eq!(n.age(1_000 - CLOCK_SLACK), Ok(0), "a clock a little behind is fine");
        assert!(n.age(1_000 - CLOCK_SLACK - 1).is_err());
    }

    #[test]
    fn in_dutch_the_source_a_note_held_has_its_article_and_a_radio_never_shows_its_address() {
        let (queue, radio, tv) = ("x-rincon-queue:RINCON_A#0", "x-sonosapi-stream:s24861?sid=254&flags=8224&sn=0", "x-sonos-htastream:RINCON_A:spdif");
        let measured = |uri: &str| Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(Measure { media: Some(Media { uri: uri.into(), meta: String::new() }), group: None, ..measure() })) }.held();
        let announced = |uri: &str| Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Announce(Box::new(Announce { volumes: vec![], ours: None, back: Back::Source { uri: uri.into(), track: None, position: None }, playing: true })) }.held();
        crate::i18n::tests::in_language("nl", || {
            for (uri, said) in [(queue, "de wachtrij speelde"), (radio, "de radio speelde"), (tv, "tv speelde")] {
                assert!(measured(uri).ends_with(said), "{uri}: {}", measured(uri));
                assert_eq!(announced(uri), said, "{uri}");
            }
        });
        assert_eq!(announced(radio), "it was playing the radio");
        assert_eq!(announced(queue), "it was playing the queue");
        assert!(!announced(radio).contains("x-sonos") && !announced(radio).contains("sid="));
    }

    #[test]
    fn what_the_note_held_is_said_in_words() {
        let n = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(measure())) };
        assert_eq!(n.held(), "the volume was 33, Trueplay was on, it was playing TV, Kitchen played with it");
        let a = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![], group: None, played: None } };
        assert_eq!(a.held(), "sub was 4");
    }

    #[test]
    fn an_old_note_does_not_rejoin_a_group() {
        let old = plan_measure(&measure(), &state(33, Trueplay::On, &[]), "x-sonos-htastream:RINCON_A:spdif", GROUP_FRESH + 1);
        assert!(!old.group && old.theirs.iter().any(|t| t.contains("too old to rejoin")), "{old:?}");
        let young = plan_measure(&measure(), &state(33, Trueplay::On, &[]), "x-sonos-htastream:RINCON_A:spdif", GROUP_FRESH);
        assert!(young.group);
    }

    fn loudness_run() -> Measure {
        Measure { change: Change { setting: Setting::Loudness, first: Value::On(false), second: Value::On(true) }, was: Value::On(false), ..measure() }
    }

    fn sub_run() -> Measure {
        Measure { change: Change { setting: Setting::Sub, first: Value::Level(0), second: Value::Level(4) }, was: Value::Level(2), ..measure() }
    }

    #[test]
    fn a_note_for_another_setting_survives_its_text_and_the_first_notes_keep_their_form() {
        for m in [loudness_run(), sub_run()] {
            let note = Note { room: "RINCON_A".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(m)) };
            let text = note.to_text();
            assert!(text.contains("\"setting\"") && !text.contains("\"trueplay\""), "{text}");
            assert_eq!(Note::from_text(&text), Ok(note));
        }
        let first = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(measure())) }.to_text();
        assert!(first.contains("\"trueplay\": true") && !first.contains("\"setting\""), "a Trueplay run writes what the first notes had: {first}");
        // a note exactly as the version before wrote it
        let old = "{\"version\":1,\"room\":\"R\",\"name\":\"Den\",\"since\":1,\"job\":{\"kind\":\"measure\",\"volume\":30,\"set_volume\":20,\"trueplay\":false,\"media\":null,\"fallback\":\"x\",\"ours\":null,\"group\":null}}";
        let Job::Measure(m) = Note::from_text(old).unwrap().job else { panic!() };
        assert_eq!((m.change, m.was), (Change::trueplay(), Value::On(false)));
    }

    #[test]
    fn a_note_that_says_what_was_measured_twice_or_not_at_all_is_refused() {
        let sub = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(sub_run())) }.to_text();
        let both = sub.replacen("\"volume\": 33,", "\"volume\": 33,\n    \"trueplay\": true,", 1);
        assert!(Note::from_text(&both).unwrap_err().contains("which setting"), "{both}");
        let none = sub.replacen("\"setting\"", "\"nothing\"", 1);
        assert!(Note::from_text(&none).is_err());
    }

    #[test]
    fn a_hand_edited_setting_in_a_note_is_refused_and_never_pulled_into_range() {
        let sub = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(sub_run())) }.to_text();
        for (from, to) in [("\"second\": \"4\"", "\"second\": \"40\""), ("\"second\": \"4\"", "\"second\": \"loud\""), ("\"first\": \"0\"", "\"first\": \"4\""), ("\"key\": \"sub\"", "\"key\": \"sofa\""), ("\"was\": \"2\"", "\"was\": \"99\"")] {
            assert!(sub.contains(from), "{from}: {sub}");
            assert!(Note::from_text(&sub.replace(from, to)).is_err(), "{to}");
        }
        let night = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(Measure { change: Change { setting: Setting::Volume, first: Value::Level(1), second: Value::Level(2) }, was: Value::Level(1), ..measure() })) }.to_text();
        assert!(Note::from_text(&night).unwrap_err().contains("can't be measured"), "the volume is not a setting a run switches");
    }

    #[test]
    fn a_setting_is_ours_only_while_it_has_one_of_the_two_values_and_the_noise_or_volume_is_ours() {
        // loudness was off, the run left it on, the noise still plays: put back
        let m = loudness_run();
        let on = State { loudness: true, ..state(20, Trueplay::On, &[]) };
        assert_eq!(plan_measure(&m, &on, NOISE, 0).setting, Some(Value::On(false)));
        // already back: nothing
        let off = State { loudness: false, ..state(33, Trueplay::On, &[]) };
        assert_eq!(plan_measure(&m, &off, "x-sonos-htastream:RINCON_A:spdif", 0).setting, None);
        // someone switched it on after the run was over: not ours
        let theirs = State { loudness: true, ..state(33, Trueplay::On, &[]) };
        let plan = plan_measure(&m, &theirs, "x-sonos-htastream:RINCON_A:spdif", 0);
        assert!(plan.setting.is_none() && plan.theirs.iter().any(|t| t.contains("loudness is on")), "{plan:?}");
        // a level moved to a third value is theirs, even in the middle of our noise
        let s = sub_run();
        let moved = State { sub: 9, ..state(20, Trueplay::On, &[]) };
        let plan = plan_measure(&s, &moved, NOISE, 0);
        assert!(plan.setting.is_none() && plan.theirs.iter().any(|t| t.contains("sub is +9, and it was +2")), "{plan:?}");
        // one of the two values: ours
        let ours = State { sub: 4, ..state(20, Trueplay::On, &[]) };
        assert_eq!(plan_measure(&s, &ours, NOISE, 0).setting, Some(Value::Level(2)));
        // a setting that is not read (an untuned room's Trueplay) is not touched
        let untuned = State { trueplay: Trueplay::NotTuned, ..state(20, Trueplay::On, &[]) };
        assert_eq!(plan_measure(&measure(), &untuned, NOISE, 0).setting, None);
    }

    #[test]
    fn a_note_for_another_setting_says_what_it_held() {
        let n = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(Measure { group: None, media: None, ..sub_run() })) };
        assert_eq!(n.held(), "the volume was 33, sub was +2");
    }

    fn group_job() -> GroupJob {
        GroupJob {
            was: Some(Layout::Follows(p("Kitchen", "RINCON_K"))),
            joined: true,
            moved: vec![Moved { room: p("Office", "RINCON_O"), back: None }, Moved { room: p("Den", "RINCON_D"), back: Some(p("Attic", "RINCON_A")) }],
            ours: vec!["Living Room".into(), "Office".into()],
        }
    }

    fn mates(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_note_with_a_group_is_written_and_read_back_the_same() {
        let note = Note { room: "RINCON_B".into(), name: "Bar".into(), since: 1000, job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: Some(group_job()), played: None } };
        assert_eq!(Note::from_text(&note.to_text()).unwrap(), note);
        let alone = Note { job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: Some(GroupJob { was: None, joined: false, moved: Vec::new(), ours: mates(&["Office"]) }), played: None }, ..note };
        assert_eq!(Note::from_text(&alone.to_text()).unwrap(), alone, "a room that was alone");
    }

    #[test]
    fn a_note_without_a_group_reads_and_writes_as_before() {
        let old = r#"{"version":1,"room":"RINCON_B","name":"Bar","since":5,"job":{"kind":"auto","before":[["vol","10"]],"wrote":[["vol","20"]]}}"#;
        let note = Note::from_text(old).unwrap();
        assert_eq!(note.job, Job::Auto { before: vec![(Setting::Volume, Value::Level(10))], wrote: vec![(Setting::Volume, Value::Level(20))], group: None, played: None });
        assert!(!note.to_text().contains("group"), "nothing new in a note that has no group: {}", note.to_text());
    }

    #[test]
    fn a_group_with_a_stray_field_is_not_one_of_ours() {
        let bad = r#"{"version":1,"room":"R","name":"Bar","since":5,"job":{"kind":"auto","before":[],"wrote":[],"group":{"was":null,"joined":false,"moved":[],"ours":[],"extra":1}}}"#;
        assert!(Note::from_text(bad).unwrap_err().contains("isn't a note sonostune wrote"));
    }

    #[test]
    fn a_group_is_taken_apart_only_while_it_is_still_what_the_rule_made() {
        let g = group_job();
        assert_eq!(plan_group(&g, &mates(&["office", " Living Room"])), GroupPlan::Undo, "order and capitals don't matter");
        assert_eq!(plan_group(&g, &mates(&["Living Room", "Office", "Den"])), GroupPlan::Theirs, "someone added a room");
        assert_eq!(plan_group(&g, &mates(&["Living Room"])), GroupPlan::Theirs, "someone took a room out");
        assert_eq!(plan_group(&g, &[]), GroupPlan::Theirs, "someone ungrouped it");
    }

    #[test]
    fn a_room_already_back_where_it_was_needs_nothing() {
        let g = group_job();
        assert_eq!(plan_group(&g, &mates(&["Kitchen"])), GroupPlan::Back, "a kill came before the join: it still follows Kitchen");
        let alone = GroupJob { was: None, joined: true, moved: Vec::new(), ours: mates(&["Kitchen"]) };
        assert_eq!(plan_group(&alone, &[]), GroupPlan::Back, "it played on its own, and does");
        assert_eq!(plan_group(&alone, &mates(&["Kitchen"])), GroupPlan::Undo);
        assert_eq!(plan_group(&alone, &mates(&["Den"])), GroupPlan::Theirs);
    }

    #[test]
    fn a_group_is_told_in_words_when_a_note_is_only_reported() {
        let note = Note { room: "R".into(), name: "Bar".into(), since: 1, job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: Some(group_job()), played: None } };
        assert_eq!(note.held(), "it played with Kitchen, a rule had grouped it with Living Room and Office");
    }
    #[test]
    fn a_note_keeps_the_music_as_a_digest_and_old_notes_still_read() {
        let note = Note { room: "R".into(), name: "Den".into(), since: 1, job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: None, played: Some(music_digest("x-sonosapi-stream:s1?sid=9&sn=2")) } };
        let text = note.to_text();
        assert!(!text.contains("sonosapi") && !text.contains("sn=2"), "{text}");
        assert_eq!(Note::from_text(&text).unwrap(), note);
        assert!(note.held().contains("music"), "{}", note.held());
        // a note from before this existed has no such field
        let old = Note { job: Job::Auto { before: Vec::new(), wrote: Vec::new(), group: None, played: None }, ..note.clone() }.to_text();
        assert!(!old.contains("played"));
        assert!(matches!(Note::from_text(&old).unwrap().job, Job::Auto { played: None, .. }));
        // something that is not a digest we write is refused
        for bad in ["x-sonosapi-stream:s1", "", "ABCDEF0123456789", "0123456789abcde"] {
            let t = text.replace(&music_digest("x-sonosapi-stream:s1?sid=9&sn=2"), bad);
            assert!(Note::from_text(&t).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_setting_that_could_not_be_read_is_not_a_setting_the_speaker_does_not_have() {
        let before = vec![(Setting::Trueplay, Value::On(true)), (Setting::Light, Value::On(true))];
        let wrote = vec![(Setting::Trueplay, Value::On(false)), (Setting::Light, Value::On(false))];
        // never tuned and the speaker said so: nothing to put back, nothing open
        let none = State { trueplay: Trueplay::NotTuned, light: None, ..State::default() };
        assert_eq!(plan_sound(&before, &wrote, &none), SoundPlan::default());
        // the read failed: still open
        let failed = State { unread: vec![Setting::Trueplay, Setting::Light], ..none };
        assert_eq!(plan_sound(&before, &wrote, &failed).unread, vec![Setting::Trueplay, Setting::Light]);
        // the measured setting too, but not for a test without a change
        let m = measure();
        let failed = State { unread: vec![Setting::Trueplay], ..state(20, Trueplay::NotTuned, &[]) };
        assert_eq!(plan_measure(&m, &failed, NOISE, 0).unread, Some(Setting::Trueplay));
        assert_eq!(plan_measure(&Measure { null: true, ..m }, &failed, NOISE, 0).unread, None);
    }

    #[test]
    fn a_measurement_note_keeps_no_more_of_the_source_than_an_announcement_note() {
        let radio = Media { uri: "x-sonosapi-stream:s1?sid=254&sn=7".into(), meta: "<DIDL-Lite>SECRET</DIDL-Lite>".into() };
        let n = Note { room: "RINCON_A".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(Measure { media: Some(radio.clone()), ..measure() })) };
        let text = n.to_text();
        assert!(!text.contains("SECRET") && !text.contains("sid=") && !text.contains("DIDL"), "{text}");
        let Job::Measure(back) = Note::from_text(&text).unwrap().job else { panic!() };
        assert_eq!((back.media, back.named.is_some()), (None, true), "only what it was, as a word");
        // the TV is kept by address, without its description
        let tv = Measure { media: Some(Media { uri: "x-sonos-htastream:RINCON_A:spdif".into(), meta: "SECRET".into() }), ..measure() };
        let text = Note { room: "RINCON_A".into(), name: "Den".into(), since: 1, job: Job::Measure(Box::new(tv)) }.to_text();
        assert!(!text.contains("SECRET") && text.contains("x-sonos-htastream:"), "{text}");
    }

    #[test]
    fn a_setting_marked_open_is_ours_whatever_the_volume_and_the_source_say() {
        // the volume and the source are back (or the person changed them): only the open mark makes Trueplay ours
        let back = state(33, Trueplay::On, &[]);
        let m = Measure { was: Value::On(false), group: None, ..measure() };
        assert_eq!(plan_measure(&m, &back, "x-sonos-htastream:RINCON_A:spdif", 0).setting, None, "not open: it reads as a choice");
        let open = Measure { open_setting: true, ..m.clone() };
        assert_eq!(plan_measure(&open, &back, "x-sonos-htastream:RINCON_A:spdif", 0).setting, Some(Value::On(false)));
    }

    #[test]
    fn a_layout_that_could_not_be_read_is_not_a_room_on_its_own() {
        let m = measure();
        let alone = state(33, Trueplay::On, &[]);
        assert!(plan_measure(&m, &alone, NOISE, 0).group, "alone and fresh: the group goes back");
        let unknown = State { layout_unread: true, ..alone.clone() };
        for age in [0, 3600 * 24 * 30] {
            let plan = plan_measure(&m, &unknown, NOISE, age);
            assert!(!plan.group && plan.group_unread, "age {age}: nothing is joined, and it is said why: {plan:?}");
            assert!(plan.theirs.is_empty(), "age {age}: not called someone else's choice either: {:?}", plan.theirs);
        }
        let none = Measure { group: None, ..m };
        assert!(!plan_measure(&none, &unknown, NOISE, 0).group_unread, "a run that took no group has nothing to say about it");
    }
}
