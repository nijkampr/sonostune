//! A real speaker over UPnP/SOAP on port 1400.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::discovery::{coordinator_of, group_mates, rooms_in, satellites, topology};
use super::http::{get_within, soap, soap_error, Service, AUDIO_IN, AVT, DEVICE, DIRECTORY, GROUP_RENDER, RENDER};
use super::library;
use super::queue;
use super::now::{base_url, now_playing, plain as plain_button, plain_read, plain_sleep, plain_sleep_read};
use super::xml::{didl, didl_stream, didl_track, escape, tag};
use crate::adapters::fileserver::mime_for;
use crate::app::leader::Lead;
use crate::app::ports::{Network, QueuePage, QueueSpeaker, SaidNo, Speaker};
use crate::domain::library::Page;
use crate::domain::tracklist::QueueEntry;
use crate::domain::now::{clean_text, clock_for_speaker};
use crate::domain::player::source_label;
use crate::domain::setting::{Distance, MusicMode};
use crate::domain::battery::{model_may_have_battery, parse_status, Reading};
use crate::domain::sleep;
use crate::domain::*;
use crate::i18n::msg;
use crate::R;

pub struct UpnpSpeaker {
    player: Player,
    /// What the room layout said about this room, and when we last asked. The
    /// layout is a large document and rarely changes, so it isn't fetched on every read.
    wired: Mutex<Option<(Instant, Layout)>>,
    /// Whether the speaker has a line-in: asked once, the answer does not change.
    line_in: Mutex<Option<bool>>,
    /// The last answer to whether the volume is fixed. Kept when a later ask fails, so the window's slider doesn't come and go.
    fixed: Mutex<FixedKnown>,
    /// The same for the other rooms this speaker is asked about (by unit id), so a room's answer is kept between questions.
    rooms_fixed: Mutex<std::collections::HashMap<String, RoomFixed>>,
    /// The other rooms (by unit id) that answered as themselves a moment ago, so a change to several rooms asks each once.
    confirmed: Mutex<std::collections::HashMap<String, (Instant, Player)>>,
    /// The model name (is it a Sonos Amp, does it play Atmos): asked once, the answer does not change.
    amp: Mutex<AmpKnown>,
    /// The last answer about the battery and when it came: a battery changes slowly, so a window that reads every few seconds asks the speaker twice a minute.
    battery: Mutex<Option<(Instant, Reading)>>,
    /// How long a kept battery answer is believed.
    battery_for: Duration,
    /// How long a kept answer about a fixed volume is believed (this room's and the other rooms').
    fixed_for: Duration,
}

/// What we know about whether the volume of this speaker is fixed.
#[derive(Default)]
struct FixedKnown {
    /// The last answer. Kept when a later ask fails, so the window's slider doesn't come and go.
    last: Option<bool>,
    /// When the last answer came: after `fixed_for` it is asked again, so a room that went from fixed to variable is noticed.
    at: Option<Instant>,
    /// The speaker said it has no such question: that does not change, so it is not asked again.
    absent: bool,
}

/// What we know about another room's fixed volume.
struct RoomFixed {
    fixed: bool,
    /// When it was asked; None when the room said it has no such question (never asked again).
    at: Option<Instant>,
}

/// How long another room's answer is believed without asking again.
const FIXED_FOR: Duration = Duration::from_secs(60);

/// How one ask about a fixed volume went.
enum Asked {
    Is(bool),
    Absent,
    Failed,
}

/// What we know about the speaker's model.
#[derive(Clone)]
enum AmpKnown {
    Unknown,
    Is(String),
    /// The description could not be fetched at this moment: not asked again until `AMP_RETRY` has passed.
    Failed(Instant),
}

/// How long a failed look at the description is left alone, so a stalled speaker is not asked on every read.
const AMP_RETRY: Duration = Duration::from_secs(60);

/// How long an answer about the battery is believed.
const BATTERY_FOR: Duration = Duration::from_secs(30);

/// What we take from the room layout: the satellites and the other rooms in
/// the group (None for each when the layout doesn't list this speaker).
#[derive(Clone)]
struct Layout {
    wired: Option<Wired>,
    mates: Option<Vec<String>>,
}

impl Layout {
    fn of(layout: &str, uuid: &str) -> Layout {
        Layout { wired: satellites(layout, uuid), mates: group_mates(layout, uuid) }
    }
}

/// (a sub, surround speakers).
type Wired = (bool, bool);

/// How long a room layout is trusted before asking again.
const LAYOUT_FOR: Duration = Duration::from_secs(30);

/// The speaker to ask to play something directly: the room that leads the
/// group when `picked` plays together with others, else `picked` itself. With
/// what to tell people about who plays it. See `app::leader`.
pub fn leading(net: &dyn Network, picked: UpnpSpeaker) -> R<(UpnpSpeaker, Lead)> {
    let l = crate::app::leader::lead(net, &picked)?;
    Ok(if l.player == picked.player { (picked, l) } else { (UpnpSpeaker::new(l.player.clone()), l) })
}

impl UpnpSpeaker {
    /// The room a change is meant for, at the address it answers at now. A stored room (from the layout, or an old note) may
    /// have its address in the hands of another speaker: nothing is sent until the address answers as the room (see
    /// `app::guard::confirm_other`). One answer counts for a few seconds, so a change to several rooms asks each once.
    fn other(&self, room: &Player) -> R<Player> {
        if let Some((at, p)) = self.confirmed.lock().unwrap().get(&room.uuid) {
            if at.elapsed() < crate::app::guard::CONFIRM_FOR {
                return Ok(p.clone());
            }
        }
        match crate::app::guard::confirm_other(self, room) {
            Ok(found) => {
                self.confirmed.lock().unwrap().insert(room.uuid.clone(), (Instant::now(), found.clone()));
                Ok(found)
            }
            Err(e) => {
                // an address that did not answer as its room: none of the answers kept for the other rooms is trusted either
                self.confirmed.lock().unwrap().clear();
                Err(e)
            }
        }
    }

    pub fn new(player: Player) -> Self {
        UpnpSpeaker { player, wired: Mutex::new(None), line_in: Mutex::new(None), fixed: Mutex::new(FixedKnown::default()), rooms_fixed: Mutex::new(Default::default()), confirmed: Mutex::new(Default::default()), amp: Mutex::new(AmpKnown::Unknown), battery: Mutex::new(None), battery_for: BATTERY_FOR, fixed_for: FIXED_FOR }
    }

    /// The same, believing a kept answer about a fixed volume for this long (a test does not wait a minute).
    pub fn with_fixed_age(mut self, age: Duration) -> Self {
        self.fixed_for = age;
        self
    }

    /// The same, believing a kept battery answer for this long (a test does not wait half a minute).
    pub fn with_battery_age(mut self, age: Duration) -> Self {
        self.battery_for = age;
        self
    }

    /// The room layout, from the cache when it's recent.
    fn layout(&self) -> Layout {
        let mut cache = self.wired.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, known)) = &*cache {
            if at.elapsed() < LAYOUT_FOR {
                return known.clone();
            }
        }
        // only an answer is kept: a read that failed is asked again by the next call, not believed for 30 seconds.
        // The reading below still falls back to "a setting that answers counts" (see `read`), which put-back and
        // restore rely on, so a failed read never hides a sub or surround setting that has to be written back.
        match topology(&self.player.address) {
            Ok(l) => {
                let known = Layout::of(&l, &self.player.uuid);
                *cache = Some((Instant::now(), known.clone()));
                known
            }
            Err(_) => {
                *cache = None;
                Layout { wired: None, mates: None }
            }
        }
    }

    /// Does this speaker have a line-in? A speaker that answers no (it has no such
    /// service) does not. If it can't be reached we say yes for now and ask again
    /// next time: hiding a rule for hardware someone has is worse than showing one they don't.
    fn line_in_answer(&self) -> Option<bool> {
        let mut known = self.line_in.lock().unwrap_or_else(|e| e.into_inner());
        if known.is_some() {
            return *known;
        }
        match self.call(AUDIO_IN, "GetAudioInputAttributes", "") {
            Ok(_) => *known = Some(true),
            Err(e) if soap_error(e.as_ref()).is_some() => *known = Some(false),
            Err(_) => return None,
        }
        *known
    }
    /// One ask whether the volume is fixed: the one cheap RenderingControl question for it (nothing is changed). No lock is
    /// held while it waits for the speaker.
    fn ask_fixed(&self) -> Asked {
        match self.call(RENDER, "GetOutputFixed", "<InstanceID>0</InstanceID>") {
            Ok(b) => tag(&b, "CurrentFixed").map_or(Asked::Failed, |v| Asked::Is(matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))),
            // the speaker answered that it has no such question: it is not fixed, and that stays so
            Err(e) if soap_error(e.as_ref()).is_some_and(|s| s.is_absent()) => Asked::Absent,
            // it could not be reached or failed this time: the last answer stands
            Err(_) => Asked::Failed,
        }
    }
    /// Is the volume set to fixed? Asked fresh, and kept. A speaker that has no such question, or can't answer and was never
    /// heard from, counts as not fixed: hiding the slider of a speaker that has one is worse than showing one that does nothing.
    fn fixed_volume_answer(&self) -> Option<bool> {
        if self.fixed.lock().unwrap_or_else(|e| e.into_inner()).absent {
            return Some(false);
        }
        let asked = self.ask_fixed();
        let mut known = self.fixed.lock().unwrap_or_else(|e| e.into_inner());
        match asked {
            Asked::Is(v) => (known.last, known.at) = (Some(v), Some(Instant::now())),
            Asked::Absent => (known.absent, known.last) = (true, Some(false)),
            // the answer stands for another while, so an unreachable speaker is not asked at every key press
            Asked::Failed => known.at = known.last.map(|_| Instant::now()),
        }
        known.last
    }
    /// The last answer, for what runs often (a slider, a key press): asked only when it was never asked or is older than
    /// `fixed_for`. The poll's `read` keeps it fresh.
    fn last_known_fixed_answer(&self) -> Option<bool> {
        let (last, young) = {
            let k = self.fixed.lock().unwrap_or_else(|e| e.into_inner());
            (k.last, k.absent || k.at.is_some_and(|at| at.elapsed() < self.fixed_for))
        };
        if young { last } else { self.fixed_volume_answer() }
    }
    /// The same for any room of the house. `fresh` asks again (and keeps the answer); otherwise an answer less than a
    /// minute old is believed. A room that said it has no such question is never asked again.
    fn room_fixed_answer(&self, room: &Player, fresh: bool) -> Option<bool> {
        if room.uuid == self.player.uuid {
            return if fresh { self.fixed_volume_answer() } else { self.last_known_fixed_answer() };
        }
        {
            let kept = self.rooms_fixed.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = kept.get(&room.uuid) {
                if k.at.is_none() || (!fresh && k.at.is_some_and(|at| at.elapsed() < self.fixed_for)) {
                    return Some(k.fixed);
                }
            }
        }
        let asked = UpnpSpeaker::new(room.clone()).ask_fixed();
        let mut kept = self.rooms_fixed.lock().unwrap_or_else(|e| e.into_inner());
        match asked {
            Asked::Is(fixed) => {
                kept.insert(room.uuid.clone(), RoomFixed { fixed, at: Some(Instant::now()) });
            }
            Asked::Absent => {
                kept.insert(room.uuid.clone(), RoomFixed { fixed: false, at: None });
            }
            Asked::Failed => {
                if let Some(k) = kept.get_mut(&room.uuid) {
                    k.at = k.at.map(|_| Instant::now());
                }
            }
        }
        kept.get(&room.uuid).map(|k| k.fixed)
    }
    fn known_line_in(&self) -> bool {
        self.line_in_answer().unwrap_or(true)
    }

    /// The model name from the description, for a Sonos Amp (the only one with a crossover setting) and for
    /// which speakers play Atmos. A Beam says "Sonos Beam" for both generations, so they are told apart by
    /// their model number (see `model_from_description`). Empty when the speaker can't be asked right now.
    /// The failure is remembered for a minute, and the question has a short time limit, so a stalled speaker
    /// does not slow down every read. Only kept in memory, and only matched, never shown.
    fn model(&self) -> String {
        let mut known = self.amp.lock().unwrap_or_else(|e| e.into_inner());
        match &*known {
            AmpKnown::Is(m) => return m.clone(),
            AmpKnown::Failed(at) if at.elapsed() < AMP_RETRY => return String::new(),
            _ => {}
        }
        match get_within(&self.player.address, "/xml/device_description.xml", Duration::from_millis(1000), Duration::from_secs(2)) {
            Ok(body) => {
                let model = crate::domain::atmos::model_from_description(&tag(&body, "modelName").unwrap_or_default(), tag(&body, "modelNumber").as_deref());
                *known = AmpKnown::Is(model.clone());
                model
            }
            Err(_) => {
                *known = AmpKnown::Failed(Instant::now());
                String::new()
            }
        }
    }

    /// The battery, asked only of a model that can have one (see `model_may_have_battery`): one read of the speaker's own
    /// status page, kept for `BATTERY_FOR`. Every other speaker is not asked at all. Only the level and the power source are kept.
    fn battery_answer(&self, model: &str) -> Reading {
        if !model_may_have_battery(model) {
            return Reading::Absent;
        }
        let mut kept = self.battery.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, known)) = &*kept {
            if at.elapsed() < self.battery_for {
                return *known;
            }
        }
        let reading = match get_within(&self.player.address, "/status/batterystatus", Duration::from_millis(1000), Duration::from_secs(2)) {
            Ok(body) => parse_status(&body),
            Err(_) => Reading::Unreadable,
        };
        *kept = Some((Instant::now(), reading));
        reading
    }

    /// One of the GetEQ settings that is only believed inside the range Sonos allows for it.
    /// Any answer from the speaker that says no (a UPnP fault of any kind) counts as "not there": one odd answer
    /// to an extra must not stop the whole read. A connection that fails is still an error.
    fn eq_in_range(&self, eqtype: &str, s: Setting) -> R<Option<i64>> {
        match self.eq(eqtype) {
            Ok(v) => Ok(v.filter(|n| s.in_range(*n))),
            Err(e) if soap_error(e.as_ref()).is_some() => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// How far a rear speaker is from the seat, as the bar says it. Anything but 0, 1 or 2 is "not given": a refusal (the
    /// rear speakers answer 803 themselves), a reply with no number or text in it, or another number. Only a connection that
    /// fails is an error, so one odd answer never stops the whole read.
    fn eq_distance(&self, eqtype: &str) -> R<Option<Distance>> {
        match self.call(RENDER, "GetEQ", &format!("<InstanceID>0</InstanceID><EQType>{eqtype}</EQType>")) {
            Ok(b) => Ok(tag(&b, "CurrentValue").and_then(|v| v.trim().parse().ok()).and_then(Distance::from_device)),
            Err(e) if soap_error(e.as_ref()).is_some() => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The layout is out of date once the group changes.
    fn forget_layout(&self) {
        *self.wired.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub(super) fn call(&self, svc: Service, action: &str, args: &str) -> R<String> {
        soap(&self.player.address, svc, action, args)
    }

    fn int(&self, svc: Service, action: &str, args: &str, want: &str) -> R<i64> {
        let b = self.call(svc, action, args)?;
        tag(&b, want).and_then(|v| v.trim().parse().ok()).ok_or_else(|| msg!("upnp-reply-missing", tag = want, action = action).into())
    }

    /// One of the GetEQ settings; None when this speaker doesn't have it.
    fn eq(&self, eqtype: &str) -> R<Option<i64>> {
        let r = self.int(RENDER, "GetEQ", &format!("<InstanceID>0</InstanceID><EQType>{eqtype}</EQType>"), "CurrentValue");
        absent_is_none(r)
    }

    fn set_eq(&self, eqtype: &str, v: i64) -> R<String> {
        self.call(RENDER, "SetEQ", &format!("<InstanceID>0</InstanceID><EQType>{eqtype}</EQType><DesiredValue>{v}</DesiredValue>"))
    }

    /// What plays in words, and whether that is the bare TV input.
    fn now_text(&self) -> R<(String, bool)> {
        let b = self.call(AVT, "GetPositionInfo", "<InstanceID>0</InstanceID>")?;
        let meta = tag(&b, "TrackMetaData").unwrap_or_default();
        let title = clean_text(&tag(&meta, "dc:title").unwrap_or_default());
        let artist = clean_text(&tag(&meta, "dc:creator").or_else(|| tag(&meta, "r:streamContent")).unwrap_or_default());
        let uri = tag(&b, "TrackURI").unwrap_or_default();
        Ok(match (title.is_empty(), artist.is_empty()) {
            (false, false) => (format!("{artist} · {title}"), false),
            (false, true) => (title, false),
            _ => (clean_text(&source_label(&uri)), crate::domain::player::is_tv(&uri)),
        })
    }
}

/// A setting this speaker doesn't have (it answers a UPnP 401 or 402 fault)
/// becomes None. Anything else (a timeout, a refused connection, a 501, a
/// garbled reply) stays an error, so nobody ever shows, saves or undoes to a
/// 0 that really meant "couldn't ask".
fn absent_is_none<T>(r: R<T>) -> R<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if soap_error(e.as_ref()).is_some_and(|s| s.is_absent()) => Ok(None),
        Err(e) => Err(e),
    }
}

/// How many songs go to the speaker in one call.
const QUEUE_BATCH: usize = 16;

/// The arguments that put `items` at the end of the queue: one song, or up to
/// `QUEUE_BATCH` (their addresses and descriptions each joined by spaces).
/// `first` counts the songs already sent, so each gets its own id.
fn add_action(items: &[QueueEntry], first: usize) -> (&'static str, String) {
    let pairs: Vec<(String, String)> =
        items.iter().enumerate().map(|(i, e)| (e.uri.clone(), didl_track(e, mime_for(e.uri.rsplit('/').next().unwrap_or("")), first + i + 1))).collect();
    enqueue(&pairs)
}

/// The same for songs that come with their own description (from a music server).
/// A space in an address would end it early in the joined list, so it is written as %20.
fn add_media_action(items: &[Media]) -> (&'static str, String) {
    let pairs: Vec<(String, String)> = items.iter().map(|m| (m.uri.replace(' ', "%20"), m.meta.clone())).collect();
    enqueue(&pairs)
}

/// The request that puts one address in the queue so that its first track is number `at` (counted from 1); 0 is the end.
/// `EnqueueAsNext` stays 0: the place is given as a number, so nothing depends on what the speaker thinks is next.
fn add_item_args(item: &Media, at: usize) -> String {
    format!(
        "<InstanceID>0</InstanceID><EnqueuedURI>{}</EnqueuedURI><EnqueuedURIMetaData>{}</EnqueuedURIMetaData><DesiredFirstTrackNumberEnqueued>{at}</DesiredFirstTrackNumberEnqueued><EnqueueAsNext>0</EnqueueAsNext>",
        escape(&item.uri),
        escape(&item.meta)
    )
}

/// One (address, description) pair goes in on its own, several as one list.
fn enqueue(pairs: &[(String, String)]) -> (&'static str, String) {
    if let [(uri, meta)] = pairs {
        let args = format!(
            "<InstanceID>0</InstanceID><EnqueuedURI>{}</EnqueuedURI><EnqueuedURIMetaData>{}</EnqueuedURIMetaData>\
<DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued><EnqueueAsNext>0</EnqueueAsNext>",
            escape(uri),
            escape(meta)
        );
        return ("AddURIToQueue", args);
    }
    let uris: Vec<&str> = pairs.iter().map(|(u, _)| u.as_str()).collect();
    let metas: Vec<&str> = pairs.iter().map(|(_, m)| m.as_str()).collect();
    let args = format!(
        "<InstanceID>0</InstanceID><UpdateID>0</UpdateID><NumberOfURIs>{}</NumberOfURIs><EnqueuedURIs>{}</EnqueuedURIs>\
<EnqueuedURIsMetaData>{}</EnqueuedURIsMetaData><ContainerURI></ContainerURI><ContainerMetaData></ContainerMetaData>\
<DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued><EnqueueAsNext>0</EnqueueAsNext>",
        pairs.len(),
        escape(&uris.join(" ")),
        escape(&metas.join(" "))
    );
    ("AddMultipleURIsToQueue", args)
}

/// A queue action the speaker turned down, in words a person can act on.
fn queue_refused(what: &str, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if soap_error(e.as_ref()).is_none() {
        return e;
    }
    msg!("speaker-queue-refused", what = what, why = e.to_string()).into()
}

/// The speaker answered no to a read or a change of its queue: a no with a next
/// step. Not being able to reach it stays as it is.
fn queue_said_no(what: &str, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if soap_error(e.as_ref()).is_none() {
        return e;
    }
    Box::new(SaidNo(msg!("speaker-queue-no", what = what)))
}

/// An edit of the queue the speaker turned down. It answered, so this is a no
/// with a next step. The use case looks at whether the queue changed in the
/// meantime and says so if it did. Not being able to reach it stays as it is.
fn edit_refused(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if soap_error(e.as_ref()).is_none() {
        return e;
    }
    Box::new(SaidNo(msg!("speaker-queue-edit-no")))
}

/// A refused write in words a person can act on.
fn plain(setting: Setting, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    let Some(s) = soap_error(e.as_ref()) else { return e };
    let with_code = |why: String| match s.upnp {
        Some(code) => msg!("speaker-error-code", why = why, code = code.to_string()),
        None => why,
    };
    match (setting, s.upnp) {
        (Setting::Trueplay, Some(800)) => with_code(setting.missing_hardware().unwrap_or_default()).into(),
        _ if s.is_absent() => {
            let why = setting.missing_hardware().unwrap_or_else(|| msg!("speaker-no-setting", setting = setting.name()));
            with_code(why).into()
        }
        _ => e,
    }
}

impl QueueSpeaker for UpnpSpeaker {
    fn queue_size(&self) -> R<usize> {
        let args = "<ObjectID>Q:0</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><Filter>*</Filter><StartingIndex>0</StartingIndex><RequestedCount>1</RequestedCount><SortCriteria></SortCriteria>";
        let b = self.call(DIRECTORY, "Browse", args).map_err(|e| queue_refused("read", e))?;
        tag(&b, "TotalMatches").and_then(|v| v.trim().parse().ok()).ok_or_else(|| msg!("upnp-reply-missing", tag = "TotalMatches", action = "Browse").into())
    }

    fn clear_queue(&self) -> R<()> {
        self.call(AVT, "RemoveAllTracksFromQueue", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(|e| queue_refused("empty", e))
    }

    fn add_to_queue(&self, items: &[QueueEntry]) -> R<()> {
        for (n, batch) in items.chunks(QUEUE_BATCH).enumerate() {
            let (action, args) = add_action(batch, n * QUEUE_BATCH);
            self.call(AVT, action, &args).map_err(|e| queue_refused("add", e))?;
        }
        Ok(())
    }

    fn add_media_to_queue(&self, items: &[Media]) -> R<()> {
        for batch in items.chunks(QUEUE_BATCH) {
            let (action, args) = add_media_action(batch);
            self.call(AVT, action, &args).map_err(|e| queue_refused("add", e))?;
        }
        Ok(())
    }

    fn add_item_to_queue(&self, item: &Media) -> R<()> {
        self.insert_item_in_queue(item, 0)
    }

    fn insert_item_in_queue(&self, item: &Media, at: usize) -> R<()> {
        self.call(AVT, "AddURIToQueue", &add_item_args(item, at)).map(|_| ()).map_err(library::plain_play)
    }

    fn read_queue(&self, start: usize, count: usize) -> R<QueuePage> {
        let b = self.call(DIRECTORY, "Browse", &queue::browse_args(start, count)).map_err(|e| queue_said_no("read", e))?;
        queue::page(&b)
    }

    fn current_track(&self) -> R<Option<usize>> {
        if self.media()?.uri != self.player.queue_uri() {
            return Ok(None);
        }
        let b = self.call(AVT, "GetPositionInfo", "<InstanceID>0</InstanceID>")?;
        Ok(queue::position_track(&b))
    }

    fn remove_tracks(&self, first: usize, count: usize, update_id: u64) -> R<()> {
        let (action, args) = queue::remove_action(first, count, update_id);
        self.call(AVT, action, &args).map(|_| ()).map_err(edit_refused)
    }

    fn move_tracks(&self, first: usize, count: usize, before: usize, update_id: u64) -> R<()> {
        self.call(AVT, "ReorderTracksInQueue", &queue::move_args(first, count, before, update_id)).map(|_| ()).map_err(edit_refused)
    }

    fn queue_to_track(&self, number: usize) -> R<()> {
        let queue_uri = self.player.queue_uri();
        if self.media()?.uri != queue_uri {
            self.set_media(&Media { uri: queue_uri, meta: String::new() }).map_err(|e| queue_said_no("switch", e))?;
        }
        self.call(AVT, "Seek", &queue::seek_args(number)).map(|_| ()).map_err(|e| queue_said_no("play", e))
    }

    fn play_track(&self, number: usize) -> R<()> {
        self.queue_to_track(number)?;
        self.play()
    }

    fn save_queue(&self, name: &str) -> R<()> {
        self.call(AVT, "SaveQueue", &queue::save_args(name)).map(|_| ()).map_err(|e| queue_said_no("save", e))
    }

    fn play_queue(&self) -> R<()> {
        self.set_media(&Media { uri: self.player.queue_uri(), meta: String::new() })?;
        // a queue just filled starts at its first track anyway: a speaker that won't seek still plays
        let _ = self.call(AVT, "Seek", "<InstanceID>0</InstanceID><Unit>TRACK_NR</Unit><Target>1</Target>");
        self.play()
    }
}

impl Speaker for UpnpSpeaker {
    fn player(&self) -> &Player {
        &self.player
    }

    fn software(&self) -> Option<String> {
        // the one read the description is used for: only the version is kept, never the rest of it
        crate::app::ports::RoomTuning::about(self).ok().map(|a| crate::domain::check::scrub(&a.software)).filter(|s| !s.is_empty())
    }

    fn has_line_in(&self) -> Option<bool> {
        self.line_in_answer()
    }

    fn battery(&self) -> Reading {
        let model = self.model();
        self.battery_answer(&model)
    }

    fn has_fixed_volume(&self) -> Option<bool> {
        self.fixed_volume_answer()
    }

    fn last_known_fixed(&self) -> Option<bool> {
        self.last_known_fixed_answer()
    }

    fn read(&self) -> R<State> {
        let master = "<InstanceID>0</InstanceID><Channel>Master</Channel>";
        let zero = "<InstanceID>0</InstanceID>";
        let mut st = State { volume: self.int(RENDER, "GetVolume", master, "CurrentVolume")?, ..Default::default() };
        st.mute = absent_is_none(self.int(RENDER, "GetMute", master, "CurrentMute"))? == Some(1);
        st.bass = absent_is_none(self.int(RENDER, "GetBass", zero, "CurrentBass"))?.unwrap_or(0);
        st.treble = absent_is_none(self.int(RENDER, "GetTreble", zero, "CurrentTreble"))?.unwrap_or(0);
        st.loudness = absent_is_none(self.int(RENDER, "GetLoudness", master, "CurrentLoudness"))? == Some(1);
        let sub = self.eq("SubGain")?;
        let surround = self.eq("SurroundLevel")?;
        let height = self.eq("HeightChannelLevel")?;
        let night = self.eq("NightMode")?;
        let speech_on = self.eq("SpeechEnhanceEnabled")? == Some(1);
        let dialog = self.eq("DialogLevel")?.unwrap_or(0);
        st.sub = sub.unwrap_or(0);
        st.surround = surround.unwrap_or(0);
        st.height = height.unwrap_or(0);
        st.night = night == Some(1);
        st.speech = Speech::from_device(speech_on, dialog);
        // a sub or surrounds count when they're really there; the room layout
        // says so. Without a layout, a setting that answers is enough.
        let layout = self.layout();
        let (has_sub, has_surrounds) = layout.wired.unwrap_or((true, true));
        st.caps = Capabilities {
            sub: sub.is_some() && has_sub,
            surrounds: surround.is_some() && has_surrounds,
            height: height.is_some(),
            tv: night.is_some(),
            line_in: self.known_line_in(),
            fixed_volume: self.fixed_volume_answer() == Some(true),
        };
        // the home theatre extras are asked only of a speaker that has what they belong to, and believed only inside their range
        if st.caps.surrounds {
            st.surrounds_on = self.eq_in_range("SurroundEnable", Setting::SurroundsOn)?.map(|n| n == 1);
            st.music_mode = self.eq_in_range("SurroundMode", Setting::MusicMode)?.and_then(MusicMode::from_device);
            st.music_surround = self.eq_in_range("MusicSurroundLevel", Setting::MusicSurround)?;
            // asked of the bar; the rear speakers refuse it themselves. A refusal is "not there", like the other extras.
            st.left_rear = self.eq_distance("AudioDelayLeftRear")?;
            st.right_rear = self.eq_distance("AudioDelayRightRear")?;
        }
        if st.caps.tv {
            st.audio_delay = self.eq_in_range("AudioDelay", Setting::AudioDelay)?;
        }
        st.model = self.model();
        st.battery = self.battery_answer(&st.model);
        if st.model.to_lowercase().ends_with("sonos amp") {
            st.crossover = self.eq_in_range("SubCrossover", Setting::Crossover)?;
        }

        match self.call(RENDER, "GetRoomCalibrationStatus", zero) {
            Ok(b) => {
                let avail = tag(&b, "RoomCalibrationAvailable").is_some_and(|v| v.trim() == "1");
                let on = tag(&b, "RoomCalibrationEnabled").is_some_and(|v| v.trim() == "1");
                st.trueplay = match (avail, on) {
                    (false, _) => Trueplay::NotTuned,
                    (true, true) => Trueplay::On,
                    (true, false) => Trueplay::Off,
                };
            }
            // a read that failed is not "never tuned": a put-back must know the difference
            Err(_) => st.unread.push(Setting::Trueplay),
        }
        st.format = self.input_format()?;
        let on_off = |b: &R<String>, t: &str| b.as_ref().ok().and_then(|b| tag(b, t)).map(|v| v.trim().eq_ignore_ascii_case("on"));
        let (light, lock) = (self.call(DEVICE, "GetLEDState", ""), self.call(DEVICE, "GetButtonLockState", ""));
        st.light = on_off(&light, "CurrentLEDState");
        st.lock = on_off(&lock, "CurrentButtonLockState");
        if light.is_err() {
            st.unread.push(Setting::Light);
        }
        if lock.is_err() {
            st.unread.push(Setting::Lock);
        }
        st.layout_unread = layout.mates.is_none();
        st.grouped_with = layout.mates.unwrap_or_default();
        st.transport = self.transport().unwrap_or_default();
        (st.now, st.now_is_tv) = self.now_text().unwrap_or_default();
        Ok(st)
    }

    fn write(&self, setting: Setting, value: Value) -> R<()> {
        // the id came from the network: it goes into the request escaped
        let uuid = &escape(&self.player.uuid);
        let on = |b: bool| if b { "On" } else { "Off" };
        let r = match (setting, value) {
            (Setting::Volume, Value::Level(v)) => self.call(
                RENDER,
                "SetVolume",
                &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{v}</DesiredVolume>"),
            ),
            (Setting::Bass, Value::Level(v)) => {
                self.call(RENDER, "SetBass", &format!("<InstanceID>0</InstanceID><DesiredBass>{v}</DesiredBass>"))
            }
            (Setting::Treble, Value::Level(v)) => {
                self.call(RENDER, "SetTreble", &format!("<InstanceID>0</InstanceID><DesiredTreble>{v}</DesiredTreble>"))
            }
            (Setting::Loudness, Value::On(b)) => self.call(
                RENDER,
                "SetLoudness",
                &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredLoudness>{}</DesiredLoudness>", b as u8),
            ),
            (Setting::Sub, Value::Level(v)) => self.set_eq("SubGain", v),
            (Setting::Surround, Value::Level(v)) => self.set_eq("SurroundLevel", v),
            (Setting::Height, Value::Level(v)) => self.set_eq("HeightChannelLevel", v),
            (Setting::Night, Value::On(b)) => self.set_eq("NightMode", b as i64),
            (Setting::SurroundsOn, Value::On(b)) => self.set_eq("SurroundEnable", b as i64),
            (Setting::MusicMode, Value::MusicMode(m)) => self.set_eq("SurroundMode", m.device()),
            (Setting::MusicSurround, Value::Level(v)) => self.set_eq("MusicSurroundLevel", v),
            (Setting::AudioDelay, Value::Level(v)) => self.set_eq("AudioDelay", v),
            (Setting::LeftRearDistance, Value::Distance(d)) => self.set_eq("AudioDelayLeftRear", d.device()),
            (Setting::RightRearDistance, Value::Distance(d)) => self.set_eq("AudioDelayRightRear", d.device()),
            (Setting::Crossover, Value::Level(v)) => self.set_eq("SubCrossover", v),
            (Setting::Speech, Value::Speech(s)) => match s.dialog_level() {
                None => {
                    // off first, so putting a level back never switches speech on, not even for a moment
                    self.set_eq("SpeechEnhanceEnabled", 0)?;
                    match s.kept_level() {
                        Some(level) => self.set_eq("DialogLevel", level as i64),
                        None => Ok(String::new()),
                    }
                }
                Some(level) => self.set_eq("DialogLevel", level).and_then(|_| self.set_eq("SpeechEnhanceEnabled", 1)),
            },
            (Setting::Light, Value::On(b)) => {
                self.call(DEVICE, "SetLEDState", &format!("<DesiredLEDState>{}</DesiredLEDState>", on(b)))
            }
            (Setting::Lock, Value::On(b)) => self.call(
                DEVICE,
                "SetButtonLockState",
                &format!("<DesiredButtonLockState>{}</DesiredButtonLockState>", on(b)),
            ),
            (Setting::Trueplay, Value::On(b)) => self.call(
                RENDER,
                "SetRoomCalibrationStatus",
                &format!("<InstanceID>0</InstanceID><RoomCalibrationEnabled>{}</RoomCalibrationEnabled>", b as u8),
            ),
            (Setting::TvVolume, Value::TvVolume(None)) => {
                self.call(DEVICE, "SetUseAutoplayVolume", &format!("<UseVolume>0</UseVolume><Source>{uuid}</Source>"))
            }
            (Setting::TvVolume, Value::TvVolume(Some(v))) => self
                .call(DEVICE, "SetAutoplayVolume", &format!("<Volume>{v}</Volume><Source>{uuid}</Source>"))
                .and_then(|_| self.call(DEVICE, "SetUseAutoplayVolume", &format!("<UseVolume>1</UseVolume><Source>{uuid}</Source>"))),
            (s, v) => return Err(msg!("speaker-cant-set", setting = s.name(), value = v.text()).into()),
        };
        r.map(|_| ()).map_err(|e| plain(setting, e))
    }

    fn input_format(&self) -> R<AudioFormat> {
        let zi = self.call(DEVICE, "GetZoneInfo", "")?;
        Ok(AudioFormat(tag(&zi, "HTAudioIn").and_then(|v| v.trim().parse().ok()).unwrap_or(0)))
    }

    fn media(&self) -> R<Media> {
        let b = self.call(AVT, "GetMediaInfo", "<InstanceID>0</InstanceID>")?;
        Ok(Media { uri: tag(&b, "CurrentURI").unwrap_or_default(), meta: tag(&b, "CurrentURIMetaData").unwrap_or_default() })
    }

    fn set_media(&self, m: &Media) -> R<()> {
        self.call(
            AVT,
            "SetAVTransportURI",
            &format!(
                "<InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
                escape(&m.uri),
                escape(&m.meta)
            ),
        )?;
        Ok(())
    }

    fn play_url(&self, url: &str, title: &str) -> R<()> {
        self.set_media(&Media { uri: url.into(), meta: didl(title) })?;
        self.play()
    }

    fn play_web(&self, uri: &str, title: &str, live: bool) -> R<()> {
        self.set_media(&Media { uri: uri.into(), meta: if live { didl_stream(title) } else { didl(title) } })?;
        self.play()
    }

    fn play(&self) -> R<()> {
        self.call(AVT, "Play", "<InstanceID>0</InstanceID><Speed>1</Speed>")?;
        Ok(())
    }

    fn resume(&self) -> R<()> {
        self.play().map_err(plain_button)
    }

    fn stop(&self) -> R<()> {
        self.call(AVT, "Stop", "<InstanceID>0</InstanceID>")?;
        Ok(())
    }

    fn transport(&self) -> R<String> {
        let b = self.call(AVT, "GetTransportInfo", "<InstanceID>0</InstanceID>")?;
        Ok(tag(&b, "CurrentTransportState").unwrap_or_default())
    }

    fn now_playing(&self) -> R<NowPlaying> {
        let zero = "<InstanceID>0</InstanceID>";
        let read = || -> R<NowPlaying> {
            let position = self.call(AVT, "GetPositionInfo", zero)?;
            let transport = self.transport()?;
            let media = self.call(AVT, "GetMediaInfo", zero)?;
            Ok(now_playing(&position, &transport, &media, &base_url(&self.player.address)))
        };
        read().map_err(plain_read)
    }

    fn pause(&self) -> R<()> {
        self.call(AVT, "Pause", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn next(&self) -> R<()> {
        self.call(AVT, "Next", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn previous(&self) -> R<()> {
        self.call(AVT, "Previous", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn seek_track(&self, number: usize) -> R<()> {
        self.call(AVT, "Seek", &queue::seek_args(number)).map(|_| ()).map_err(|e| queue_said_no("play", e))
    }

    fn seek(&self, to: Duration) -> R<()> {
        let args = format!("<InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{}</Target>", clock_for_speaker(to));
        self.call(AVT, "Seek", &args).map(|_| ()).map_err(plain_button)
    }

    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> {
        let wanted = after.map(sleep::for_speaker).unwrap_or_default();
        let args = format!("<InstanceID>0</InstanceID><NewSleepTimerDuration>{wanted}</NewSleepTimerDuration>");
        self.call(AVT, "ConfigureSleepTimer", &args).map(|_| ()).map_err(plain_sleep)
    }

    fn sleep_timer(&self) -> R<Option<Duration>> {
        let read = || -> R<Option<Duration>> {
            let b = self.call(AVT, "GetRemainingSleepTimerDuration", "<InstanceID>0</InstanceID>")?;
            let left = tag(&b, "RemainingSleepTimerDuration").ok_or_else(|| msg!("upnp-reply-missing", tag = "RemainingSleepTimerDuration", action = "GetRemainingSleepTimerDuration"))?;
            Ok(sleep::from_speaker(&left))
        };
        read().map_err(plain_sleep_read)
    }

    fn play_modes(&self) -> R<crate::domain::playmode::Modes> {
        self.read_play_modes()
    }

    fn set_play_mode(&self, mode: &crate::domain::playmode::Mode) -> R<()> {
        self.write_play_mode(mode)
    }

    fn set_crossfade(&self, on: bool) -> R<()> {
        self.write_crossfade(on)
    }

    fn browse(&self, id: &str, start: usize, count: usize) -> R<Page> {
        let args = format!(
            "<ObjectID>{}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><Filter>{}</Filter><StartingIndex>{start}</StartingIndex><RequestedCount>{count}</RequestedCount><SortCriteria></SortCriteria>",
            escape(id),
            library::FILTER
        );
        let body = self.call(DIRECTORY, "Browse", &args).map_err(library::plain_list)?;
        library::page(&body)
    }

    fn delete_playlist(&self, id: &str) -> R<()> {
        self.call(DIRECTORY, "DestroyObject", &library::destroy_args(id)).map(|_| ()).map_err(library::plain_delete)
    }

    fn play_media(&self, item: &Media) -> R<()> {
        self.set_media(item).and_then(|_| self.play()).map_err(library::plain_play)
    }

    fn grouped_with(&self) -> R<Vec<String>> {
        let layout = topology(&self.player.address)?;
        group_mates(&layout, &self.player.uuid).ok_or_else(|| msg!("speaker-not-in-layout").into())
    }

    fn coordinator_of(&self, uuid: &str) -> R<String> {
        let layout = topology(&self.player.address)?;
        coordinator_of(&layout, uuid).ok_or_else(|| msg!("speaker-other-not-in-layout").into())
    }

    fn channels(&self) -> R<crate::domain::channels::Channels> {
        Ok(super::discovery::channels_in(&topology(&self.player.address)?, &self.player.uuid))
    }

    fn layout_rooms(&self) -> R<Vec<Player>> {
        Ok(rooms_in(&topology(&self.player.address)?))
    }

    fn identify(&self, address: &str) -> R<String> {
        Ok(super::discovery::describe(address)?.uuid)
    }

    fn identity(&self) -> crate::app::ports::Identity {
        use crate::app::ports::Identity;
        match self.identify(&self.player.address) {
            Ok(uuid) if uuid == self.player.uuid => Identity::Same,
            Ok(_) => Identity::Other,
            Err(_) => Identity::Silent,
        }
    }

    fn join(&self, coordinator_uuid: &str) -> R<()> {
        let r = self.set_media(&Media { uri: format!("x-rincon:{coordinator_uuid}"), meta: String::new() });
        self.forget_layout();
        r
    }

    fn join_room(&self, room: &Player, coordinator_uuid: &str) -> R<()> {
        let r = self.other(room).and_then(|room| UpnpSpeaker::new(room).join(coordinator_uuid));
        self.forget_layout();
        r
    }

    fn leave_room(&self, room: &Player) -> R<()> {
        let r = self.other(room).and_then(|room| UpnpSpeaker::new(room).leave());
        self.forget_layout();
        r
    }

    // asked of the room that leads; RejoinGroup 0 makes it leave, so it ends up on its own and quiet
    fn hand_over(&self, lead: &Player, new_lead_uuid: &str) -> R<()> {
        let args = format!("<InstanceID>0</InstanceID><NewCoordinator>{}</NewCoordinator><RejoinGroup>0</RejoinGroup>", escape(new_lead_uuid));
        let r = self.other(lead).and_then(|lead| UpnpSpeaker::new(lead).call(AVT, "DelegateGroupCoordinationTo", &args));
        self.forget_layout();
        r.map(|_| ())
    }

    fn leave(&self) -> R<()> {
        let r = self.call(AVT, "BecomeCoordinatorOfStandaloneGroup", "<InstanceID>0</InstanceID>");
        self.forget_layout();
        r.map(|_| ())
    }

    fn room_volume(&self, room: &Player) -> R<i64> {
        UpnpSpeaker::new(room.clone()).int(RENDER, "GetVolume", "<InstanceID>0</InstanceID><Channel>Master</Channel>", "CurrentVolume")
    }

    fn room_has_fixed_volume(&self, room: &Player) -> Option<bool> {
        self.room_fixed_answer(room, true)
    }

    fn room_last_known_fixed(&self, room: &Player) -> Option<bool> {
        self.room_fixed_answer(room, false)
    }

    fn set_room_volume(&self, room: &Player, volume: i64) -> R<()> {
        UpnpSpeaker::new(self.other(room)?).write(Setting::Volume, Value::Level(volume.clamp(0, 100)))
    }

    // the group's own volume lives on the room that leads it, and only there
    fn group_volume(&self, lead: &Player) -> R<i64> {
        UpnpSpeaker::new(lead.clone()).int(GROUP_RENDER, "GetGroupVolume", "<InstanceID>0</InstanceID>", "CurrentVolume")
    }

    fn snapshot_group_volume(&self, lead: &Player) -> R<()> {
        UpnpSpeaker::new(self.other(lead)?).call(GROUP_RENDER, "SnapshotGroupVolume", "<InstanceID>0</InstanceID>").map(|_| ())
    }

    fn step_room_volume(&self, room: &Player, delta: i64) -> R<i64> {
        UpnpSpeaker::new(self.other(room)?).int(RENDER, "SetRelativeVolume", &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><Adjustment>{}</Adjustment>", delta.clamp(-100, 100)), "NewVolume")
    }

    fn step_group_volume(&self, lead: &Player, delta: i64) -> R<i64> {
        UpnpSpeaker::new(self.other(lead)?).int(GROUP_RENDER, "SetRelativeGroupVolume", &format!("<InstanceID>0</InstanceID><Adjustment>{}</Adjustment>", delta.clamp(-100, 100)), "NewVolume")
    }

    fn set_room_mute(&self, room: &Player, muted: bool) -> R<()> {
        UpnpSpeaker::new(self.other(room)?)
            .call(RENDER, "SetMute", &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredMute>{}</DesiredMute>", muted as u8))
            .map(|_| ())
    }

    fn set_group_mute(&self, lead: &Player, muted: bool) -> R<()> {
        UpnpSpeaker::new(self.other(lead)?)
            .call(GROUP_RENDER, "SetGroupMute", &format!("<InstanceID>0</InstanceID><DesiredMute>{}</DesiredMute>", muted as u8))
            .map(|_| ())
    }

    fn set_group_volume(&self, lead: &Player, volume: i64) -> R<()> {
        UpnpSpeaker::new(self.other(lead)?)
            .call(GROUP_RENDER, "SetGroupVolume", &format!("<InstanceID>0</InstanceID><DesiredVolume>{}</DesiredVolume>", volume.clamp(0, 100)))
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tracklist::TrackInfo;

    fn entry(n: usize) -> QueueEntry {
        QueueEntry { uri: format!("http://192.0.2.9:5000/s/{n}.flac"), info: TrackInfo { title: format!("Song {n} & more"), ..Default::default() } }
    }

    #[test]
    fn one_song_goes_in_with_add_uri_to_queue_and_is_escaped_for_the_envelope() {
        let (action, args) = add_action(&[entry(0)], 0);
        assert_eq!(action, "AddURIToQueue");
        assert_eq!(tag(&args, "EnqueuedURI").as_deref(), Some("http://192.0.2.9:5000/s/0.flac"));
        assert!(!args.contains("<DIDL-Lite"), "the metadata is escaped text, not markup: {args}");
        let meta = tag(&args, "EnqueuedURIMetaData").unwrap();
        assert_eq!(tag(&meta, "dc:title").as_deref(), Some("Song 0 & more"));
        assert!(meta.contains("audio/flac"));
        assert_eq!(tag(&args, "EnqueueAsNext").as_deref(), Some("0"));
        assert_eq!(tag(&args, "DesiredFirstTrackNumberEnqueued").as_deref(), Some("0"));
    }

    #[test]
    fn a_favourite_goes_in_at_a_number_with_its_description_as_listed_and_never_as_next() {
        let item = Media { uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), meta: "<DIDL-Lite><container id=\"p&q\"/></DIDL-Lite>".into() };
        let end = add_item_args(&item, 0);
        assert_eq!(tag(&end, "DesiredFirstTrackNumberEnqueued").as_deref(), Some("0"), "0 is the end of the queue");
        let at = add_item_args(&item, 6);
        assert_eq!(tag(&at, "DesiredFirstTrackNumberEnqueued").as_deref(), Some("6"));
        assert_eq!(tag(&at, "EnqueueAsNext").as_deref(), Some("0"), "the place is a number, not the speaker's idea of next");
        assert_eq!(tag(&at, "EnqueuedURI").as_deref(), Some(item.uri.as_str()));
        assert!(!at.contains("<DIDL-Lite"), "the description is escaped text: {at}");
        assert_eq!(tag(&at, "EnqueuedURIMetaData").as_deref(), Some(item.meta.as_str()));
    }

    #[test]
    fn songs_from_a_music_server_go_in_with_their_own_description_and_no_space_in_an_address() {
        let one = Media { uri: "http://nas:8200/a b.flac".into(), meta: "<DIDL-Lite>x</DIDL-Lite>".into() };
        let (action, args) = add_media_action(std::slice::from_ref(&one));
        assert_eq!(action, "AddURIToQueue");
        assert_eq!(tag(&args, "EnqueuedURI").as_deref(), Some("http://nas:8200/a%20b.flac"));
        assert_eq!(tag(&args, "EnqueuedURIMetaData").as_deref(), Some("<DIDL-Lite>x</DIDL-Lite>"));
        let two = [one, Media { uri: "http://nas:8200/c.flac".into(), meta: "<DIDL-Lite>y</DIDL-Lite>".into() }];
        let (action, args) = add_media_action(&two);
        assert_eq!(action, "AddMultipleURIsToQueue");
        assert_eq!(tag(&args, "NumberOfURIs").as_deref(), Some("2"));
        assert_eq!(tag(&args, "EnqueuedURIs").as_deref(), Some("http://nas:8200/a%20b.flac http://nas:8200/c.flac"));
        assert_eq!(tag(&args, "EnqueuedURIsMetaData").as_deref(), Some("<DIDL-Lite>x</DIDL-Lite> <DIDL-Lite>y</DIDL-Lite>"));
    }

    #[test]
    fn several_songs_go_in_with_add_multiple_with_matching_counts_and_ids() {
        let items: Vec<_> = (0..3).map(entry).collect();
        let (action, args) = add_action(&items, 16);
        assert_eq!(action, "AddMultipleURIsToQueue");
        assert_eq!(tag(&args, "NumberOfURIs").as_deref(), Some("3"));
        let uris = tag(&args, "EnqueuedURIs").unwrap();
        assert_eq!(uris.split(' ').count(), 3);
        let metas = tag(&args, "EnqueuedURIsMetaData").unwrap();
        assert_eq!(metas.matches("<DIDL-Lite ").count(), 3);
        assert!(metas.contains("id=\"sonostune-17\"") && metas.contains("id=\"sonostune-19\""), "{metas}");
    }
}
