//! In-memory stand-ins for the ports, so the use cases are tested without a
//! network, a disk or a microphone.

use std::collections::BTreeMap;
use std::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};

use super::live::Clock;
use super::ports::{Described, Searched, Survey, MediaServer, Servers, Probe, Web, WebPage, LockOutcome, About, AlarmClock, EventService, Events, MediaHost, Network, QueuePage, QueueSpeaker, Refused, RoomTuning, Served, ServedList, Speaker, Store, Subscription, Tags, TuningLog, TuningStore, WatchFile, BackupFiles};
use crate::domain::auto::AutoFile;
use crate::domain::musicserver::{Listing, Node, Server};
use crate::domain::note::Note;
use crate::domain::setting::{Distance, MusicMode};
use crate::domain::tracklist::{QueueEntry, TrackInfo};
use crate::domain::*;
use crate::R;

/// What the fake speaker keeps of shuffle, repeat and crossfade.
pub struct FakeModes {
    pub now: crate::domain::playmode::Modes,
    /// What was asked of it, in order ("mode SHUFFLE", "crossfade true").
    pub log: Vec<String>,
    /// The speaker says no to a read or a write (its UPnP error 712).
    pub refuse: bool,
    /// After the next write of a play mode the speaker has this one instead (it did not take it).
    pub keeps: Option<crate::domain::playmode::Mode>,
    /// How many of the next writes fail as if the speaker could not be reached.
    pub fail_writes: usize,
    /// How long a write takes, like a slow speaker.
    pub delay: Duration,
    /// A new source (`set_media`) leaves shuffle, repeat and crossfade off, as a speaker that drops them with the queue does.
    pub reset_by_media: bool,
    /// Handing the lead over leaves shuffle, repeat and crossfade off, as a speaker that drops them with the lead does.
    pub reset_by_hand_over: bool,
}

impl Default for FakeModes {
    fn default() -> Self {
        FakeModes {
            now: crate::domain::playmode::Modes { mode: crate::domain::playmode::Mode::Known { shuffle: false, repeat: crate::domain::playmode::Repeat::Off }, crossfade: false },
            log: Vec::new(),
            refuse: false,
            keeps: None,
            fail_writes: 0,
            delay: Duration::ZERO,
            reset_by_media: false,
            reset_by_hand_over: false,
        }
    }
}

/// What a test runs after a step took effect (see `FakeSpeaker::after_step`).
type StepHook = Box<dyn Fn(&str) + Send>;

/// What a test runs at the start of a read or a button (see `FakeSpeaker::on_call`).
type CallHook = Arc<dyn Fn(&str) + Send + Sync>;

pub struct FakeSpeaker {
    player: Player,
    modes: Mutex<FakeModes>,
    state: Mutex<State>,
    media: Mutex<Media>,
    writes: Mutex<Vec<(Setting, Value)>>,
    fail_reads: AtomicBool,
    /// How many times `read` was called.
    reads: AtomicUsize,
    now: Mutex<NowPlaying>,
    actions: Mutex<Vec<String>>,
    fail_buttons: AtomicBool,
    /// Writing a speech level kept while off fails after the switch went off, as a lost packet would leave it.
    fail_level_write: AtomicBool,
    upnp_off: AtomicBool,
    cut_buttons: AtomicBool,
    /// Play is accepted and the speaker stays stopped (it never fetched what it was given).
    stays_stopped: AtomicBool,
    /// Play starts the music and still answers with an error (the answer was lost on the way).
    play_answers_no: AtomicBool,
    read_answers_no: AtomicBool,
    fail_group_check: AtomicBool,
    /// member uuid -> the uuid of the coordinator of its group (alone when absent)
    coordinators: Mutex<BTreeMap<String, String>>,
    /// What the room reads as grouped with after the next join.
    after_join: Mutex<Vec<String>>,
    changes: Mutex<Vec<String>>,
    fail_group_change: AtomicBool,
    /// Only joining fails; leaving works.
    fail_join: AtomicBool,
    /// Kinds of call ('volume', 'write', 'join', 'leave') that make their change and then answer with an error, like a time-out.
    late_errors: Mutex<Vec<String>>,
    fail_leave_room: AtomicBool,
    /// Rooms (by unit id) that can't be joined to a group or taken out of one; the others work.
    refused_rooms: Mutex<Vec<String>>,
    /// Handing the lead over fails.
    fail_hand_over: AtomicBool,
    /// Handing the lead over answers yes and changes nothing.
    ignore_hand_over: AtomicBool,
    /// The next hand-over works and then answers with an error.
    error_after_hand_over: AtomicBool,
    /// Handing the lead over panics (a bug somewhere in the middle of a move).
    panic_hand_over: AtomicBool,
    /// After a hand-over the layout shows the old groups for this many reads.
    layout_lag: AtomicUsize,
    /// The layout as it was before the hand-over, and how many reads still show it.
    stale: Mutex<Option<(BTreeMap<String, String>, usize)>>,
    /// After a hand-over the layout can't be read any more.
    layout_gone_after_hand_over: AtomicBool,
    layout_gone: AtomicBool,
    /// Every volume put on a room of the house, in order (uuid, volume).
    volume_history: Mutex<Vec<(String, i64)>>,
    /// How loud a room was when it joined another (uuid, volume).
    volume_at_join: Mutex<Vec<(String, i64)>>,
    /// Stopping answers yes and does nothing.
    ignore_stop: AtomicBool,
    ignore_set_media: AtomicBool,
    /// A stop also silences the TV input, as a speaker that drops the HDMI sound would.
    stop_silences_tv: AtomicBool,
    /// The TV format can't be read while the speaker is stopped.
    fail_format_when_stopped: AtomicBool,
    /// The next volume set on this room applies and then fails (or panics).
    break_volume: Mutex<Option<(String, bool)>>,
    /// When the broken volume set has happened, reading volumes fails too.
    reads_fail_after_break: AtomicBool,
    /// The next answers of `coordinator_of`, one for each call, before it answers from the real layout again.
    scripted: Mutex<std::collections::VecDeque<String>>,
    /// The next states `now_playing` answers with, one for each call, before it answers from `set_now` again.
    scripted_play: Mutex<std::collections::VecDeque<Play>>,
    /// Volume and Trueplay at the moment of each join, to see what was put back before the group.
    joined_at: Mutex<Vec<(i64, Trueplay)>>,
    fail_coordinator: AtomicBool,
    /// The rooms this speaker's layout lists; None: it can't say.
    layout: Mutex<Option<Vec<Player>>>,
    channels: Mutex<crate::domain::channels::Channels>,
    stay_grouped: AtomicBool,
    sleep: Mutex<Option<Duration>>,
    refuse_sleep: AtomicBool,
    fail_next_reads: AtomicUsize,
    /// How many of the next reads of one room's volume fail.
    fail_next_volume_reads: AtomicUsize,
    /// The software version it says it has; None: it can't say.
    software: Mutex<Option<String>>,
    fail_all_writes: AtomicBool,
    fail_writes_of: Mutex<Vec<Setting>>,
    /// Called at the start of every write: a test uses it to do something while a restore is in the middle.
    on_write: Mutex<Option<Box<dyn Fn() + Send>>>,
    /// Called at the start of a read of what plays ("now"), and of the pause and play buttons ("pause", "play"): a test uses it to hold a room up or to make it panic.
    on_call: Mutex<Option<CallHook>>,
    /// Called after a volume, group or stop step took effect, with what it was: a test uses it to press Ctrl-C at an exact step.
    after_step: Mutex<Option<StepHook>>,
    /// The next write of this setting takes effect and then answers with an error (once).
    fail_after_write: Mutex<Option<Setting>>,
    /// The next write of this setting takes effect and then panics (once).
    panic_after_write: Mutex<Option<Setting>>,
    queue: Mutex<Vec<QueueEntry>>,
    /// What was done to the queue, in order ("clear", "add 3", "play queue").
    queue_log: Mutex<Vec<String>>,
    fail_add: AtomicBool,
    fail_queue_size: AtomicBool,
    /// How many queue entries one container (a playlist, an album) added with `insert_item_in_queue` turns into.
    container_tracks: AtomicUsize,
    /// `insert_item_in_queue` puts the entries in and then answers with an error: the answer was lost.
    lose_answer: AtomicBool,
    /// After `insert_item_in_queue` the queue can't be counted any more.
    blind_after_insert: AtomicBool,
    /// The speaker's number for this state of the queue; every change moves it on.
    queue_update: AtomicU64,
    /// The track playing from the queue, counted from 1; 0 when none.
    queue_current: AtomicUsize,
    refuse_edits: AtomicBool,
    fail_media: AtomicBool,
    /// How many more answers about what is loaded come before that question fails; `usize::MAX` means it keeps answering.
    media_answers_left: AtomicUsize,
    /// Settings whose read fails inside `read` while the rest answers (the speaker has them; this one call failed).
    unread: Mutex<Vec<Setting>>,
    /// From this call of `set_media` on (counted from 1) it is refused; 0 means never.
    fail_set_media_from: AtomicUsize,
    set_media_calls: AtomicUsize,
    /// How many of the next presses of play are refused.
    fail_plays: AtomicUsize,
    /// Asking the transport state fails.
    fail_transport: AtomicBool,
    /// Going to a track of the queue (without playing) is refused.
    fail_to_track: AtomicBool,
    /// Play panics.
    panic_plays: AtomicBool,
    /// The next press of play panics, once.
    panic_play_once: AtomicBool,
    alarms: Mutex<Vec<crate::domain::alarm::Alarm>>,
    alarm_rooms: Mutex<Vec<Player>>,
    alarm_unreadable: Mutex<usize>,
    alarm_calls: Mutex<Vec<String>>,
    clock: Mutex<Option<crate::domain::alarm::SpeakerTime>>,
    next_alarm: Mutex<u64>,
    refuse_alarms: AtomicBool,
    refuse_alarm_changes: AtomicBool,
    refuse_alarm_destroy: AtomicBool,
    hide_new_alarm_number: AtomicBool,
    cut_alarms: AtomicBool,
    fail_alarm_rooms: AtomicBool,
    /// The alarm that rings now, and the snoozes that were asked for (in minutes).
    ringing_alarm: Mutex<Option<String>>,
    snoozes: Mutex<Vec<u16>>,
    refuse_snooze: AtomicBool,
    /// An update is applied, and then the answer is lost (a timeout after the speaker took it).
    lose_update_answer: AtomicBool,
    /// What the speaker lists under each id ("FV:2", "SQ:").
    library: Mutex<BTreeMap<String, Vec<crate::domain::library::Entry>>>,
    /// Items added to the queue with their own metadata.
    items: Mutex<Vec<Media>>,
    /// The most it lists in one answer.
    page_limit: Mutex<usize>,
    /// The speaker leaves out the total of a list: the answer's total is only as long as the entries in it (what the real reader makes of it).
    list_without_total: AtomicBool,
    /// How many Browse calls were made, as (id, start, count).
    browses: Mutex<Vec<(String, usize, usize)>>,
    refuse_library: AtomicBool,
    refuse_lists: Mutex<Vec<String>>,
    /// A list that stops answering from this place on: (id, place, whether it says no, else it says nothing).
    cut_list: Mutex<Option<(String, usize, bool)>>,
    /// The next listing of this id gets no answer until the sender is dropped.
    held_list: Mutex<Option<(String, std::sync::mpsc::Receiver<()>)>>,
    refuse_queue: AtomicBool,
    /// The ids of the playlists that were deleted, in order.
    destroyed: Mutex<Vec<String>>,
    /// The speaker answers no to deleting a playlist.
    refuse_delete: AtomicBool,
    /// The speaker says yes to deleting a playlist and keeps it.
    keep_on_delete: AtomicBool,
    /// After a playlist is deleted the speaker stops listing its playlists.
    unreadable_after_delete: AtomicBool,
    /// After a playlist is deleted the speaker lists only this many of its playlists, and whether its count is that low too.
    short_list_after_delete: Mutex<Option<(usize, bool)>>,
    /// The answer to deleting a playlist never arrives, whatever the speaker did with it.
    lose_delete_answer: AtomicBool,
    /// address -> the unit id of the device that answers there
    identities: Mutex<BTreeMap<String, String>>,
    silent: AtomicBool,
    reached: Mutex<Vec<String>>,
    /// The volume of the other rooms of the house, by unit id (this room's own is in `state`).
    room_volumes: Mutex<BTreeMap<String, i64>>,
    /// The rooms other than this one that are muted (this room's own mute is in `state`).
    muted_rooms: Mutex<std::collections::BTreeSet<String>>,
    /// What changed the volume or the mute, in order: "volume" or "mute" (for the order of a volume and an unmute).
    order: Mutex<Vec<&'static str>>,
    fail_mute_writes: AtomicBool,
    /// The volume of each room when the group last made a snapshot, by unit id.
    snapshot: Mutex<Option<BTreeMap<String, i64>>>,
    /// The group volume calls, in order ("snapshot RINCON_X", "set RINCON_X 20").
    group_log: Mutex<Vec<String>>,
    /// Setting the volume of these rooms (unit ids) fails.
    fail_room_volume: Mutex<Vec<String>>,
    /// The other rooms whose volume is set to fixed (uuids). This room's own is in its `caps`.
    fixed_rooms: Mutex<Vec<String>>,
    /// The volume the room has right after the next read of it (someone changed it in between).
    after_read: Mutex<Option<i64>>,
    fail_group_volume: AtomicBool,
    /// How long a volume change takes, like a slow speaker.
    volume_delay: Mutex<Duration>,
    /// How many volume changes are running right now, and the most that ever ran at once.
    volume_running: AtomicUsize,
    volume_most_running: AtomicUsize,
    /// The speaker keeps its volume at or below this, whatever it is told (a volume limit set in the Sonos app).
    volume_ceiling: Mutex<Option<i64>>,
    /// The relative volume calls that were made, in order ("room RINCON_X +3", "group RINCON_X -2").
    step_log: Mutex<Vec<String>>,
    /// A volume change panics (a bug in the thread that makes them).
    volume_panics: AtomicBool,
    /// Only reading a room's volume fails.
    fail_volume_reads: AtomicBool,
    /// Setting a room's volume says yes and changes nothing.
    volume_stuck: AtomicBool,
    /// play_url shows the address as x-rincon-mp3radio://..., like a speaker that rewrites the scheme.
    rewrite_urls: AtomicBool,
    /// After play_url, this many reads of the source still show the old one (a speaker slow to update).
    lag_reads: AtomicUsize,
    lag_left: AtomicUsize,
    lag_media: Mutex<Media>,
}

/// A volume change that is running. It takes the speaker's delay, and counts as running until it is dropped.
struct Running<'a>(&'a FakeSpeaker);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.volume_running.fetch_sub(1, Ordering::SeqCst);
    }
}

impl FakeSpeaker {
    /// A soundbar with a sub, surrounds and height, tuned, idling on the TV input.
    pub fn new() -> Self {
        Self::with_room("Fake Room")
    }
    /// A bar with no sub and no surround speakers: what only they give is not there.
    pub fn without_surrounds_or_sub(self) -> Self {
        self.edit(|s| {
            s.caps.sub = false;
            s.caps.surrounds = false;
            (s.surrounds_on, s.music_mode, s.music_surround) = (None, None, None);
            (s.left_rear, s.right_rear) = (None, None);
        });
        self
    }
    /// A bar whose rear speakers say how far they are from the seat (the plain fake does not, like a bar that refuses the question).
    pub fn with_rear_distances(self, left: Distance, right: Distance) -> Self {
        self.edit(|s| (s.left_rear, s.right_rear) = (Some(left), Some(right)));
        self
    }
    /// A speaker whose volume is set to fixed, like a Port or an Amp can be: it ignores every volume command.
    pub fn with_fixed_volume(self) -> Self {
        self.edit(|s| s.caps.fixed_volume = true);
        self
    }
    /// Another room of the house whose volume is set to fixed.
    pub fn fix_volume_of(&self, uuid: &str) {
        self.fixed_rooms.lock().unwrap().push(uuid.into());
    }
    /// A bar with no up-firing drivers and no height answer, a Ray: it does not play Atmos.
    pub fn without_height(self) -> Self {
        self.edit(|s| {
            s.caps.height = false;
            s.model = "Sonos Ray".into();
        });
        self
    }
    /// Nothing plays.
    pub fn stopped(self) -> Self {
        self.edit(|s| s.transport = "STOPPED".into());
        self
    }
    /// Nothing plays any more (for a speaker that is already shared).
    pub fn stop_playing(&self) {
        self.edit(|s| s.transport = "STOPPED".into());
    }
    /// What the speaker's description says its model is.
    pub fn with_model(self, model: &str) -> Self {
        self.edit(|s| s.model = model.into());
        self
    }
    /// A Move or a Roam: this battery, and the model name that goes with it.
    pub fn with_battery(self, reading: crate::domain::battery::Reading) -> Self {
        self.edit(|s| {
            s.battery = reading;
            s.model = "Sonos Move".into();
        });
        self
    }
    /// A battery at this level, charging or not.
    pub fn with_battery_level(self, percent: u8, charging: bool) -> Self {
        use crate::domain::battery::{Battery, Power, Reading};
        self.with_battery(Reading::Level(Battery { percent, power: if charging { Power::Charging } else { Power::OnBattery } }))
    }
    /// A Sonos Amp: it has a crossover, set to 80 Hz.
    pub fn amp(self) -> Self {
        self.edit(|s| s.crossover = Some(80));
        self
    }
    /// Like `new`, in a room with this name.
    pub fn with_room(room: &str) -> Self {
        Self::with_player(Player { address: "192.0.2.49".into(), uuid: "RINCON_FAKE01400".into(), room: room.into() })
    }
    /// Like `new`, for this player (to have several rooms in one test).
    pub fn with_player(player: Player) -> Self {
        let state = State {
            volume: 12,
            bass: 1,
            loudness: true,
            sub: 4,
            height: 2,
            surrounds_on: Some(true),
            music_mode: Some(MusicMode::Ambient),
            music_surround: Some(0),
            audio_delay: Some(0),
            light: Some(false),
            lock: Some(false),
            trueplay: Trueplay::On,
            transport: "PLAYING".into(),
            now: "TV".into(),
            now_is_tv: true,
            ..Default::default()
        };
        let tv = player.tv_uri();
        let media = Media { uri: tv.clone(), meta: String::new() };
        FakeSpeaker {
            player,
            modes: Mutex::new(FakeModes::default()),
            state: Mutex::new(state),
            media: Mutex::new(media),
            writes: Mutex::new(Vec::new()),
            fail_reads: AtomicBool::new(false),
            reads: AtomicUsize::new(0),
            now: Mutex::new(NowPlaying { uri: tv.clone(), state: Play::Playing, ..Default::default() }.with_source(Source::Tv)),
            actions: Mutex::new(Vec::new()),
            fail_buttons: AtomicBool::new(false),
            fail_level_write: AtomicBool::new(false),
            upnp_off: AtomicBool::new(false),
            cut_buttons: AtomicBool::new(false),
            stays_stopped: AtomicBool::new(false),
            play_answers_no: AtomicBool::new(false),
            read_answers_no: AtomicBool::new(false),
            fail_group_check: AtomicBool::new(false),
            coordinators: Mutex::new(BTreeMap::new()),
            after_join: Mutex::new(Vec::new()),
            changes: Mutex::new(Vec::new()),
            fail_group_change: AtomicBool::new(false),
            fail_join: AtomicBool::new(false),
            late_errors: Mutex::new(Vec::new()),
            fail_leave_room: AtomicBool::new(false),
            refused_rooms: Mutex::new(Vec::new()),
            fail_hand_over: AtomicBool::new(false),
            ignore_hand_over: AtomicBool::new(false),
            error_after_hand_over: AtomicBool::new(false),
            panic_hand_over: AtomicBool::new(false),
            layout_lag: AtomicUsize::new(0),
            stale: Mutex::new(None),
            layout_gone_after_hand_over: AtomicBool::new(false),
            layout_gone: AtomicBool::new(false),
            volume_history: Mutex::new(Vec::new()),
            volume_at_join: Mutex::new(Vec::new()),
            ignore_stop: AtomicBool::new(false),
            ignore_set_media: AtomicBool::new(false),
            stop_silences_tv: AtomicBool::new(false),
            fail_format_when_stopped: AtomicBool::new(false),
            break_volume: Mutex::new(None),
            reads_fail_after_break: AtomicBool::new(false),
            scripted: Mutex::new(std::collections::VecDeque::new()),
            scripted_play: Mutex::new(std::collections::VecDeque::new()),
            joined_at: Mutex::new(Vec::new()),
            fail_coordinator: AtomicBool::new(false),
            layout: Mutex::new(None),
            channels: Mutex::new(Default::default()),
            stay_grouped: AtomicBool::new(false),
            sleep: Mutex::new(None),
            refuse_sleep: AtomicBool::new(false),
            fail_next_reads: AtomicUsize::new(0),
            fail_next_volume_reads: AtomicUsize::new(0),
            software: Mutex::new(None),
            fail_all_writes: AtomicBool::new(false),
            fail_writes_of: Mutex::new(Vec::new()),
            on_write: Mutex::new(None),
            on_call: Mutex::new(None),
            after_step: Mutex::new(None),
            fail_after_write: Mutex::new(None),
            panic_after_write: Mutex::new(None),
            queue: Mutex::new(Vec::new()),
            queue_log: Mutex::new(Vec::new()),
            fail_add: AtomicBool::new(false),
            fail_queue_size: AtomicBool::new(false),
            container_tracks: AtomicUsize::new(1),
            lose_answer: AtomicBool::new(false),
            blind_after_insert: AtomicBool::new(false),
            queue_update: AtomicU64::new(1),
            queue_current: AtomicUsize::new(0),
            refuse_edits: AtomicBool::new(false),
            fail_media: AtomicBool::new(false),
            media_answers_left: AtomicUsize::new(usize::MAX),
            unread: Mutex::new(Vec::new()),
            fail_set_media_from: AtomicUsize::new(0),
            set_media_calls: AtomicUsize::new(0),
            fail_plays: AtomicUsize::new(0),
            fail_transport: AtomicBool::new(false),
            fail_to_track: AtomicBool::new(false),
            panic_plays: AtomicBool::new(false),
            panic_play_once: AtomicBool::new(false),
            alarms: Mutex::new(Vec::new()),
            alarm_rooms: Mutex::new(Vec::new()),
            alarm_unreadable: Mutex::new(0),
            alarm_calls: Mutex::new(Vec::new()),
            clock: Mutex::new(None),
            next_alarm: Mutex::new(1),
            refuse_alarms: AtomicBool::new(false),
            refuse_alarm_changes: AtomicBool::new(false),
            refuse_alarm_destroy: AtomicBool::new(false),
            hide_new_alarm_number: AtomicBool::new(false),
            cut_alarms: AtomicBool::new(false),
            fail_alarm_rooms: AtomicBool::new(false),
            ringing_alarm: Mutex::new(None),
            snoozes: Mutex::new(Vec::new()),
            refuse_snooze: AtomicBool::new(false),
            lose_update_answer: AtomicBool::new(false),
            library: Mutex::new(BTreeMap::new()),
            items: Mutex::new(Vec::new()),
            page_limit: Mutex::new(usize::MAX),
            list_without_total: AtomicBool::new(false),
            browses: Mutex::new(Vec::new()),
            refuse_library: AtomicBool::new(false),
            refuse_lists: Mutex::new(Vec::new()),
            cut_list: Mutex::new(None),
            held_list: Mutex::new(None),
            refuse_queue: AtomicBool::new(false),
            destroyed: Mutex::new(Vec::new()),
            refuse_delete: AtomicBool::new(false),
            keep_on_delete: AtomicBool::new(false),
            unreadable_after_delete: AtomicBool::new(false),
            short_list_after_delete: Mutex::new(None),
            lose_delete_answer: AtomicBool::new(false),
            identities: Mutex::new(BTreeMap::new()),
            silent: AtomicBool::new(false),
            reached: Mutex::new(Vec::new()),
            room_volumes: Mutex::new(BTreeMap::new()),
            muted_rooms: Mutex::new(Default::default()),
            order: Mutex::new(Vec::new()),
            fail_mute_writes: AtomicBool::new(false),
            snapshot: Mutex::new(None),
            group_log: Mutex::new(Vec::new()),
            fail_room_volume: Mutex::new(Vec::new()),
            fixed_rooms: Mutex::new(Vec::new()),
            after_read: Mutex::new(None),
            fail_group_volume: AtomicBool::new(false),
            volume_delay: Mutex::new(Duration::ZERO),
            volume_running: AtomicUsize::new(0),
            volume_most_running: AtomicUsize::new(0),
            volume_ceiling: Mutex::new(None),
            step_log: Mutex::new(Vec::new()),
            volume_panics: AtomicBool::new(false),
            fail_volume_reads: AtomicBool::new(false),
            volume_stuck: AtomicBool::new(false),
            rewrite_urls: AtomicBool::new(false),
            lag_reads: AtomicUsize::new(0),
            lag_left: AtomicUsize::new(0),
            lag_media: Mutex::new(Media::default()),
        }
    }
    /// No device answers at any address.
    pub fn nobody_answers(&self) {
        self.identities.lock().unwrap().clear();
    }
    /// The addresses that changes to other rooms were sent to, as "method address", in order.
    pub fn reached(&self) -> Vec<String> {
        self.reached.lock().unwrap().clone()
    }
    /// Nothing answers at this speaker's own address (for the check of who is there).
    pub fn go_silent(&self, on: bool) {
        self.silent.store(on, Ordering::SeqCst)
    }
    /// The device at `address` answers as unit `uuid`.
    pub fn knows(&self, address: &str, uuid: &str) {
        self.identities.lock().unwrap().insert(address.into(), uuid.into());
    }
    /// Put `n` tracks of someone else's in the queue already.
    pub fn fill_queue(&self, n: usize) {
        *self.queue.lock().unwrap() = (0..n).map(|i| QueueEntry { uri: format!("x-file-cifs://nas/old/{i}.mp3"), info: TrackInfo { title: format!("Old {i}"), ..Default::default() } }).collect();
    }
    /// The same, with an artist on each track.
    pub fn fill_queue_by(&self, n: usize, artist: &str) {
        *self.queue.lock().unwrap() = (0..n).map(|i| QueueEntry { uri: format!("x-file-cifs://nas/old/{i}.mp3"), info: TrackInfo { title: format!("Old {i}"), artist: artist.to_string(), ..Default::default() } }).collect();
    }
    /// The queue as it is now.
    pub fn queue(&self) -> Vec<QueueEntry> {
        self.queue.lock().unwrap().clone()
    }
    /// What was done to the queue, in order.
    pub fn queue_log(&self) -> Vec<String> {
        self.queue_log.lock().unwrap().clone()
    }
    /// Adding to the queue fails.
    pub fn fail_add(&self, on: bool) {
        self.fail_add.store(on, Ordering::SeqCst)
    }
    /// Asking what is loaded fails, like a speaker that stopped answering.
    /// From now on `read` answers without these settings and lists them as unread, like a speaker whose one call failed.
    pub fn fail_reading(&self, settings: &[Setting]) {
        *self.unread.lock().unwrap() = settings.to_vec();
    }

    pub fn fail_media(&self, on: bool) {
        self.fail_media.store(on, Ordering::SeqCst)
    }
    /// What is loaded can be read `answers` more times; after that the question fails.
    pub fn fail_media_after(&self, answers: usize) {
        self.media_answers_left.store(answers, Ordering::SeqCst)
    }
    /// The speaker refuses to switch source from this call on (counted from 1, from now). 0 lifts it.
    pub fn fail_set_media_from(&self, nth: usize) {
        self.set_media_calls.store(0, Ordering::SeqCst);
        self.fail_set_media_from.store(nth, Ordering::SeqCst)
    }
    pub fn fail_transport(&self, on: bool) {
        self.fail_transport.store(on, Ordering::SeqCst)
    }
    pub fn fail_to_track(&self, on: bool) {
        self.fail_to_track.store(on, Ordering::SeqCst)
    }
    /// The next press of play panics, and the ones after it work again.
    pub fn panic_on_next_play(&self) {
        self.panic_play_once.store(true, Ordering::SeqCst)
    }
    pub fn panic_on_play(&self, on: bool) {
        self.panic_plays.store(on, Ordering::SeqCst)
    }
    /// The next `n` presses of play are refused, then it works again.
    pub fn fail_next_plays(&self, n: usize) {
        self.fail_plays.store(n, Ordering::SeqCst)
    }
    /// The speaker's number for the queue as it is now.
    pub fn queue_update_id(&self) -> u64 {
        self.queue_update.load(Ordering::SeqCst)
    }
    /// The speaker names this state of the queue with this number (0 is "whatever it is now").
    pub fn set_queue_update_id(&self, n: u64) {
        self.queue_update.store(n, Ordering::SeqCst)
    }
    /// Someone changes the queue in the Sonos app: its first track goes.
    pub fn change_queue_elsewhere(&self) {
        let mut q = self.queue.lock().unwrap();
        if !q.is_empty() {
            q.remove(0);
        }
        self.queue_update.fetch_add(1, Ordering::SeqCst);
    }
    /// Edits to the queue are turned down although nothing changed.
    pub fn refuse_edits(&self, on: bool) {
        self.refuse_edits.store(on, Ordering::SeqCst)
    }
    /// The queue is playing at this track (counted from 1).
    pub fn play_from_queue_at(&self, n: usize) {
        *self.media.lock().unwrap() = Media { uri: self.player.queue_uri(), meta: String::new() };
        self.queue_current.store(n, Ordering::SeqCst);
    }
    fn queue_moved_on(&self) {
        self.queue_update.fetch_add(1, Ordering::SeqCst);
    }
    /// An edit goes through only on the state of the queue it was asked about.
    fn edit_allowed(&self, update_id: u64) -> R<()> {
        if self.refuse_edits.load(Ordering::SeqCst) || update_id != self.queue_update_id() {
            return Err(Box::new(super::ports::SaidNo("The speaker said no to that change to its queue.".into())));
        }
        Ok(())
    }
    /// Asking how big the queue is fails.
    /// Make a container added by `insert_item_in_queue` open into this many tracks, as a playlist does on a speaker.
    pub fn containers_hold(&self, tracks: usize) {
        self.container_tracks.store(tracks, Ordering::SeqCst)
    }
    /// The speaker takes the item and then the answer is lost (an error comes back).
    pub fn lose_answer(&self, on: bool) {
        self.lose_answer.store(on, Ordering::SeqCst)
    }
    /// After the next `insert_item_in_queue` the queue can't be counted any more.
    pub fn blind_after_insert(&self, on: bool) {
        self.blind_after_insert.store(on, Ordering::SeqCst)
    }
    /// Set the number of the track that plays now (on the queue).
    pub fn playing_track(&self, n: usize) {
        self.queue_current.store(n, Ordering::SeqCst)
    }
    pub fn fail_queue_size(&self, on: bool) {
        self.fail_queue_size.store(on, Ordering::SeqCst)
    }
    /// Say which unit leads the group that room `member` is in.
    pub fn set_coordinator(&self, member: &str, coordinator: &str) {
        self.coordinators.lock().unwrap().insert(member.into(), coordinator.into());
    }
    /// What this room reads as grouped with once it has joined.
    pub fn will_group_with(&self, names: &[&str]) {
        *self.after_join.lock().unwrap() = names.iter().map(|n| n.to_string()).collect();
    }
    /// The group changes that were made, in order ("join RINCON_X", "leave").
    /// The room plays what another app started (the Spotify app, AirPlay), given as its address. It is there already:
    /// `set_media` refuses such an address, like a real speaker that can't start it again.
    pub fn plays_session(&self, uri: &str) {
        *self.media.lock().unwrap() = Media { uri: uri.into(), meta: String::new() };
        self.edit(|s| s.transport = "PLAYING".into());
    }

    pub fn changes(&self) -> Vec<String> {
        self.changes.lock().unwrap().clone()
    }
    /// Make `rooms` (this room among them) one group led by `lead`, at these volumes.
    pub fn group_at(&self, lead: &Player, rooms: &[(&Player, i64)]) {
        let mut coordinators = self.coordinators.lock().unwrap();
        for (p, v) in rooms {
            coordinators.insert(p.uuid.clone(), lead.uuid.clone());
            self.put_volume(&p.uuid, *v);
        }
        drop(coordinators);
        self.set_layout_rooms(rooms.iter().map(|(p, _)| (*p).clone()).collect());
        let mates: Vec<String> = rooms.iter().filter(|(p, _)| p.uuid != self.player.uuid).map(|(p, _)| p.room.clone()).collect();
        self.edit(|s| s.grouped_with = mates);
    }
    /// How loud a room of the house is (this one or another).
    pub fn volume_of(&self, uuid: &str) -> i64 {
        if uuid == self.player.uuid {
            self.state.lock().unwrap().volume
        } else {
            self.room_volumes.lock().unwrap().get(uuid).copied().unwrap_or(0)
        }
    }
    /// Every volume change takes this long.
    pub fn slow_volume(&self, d: Duration) {
        *self.volume_delay.lock().unwrap() = d;
    }
    /// The most volume changes that ever ran at the same time.
    pub fn most_volume_changes_at_once(&self) -> usize {
        self.volume_most_running.load(Ordering::SeqCst)
    }
    /// The speaker never goes above this volume, whatever it is told.
    /// Reading the volume of a room fails; everything else answers.
    /// Setting a room's volume says yes and changes nothing.
    pub fn stick_volume(&self, on: bool) {
        self.volume_stuck.store(on, Ordering::SeqCst);
    }
    /// play_url shows the address with another scheme (x-rincon-mp3radio://), like some speakers do.
    pub fn rewrite_urls(&self, on: bool) {
        self.rewrite_urls.store(on, Ordering::SeqCst);
    }
    /// After a play_url, the next `n` reads of the source still show the old one.
    pub fn lag_after_play_url(&self, n: usize) {
        self.lag_reads.store(n, Ordering::SeqCst);
    }
    pub fn fail_volume_reads(&self, on: bool) {
        self.fail_volume_reads.store(on, Ordering::SeqCst);
    }
    pub fn volume_ceiling(&self, max: i64) {
        *self.volume_ceiling.lock().unwrap() = Some(max);
    }
    /// The relative volume calls that were made, in order.
    pub fn step_log(&self) -> Vec<String> {
        self.step_log.lock().unwrap().clone()
    }
    /// A volume change starts: it takes the speaker's delay, and is counted until the guard is dropped.
    pub fn panic_on_volume(&self, on: bool) {
        self.volume_panics.store(on, Ordering::SeqCst);
    }
    fn running(&self) -> Running<'_> {
        assert!(!self.volume_panics.load(Ordering::SeqCst), "the fake speaker was told to panic");
        let now = self.volume_running.fetch_add(1, Ordering::SeqCst) + 1;
        self.volume_most_running.fetch_max(now, Ordering::SeqCst);
        let guard = Running(self);
        std::thread::sleep(*self.volume_delay.lock().unwrap());
        guard
    }
    fn put_mute(&self, uuid: &str, muted: bool) {
        self.order.lock().unwrap().push("mute");
        if uuid == self.player.uuid {
            self.state.lock().unwrap().mute = muted;
        } else if muted {
            self.muted_rooms.lock().unwrap().insert(uuid.into());
        } else {
            self.muted_rooms.lock().unwrap().remove(uuid);
        }
    }
    /// What changed the volume or the mute so far, in order.
    pub fn order(&self) -> Vec<&'static str> {
        self.order.lock().unwrap().clone()
    }
    /// Forget what changed so far, so a test looks only at what comes after its setup.
    pub fn forget_order(&self) {
        self.order.lock().unwrap().clear();
    }
    /// Turning the sound on or off fails.
    pub fn fail_mute_writes(&self, on: bool) {
        self.fail_mute_writes.store(on, Ordering::SeqCst)
    }
    /// Is this room muted?
    pub fn muted(&self, uuid: &str) -> bool {
        if uuid == self.player.uuid {
            self.state.lock().unwrap().mute
        } else {
            self.muted_rooms.lock().unwrap().contains(uuid)
        }
    }
    fn put_volume(&self, uuid: &str, v: i64) {
        self.order.lock().unwrap().push("volume");
        let v = self.volume_ceiling.lock().unwrap().map_or(v, |max| v.min(max));
        self.volume_history.lock().unwrap().push((uuid.into(), v));
        if uuid == self.player.uuid {
            self.state.lock().unwrap().volume = v;
        } else {
            self.room_volumes.lock().unwrap().insert(uuid.into(), v);
        }
        self.stepped("volume");
    }
    /// The group volume calls that were made, in order.
    pub fn group_log(&self) -> Vec<String> {
        self.group_log.lock().unwrap().clone()
    }
    /// Right after the next read of a room's volume, that room's volume becomes `to`: a change between a read and a write.
    pub fn change_after_next_read(&self, to: i64) {
        *self.after_read.lock().unwrap() = Some(to);
    }
    /// Setting this room's volume (from another room) fails.
    pub fn fail_volume_of(&self, uuid: &str) {
        self.fail_room_volume.lock().unwrap().push(uuid.into());
    }
    /// Setting the volume of this room works again.
    pub fn heal_volume_of(&self, uuid: &str) {
        self.fail_room_volume.lock().unwrap().retain(|u| u != uuid);
    }
    /// The group volume calls fail.
    pub fn fail_group_volume(&self, on: bool) {
        self.fail_group_volume.store(on, Ordering::SeqCst)
    }
    /// The rooms the group led by `lead` has, from this speaker's layout.
    fn members_of(&self, lead: &str) -> Vec<String> {
        let rooms = self.layout.lock().unwrap().clone().unwrap_or_default();
        let coordinators = self.coordinators.lock().unwrap();
        rooms.iter().filter(|p| coordinators.get(&p.uuid).map_or(p.uuid == lead, |c| c == lead)).map(|p| p.uuid.clone()).collect()
    }
    /// Like the real speaker: only the room that leads a group has a group volume.
    fn lead_only(&self, lead: &Player) -> R<()> {
        if self.fail_group_volume.load(Ordering::SeqCst) {
            return Err("SetGroupVolume failed (HTTP 500)".into());
        }
        let c = self.coordinators.lock().unwrap().get(&lead.uuid).cloned().unwrap_or_else(|| lead.uuid.clone());
        if c != lead.uuid {
            return Err("GetGroupVolume failed (HTTP 500, UPnP 701)".into());
        }
        Ok(())
    }
    /// Which speaker does which job in this room, as the speaker's own layout gives it.
    pub fn set_channels(&self, channels: crate::domain::channels::Channels) {
        *self.channels.lock().unwrap() = channels;
    }
    /// The rooms this speaker's own layout lists.
    pub fn set_layout_rooms(&self, rooms: Vec<Player>) {
        *self.layout.lock().unwrap() = Some(rooms);
    }
    /// The speaker can't tell what its layout lists.
    pub fn no_layout(&self) {
        *self.layout.lock().unwrap() = None;
    }
    /// The group's coordinator can't be found in the layout.
    pub fn fail_coordinator(&self, on: bool) {
        self.fail_coordinator.store(on, Ordering::SeqCst)
    }
    /// Leaving is accepted but the room stays in its group.
    pub fn stay_grouped(&self, on: bool) {
        self.stay_grouped.store(on, Ordering::SeqCst)
    }
    /// Joining and leaving fail.
    pub fn fail_group_change(&self, on: bool) {
        self.fail_group_change.store(on, Ordering::SeqCst)
    }
    /// Joining fails (this room and the rooms it joins for), leaving works.
    /// Every call of this kind ('volume', 'write', 'join' or 'leave') makes its change and then answers with an error.
    pub fn error_after_landing(&self, kind: &str) {
        self.late_errors.lock().unwrap().push(kind.into());
    }
    /// The speaker answers properly again.
    pub fn answer_again(&self) {
        self.late_errors.lock().unwrap().clear();
    }
    /// Make the call of this kind for real, then answer with an error.
    fn landing_then_error(&self, kind: &str, call: impl FnOnce() -> R<()>) -> Option<R<()>> {
        let at = self.late_errors.lock().unwrap().iter().position(|x| x == kind)?;
        let took = self.late_errors.lock().unwrap().remove(at);
        let done = call();
        self.late_errors.lock().unwrap().push(took);
        Some(done.and_then(|()| Err("the speaker did not answer in time".into())))
    }
    pub fn fail_join(&self, on: bool) {
        self.fail_join.store(on, Ordering::SeqCst)
    }
    /// Taking another room out of its group fails.
    pub fn fail_hand_over(&self, on: bool) {
        self.fail_hand_over.store(on, Ordering::SeqCst)
    }
    /// Handing the lead over says yes and does nothing.
    pub fn ignore_hand_over(&self, on: bool) {
        self.ignore_hand_over.store(on, Ordering::SeqCst)
    }
    /// The next hand-over works, and the answer is an error anyway.
    pub fn error_after_hand_over(&self, on: bool) {
        self.error_after_hand_over.store(on, Ordering::SeqCst)
    }
    /// Every hand-over from now on leaves shuffle, repeat and crossfade off.
    pub fn modes_reset_by_hand_over(&self, on: bool) {
        self.modes.lock().unwrap().reset_by_hand_over = on;
    }
    /// After a hand-over the layout shows the old groups for this many reads.
    pub fn lag_layout(&self, reads: usize) {
        self.layout_lag.store(reads, Ordering::SeqCst)
    }
    /// After a hand-over the layout can't be read.
    pub fn lose_layout_after_hand_over(&self, on: bool) {
        self.layout_gone_after_hand_over.store(on, Ordering::SeqCst)
    }
    /// Every volume put on this room of the house, in order.
    pub fn volume_history(&self, uuid: &str) -> Vec<i64> {
        self.volume_history.lock().unwrap().iter().filter(|(u, _)| u == uuid).map(|(_, v)| *v).collect()
    }
    /// How loud this room was each time it joined another.
    pub fn volume_at_join(&self, uuid: &str) -> Vec<i64> {
        self.volume_at_join.lock().unwrap().iter().filter(|(u, _)| u == uuid).map(|(_, v)| *v).collect()
    }
    /// The next volume set on this room applies, and then fails, or panics when `panic`.
    pub fn break_volume_once(&self, uuid: &str, panic: bool) {
        *self.break_volume.lock().unwrap() = Some((uuid.into(), panic));
    }
    /// The next calls of `coordinator_of` answer these, in order, whoever is asked.
    pub fn script_coordinators(&self, answers: &[&str]) {
        *self.scripted.lock().unwrap() = answers.iter().map(|a| a.to_string()).collect();
    }
    /// After the broken volume set, reading volumes fails.
    pub fn fail_reads_after_break(&self) {
        self.reads_fail_after_break.store(true, Ordering::SeqCst)
    }
    /// The TV format can't be read while the speaker is stopped (a stop is then the last thing known about it).
    pub fn fail_format_when_stopped(&self, on: bool) {
        self.fail_format_when_stopped.store(on, Ordering::SeqCst)
    }
    /// A stop also silences the TV input.
    pub fn stop_silences_tv(&self, on: bool) {
        self.stop_silences_tv.store(on, Ordering::SeqCst)
    }
    /// The speaker says yes to a new source and stays on the one it had (a source that sticks).
    pub fn ignore_set_media(&self, on: bool) {
        self.ignore_set_media.store(on, Ordering::SeqCst)
    }
    /// Stopping says yes and does nothing.
    pub fn ignore_stop(&self, on: bool) {
        self.ignore_stop.store(on, Ordering::SeqCst)
    }
    /// Handing the lead over panics.
    pub fn panic_hand_over(&self, on: bool) {
        self.panic_hand_over.store(on, Ordering::SeqCst)
    }
    /// Joining and leaving fail for this room alone (its unit id).
    pub fn refuse_room(&self, uuid: &str) {
        self.refused_rooms.lock().unwrap().push(uuid.into());
    }
    pub fn fail_leave_room(&self, on: bool) {
        self.fail_leave_room.store(on, Ordering::SeqCst)
    }
    /// (volume, Trueplay) at the moment of each join, in order.
    pub fn joined_at(&self) -> Vec<(i64, Trueplay)> {
        self.joined_at.lock().unwrap().clone()
    }
    /// The speaker answers no to the sleep timer (set and read).
    /// Every write to a setting fails.
    pub fn fail_all_writes(&self, on: bool) {
        self.fail_all_writes.store(on, Ordering::SeqCst)
    }
    /// Writes to this one setting fail.
    pub fn clear_write_failures(&self) {
        self.fail_all_writes.store(false, Ordering::SeqCst);
        self.fail_writes_of.lock().unwrap().clear();
    }
    /// The next `n` reads of the whole state fail, then they work again.
    /// Say this software version from now on (None: can't say), like a speaker that updated.
    pub fn set_software(&self, software: Option<&str>) {
        *self.software.lock().unwrap() = software.map(String::from);
    }
    pub fn fail_next_reads(&self, n: usize) {
        self.fail_next_reads.store(n, Ordering::SeqCst);
    }
    /// The next `n` reads of a room's volume fail, then they work again.
    pub fn fail_next_volume_reads(&self, n: usize) {
        self.fail_next_volume_reads.store(n, Ordering::SeqCst);
    }
    /// The next write of this setting is done, and then the program panics.
    pub fn panic_after_writing(&self, setting: Setting) {
        *self.panic_after_write.lock().unwrap() = Some(setting);
    }
    /// The next write of this setting is done, and then answered with an error.
    pub fn fail_after_writing(&self, setting: Setting) {
        *self.fail_after_write.lock().unwrap() = Some(setting);
    }
    /// Run this at the start of every read of what plays and every pause and play button from now on, with "now", "pause" or "play".
    pub fn on_call(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        *self.on_call.lock().unwrap() = Some(Arc::new(f));
    }
    fn called(&self, what: &str) {
        // the lock is let go before the hook runs: a hook may wait for a long time
        let hook = self.on_call.lock().unwrap().clone();
        if let Some(f) = hook {
            f(what);
        }
    }
    /// Run this at the start of every write from now on.
    pub fn on_write(&self, f: impl Fn() + Send + 'static) {
        *self.on_write.lock().unwrap() = Some(Box::new(f));
    }
    /// Run this after every volume, join, leave, hand-over and stop that took effect, with its name ("volume", "join", "leave", "hand_over", "stop").
    pub fn after_step(&self, f: impl Fn(&str) + Send + 'static) {
        *self.after_step.lock().unwrap() = Some(Box::new(f));
    }
    fn stepped(&self, what: &str) {
        if let Some(f) = self.after_step.lock().unwrap().as_ref() {
            f(what);
        }
    }

    pub fn fail_writes_of(&self, setting: Setting) {
        self.fail_writes_of.lock().unwrap().push(setting);
    }
    pub fn refuse_sleep(&self, on: bool) {
        self.refuse_sleep.store(on, Ordering::SeqCst)
    }
    /// The alarm that rings in this room now (None: none does).
    pub fn set_ringing(&self, id: Option<&str>) {
        *self.ringing_alarm.lock().unwrap() = id.map(String::from);
    }
    /// The snoozes the speaker was asked for, in minutes.
    pub fn snoozes(&self) -> Vec<u16> {
        self.snoozes.lock().unwrap().clone()
    }
    /// The speaker applies the next updates but its answer is lost.
    pub fn lose_update_answer(&self, on: bool) {
        self.lose_update_answer.store(on, Ordering::SeqCst)
    }
    /// The speaker answers no to a snooze.
    pub fn refuse_snooze(&self, on: bool) {
        self.refuse_snooze.store(on, Ordering::SeqCst)
    }
    /// An alarm the speaker already had (made in the Sonos app, say).
    pub fn put_alarm(&self, alarm: crate::domain::alarm::Alarm) {
        self.alarms.lock().unwrap().push(alarm);
    }
    /// Change the alarms the speaker has (the volume given in the Sonos app, say).
    pub fn edit_alarms(&self, f: impl FnOnce(&mut Vec<crate::domain::alarm::Alarm>)) {
        f(&mut self.alarms.lock().unwrap());
    }
    pub fn stored_alarms(&self) -> Vec<crate::domain::alarm::Alarm> {
        self.alarms.lock().unwrap().clone()
    }
    /// The alarm changes that were sent, in order ("create", "update 14", "destroy 14").
    pub fn alarm_calls(&self) -> Vec<String> {
        self.alarm_calls.lock().unwrap().clone()
    }
    /// What the speaker's own clock says. It says nothing until this is called.
    pub fn set_clock(&self, now: Option<crate::domain::alarm::SpeakerTime>) {
        *self.clock.lock().unwrap() = now;
    }
    /// The other rooms the speaker knows by (uuid, name).
    pub fn set_rooms(&self, rooms: &[(&str, &str)]) {
        *self.alarm_rooms.lock().unwrap() = rooms.iter().map(|(u, r)| Player { address: "192.0.2.77".into(), uuid: u.to_string(), room: r.to_string() }).collect();
    }
    /// How many alarms the list says it couldn't read.
    pub fn set_unreadable(&self, n: usize) {
        *self.alarm_unreadable.lock().unwrap() = n;
    }
    /// The speaker answers no to listing alarms.
    pub fn refuse_alarms(&self, on: bool) {
        self.refuse_alarms.store(on, Ordering::SeqCst)
    }
    /// The speaker lists alarms but answers no to making, changing or removing one.
    /// Only taking an alarm away is refused (making one still works).
    pub fn refuse_alarm_destroy(&self, on: bool) {
        self.refuse_alarm_destroy.store(on, Ordering::SeqCst)
    }
    /// The speaker makes an alarm but does not say which number it got (the alarm is in the list).
    pub fn hide_new_alarm_number(&self, on: bool) {
        self.hide_new_alarm_number.store(on, Ordering::SeqCst)
    }
    pub fn refuse_alarm_changes(&self, on: bool) {
        self.refuse_alarm_changes.store(on, Ordering::SeqCst)
    }
    /// The speaker can't be reached for alarms at all.
    pub fn cut_alarms(&self, on: bool) {
        self.cut_alarms.store(on, Ordering::SeqCst)
    }
    /// Looking up the room names fails.
    pub fn fail_alarm_rooms(&self, on: bool) {
        self.fail_alarm_rooms.store(on, Ordering::SeqCst)
    }
    fn alarms_reachable(&self) -> R<()> {
        if self.cut_alarms.load(Ordering::SeqCst) {
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        Ok(())
    }
    fn alarm_change_allowed(&self) -> R<()> {
        self.alarms_reachable()?;
        if self.refuse_alarm_changes.load(Ordering::SeqCst) || self.refuse_alarms.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(super::alarms::cant_change())));
        }
        Ok(())
    }
    /// What the speaker lists under `id` (like "FV:2").
    /// What went into the queue as whole items, with the metadata they came with.
    pub fn queued_items(&self) -> Vec<Media> {
        self.items.lock().unwrap().clone()
    }
    pub fn put_library(&self, id: &str, entries: Vec<crate::domain::library::Entry>) {
        self.library.lock().unwrap().insert(id.into(), entries);
    }
    /// It lists at most this many in one answer, like a speaker with a long list.
    pub fn list_at_most(&self, n: usize) {
        *self.page_limit.lock().unwrap() = n;
    }
    /// Its answers to a list leave out the total number (TotalMatches).
    pub fn list_without_total(&self, on: bool) {
        self.list_without_total.store(on, Ordering::SeqCst)
    }
    pub fn browses(&self) -> Vec<(String, usize, usize)> {
        self.browses.lock().unwrap().clone()
    }
    /// The speaker answers no to listing its music.
    pub fn refuse_library(&self, on: bool) {
        self.refuse_library.store(on, Ordering::SeqCst)
    }
    /// The speaker answers no to listing this one list (a browse id such as `FV:2`) and lists the others.
    pub fn refuse_list(&self, id: &str) {
        self.refuse_lists.lock().unwrap().push(id.into());
    }
    /// This one list is read fine up to `from` and not after: with `says_no` the speaker answers no from there, else it answers with nothing.
    pub fn cut_list(&self, id: &str, from: usize, says_no: bool) {
        *self.cut_list.lock().unwrap() = Some((id.into(), from, says_no));
    }
    /// The speaker takes its time over listing this one list (a browse id such as `SQ:`): it answers when the returned sender is dropped.
    pub fn hold_list(&self, id: &str) -> std::sync::mpsc::Sender<()> {
        let (go, wait) = std::sync::mpsc::channel();
        *self.held_list.lock().unwrap() = Some((id.into(), wait));
        go
    }
    /// The ids of the playlists the speaker was told to delete, in order.
    pub fn destroyed(&self) -> Vec<String> {
        self.destroyed.lock().unwrap().clone()
    }
    /// The speaker answers no to deleting a playlist.
    pub fn refuse_delete(&self, on: bool) {
        self.refuse_delete.store(on, Ordering::SeqCst)
    }
    /// The speaker says yes to deleting a playlist and keeps it in its list.
    pub fn keep_on_delete(&self, on: bool) {
        self.keep_on_delete.store(on, Ordering::SeqCst)
    }
    /// After a playlist is deleted the speaker lists only the first `n` of its playlists. With `count_too` it also says it has no
    /// more than that; without it, its count is still the real one.
    pub fn short_list_after_delete(&self, n: usize, count_too: bool) {
        *self.short_list_after_delete.lock().unwrap() = Some((n, count_too))
    }
    /// The answer to deleting a playlist gets lost on the way: the caller sees a failed connection.
    pub fn lose_delete_answer(&self, on: bool) {
        self.lose_delete_answer.store(on, Ordering::SeqCst)
    }
    /// After a playlist is deleted the speaker answers no to listing its playlists.
    pub fn unreadable_after_delete(&self, on: bool) {
        self.unreadable_after_delete.store(on, Ordering::SeqCst)
    }
    /// The speaker answers no to queue changes and to starting what it listed.
    pub fn refuse_queue(&self, on: bool) {
        self.refuse_queue.store(on, Ordering::SeqCst)
    }
    /// Change what the speaker says is playing.
    /// The states the next calls of `now_playing` say, one each: the music stopping between two looks.
    pub fn script_play(&self, states: &[Play]) {
        *self.scripted_play.lock().unwrap() = states.iter().copied().collect();
    }
    pub fn set_now(&self, now: NowPlaying) {
        *self.now.lock().unwrap() = now;
    }
    /// The playback buttons that were pressed, in order ("pause", "play", "next", "previous", "seek 83").
    pub fn actions(&self) -> Vec<String> {
        self.actions.lock().unwrap().clone()
    }
    fn press(&self, what: String) -> R<()> {
        self.buttons_work()?;
        self.actions.lock().unwrap().push(what);
        Ok(())
    }
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    /// Shuffle, repeat and crossfade as the speaker has them now.
    pub fn modes_now(&self) -> crate::domain::playmode::Modes {
        self.modes.lock().unwrap().now.clone()
    }
    /// Put the speaker in this play mode word and crossfade, without it being asked (someone used the Sonos app).
    pub fn have_modes(&self, word: &str, crossfade: bool) {
        self.modes.lock().unwrap().now = crate::domain::playmode::Modes { mode: crate::domain::playmode::Mode::from_speaker(word), crossfade };
    }
    /// What was asked of shuffle, repeat and crossfade, in order ("mode SHUFFLE", "crossfade true").
    pub fn mode_log(&self) -> Vec<String> {
        self.modes.lock().unwrap().log.clone()
    }
    /// The speaker answers every call about shuffle, repeat and crossfade with its "not supported" (712).
    pub fn refuse_modes(&self, on: bool) {
        self.modes.lock().unwrap().refuse = on;
    }
    /// The next writes of shuffle, repeat or crossfade (this many) fail as if the speaker could not be reached.
    pub fn fail_mode_writes(&self, times: usize) {
        self.modes.lock().unwrap().fail_writes = times;
    }
    /// The next write of a play mode answers yes and leaves the speaker in this one.
    pub fn keep_mode(&self, word: &str) {
        self.modes.lock().unwrap().keeps = Some(crate::domain::playmode::Mode::from_speaker(word));
    }
    /// Every `set_media` from now on leaves shuffle, repeat and crossfade off.
    pub fn modes_reset_by_media(&self, on: bool) {
        self.modes.lock().unwrap().reset_by_media = on;
    }
    /// Writing shuffle, repeat or crossfade takes this long.
    pub fn slow_mode_writes(&self, by: Duration) {
        self.modes.lock().unwrap().delay = by;
    }
    fn modes_read_ok(&self) -> R<()> {
        self.buttons_work()?;
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("GetTransportSettings failed (HTTP 500)".into());
        }
        if self.modes.lock().unwrap().refuse {
            return Err(Box::new(super::ports::SaidNo(crate::i18n::msg!("playmode-refused"))));
        }
        Ok(())
    }
    /// The common start of a write of shuffle, repeat or crossfade: the delay, the refusals and the failures.
    fn modes_write_ok(&self, what: String) -> R<std::sync::MutexGuard<'_, FakeModes>> {
        let delay = self.modes.lock().unwrap().delay;
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        self.modes_read_ok()?;
        let mut m = self.modes.lock().unwrap();
        if m.fail_writes > 0 {
            m.fail_writes -= 1;
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        m.log.push(what);
        Ok(m)
    }
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }
    fn note_join(&self) {
        let s = self.state();
        self.joined_at.lock().unwrap().push((s.volume, s.trueplay));
    }
    pub fn edit(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap())
    }
    fn check_upnp(&self) -> R<()> {
        if self.upnp_off.load(Ordering::SeqCst) {
            return Err(Box::new(super::upnp_off::UpnpOff));
        }
        Ok(())
    }
    /// The buttons can't be pressed: the speaker answers no, or can't be reached.
    fn buttons_work(&self) -> R<()> {
        self.check_upnp()?;
        if self.cut_buttons.load(Ordering::SeqCst) {
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        if self.fail_buttons.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo("The speaker said no to that button right now. Check the Sonos app, then try again.".into())));
        }
        Ok(())
    }
    /// The speaker answers "what's playing" with an error.
    pub fn fail_read_answer(&self, on: bool) {
        self.read_answers_no.store(on, Ordering::SeqCst)
    }
    /// Make the speaker not answer the buttons at all (reads keep working).
    pub fn play_answers_no(&self, on: bool) {
        self.play_answers_no.store(on, Ordering::SeqCst)
    }
    pub fn stays_stopped(&self, on: bool) {
        self.stays_stopped.store(on, Ordering::SeqCst)
    }
    pub fn cut_buttons(&self, on: bool) {
        self.cut_buttons.store(on, Ordering::SeqCst)
    }
    /// Make the playback buttons fail while reads keep working.
    /// The speaker's UPnP switch is off: every read, change and button answers 403.
    pub fn upnp_off(&self, on: bool) {
        self.upnp_off.store(on, Ordering::SeqCst)
    }
    pub fn fail_level_write(&self, on: bool) {
        self.fail_level_write.store(on, Ordering::SeqCst)
    }
    pub fn fail_buttons(&self, on: bool) {
        self.fail_buttons.store(on, Ordering::SeqCst)
    }
    pub fn fail_reads(&self, on: bool) {
        self.fail_reads.store(on, Ordering::SeqCst)
    }
    /// Make the question "who is this room grouped with?" fail.
    pub fn fail_group_check(&self, on: bool) {
        self.fail_group_check.store(on, Ordering::SeqCst)
    }
    pub fn writes(&self) -> Vec<Setting> {
        self.writes.lock().unwrap().iter().map(|(s, _)| *s).collect()
    }
    /// The values written to one setting, in order.
    pub fn values_written(&self, setting: Setting) -> Vec<Value> {
        self.writes.lock().unwrap().iter().filter(|(s, _)| *s == setting).map(|(_, v)| *v).collect()
    }
    pub fn volumes_written(&self) -> Vec<i64> {
        self.writes
            .lock()
            .unwrap()
            .iter()
            .filter_map(|w| match w {
                (Setting::Volume, Value::Level(v)) => Some(*v),
                _ => None,
            })
            .collect()
    }
}

impl Speaker for FakeSpeaker {
    // the kept answer, with no read (a test that counts reads must not see this one)
    fn last_known_fixed(&self) -> Option<bool> {
        Some(self.state.lock().unwrap().caps.fixed_volume)
    }
    fn software(&self) -> Option<String> {
        self.software.lock().unwrap().clone()
    }
    fn player(&self) -> &Player {
        &self.player
    }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<crate::domain::library::Page> {
        self.browses.lock().unwrap().push((id.into(), start, count));
        // what the speaker says is what it had when it was asked, also when it takes its time to say it
        let refused = self.refuse_library.load(Ordering::SeqCst) || self.refuse_lists.lock().unwrap().iter().any(|l| l == id);
        let all: Vec<crate::domain::library::Entry> = self.library.lock().unwrap().get(id).cloned().unwrap_or_default();
        let held = self.held_list.lock().unwrap().take_if(|(l, _)| l == id);
        if let Some((_, wait)) = held {
            let _ = wait.recv();
        }
        if refused {
            return Err(Box::new(super::ports::SaidNo("no".into())));
        }
        if let Some((_, _, says_no)) = self.cut_list.lock().unwrap().as_ref().filter(|(l, from, _)| l == id && start >= *from) {
            if *says_no {
                return Err(Box::new(super::ports::SaidNo("no".into())));
            }
            return Ok(crate::domain::library::Page { returned: 0, total: all.len(), entries: Vec::new() });
        }
        let n = count.min(*self.page_limit.lock().unwrap());
        let entries: Vec<_> = all.iter().skip(start).take(n).cloned().collect();
        let total = if self.list_without_total.load(Ordering::SeqCst) { entries.len() } else { all.len() };
        Ok(crate::domain::library::Page { returned: entries.len(), total, entries })
    }
    fn delete_playlist(&self, id: &str) -> R<()> {
        self.destroyed.lock().unwrap().push(id.into());
        if self.refuse_delete.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo("no".into())));
        }
        if !self.keep_on_delete.load(Ordering::SeqCst) {
            if let Some(list) = self.library.lock().unwrap().get_mut(super::favourites::PLAYLISTS) {
                list.retain(|e| e.id != id);
            }
        }
        if let Some((n, count_too)) = *self.short_list_after_delete.lock().unwrap() {
            if count_too {
                if let Some(list) = self.library.lock().unwrap().get_mut(super::favourites::PLAYLISTS) {
                    list.truncate(n);
                }
            } else {
                *self.cut_list.lock().unwrap() = Some((super::favourites::PLAYLISTS.into(), n, false));
                *self.page_limit.lock().unwrap() = n.max(1);
            }
        }
        if self.unreadable_after_delete.load(Ordering::SeqCst) {
            self.refuse_list(super::favourites::PLAYLISTS);
        }
        if self.lose_delete_answer.load(Ordering::SeqCst) {
            return Err("timed out".into());
        }
        Ok(())
    }
    fn play_media(&self, item: &Media) -> R<()> {
        if self.refuse_queue.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo("no".into())));
        }
        self.set_media(item)?;
        self.play()
    }
    fn read(&self) -> R<State> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.check_upnp()?;
        if self.fail_next_reads.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
            return Err("GetBass failed (HTTP 500)".into());
        }
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("GetBass failed (HTTP 500)".into());
        }
        let mut st = self.state();
        // a layout that can't be read says nothing about the group, like the real speaker
        if self.fail_group_check.load(Ordering::SeqCst) {
            st.grouped_with = Vec::new();
            st.layout_unread = true;
        }
        for &s in self.unread.lock().unwrap().iter() {
            match s {
                Setting::Trueplay => st.trueplay = Trueplay::NotTuned,
                Setting::Light => st.light = None,
                Setting::Lock => st.lock = None,
                _ => {}
            }
            st.unread.push(s);
        }
        Ok(st)
    }
    fn write(&self, setting: Setting, value: Value) -> R<()> {
        if let Some(r) = self.landing_then_error("write", || self.write(setting, value)) {
            return r;
        }
        if let Some(f) = self.on_write.lock().unwrap().as_ref() {
            f();
        }
        let _running = (setting == Setting::Volume).then(|| self.running());
        self.check_upnp()?;
        if self.fail_all_writes.load(Ordering::SeqCst) || self.fail_writes_of.lock().unwrap().contains(&setting) {
            return Err(format!("Set{} failed (HTTP 500)", setting.key()).into());
        }
        let mut st = self.state.lock().unwrap();
        match (setting, value) {
            // a fixed volume takes the command and stays where it is
            (Setting::Volume, Value::Level(_)) if st.caps.fixed_volume => {}
            (Setting::Volume, Value::Level(v)) => {
                self.order.lock().unwrap().push("volume");
                st.volume = self.volume_ceiling.lock().unwrap().map_or(v, |max| v.min(max))
            }
            (Setting::Bass, Value::Level(v)) => st.bass = v,
            (Setting::Treble, Value::Level(v)) => st.treble = v,
            (Setting::Sub, Value::Level(v)) => st.sub = v,
            (Setting::Surround, Value::Level(v)) => st.surround = v,
            (Setting::Height, Value::Level(v)) => st.height = v,
            // like the speaker, a fake without the hardware has nothing to write these to
            (Setting::SurroundsOn, Value::On(b)) if st.surrounds_on.is_some() => st.surrounds_on = Some(b),
            (Setting::MusicMode, Value::MusicMode(m)) if st.music_mode.is_some() => st.music_mode = Some(m),
            (Setting::MusicSurround, Value::Level(v)) if st.music_surround.is_some() => st.music_surround = Some(v),
            (Setting::AudioDelay, Value::Level(v)) if st.audio_delay.is_some() => st.audio_delay = Some(v),
            (Setting::Crossover, Value::Level(v)) if st.crossover.is_some() => st.crossover = Some(v),
            (Setting::LeftRearDistance, Value::Distance(d)) if st.left_rear.is_some() => st.left_rear = Some(d),
            (Setting::RightRearDistance, Value::Distance(d)) if st.right_rear.is_some() => st.right_rear = Some(d),
            (Setting::Loudness, Value::On(b)) => st.loudness = b,
            (Setting::Night, Value::On(b)) => st.night = b,
            (Setting::Light, Value::On(b)) => st.light = Some(b),
            (Setting::Lock, Value::On(b)) => st.lock = Some(b),
            (Setting::Speech, Value::Speech(crate::domain::Speech::OffAt(_))) if self.fail_level_write.load(Ordering::SeqCst) => {
                st.speech = st.speech.after_write(crate::domain::Speech::Off);
                return Err("SetEQ DialogLevel failed (HTTP 500)".into());
            }
            (Setting::Speech, Value::Speech(s)) => st.speech = st.speech.after_write(s),
            (Setting::Trueplay, Value::On(_)) if st.trueplay == Trueplay::NotTuned => {
                return Err("SetRoomCalibrationStatus failed (HTTP 500, UPnP 800)".into())
            }
            (Setting::Trueplay, Value::On(b)) => st.trueplay = if b { Trueplay::On } else { Trueplay::Off },
            (Setting::TvVolume, Value::TvVolume(_)) => {}
            (s, v) => return Err(format!("fake speaker: {s:?} can't take {v:?}").into()),
        }
        self.writes.lock().unwrap().push((setting, value));
        let panics = self.panic_after_write.lock().unwrap().take_if(|s| *s == setting).is_some();
        if panics {
            drop(st);
            panic!("the fake speaker was told to panic after writing");
        }
        if self.fail_after_write.lock().unwrap().take_if(|s| *s == setting).is_some() {
            return Err(format!("Set{} failed after it was done (HTTP 500)", setting.key()).into());
        }
        Ok(())
    }
    fn input_format(&self) -> R<AudioFormat> {
        if self.fail_format_when_stopped.load(Ordering::SeqCst) && self.state().transport == "STOPPED" {
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        Ok(self.state().format)
    }
    fn media(&self) -> R<Media> {
        let out_of_answers = self.media_answers_left.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| if n == usize::MAX { Some(n) } else { n.checked_sub(1) }).is_err();
        if self.fail_media.load(Ordering::SeqCst) || out_of_answers {
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        if self.lag_left.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
            return Ok(self.lag_media.lock().unwrap().clone());
        }
        Ok(self.media.lock().unwrap().clone())
    }
    fn set_media(&self, media: &Media) -> R<()> {
        let nth = self.set_media_calls.fetch_add(1, Ordering::SeqCst) + 1;
        let from = self.fail_set_media_from.load(Ordering::SeqCst);
        if from != 0 && nth >= from {
            return Err(Box::new(super::ports::SaidNo("The speaker said no to that source right now.".into())));
        }
        if self.ignore_set_media.load(Ordering::SeqCst) {
            return Ok(());
        }
        // a session another app started is a link the speaker can't load again (see `plays_session`)
        if crate::domain::Session::of(&media.uri).is_some() {
            return Err(Box::new(super::ports::SaidNo("The speaker said no to that source right now.".into())));
        }
        *self.media.lock().unwrap() = media.clone();
        self.edit(|s| s.transport = "STOPPED".into());
        {
            let mut m = self.modes.lock().unwrap();
            if m.reset_by_media {
                m.now = FakeModes::default().now;
            }
        }
        Ok(())
    }
    fn play_url(&self, url: &str, title: &str) -> R<()> {
        let uri = if self.rewrite_urls.load(Ordering::SeqCst) { url.replacen("http://", "x-rincon-mp3radio://", 1) } else { url.to_string() };
        *self.lag_media.lock().unwrap() = self.media.lock().unwrap().clone();
        self.lag_left.store(self.lag_reads.load(Ordering::SeqCst), Ordering::SeqCst);
        *self.media.lock().unwrap() = Media { uri, meta: title.into() };
        self.play()
    }
    fn play_web(&self, uri: &str, title: &str, live: bool) -> R<()> {
        self.actions.lock().unwrap().push(format!("web {}", if live { "stream" } else { "file" }));
        self.play_url(uri, title)
    }
    fn play(&self) -> R<()> {
        self.called("play");
        self.buttons_work()?;
        if self.panic_plays.load(Ordering::SeqCst) || self.panic_play_once.swap(false, Ordering::SeqCst) {
            panic!("the speaker's play call blew up");
        }
        if self.fail_plays.load(Ordering::SeqCst) > 0 {
            self.fail_plays.fetch_sub(1, Ordering::SeqCst);
            return Err(Box::new(super::ports::SaidNo("The speaker said no to that button right now. Check the Sonos app, then try again.".into())));
        }
        if self.stays_stopped.load(Ordering::SeqCst) {
            self.actions.lock().unwrap().push("play".into());
            return Ok(());
        }
        self.edit(|s| s.transport = "PLAYING".into());
        self.now.lock().unwrap().state = Play::Playing;
        self.actions.lock().unwrap().push("play".into());
        if self.play_answers_no.load(Ordering::SeqCst) {
            return Err("Play failed (HTTP 500)".into());
        }
        Ok(())
    }
    fn stop(&self) -> R<()> {
        if self.ignore_stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        let silence = self.stop_silences_tv.load(Ordering::SeqCst);
        self.edit(|s| {
            s.transport = "STOPPED".into();
            if silence {
                s.format = AudioFormat(0);
            }
        });
        self.stepped("stop");
        Ok(())
    }
    fn transport(&self) -> R<String> {
        if self.fail_transport.load(Ordering::SeqCst) {
            return Err("GetTransportInfo failed (HTTP 500)".into());
        }
        Ok(self.state().transport)
    }
    fn now_playing(&self) -> R<NowPlaying> {
        self.called("now");
        if self.read_answers_no.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(
                "The speaker couldn't say what it's playing right now. Check the Sonos app, then try again.".into(),
            )));
        }
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("GetPositionInfo failed (HTTP 500)".into());
        }
        let mut now = self.now.lock().unwrap();
        if let Some(state) = self.scripted_play.lock().unwrap().pop_front() {
            now.state = state;
        }
        Ok(now.clone())
    }
    fn pause(&self) -> R<()> {
        self.called("pause");
        self.press("pause".into())?;
        self.now.lock().unwrap().state = Play::Paused;
        Ok(())
    }
    fn next(&self) -> R<()> {
        self.press("next".into())
    }
    fn previous(&self) -> R<()> {
        self.press("previous".into())
    }
    fn seek_track(&self, number: usize) -> R<()> {
        if number == 0 || number > self.queue.lock().unwrap().len() {
            return Err(Box::new(super::ports::SaidNo("no such track".into())));
        }
        self.queue_current.store(number, Ordering::SeqCst);
        self.queue_log.lock().unwrap().push(format!("seek track {number}"));
        Ok(())
    }
    fn seek(&self, to: Duration) -> R<()> {
        self.press(format!("seek {}", to.as_secs()))?;
        self.now.lock().unwrap().position = Some(to);
        Ok(())
    }

    fn play_modes(&self) -> R<crate::domain::playmode::Modes> {
        self.modes_read_ok()?;
        Ok(self.modes_now())
    }
    fn set_play_mode(&self, mode: &crate::domain::playmode::Mode) -> R<()> {
        let mut m = self.modes_write_ok(format!("mode {}", mode.for_speaker()))?;
        m.now.mode = m.keeps.take().unwrap_or_else(|| mode.clone());
        Ok(())
    }
    fn set_crossfade(&self, on: bool) -> R<()> {
        let mut m = self.modes_write_ok(format!("crossfade {on}"))?;
        m.now.crossfade = on;
        Ok(())
    }

    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> {
        if self.refuse_sleep.load(Ordering::SeqCst) {
            return Err(Box::new(super::sleep::SleepRefused));
        }
        self.press(match after {
            Some(d) => format!("sleep {}", d.as_secs()),
            None => "sleep off".into(),
        })?;
        *self.sleep.lock().unwrap() = after;
        Ok(())
    }
    fn sleep_timer(&self) -> R<Option<Duration>> {
        if self.refuse_sleep.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(super::sleep::cant_say())));
        }
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("GetRemainingSleepTimerDuration failed (HTTP 500)".into());
        }
        Ok(*self.sleep.lock().unwrap())
    }

    fn grouped_with(&self) -> R<Vec<String>> {
        if self.fail_group_check.load(Ordering::SeqCst) {
            return Err("GetZoneGroupState failed (HTTP 500)".into());
        }
        Ok(self.state().grouped_with)
    }
    fn coordinator_of(&self, uuid: &str) -> R<String> {
        if self.fail_group_check.load(Ordering::SeqCst) {
            return Err("GetZoneGroupState failed (HTTP 500)".into());
        }
        if self.fail_coordinator.load(Ordering::SeqCst) || self.layout_gone.load(Ordering::SeqCst) {
            return Err("that speaker is not in the room layout".into());
        }
        if let Some(a) = self.scripted.lock().unwrap().pop_front() {
            return Ok(a);
        }
        if let Some((old, left)) = self.stale.lock().unwrap().as_mut().filter(|(_, left)| *left > 0) {
            *left -= 1;
            return Ok(old.get(uuid).cloned().unwrap_or_else(|| uuid.to_string()));
        }
        Ok(self.coordinators.lock().unwrap().get(uuid).cloned().unwrap_or_else(|| uuid.to_string()))
    }
    fn identity(&self) -> super::ports::Identity {
        use super::ports::Identity;
        if self.silent.load(Ordering::SeqCst) {
            return Identity::Silent;
        }
        match self.identities.lock().unwrap().get(&self.player.address) {
            Some(uuid) if *uuid != self.player.uuid => Identity::Other,
            _ => Identity::Same,
        }
    }
    fn identify(&self, address: &str) -> R<String> {
        self.identities.lock().unwrap().get(address).cloned().ok_or_else(|| format!("nothing answered at {address}").into())
    }
    fn channels(&self) -> R<crate::domain::channels::Channels> {
        if self.fail_group_check.load(Ordering::SeqCst) {
            return Err("GetZoneGroupState failed (HTTP 500)".into());
        }
        Ok(self.channels.lock().unwrap().clone())
    }
    fn layout_rooms(&self) -> R<Vec<Player>> {
        self.layout.lock().unwrap().clone().ok_or_else(|| "GetZoneGroupState failed (HTTP 500)".into())
    }
    fn join(&self, coordinator_uuid: &str) -> R<()> {
        if self.fail_group_change.load(Ordering::SeqCst) || self.fail_join.load(Ordering::SeqCst) {
            return Err("SetAVTransportURI failed (HTTP 500)".into());
        }
        self.changes.lock().unwrap().push(format!("join {coordinator_uuid}"));
        self.note_join();
        self.coordinators.lock().unwrap().insert(self.player.uuid.clone(), coordinator_uuid.into());
        let names = self.after_join.lock().unwrap().clone();
        self.edit(|s| s.grouped_with = names);
        Ok(())
    }
    fn leave(&self) -> R<()> {
        if self.fail_group_change.load(Ordering::SeqCst) {
            return Err("BecomeCoordinatorOfStandaloneGroup failed (HTTP 500)".into());
        }
        self.changes.lock().unwrap().push("leave".into());
        if !self.stay_grouped.load(Ordering::SeqCst) {
            self.edit(|s| s.grouped_with = Vec::new());
            // like a real group: when the leader leaves, the first follower leads the rest
            let mut lead = self.coordinators.lock().unwrap();
            let me = self.player.uuid.clone();
            let followers: Vec<String> = lead.iter().filter(|(m, c)| **c == me && **m != me).map(|(m, _)| m.clone()).collect();
            lead.remove(&me);
            if let Some((new, rest)) = followers.split_first() {
                lead.remove(new);
                for m in rest {
                    lead.insert(m.clone(), new.clone());
                }
            }
        }
        self.stepped("leave");
        Ok(())
    }
    fn hand_over(&self, lead: &Player, new_lead_uuid: &str) -> R<()> {
        self.reached.lock().unwrap().push(format!("hand_over {}", lead.address));
        assert!(!self.panic_hand_over.load(Ordering::SeqCst), "the fake speaker was told to panic");
        if self.fail_group_change.load(Ordering::SeqCst) || self.fail_hand_over.load(Ordering::SeqCst) {
            return Err("DelegateGroupCoordinationTo failed (HTTP 500)".into());
        }
        self.changes.lock().unwrap().push(format!("{} hands over to {new_lead_uuid}", lead.uuid));
        if self.ignore_hand_over.load(Ordering::SeqCst) {
            return Ok(());
        }
        {
            // the new leader leads what the old one led, and the old one is on its own
            let mut c = self.coordinators.lock().unwrap();
            let lag = self.layout_lag.load(Ordering::SeqCst);
            if lag > 0 {
                *self.stale.lock().unwrap() = Some((c.clone(), lag));
            }
            self.layout_gone.store(self.layout_gone_after_hand_over.load(Ordering::SeqCst), Ordering::SeqCst);
            for who in c.values_mut().filter(|who| **who == lead.uuid) {
                *who = new_lead_uuid.to_string();
            }
            c.remove(new_lead_uuid);
            c.remove(&lead.uuid);
        }
        if lead.uuid == self.player.uuid {
            self.edit(|s| s.grouped_with = Vec::new());
        } else if self.player.uuid == new_lead_uuid {
            let layout = self.layout.lock().unwrap().clone().unwrap_or_default();
            let mates = self.members_of(new_lead_uuid);
            let names: Vec<String> = layout.iter().filter(|p| p.uuid != self.player.uuid && mates.contains(&p.uuid)).map(|p| p.room.clone()).collect();
            self.edit(|s| s.grouped_with = names);
        }
        {
            let mut m = self.modes.lock().unwrap();
            if m.reset_by_hand_over {
                m.now = FakeModes::default().now;
            }
        }
        if self.error_after_hand_over.swap(false, Ordering::SeqCst) {
            return Err("DelegateGroupCoordinationTo failed (HTTP 500)".into());
        }
        self.stepped("hand_over");
        Ok(())
    }
    fn room_volume(&self, room: &Player) -> R<i64> {
        self.check_upnp()?;
        if self.fail_volume_reads.load(Ordering::SeqCst) || self.fail_next_volume_reads.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
            return Err("GetVolume failed (HTTP 500)".into());
        }
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("GetVolume failed (HTTP 500)".into());
        }
        let seen = self.volume_of(&room.uuid);
        if let Some(to) = self.after_read.lock().unwrap().take() {
            self.put_volume(&room.uuid, to);
        }
        Ok(seen)
    }
    fn room_has_fixed_volume(&self, room: &Player) -> Option<bool> {
        self.check_upnp().ok()?;
        Some(if room.uuid == self.player.uuid { self.state.lock().unwrap().caps.fixed_volume } else { self.fixed_rooms.lock().unwrap().contains(&room.uuid) })
    }
    fn set_room_volume(&self, room: &Player, volume: i64) -> R<()> {
        if let Some(r) = self.landing_then_error("volume", || self.set_room_volume(room, volume)) {
            return r;
        }
        self.reached.lock().unwrap().push(format!("set_room_volume {}", room.address));
        let _running = self.running();
        self.check_upnp()?;
        if self.fail_all_writes.load(Ordering::SeqCst) || self.fail_room_volume.lock().unwrap().contains(&room.uuid) {
            return Err("SetVolume failed (HTTP 500)".into());
        }
        if self.volume_stuck.load(Ordering::SeqCst) {
            return Ok(());
        }
        if room.uuid == self.player.uuid {
            self.writes.lock().unwrap().push((Setting::Volume, Value::Level(volume)));
        }
        // a fixed volume takes the command and stays where it is
        if self.room_has_fixed_volume(room) != Some(true) {
            self.put_volume(&room.uuid, volume);
        }
        let broken = { let mut b = self.break_volume.lock().unwrap(); if b.as_ref().is_some_and(|(u, _)| *u == room.uuid) { b.take() } else { None } };
        if let Some((_, panic)) = broken {
            assert!(!panic, "the fake speaker was told to panic");
            if self.reads_fail_after_break.load(Ordering::SeqCst) {
                self.fail_reads.store(true, Ordering::SeqCst);
            }
            return Err("SetVolume failed after it applied (HTTP 500)".into());
        }
        Ok(())
    }
    fn group_volume(&self, lead: &Player) -> R<i64> {
        self.lead_only(lead)?;
        let all = self.members_of(&lead.uuid);
        Ok(all.iter().map(|u| self.volume_of(u)).sum::<i64>() / all.len().max(1) as i64)
    }
    fn snapshot_group_volume(&self, lead: &Player) -> R<()> {
        self.reached.lock().unwrap().push(format!("snapshot_group_volume {}", lead.address));
        self.lead_only(lead)?;
        self.group_log.lock().unwrap().push(format!("snapshot {}", lead.uuid));
        let seen = self.members_of(&lead.uuid).into_iter().map(|u| (u.clone(), self.volume_of(&u))).collect();
        *self.snapshot.lock().unwrap() = Some(seen);
        Ok(())
    }
    // like the speaker: every room moves by the same factor, from the volumes at the last snapshot
    fn step_room_volume(&self, room: &Player, delta: i64) -> R<i64> {
        self.reached.lock().unwrap().push(format!("step_room_volume {}", room.address));
        let _running = self.running();
        self.check_upnp()?;
        if self.fail_all_writes.load(Ordering::SeqCst) || self.fail_room_volume.lock().unwrap().contains(&room.uuid) {
            return Err("SetRelativeVolume failed (HTTP 500)".into());
        }
        self.step_log.lock().unwrap().push(format!("room {} {delta:+}", room.uuid));
        self.put_volume(&room.uuid, (self.volume_of(&room.uuid) + delta).clamp(0, 100));
        if room.uuid == self.player.uuid {
            self.writes.lock().unwrap().push((Setting::Volume, Value::Level(self.volume_of(&room.uuid))));
        }
        Ok(self.volume_of(&room.uuid))
    }
    // like the speaker: the whole group moves by `delta` from the snapshot, every room by the same factor
    fn step_group_volume(&self, lead: &Player, delta: i64) -> R<i64> {
        self.reached.lock().unwrap().push(format!("step_group_volume {}", lead.address));
        let _running = self.running();
        self.lead_only(lead)?;
        self.group_log.lock().unwrap().push(format!("step {} {delta:+}", lead.uuid));
        self.step_log.lock().unwrap().push(format!("group {} {delta:+}", lead.uuid));
        let snap = self.snapshot.lock().unwrap().clone().ok_or("SetRelativeGroupVolume without a snapshot")?;
        let was = snap.values().sum::<i64>() as f64 / snap.len().max(1) as f64;
        let want = (was.round() as i64 + delta).clamp(0, 100);
        for (uuid, old) in snap {
            let now = if was == 0.0 { want } else { ((old as f64) * (want as f64) / was).round() as i64 };
            self.put_volume(&uuid, now.clamp(0, 100));
        }
        Ok(want)
    }
    fn set_group_volume(&self, lead: &Player, volume: i64) -> R<()> {
        self.reached.lock().unwrap().push(format!("set_group_volume {}", lead.address));
        let _running = self.running();
        self.lead_only(lead)?;
        self.group_log.lock().unwrap().push(format!("set {} {volume}", lead.uuid));
        let snap = self.snapshot.lock().unwrap().clone().ok_or("SetGroupVolume without a snapshot")?;
        let was = snap.values().sum::<i64>() as f64 / snap.len().max(1) as f64;
        for (uuid, old) in snap {
            let now = if was == 0.0 { volume } else { ((old as f64) * (volume as f64) / was).round() as i64 };
            self.put_volume(&uuid, now.clamp(0, 100));
        }
        Ok(())
    }
    fn set_room_mute(&self, room: &Player, muted: bool) -> R<()> {
        self.reached.lock().unwrap().push(format!("set_room_mute {} {muted}", room.address));
        let _running = self.running();
        self.check_upnp()?;
        if self.fail_all_writes.load(Ordering::SeqCst) || self.fail_mute_writes.load(Ordering::SeqCst) {
            return Err("SetMute failed (HTTP 500)".into());
        }
        self.put_mute(&room.uuid, muted);
        Ok(())
    }
    fn set_group_mute(&self, lead: &Player, muted: bool) -> R<()> {
        self.reached.lock().unwrap().push(format!("set_group_mute {} {muted}", lead.address));
        let _running = self.running();
        self.lead_only(lead)?;
        if self.fail_all_writes.load(Ordering::SeqCst) || self.fail_mute_writes.load(Ordering::SeqCst) {
            return Err("SetGroupMute failed (HTTP 500)".into());
        }
        for uuid in self.members_of(&lead.uuid) {
            self.put_mute(&uuid, muted);
        }
        Ok(())
    }
    fn join_room(&self, room: &Player, coordinator_uuid: &str) -> R<()> {
        if let Some(r) = self.landing_then_error("join", || self.join_room(room, coordinator_uuid)) {
            return r;
        }
        self.reached.lock().unwrap().push(format!("join_room {}", room.address));
        if self.refused_rooms.lock().unwrap().contains(&room.uuid) {
            return Err("SetAVTransportURI failed (HTTP 500)".into());
        }
        if self.fail_group_change.load(Ordering::SeqCst) || self.fail_join.load(Ordering::SeqCst) {
            return Err("SetAVTransportURI failed (HTTP 500)".into());
        }
        self.changes.lock().unwrap().push(format!("{} joins {coordinator_uuid}", room.uuid));
        let v = self.volume_of(&room.uuid);
        self.volume_at_join.lock().unwrap().push((room.uuid.clone(), v));
        self.note_join();
        self.coordinators.lock().unwrap().insert(room.uuid.clone(), coordinator_uuid.into());
        if coordinator_uuid == self.player.uuid {
            self.edit(|s| {
                if !s.grouped_with.contains(&room.room) {
                    s.grouped_with.push(room.room.clone())
                }
            });
        } else {
            // it followed this room and follows another now
            self.edit(|s| s.grouped_with.retain(|n| *n != room.room));
        }
        self.stepped("join");
        Ok(())
    }
    fn leave_room(&self, room: &Player) -> R<()> {
        if let Some(r) = self.landing_then_error("leave", || self.leave_room(room)) {
            return r;
        }
        self.reached.lock().unwrap().push(format!("leave_room {}", room.address));
        if self.refused_rooms.lock().unwrap().contains(&room.uuid) {
            return Err("BecomeCoordinatorOfStandaloneGroup failed (HTTP 500)".into());
        }
        if self.fail_group_change.load(Ordering::SeqCst) || self.fail_leave_room.load(Ordering::SeqCst) {
            return Err("BecomeCoordinatorOfStandaloneGroup failed (HTTP 500)".into());
        }
        self.changes.lock().unwrap().push(format!("{} leaves", room.uuid));
        self.coordinators.lock().unwrap().remove(&room.uuid);
        self.edit(|s| s.grouped_with.retain(|n| *n != room.room));
        self.stepped("leave");
        Ok(())
    }
}

impl QueueSpeaker for FakeSpeaker {
    fn queue_size(&self) -> R<usize> {
        if self.fail_queue_size.load(Ordering::SeqCst) {
            return Err("Browse failed (HTTP 500)".into());
        }
        Ok(self.queue.lock().unwrap().len())
    }
    fn clear_queue(&self) -> R<()> {
        self.queue.lock().unwrap().clear();
        self.queue_moved_on();
        self.queue_log.lock().unwrap().push("clear".into());
        Ok(())
    }
    fn add_to_queue(&self, items: &[QueueEntry]) -> R<()> {
        if self.fail_add.load(Ordering::SeqCst) {
            return Err("AddMultipleURIsToQueue failed (HTTP 500)".into());
        }
        self.queue.lock().unwrap().extend_from_slice(items);
        self.queue_moved_on();
        self.queue_log.lock().unwrap().push(format!("add {}", items.len()));
        Ok(())
    }
    fn add_media_to_queue(&self, items: &[Media]) -> R<()> {
        if self.fail_add.load(Ordering::SeqCst) {
            return Err("AddMultipleURIsToQueue failed (HTTP 500)".into());
        }
        let mut q = self.queue.lock().unwrap();
        q.extend(items.iter().map(|m| QueueEntry { uri: m.uri.clone(), info: TrackInfo::default() }));
        drop(q);
        self.queue_moved_on();
        self.items.lock().unwrap().extend_from_slice(items);
        self.queue_log.lock().unwrap().push(format!("add media {}", items.len()));
        Ok(())
    }
    fn add_item_to_queue(&self, item: &Media) -> R<()> {
        if self.refuse_queue.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo("no".into())));
        }
        self.queue.lock().unwrap().push(QueueEntry { uri: item.uri.clone(), info: TrackInfo::default() });
        self.queue_moved_on();
        self.items.lock().unwrap().push(item.clone());
        self.queue_log.lock().unwrap().push(format!("add item {}", item.uri));
        Ok(())
    }
    fn insert_item_in_queue(&self, item: &Media, at: usize) -> R<()> {
        if self.refuse_queue.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo("no".into())));
        }
        if self.fail_add.load(Ordering::SeqCst) {
            return Err("AddURIToQueue failed (HTTP 500)".into());
        }
        let mut q = self.queue.lock().unwrap();
        let place = if at == 0 || at > q.len() { q.len() } else { at - 1 };
        for i in 0..self.container_tracks.load(Ordering::SeqCst) {
            q.insert(place + i, QueueEntry { uri: item.uri.clone(), info: TrackInfo::default() });
        }
        drop(q);
        self.queue_moved_on();
        self.items.lock().unwrap().push(item.clone());
        self.queue_log.lock().unwrap().push(format!("insert {} at {at}", item.uri));
        if self.blind_after_insert.load(Ordering::SeqCst) {
            self.fail_queue_size.store(true, Ordering::SeqCst);
        }
        if self.lose_answer.load(Ordering::SeqCst) {
            return Err("the answer never came (timed out)".into());
        }
        Ok(())
    }
    fn play_queue(&self) -> R<()> {
        self.set_media(&Media { uri: self.player.queue_uri(), meta: String::new() })?;
        self.queue_current.store(1, Ordering::SeqCst);
        self.queue_log.lock().unwrap().push("play queue".into());
        self.play()
    }
    fn read_queue(&self, start: usize, count: usize) -> R<QueuePage> {
        if self.fail_queue_size.load(Ordering::SeqCst) {
            return Err("Browse failed (HTTP 500)".into());
        }
        let q = self.queue.lock().unwrap();
        let n = count.min(*self.page_limit.lock().unwrap());
        self.browses.lock().unwrap().push(("Q:0".into(), start, count));
        Ok(QueuePage { tracks: q.iter().skip(start.saturating_sub(1)).take(n).map(|e| e.info.clone()).collect(), total: q.len(), update_id: self.queue_update_id() })
    }
    fn current_track(&self) -> R<Option<usize>> {
        let on_queue = self.media()?.uri == self.player.queue_uri();
        Ok(Some(self.queue_current.load(Ordering::SeqCst)).filter(|n| on_queue && *n > 0))
    }
    fn remove_tracks(&self, first: usize, count: usize, update_id: u64) -> R<()> {
        self.edit_allowed(update_id)?;
        let mut q = self.queue.lock().unwrap();
        if first == 0 || first - 1 + count > q.len() {
            return Err(Box::new(super::ports::SaidNo("no such track".into())));
        }
        q.drain(first - 1..first - 1 + count);
        drop(q);
        self.queue_moved_on();
        self.queue_log.lock().unwrap().push(if count == 1 { format!("remove {first}") } else { format!("remove {first}-{}", first + count - 1) });
        Ok(())
    }
    fn move_tracks(&self, first: usize, count: usize, before: usize, update_id: u64) -> R<()> {
        self.edit_allowed(update_id)?;
        let mut q = self.queue.lock().unwrap();
        if first == 0 || first - 1 + count > q.len() || before == 0 || before > q.len() + 1 || (first < before && before < first + count) {
            return Err(Box::new(super::ports::SaidNo("no such place".into())));
        }
        let block: Vec<QueueEntry> = q.drain(first - 1..first - 1 + count).collect();
        // `before` was counted before the block left
        let at = if before > first { before - count } else { before } - 1;
        for (i, e) in block.into_iter().enumerate() {
            q.insert(at + i, e);
        }
        drop(q);
        self.queue_moved_on();
        self.queue_log.lock().unwrap().push(format!("move {first}+{count} before {before}"));
        Ok(())
    }
    fn queue_to_track(&self, number: usize) -> R<()> {
        if self.fail_to_track.load(Ordering::SeqCst) || number == 0 || number > self.queue.lock().unwrap().len() {
            return Err(Box::new(super::ports::SaidNo("no such track".into())));
        }
        if self.media()?.uri != self.player.queue_uri() {
            self.set_media(&Media { uri: self.player.queue_uri(), meta: String::new() })?;
        }
        self.queue_current.store(number, Ordering::SeqCst);
        Ok(())
    }
    fn play_track(&self, number: usize) -> R<()> {
        self.queue_to_track(number)?;
        self.queue_log.lock().unwrap().push(format!("play track {number}"));
        self.play()
    }
    fn save_queue(&self, name: &str) -> R<()> {
        self.queue_log.lock().unwrap().push(format!("save {name}"));
        Ok(())
    }
}

/// The fake speaker's alarms with something that happens in the middle of a use case: another sonostune changes a list
/// while this one waits for the speaker. The step runs once, right after the speaker has answered.
pub struct Racing<'a> {
    inner: &'a FakeSpeaker,
    after_alarms: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
    after_create: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl<'a> Racing<'a> {
    /// The step runs after the alarms were asked for.
    pub fn after_alarms(inner: &'a FakeSpeaker, step: impl FnOnce() + Send + 'a) -> Racing<'a> {
        Racing { inner, after_alarms: Mutex::new(Some(Box::new(step))), after_create: Mutex::new(None) }
    }

    /// The step runs after an alarm was made.
    pub fn after_create(inner: &'a FakeSpeaker, step: impl FnOnce() + Send + 'a) -> Racing<'a> {
        Racing { inner, after_alarms: Mutex::new(None), after_create: Mutex::new(Some(Box::new(step))) }
    }
}

impl AlarmClock for Racing<'_> {
    fn alarms(&self) -> R<crate::domain::alarm::AlarmList> {
        let list = self.inner.alarms();
        if let Some(step) = self.after_alarms.lock().unwrap().take() {
            step();
        }
        list
    }
    fn rooms(&self) -> R<Vec<Player>> {
        self.inner.rooms()
    }
    fn create(&self, alarm: &crate::domain::alarm::Alarm) -> R<String> {
        let id = self.inner.create(alarm);
        if let Some(step) = self.after_create.lock().unwrap().take() {
            step();
        }
        id
    }
    fn update(&self, alarm: &crate::domain::alarm::Alarm) -> R<()> {
        self.inner.update(alarm)
    }
    fn destroy(&self, id: &str) -> R<()> {
        self.inner.destroy(id)
    }
    fn time_now(&self) -> R<Option<crate::domain::alarm::SpeakerTime>> {
        self.inner.time_now()
    }
    fn running_alarm(&self) -> R<Option<String>> {
        self.inner.running_alarm()
    }
    fn snooze(&self, minutes: u16) -> R<()> {
        self.inner.snooze(minutes)
    }
}

impl AlarmClock for FakeSpeaker {
    fn alarms(&self) -> R<crate::domain::alarm::AlarmList> {
        self.alarms_reachable()?;
        if self.refuse_alarms.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(super::alarms::cant_list())));
        }
        Ok(crate::domain::alarm::AlarmList { alarms: self.stored_alarms(), unreadable: *self.alarm_unreadable.lock().unwrap() })
    }
    fn rooms(&self) -> R<Vec<Player>> {
        if self.fail_alarm_rooms.load(Ordering::SeqCst) {
            return Err("GetZoneGroupState failed (HTTP 500)".into());
        }
        Ok(self.alarm_rooms.lock().unwrap().clone())
    }
    fn create(&self, alarm: &crate::domain::alarm::Alarm) -> R<String> {
        self.alarm_change_allowed()?;
        let mut next = self.next_alarm.lock().unwrap();
        let id = next.to_string();
        *next += 1;
        self.alarm_calls.lock().unwrap().push("create".into());
        self.alarms.lock().unwrap().push(crate::domain::alarm::Alarm { id: id.clone(), ..alarm.clone() });
        if self.hide_new_alarm_number.load(Ordering::SeqCst) {
            return Ok(String::new());
        }
        Ok(id)
    }
    fn update(&self, alarm: &crate::domain::alarm::Alarm) -> R<()> {
        self.alarm_change_allowed()?;
        let mut all = self.alarms.lock().unwrap();
        let slot = all.iter_mut().find(|a| a.id == alarm.id).ok_or("UpdateAlarm failed (HTTP 500, UPnP 804)")?;
        *slot = alarm.clone();
        self.alarm_calls.lock().unwrap().push(format!("update {}", alarm.id));
        if self.lose_update_answer.load(Ordering::SeqCst) {
            return Err(super::ports::Unreachable::boxed("192.0.2.49", "timed out"));
        }
        Ok(())
    }
    fn time_now(&self) -> R<Option<crate::domain::alarm::SpeakerTime>> {
        self.alarms_reachable()?;
        Ok(*self.clock.lock().unwrap())
    }
    fn running_alarm(&self) -> R<Option<String>> {
        self.alarms_reachable()?;
        Ok(self.ringing_alarm.lock().unwrap().clone())
    }
    fn snooze(&self, minutes: u16) -> R<()> {
        self.alarms_reachable()?;
        if self.refuse_snooze.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(crate::i18n::msg!("alarm-snooze-cant"))));
        }
        self.snoozes.lock().unwrap().push(minutes);
        Ok(())
    }
    fn destroy(&self, id: &str) -> R<()> {
        self.alarm_change_allowed()?;
        if self.refuse_alarm_destroy.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::SaidNo(super::alarms::cant_change())));
        }
        let mut all = self.alarms.lock().unwrap();
        let before = all.len();
        all.retain(|a| a.id != id);
        if all.len() == before {
            return Err("DestroyAlarm failed (HTTP 500, UPnP 804)".into());
        }
        self.alarm_calls.lock().unwrap().push(format!("destroy {id}"));
        Ok(())
    }
}

/// A speaker whose tuning can be read. Nothing it does changes anything.
pub struct FakeTuning {
    pub player: Player,
    pub about: Result<About, String>,
    pub status: Result<Vec<crate::domain::tuning::Field>, String>,
}

/// A value as the speaker would report it, with nothing to escape.
pub fn field(name: &str, value: &str) -> crate::domain::tuning::Field {
    crate::domain::tuning::Field { name: name.into(), value: value.into(), raw: value.into() }
}

impl FakeTuning {
    pub fn new() -> Self {
        FakeTuning {
            player: Player { address: "192.0.2.49".into(), uuid: "RINCON_FAKE01400".into(), room: "Living Room".into() },
            about: Ok(About { model: "Made Up Bar".into(), software: "99.9-12345".into() }),
            status: Ok(vec![field("RoomCalibrationEnabled", "1"), field("RoomCalibrationAvailable", "1")]),
        }
    }
}

impl RoomTuning for FakeTuning {
    fn player(&self) -> &Player {
        &self.player
    }
    fn about(&self) -> R<About> {
        self.about.clone().map_err(Into::into)
    }
    fn calibration_status(&self) -> R<Vec<crate::domain::tuning::Field>> {
        self.status.clone().map_err(Into::into)
    }
}

/// The name a profile is kept under: the four built-in ones in small letters, so capitals never make two.
fn profile_key(name: &str) -> String {
    crate::domain::profile::built_in_key(name).map_or_else(|| name.to_string(), str::to_string)
}

impl MemStore {
    /// Make the own version of a built-in profile damaged, as a file nobody can read would be (tests).
    pub fn damage_own_profile(&self, name: &str) {
        self.damaged_own.lock().unwrap().push(profile_key(name));
    }
}

#[derive(Default)]
pub struct MemStore {
    tunings: Mutex<Vec<crate::domain::tuning::Tuning>>,
    /// The text of each watch file, in the order they were begun.
    watches: Mutex<Vec<Arc<Mutex<String>>>>,
    /// How many appends a watch file takes before every next one fails (None: never fails).
    watch_fails_after: Mutex<Option<usize>>,
    /// While set, every append to a watch file fails (a disk that is full, until someone makes room).
    watch_broken: Arc<std::sync::atomic::AtomicBool>,
    undo: Mutex<BTreeMap<String, Sound>>,
    /// The identity of each undo step (a step saved without one, like an old file's, has no entry).
    undo_ids: Mutex<BTreeMap<String, String>>,
    group_undo: Mutex<BTreeMap<String, super::ports::GroupStep>>,
    /// Reading an undo step fails while this is set.
    pub fail_undo_loads: AtomicBool,
    /// Saved profiles by name; the own version of a built-in one by its name in small letters.
    profiles: Mutex<BTreeMap<String, Sound>>,
    /// Built-in profiles whose own version is damaged (a file that can't be read).
    damaged_own: Mutex<Vec<String>>,
    /// Removing a saved profile fails while this is set.
    pub fail_profile_removes: AtomicBool,
    remembered: Mutex<Option<Player>>,
    house: Mutex<Vec<Player>>,
    auto: Mutex<AutoFile>,
    clock: Mutex<crate::domain::clock::ClockFile>,
    /// Reading or keeping what the clock rules did fails while this is set.
    pub fail_clock: AtomicBool,
    /// Only keeping it fails while this is set.
    pub fail_clock_saves: AtomicBool,
    pins: Mutex<Vec<String>>,
    history_on: AtomicBool,
    service_pause: Mutex<Option<u64>>,
    left: Mutex<Vec<crate::domain::left::Left>>,
    /// The list of what could not be put back can't be written.
    pub fail_left: AtomicBool,
    /// The list of what could not be put back is locked by another program: adding to it is turned away as busy.
    pub busy_left: AtomicBool,
    /// Taking entries away from the list fails while this is set.
    pub fail_clear_left: AtomicBool,
    /// Run once, right after the note under this key was read: another process getting in between a read and what follows.
    #[allow(clippy::type_complexity)]
    pub after_load: Mutex<Option<(String, Box<dyn FnOnce(&MemStore) + Send>)>>,
    recorded: crate::domain::left::Recorded,
    service_stop: Mutex<Option<u64>>,
    service_asks: Arc<Mutex<Vec<String>>>,
    service_serving: Arc<Mutex<Vec<String>>>,
    history: Mutex<Vec<crate::domain::history::Entry>>,
    /// Reading the history fails while this is set.
    pub fail_history_loads: AtomicBool,
    /// Adding to the history fails while this is set.
    pub fail_history_appends: AtomicBool,
    paused: Mutex<Vec<crate::domain::paused::Paused>>,
    /// Reading the paused rooms fails while this is set.
    pub fail_paused_loads: AtomicBool,
    /// Keeping the paused rooms fails while this is set (no settings folder).
    pub fail_paused_saves: AtomicBool,
    key_limit: Mutex<Option<i64>>,
    media_keys: AtomicBool,
    soft: Mutex<Vec<crate::domain::soft::Soft>>,
    /// Reading the soft alarms fails while this is set.
    pub fail_soft_loads: AtomicBool,
    /// Keeping the soft alarms fails while this is set (no settings folder).
    pub fail_soft_saves: AtomicBool,
    scenes: Mutex<Vec<crate::domain::scene::Scene>>,
    scene_undo: Mutex<Option<crate::domain::scene::Step>>,
    /// Reading the scenes fails while this is set.
    pub fail_scene_loads: AtomicBool,
    /// Keeping the scenes fails while this is set.
    pub fail_scene_saves: AtomicBool,
    /// Keeping the step that undoes a scene fails while this is set.
    pub fail_scene_undo_saves: AtomicBool,
    /// Keeping the step that undoes a scene fails from this save on (1 is the first save), and 0 never.
    pub fail_scene_undo_saves_from: std::sync::atomic::AtomicUsize,
    scene_undo_saves: std::sync::atomic::AtomicUsize,
    ceilings: Mutex<Vec<crate::domain::ceiling::Ceiling>>,
    /// Reading the ceilings fails while this is set.
    pub fail_ceiling_loads: AtomicBool,
    update_told: Mutex<BTreeMap<String, String>>,
    setup: Mutex<Option<crate::domain::setup::Saved>>,
    /// Keeping the setup fails while this is set (no settings folder).
    pub fail_setup_saves: AtomicBool,
    /// Keeping the software version the person was told about fails while this is set (no settings folder).
    pub fail_update_told_saves: AtomicBool,
    /// The notes as text, by room, the way the real folder keeps them.
    notes: Mutex<BTreeMap<String, String>>,
    /// Taking a room's lock fails while this is set.
    pub fail_locks: AtomicBool,
    /// Removing a note fails while this is set.
    pub fail_note_clears: AtomicBool,
    /// Reading a note fails (not as a bad note: the disk won't answer) while this is set.
    pub fail_note_reads: AtomicBool,
    /// Keeping a note fails while this is set (no settings folder).
    pub fail_note_saves: AtomicBool,
    /// From this save of a note on (counted from 1) it fails; 0 means never.
    pub fail_note_saves_from: AtomicUsize,
    note_saves: AtomicUsize,
    /// Reading the pinned rooms fails while this is set.
    pub fail_pin_loads: AtomicBool,
    /// Saving the pinned rooms fails while this is set.
    pub fail_pin_saves: AtomicBool,
    auto_saves: std::sync::atomic::AtomicU64,
    pub auto_loads: std::sync::atomic::AtomicU64,
    /// Reading the rules fails while this is set.
    pub fail_auto_loads: AtomicBool,
    /// Keeping the rules fails while this is set.
    pub fail_auto_saves: AtomicBool,
    locks: Arc<Mutex<Vec<String>>>,
    /// Rooms a job is asking for, one asker per room, like the real folder.
    asks: Arc<Mutex<Vec<String>>>,
    /// The next this many tries to say a loop waits find the marker taken (a look at it by someone else).
    pub lend_collisions: std::sync::atomic::AtomicUsize,
    /// Rooms whose loop waits for a job that has them.
    lent: Arc<Mutex<Vec<String>>>,
    /// Rooms another sonostune is pretending to hold.
    pub foreign: Mutex<Vec<String>>,
    #[cfg(feature = "measure")]
    curves: Mutex<Vec<crate::domain::measurement::Curve>>,
    /// Sentences for saved files that can't be read, as the real store reports them.
    #[cfg(feature = "measure")]
    pub unreadable: Mutex<Vec<String>>,
}

impl MemStore {
    /// Does a loop in this process hold the room's lock? A look only: it never takes the lock, so it can't turn a starting loop away.
    pub fn lock_held(&self, room: &str) -> bool {
        self.locks.lock().unwrap().iter().any(|r| r == room)
    }
    /// The note kept for a room, as text.
    pub fn note_text(&self, room: &str) -> Option<String> {
        self.notes.lock().unwrap().get(room).cloned()
    }
    /// Put a note in as text, as a dead run (or a bad disk) would have left it.
    pub fn put_note_text(&self, room: &str, text: &str) {
        self.notes.lock().unwrap().insert(room.into(), text.into());
    }
    /// What a phone leaves while a clock rule's profile is on: the clock file says the room holds it, and the room's note
    /// (young) says what it changed. No lock is held, as with the phone between two looks.
    pub fn hold_by_clock(&self, room: &str) {
        self.hold_by_clock_until(room, u64::MAX / 2);
    }
    /// The same, for a rule whose time ends at this time (seconds since 1970).
    pub fn hold_by_clock_until(&self, room: &str, until: u64) {
        use crate::domain::note::Job;
        let rule = crate::domain::auto::Rule::parse_line("any 21:00-23:00 late").unwrap();
        *self.clock.lock().unwrap() = crate::domain::clock::ClockFile { holding: Some(crate::domain::clock::Held { room: room.into(), rule, until }), missed: Vec::new() };
        let job = Job::Auto { before: vec![(Setting::Sub, Value::Level(4))], wrote: vec![(Setting::Sub, Value::Level(0))], group: None, played: None };
        self.save_note(&Note { room: room.into(), name: "Fake Room".into(), since: super::recover::unix_now(), job }).unwrap();
    }
    pub fn note_count(&self) -> usize {
        self.notes.lock().unwrap().len()
    }
    #[cfg(feature = "measure")]
    pub fn curve_count(&self) -> usize {
        self.curves.lock().unwrap().len()
    }
}

/// Backup files kept in memory, by path.
#[derive(Default)]
pub struct MemFiles {
    files: Mutex<BTreeMap<PathBuf, String>>,
}

impl MemFiles {
    pub fn put(&self, path: &str, text: &str) {
        self.files.lock().unwrap().insert(path.into(), text.into());
    }
    pub fn get(&self, path: &str) -> Option<String> {
        self.files.lock().unwrap().get(Path::new(path)).cloned()
    }
}

/// The phone's file picker, in memory: what was asked of it, and the answers it is told to give.
#[derive(Default)]
pub struct FakePhoneFiles {
    saves: Mutex<Vec<(String, String)>>,
    opens: AtomicUsize,
    state: Mutex<Option<super::phone_backup::State>>,
    text: Mutex<Option<String>>,
    refuse: AtomicBool,
}

impl FakePhoneFiles {
    /// Every `begin_save`: the suggested name and the text.
    pub fn saves(&self) -> Vec<(String, String)> {
        self.saves.lock().unwrap().clone()
    }
    pub fn opens(&self) -> usize {
        self.opens.load(Ordering::SeqCst)
    }
    /// A phone that cannot open its picker.
    pub fn refuse(&self, on: bool) {
        self.refuse.store(on, Ordering::SeqCst)
    }
    /// What `state` answers next (once, but `Waiting` stays).
    pub fn answer(&self, state: super::phone_backup::State) {
        *self.state.lock().unwrap() = Some(state);
    }
    /// A file was read: `state` says `Read`, and `take_text` gives this once.
    pub fn answer_read(&self, text: &str) {
        *self.text.lock().unwrap() = Some(text.into());
        self.answer(super::phone_backup::State::Read);
    }
}

impl super::phone_backup::PhoneFiles for FakePhoneFiles {
    fn begin_save(&self, name: &str, text: &str) -> bool {
        if self.refuse.load(Ordering::SeqCst) {
            return false;
        }
        self.saves.lock().unwrap().push((name.into(), text.into()));
        self.answer(super::phone_backup::State::Waiting);
        true
    }
    fn begin_open(&self) -> bool {
        if self.refuse.load(Ordering::SeqCst) {
            return false;
        }
        self.opens.fetch_add(1, Ordering::SeqCst);
        self.answer(super::phone_backup::State::Waiting);
        true
    }
    fn state(&self) -> super::phone_backup::State {
        use super::phone_backup::State;
        let mut now = self.state.lock().unwrap();
        match *now {
            Some(State::Waiting) => State::Waiting,
            Some(s) => {
                *now = None;
                s
            }
            None => State::Idle,
        }
    }
    fn take_text(&self) -> Option<String> {
        self.text.lock().unwrap().take()
    }
}

impl BackupFiles for MemFiles {
    fn write_new(&self, path: &Path, text: &str) -> R<()> {
        let mut files = self.files.lock().unwrap();
        if files.contains_key(path) {
            return Err(crate::i18n::msg!("backup-file-exists", file = path.display().to_string()).into());
        }
        files.insert(path.into(), text.into());
        Ok(())
    }
    fn read(&self, path: &Path) -> R<String> {
        self.files.lock().unwrap().get(path).cloned().ok_or_else(|| crate::i18n::msg!("backup-cant-read", file = path.display().to_string(), why = "no such file").into())
    }
}

impl TuningStore for MemStore {
    fn save_tuning(&self, tuning: &crate::domain::tuning::Tuning) -> R<std::path::PathBuf> {
        let mut all = self.tunings.lock().unwrap();
        all.push(tuning.clone());
        Ok(format!("memory/tuning-{}.txt", all.len()).into())
    }
    fn load_tuning(&self, path: &Path) -> R<crate::domain::tuning::Tuning> {
        let all = self.tunings.lock().unwrap();
        (1..=all.len()).find(|n| Path::new(&format!("memory/tuning-{n}.txt")) == path).map(|n| all[n - 1].clone()).ok_or_else(|| format!("can't find {}", path.display()).into())
    }
}

impl MemStore {
    pub fn tuning_count(&self) -> usize {
        self.tunings.lock().unwrap().len()
    }

    /// The text of each watch file begun so far.
    pub fn watch_files(&self) -> Vec<String> {
        self.watches.lock().unwrap().iter().map(|w| w.lock().unwrap().clone()).collect()
    }

    /// Every append to a watch file fails while this is on.
    pub fn watch_broken(&self, on: bool) {
        self.watch_broken.store(on, std::sync::atomic::Ordering::SeqCst);
    }

    /// From now on a watch file takes `n` more appends and then every append fails (a full disk).
    pub fn watch_fails_after(&self, n: usize) {
        *self.watch_fails_after.lock().unwrap() = Some(n);
    }
}

struct MemWatch {
    text: Arc<Mutex<String>>,
    path: std::path::PathBuf,
    left: Option<usize>,
    broken: Arc<std::sync::atomic::AtomicBool>,
}

impl WatchFile for MemWatch {
    fn path(&self) -> &Path {
        &self.path
    }
    fn append(&mut self, text: &str) -> R<()> {
        if self.broken.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the disk is full".into());
        }
        if let Some(left) = self.left.as_mut() {
            if *left == 0 {
                return Err("the disk is full".into());
            }
            *left -= 1;
        }
        self.text.lock().unwrap().push_str(text);
        Ok(())
    }
}

impl TuningLog for MemStore {
    fn begin_watch(&self, _started_unix: u64, header: &str) -> R<Box<dyn WatchFile>> {
        let mut all = self.watches.lock().unwrap();
        let text = Arc::new(Mutex::new(header.to_string()));
        all.push(text.clone());
        Ok(Box::new(MemWatch { text, path: format!("memory/watch-{}.txt", all.len()).into(), left: *self.watch_fails_after.lock().unwrap(), broken: self.watch_broken.clone() }))
    }
}

impl MemStore {
    /// The step as an old version left it: there, and with no identity (tests).
    pub fn forget_undo_id(&self, room: &str) {
        self.undo_ids.lock().unwrap().remove(room);
    }
}

impl Store for MemStore {
    fn save_undo_marked(&self, room: &str, sound: &Sound) -> R<String> {
        let id = super::control::new_step_id();
        self.undo.lock().unwrap().insert(room.into(), sound.clone());
        self.undo_ids.lock().unwrap().insert(room.into(), id.clone());
        Ok(id)
    }
    fn undo_id(&self, room: &str) -> Option<String> {
        self.undo_ids.lock().unwrap().get(room).cloned()
    }
    fn load_undo(&self, room: &str) -> R<Option<Sound>> {
        if self.fail_undo_loads.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("can't read the undo step".into());
        }
        Ok(self.undo.lock().unwrap().get(room).cloned())
    }
    fn clear_undo(&self, room: &str) {
        self.undo.lock().unwrap().remove(room);
        self.undo_ids.lock().unwrap().remove(room);
    }
    fn save_group_undo(&self, room: &str, step: &super::ports::GroupStep) -> R<()> {
        self.group_undo.lock().unwrap().insert(room.into(), step.clone());
        Ok(())
    }
    fn load_group_undo(&self, room: &str) -> R<Option<super::ports::GroupStep>> {
        if self.fail_undo_loads.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("can't read the undo step".into());
        }
        Ok(self.group_undo.lock().unwrap().get(room).cloned())
    }
    fn clear_group_undo(&self, room: &str) {
        self.group_undo.lock().unwrap().remove(room);
    }
    fn save_profile(&self, name: &str, sound: &Sound) -> R<()> {
        self.damaged_own.lock().unwrap().retain(|d| !d.eq_ignore_ascii_case(name));
        self.profiles.lock().unwrap().insert(profile_key(name), sound.clone());
        Ok(())
    }
    fn load_profile(&self, name: &str) -> R<Option<Sound>> {
        if let Some(key) = crate::domain::profile::built_in_key(name) {
            if self.damaged_own.lock().unwrap().iter().any(|d| d == key) {
                return Err(Box::new(crate::app::ports::OwnDamaged { name: key.to_string(), file: "own-profiles".to_string() }));
            }
        }
        Ok(self.profiles.lock().unwrap().get(&profile_key(name)).cloned())
    }
    fn saved_profiles(&self) -> Vec<String> {
        self.profiles.lock().unwrap().keys().filter(|n| crate::domain::profile::built_in_key(n).is_none()).cloned().collect()
    }
    fn changed_built_ins(&self) -> Vec<String> {
        let kept = self.profiles.lock().unwrap();
        let damaged = self.damaged_own.lock().unwrap();
        crate::domain::profile::BUILT_IN.iter().filter(|k| kept.contains_key(**k) || damaged.iter().any(|d| d == *k)).map(|k| k.to_string()).collect()
    }
    fn remove_profile(&self, name: &str) -> R<bool> {
        if let Some(key) = crate::domain::profile::built_in_key(name) {
            let was_damaged = { let mut d = self.damaged_own.lock().unwrap(); let n = d.len(); d.retain(|x| x != key); n != d.len() };
            return Ok(self.profiles.lock().unwrap().remove(key).is_some() || was_damaged);
        }
        crate::domain::profile::check_name(name)?;
        if self.fail_profile_removes.load(Ordering::SeqCst) {
            return Err(crate::i18n::msg!("store-profile-cant-remove", name = name, file = "profiles", why = "it is locked").into());
        }
        Ok(self.profiles.lock().unwrap().remove(name).is_some())
    }
    fn remember(&self, player: &Player) {
        *self.remembered.lock().unwrap() = Some(player.clone());
    }
    fn remembered(&self) -> Option<Player> {
        self.remembered.lock().unwrap().clone()
    }
    fn remember_house(&self, rooms: &[Player]) {
        *self.house.lock().unwrap() = rooms.to_vec();
    }
    fn remembered_house(&self) -> Vec<Player> {
        let kept = self.house.lock().unwrap().clone();
        if kept.is_empty() { self.remembered().into_iter().collect() } else { kept }
    }
    fn lock_raw(&self, room: &str) -> R<LockOutcome> {
        if self.fail_locks.load(Ordering::SeqCst) {
            return Err("can't open the lock file".into());
        }
        if self.foreign.lock().unwrap().iter().any(|r| r == room) {
            return Ok(LockOutcome::HeldElsewhere);
        }
        let mut held = self.locks.lock().unwrap();
        if held.iter().any(|r| r == room) {
            return Ok(LockOutcome::HeldHere);
        }
        held.push(room.to_string());
        struct Guard(Arc<Mutex<Vec<String>>>, String);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.lock().unwrap().retain(|r| *r != self.1);
            }
        }
        Ok(LockOutcome::Got(Box::new(Guard(self.locks.clone(), room.to_string()))))
    }
    fn ask_for_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        let mut asks = self.asks.lock().unwrap();
        if asks.iter().any(|r| r == room) {
            return Ok(None);
        }
        asks.push(room.to_string());
        struct Marker(Arc<Mutex<Vec<String>>>, String);
        impl Drop for Marker {
            fn drop(&mut self) {
                self.0.lock().unwrap().retain(|r| *r != self.1);
            }
        }
        Ok(Some(Box::new(Marker(self.asks.clone(), room.to_string()))))
    }
    fn room_asked(&self, room: &str) -> bool {
        self.asks.lock().unwrap().iter().any(|r| r == room)
    }
    fn lend_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        // someone looking at the marker at the same moment holds it: the first few tries find it taken
        let collisions = self.lend_collisions.load(Ordering::SeqCst);
        if collisions > 0 {
            self.lend_collisions.store(collisions - 1, Ordering::SeqCst);
            return Ok(None);
        }
        let mut lent = self.lent.lock().unwrap();
        if lent.iter().any(|r| r == room) {
            return Ok(None);
        }
        lent.push(room.to_string());
        struct Marker(Arc<Mutex<Vec<String>>>, String);
        impl Drop for Marker {
            fn drop(&mut self) {
                self.0.lock().unwrap().retain(|r| *r != self.1);
            }
        }
        Ok(Some(Box::new(Marker(self.lent.clone(), room.to_string()))))
    }
    fn room_lent(&self, room: &str) -> bool {
        self.lent.lock().unwrap().iter().any(|r| r == room)
    }
    fn save_note(&self, note: &Note) -> R<()> {
        let nth = self.note_saves.fetch_add(1, Ordering::SeqCst) + 1;
        let from = self.fail_note_saves_from.load(Ordering::SeqCst);
        if self.fail_note_saves.load(Ordering::SeqCst) || (from > 0 && nth >= from) {
            return Err(crate::adapters::store::no_folder().into());
        }
        self.notes.lock().unwrap().insert(note.room.clone(), note.to_text());
        Ok(())
    }
    fn load_note(&self, room: &str) -> R<Option<Note>> {
        if self.fail_note_reads.load(Ordering::SeqCst) {
            return Err("the note can't be read right now".into());
        }
        let found = self.notes.lock().unwrap().get(room).cloned();
        let hook = { let mut h = self.after_load.lock().unwrap(); if h.as_ref().is_some_and(|(k, _)| k == room && found.is_some()) { h.take() } else { None } };
        if let Some((_, run)) = hook {
            run(self);
        }
        let Some(text) = found else { return Ok(None) };
        let broken = |why: String| -> Box<dyn std::error::Error + Send + Sync> { Box::new(crate::app::ports::BrokenNote(why)) };
        if text.len() as u64 > crate::domain::note::MAX_NOTE {
            return Err(broken("the note is too big".into()));
        }
        let note = Note::from_text(&text).map_err(broken)?;
        if note.room != room {
            return Err(broken("the note is for another room".into()));
        }
        Ok(Some(note))
    }
    fn note_file(&self, room: &str) -> Option<String> {
        Some(format!("memory/notes/{room}.json"))
    }
    fn clear_note(&self, room: &str) -> R<()> {
        if self.fail_note_clears.load(Ordering::SeqCst) {
            return Err("can't remove the note".into());
        }
        self.notes.lock().unwrap().remove(room);
        Ok(())
    }
    fn auto_version(&self) -> u64 {
        self.auto_saves.load(Ordering::SeqCst)
    }
    fn load_pins(&self) -> R<Vec<String>> {
        if self.fail_pin_loads.load(Ordering::SeqCst) {
            return Err("can't read pinned.txt".into());
        }
        Ok(self.pins.lock().unwrap().clone())
    }
    fn load_paused(&self) -> R<Vec<crate::domain::paused::Paused>> {
        if self.fail_paused_loads.load(Ordering::SeqCst) {
            return Err("can't read paused.txt".into());
        }
        Ok(self.paused.lock().unwrap().clone())
    }
    fn save_paused(&self, list: &[crate::domain::paused::Paused]) -> R<()> {
        if self.fail_paused_saves.load(Ordering::SeqCst) {
            return Err("can't save paused.txt".into());
        }
        *self.paused.lock().unwrap() = list.to_vec();
        Ok(())
    }
    fn load_scenes(&self) -> R<Vec<crate::domain::scene::Scene>> {
        if self.fail_scene_loads.load(Ordering::SeqCst) {
            return Err(Box::new(super::ports::ScenesDamaged { trouble: super::ports::ScenesTrouble::Unreadable, text: "can't read scenes.txt".into() }));
        }
        Ok(self.scenes.lock().unwrap().clone())
    }
    fn save_scenes(&self, list: &[crate::domain::scene::Scene]) -> R<()> {
        if self.fail_scene_saves.load(Ordering::SeqCst) {
            return Err("can't save scenes.txt".into());
        }
        *self.scenes.lock().unwrap() = list.to_vec();
        Ok(())
    }
    fn load_scene_undo(&self) -> R<Option<crate::domain::scene::Step>> {
        Ok(self.scene_undo.lock().unwrap().clone())
    }
    fn save_scene_undo(&self, step: &crate::domain::scene::Step) -> R<()> {
        let nth = self.scene_undo_saves.fetch_add(1, Ordering::SeqCst) + 1;
        let from = self.fail_scene_undo_saves_from.load(Ordering::SeqCst);
        if self.fail_scene_undo_saves.load(Ordering::SeqCst) || (from > 0 && nth >= from) {
            return Err("can't save scene-undo".into());
        }
        *self.scene_undo.lock().unwrap() = Some(step.clone());
        Ok(())
    }
    fn clear_scene_undo(&self) {
        *self.scene_undo.lock().unwrap() = None;
    }
    fn load_ceilings(&self) -> R<Vec<crate::domain::ceiling::Ceiling>> {
        if self.fail_ceiling_loads.load(Ordering::SeqCst) {
            return Err("can't read ceilings.txt".into());
        }
        Ok(self.ceilings.lock().unwrap().clone())
    }
    fn save_ceilings(&self, list: &[crate::domain::ceiling::Ceiling]) -> R<()> {
        *self.ceilings.lock().unwrap() = list.to_vec();
        Ok(())
    }
    fn load_update_told(&self, room: &str) -> Option<String> {
        self.update_told.lock().unwrap().get(room).cloned()
    }
    fn save_update_told(&self, room: &str, software: &str) -> R<()> {
        if self.fail_update_told_saves.load(Ordering::SeqCst) {
            return Err("can't save update_told".into());
        }
        self.update_told.lock().unwrap().insert(room.to_string(), software.to_string());
        Ok(())
    }
    fn load_setup(&self) -> Option<crate::domain::setup::Saved> {
        self.setup.lock().unwrap().clone()
    }
    fn save_setup(&self, saved: &crate::domain::setup::Saved) -> R<()> {
        if self.fail_setup_saves.load(Ordering::SeqCst) {
            return Err("can't save the setup".into());
        }
        *self.setup.lock().unwrap() = Some(saved.clone());
        Ok(())
    }
    fn ask_service_for_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        let mut asks = self.service_asks.lock().unwrap();
        if asks.iter().any(|r| r == room) {
            return Ok(None);
        }
        asks.push(room.to_string());
        struct Marker(Arc<Mutex<Vec<String>>>, String);
        impl Drop for Marker {
            fn drop(&mut self) {
                self.0.lock().unwrap().retain(|r| *r != self.1);
            }
        }
        Ok(Some(Box::new(Marker(self.service_asks.clone(), room.to_string()))))
    }
    fn mark_service_room(&self, room: &str) -> R<Option<Box<dyn Send>>> {
        let mut serving = self.service_serving.lock().unwrap();
        if serving.iter().any(|r| r == room) {
            return Ok(None);
        }
        serving.push(room.to_string());
        struct Marker(Arc<Mutex<Vec<String>>>, String);
        impl Drop for Marker {
            fn drop(&mut self) {
                self.0.lock().unwrap().retain(|r| *r != self.1);
            }
        }
        Ok(Some(Box::new(Marker(self.service_serving.clone(), room.to_string()))))
    }
    fn service_holds(&self, room: &str) -> bool {
        self.service_serving.lock().unwrap().iter().any(|r| r == room)
    }
    fn service_asked(&self, room: &str) -> bool {
        self.service_asks.lock().unwrap().iter().any(|r| r == room)
    }
    fn service_stop_request(&self) -> Option<u64> {
        *self.service_stop.lock().unwrap()
    }
    fn set_service_stop_request(&self, at: Option<u64>) -> R<()> {
        *self.service_stop.lock().unwrap() = at;
        Ok(())
    }
    fn load_left(&self) -> Vec<crate::domain::left::Left> {
        self.left.lock().unwrap().clone()
    }
    fn add_left(&self, left: &crate::domain::left::Left) -> Result<(), crate::app::ports::NotKept> {
        use crate::app::ports::NotKept;
        if self.busy_left.load(Ordering::SeqCst) {
            return Err(NotKept::Busy);
        }
        if self.fail_left.load(Ordering::SeqCst) {
            return Err(NotKept::CantWrite);
        }
        if self.recorded.has(left) {
            return Ok(());
        }
        let mut list = self.left.lock().unwrap();
        *list = crate::domain::left::add(std::mem::take(&mut list), left.clone(), left.at);
        self.recorded.note(left);
        Ok(())
    }
    fn forget_left(&self, left: &crate::domain::left::Left) {
        self.recorded.forget(left);
    }
    fn clear_left(&self, seen: &[crate::domain::left::Left]) -> bool {
        if self.fail_clear_left.load(Ordering::SeqCst) {
            return false;
        }
        let mut list = self.left.lock().unwrap();
        *list = crate::domain::left::without(std::mem::take(&mut list), seen);
        true
    }
    fn service_pause_until(&self) -> Option<u64> {
        *self.service_pause.lock().unwrap()
    }
    fn set_service_pause(&self, until: Option<u64>) -> R<()> {
        *self.service_pause.lock().unwrap() = until;
        Ok(())
    }
    fn history_enabled(&self) -> bool {
        self.history_on.load(Ordering::SeqCst)
    }
    fn has_history(&self) -> bool {
        !self.history.lock().unwrap().is_empty()
    }
    fn set_history_enabled(&self, on: bool) -> R<()> {
        self.history_on.store(on, Ordering::SeqCst);
        Ok(())
    }
    fn load_history(&self) -> R<Vec<crate::domain::history::Entry>> {
        if self.fail_history_loads.load(Ordering::SeqCst) {
            return Err("can't read history.txt".into());
        }
        Ok(self.history.lock().unwrap().clone())
    }
    fn append_history(&self, entry: &crate::domain::history::Entry) -> R<()> {
        if self.fail_history_appends.load(Ordering::SeqCst) {
            return Err("can't save history.txt".into());
        }
        let mut list = self.history.lock().unwrap();
        list.push(entry.clone());
        *list = crate::domain::history::trimmed(&list, crate::domain::history::CUT_TO);
        Ok(())
    }
    fn clear_history(&self) -> R<usize> {
        Ok(std::mem::take(&mut *self.history.lock().unwrap()).len())
    }
    fn load_soft(&self) -> R<Vec<crate::domain::soft::Soft>> {
        if self.fail_soft_loads.load(Ordering::SeqCst) {
            return Err("the soft alarms can't be read".into());
        }
        Ok(self.soft.lock().unwrap().clone())
    }
    fn save_soft(&self, list: &[crate::domain::soft::Soft]) -> R<()> {
        if self.fail_soft_saves.load(Ordering::SeqCst) {
            return Err("the soft alarms can't be kept".into());
        }
        *self.soft.lock().unwrap() = list.to_vec();
        Ok(())
    }
    fn load_key_limit(&self) -> Option<i64> {
        *self.key_limit.lock().unwrap()
    }
    fn save_key_limit(&self, limit: Option<i64>) -> R<()> {
        *self.key_limit.lock().unwrap() = limit;
        Ok(())
    }
    fn load_media_keys(&self) -> bool {
        self.media_keys.load(Ordering::SeqCst)
    }
    fn save_media_keys(&self, on: bool) -> R<()> {
        self.media_keys.store(on, Ordering::SeqCst);
        Ok(())
    }
    fn save_pins(&self, pinned: &[String]) -> R<()> {
        if self.fail_pin_saves.load(Ordering::SeqCst) {
            return Err("can't save pinned.txt".into());
        }
        *self.pins.lock().unwrap() = pinned.to_vec();
        Ok(())
    }
    fn load_auto(&self) -> R<AutoFile> {
        self.auto_loads.fetch_add(1, Ordering::SeqCst);
        if self.fail_auto_loads.load(Ordering::SeqCst) {
            return Err("can't read auto.txt".into());
        }
        Ok(self.auto.lock().unwrap().clone())
    }
    fn save_auto(&self, file: &AutoFile) -> R<()> {
        if self.fail_auto_saves.load(Ordering::SeqCst) {
            return Err("can't write auto.txt".into());
        }
        self.auto_saves.fetch_add(1, Ordering::SeqCst);
        *self.auto.lock().unwrap() = file.clone();
        Ok(())
    }
    fn load_clock(&self) -> R<crate::domain::clock::ClockFile> {
        if self.fail_clock.load(Ordering::SeqCst) {
            return Err("can't read clock.txt".into());
        }
        Ok(self.clock.lock().unwrap().clone())
    }
    fn save_clock(&self, file: &crate::domain::clock::ClockFile) -> R<()> {
        if self.fail_clock.load(Ordering::SeqCst) || self.fail_clock_saves.load(Ordering::SeqCst) {
            return Err("can't write clock.txt".into());
        }
        *self.clock.lock().unwrap() = file.clone();
        Ok(())
    }
}


pub struct FakeNet {
    players: Vec<Player>,
    upnp_off: bool,
}

impl FakeNet {
    pub fn new(players: Vec<Player>) -> Self {
        FakeNet { players, upnp_off: false }
    }
    /// Speakers that answer a search and describe themselves, but turn every control call away with a 403.
    pub fn with_upnp_off(players: Vec<Player>) -> Self {
        FakeNet { players, upnp_off: true }
    }
}

impl Network for FakeNet {
    fn find(&self) -> R<Vec<Player>> {
        if self.upnp_off && !self.players.is_empty() {
            return Err(Box::new(super::upnp_off::UpnpOff));
        }
        Ok(self.players.clone())
    }
    fn resolve(&self, address: &str) -> R<Player> {
        if self.upnp_off && self.players.iter().any(|p| p.address == address) {
            return Err(Box::new(super::upnp_off::UpnpOff));
        }
        self.players.iter().find(|p| p.address == address).cloned().ok_or_else(|| "connection refused".into())
    }
    /// Every speaker the fake has is one house: any of their addresses gives all the rooms.
    fn house(&self, address: &str) -> R<Vec<Player>> {
        self.resolve(address).map(|_| self.players.clone())
    }
}

/// A music server with a tree of folders and songs, kept in memory. "0" is the top.
#[derive(Default)]
pub struct FakeMediaServer {
    server: Server,
    children: Mutex<BTreeMap<String, Vec<Node>>>,
    /// The most things it puts in one answer.
    page_limit: AtomicUsize,
    /// It says 0 for the total (some servers do when they don't know).
    unknown_total: AtomicBool,
    /// It has gone: every question fails like an unreachable machine.
    gone: AtomicBool,
    /// It ignores where the page should start, like a broken server.
    ignores_start: AtomicBool,
    /// It has nothing from this number on, whatever its total says.
    ends_at: AtomicUsize,
    /// Folders it answers "no such folder" for.
    missing: Mutex<Vec<String>>,
    /// Every question: (folder, start, count).
    asked: Mutex<Vec<(String, usize, usize)>>,
    /// Folders whose answers say this many songs were left out for their addresses.
    elsewhere: Mutex<BTreeMap<String, usize>>,
}

impl FakeMediaServer {
    pub fn new(name: &str) -> Self {
        let server = Server { name: name.into(), address: "192.0.2.50:8200".into(), id: format!("uuid:{name}"), control: "/ctl".into(), service: "urn:schemas-upnp-org:service:ContentDirectory:1".into() };
        FakeMediaServer { server, page_limit: AtomicUsize::new(usize::MAX), ends_at: AtomicUsize::new(usize::MAX), ..Default::default() }
    }
    pub fn put(&self, folder: &str, nodes: Vec<Node>) {
        self.children.lock().unwrap().insert(folder.into(), nodes);
    }
    pub fn list_at_most(&self, n: usize) {
        self.page_limit.store(n, Ordering::SeqCst);
    }
    pub fn say_no_total(&self) {
        self.unknown_total.store(true, Ordering::SeqCst);
    }
    pub fn say_elsewhere(&self, folder: &str, n: usize) {
        self.elsewhere.lock().unwrap().insert(folder.into(), n);
    }
    pub fn ignore_start(&self) {
        self.ignores_start.store(true, Ordering::SeqCst);
    }
    /// It stops listing at number `n` (counted from 0) but keeps saying how many there are in all.
    pub fn end_at(&self, n: usize) {
        self.ends_at.store(n, Ordering::SeqCst);
    }
    pub fn go_away(&self) {
        self.gone.store(true, Ordering::SeqCst);
    }
    pub fn forget(&self, folder: &str) {
        self.missing.lock().unwrap().push(folder.into());
    }
    pub fn asked(&self) -> Vec<(String, usize, usize)> {
        self.asked.lock().unwrap().clone()
    }
    pub fn info(&self) -> Server {
        self.server.clone()
    }
}

impl MediaServer for FakeMediaServer {
    fn server(&self) -> &Server {
        &self.server
    }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing> {
        if self.gone.load(Ordering::SeqCst) {
            return Err(super::ports::Unreachable::boxed(&self.server.address, "connection refused"));
        }
        self.asked.lock().unwrap().push((id.into(), start, count));
        if self.missing.lock().unwrap().iter().any(|m| m == id) {
            return Err(Box::new(super::ports::SaidNo(format!("{} no longer has that folder. Go back and look again.", self.server.name))));
        }
        let all = self.children.lock().unwrap().get(id).cloned().unwrap_or_default();
        let n = count.min(self.page_limit.load(Ordering::SeqCst));
        let start = if self.ignores_start.load(Ordering::SeqCst) { 0 } else { start };
        let nodes: Vec<Node> = all.iter().take(self.ends_at.load(Ordering::SeqCst)).skip(start).take(n).cloned().collect();
        let total = if self.unknown_total.load(Ordering::SeqCst) { 0 } else { all.len() };
        let elsewhere = if start == 0 { self.elsewhere.lock().unwrap().get(id).copied().unwrap_or(0) } else { 0 };
        Ok(Listing { returned: nodes.len(), nodes, total, skipped: 0, elsewhere })
    }
}

/// The servers on a network, each one a `FakeMediaServer` you can change.
#[derive(Default)]
pub struct FakeServers {
    pub list: Vec<Arc<FakeMediaServer>>,
    pub fail: bool,
}

struct Shared(Arc<FakeMediaServer>);

impl MediaServer for Shared {
    fn server(&self) -> &Server {
        self.0.server()
    }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<Listing> {
        self.0.browse(id, start, count)
    }
}

impl Servers for FakeServers {
    fn find(&self) -> R<Vec<Server>> {
        if self.fail {
            return Err("couldn't search the network".into());
        }
        Ok(self.list.iter().map(|s| s.info()).collect())
    }
    fn open(&self, server: &Server) -> Box<dyn MediaServer> {
        let found = self.list.iter().find(|s| s.info().id == server.id).cloned().unwrap_or_else(|| Arc::new(FakeMediaServer::new(&server.name)));
        Box::new(Shared(found))
    }
}

/// Web links with the answers they were given, and a log of what was asked. A link nobody set up can't be reached.
#[derive(Default)]
pub struct FakeWeb {
    probes: BTreeMap<String, Probe>,
    texts: BTreeMap<String, (Option<String>, String)>,
    /// How long a link takes to answer.
    delays: BTreeMap<String, Duration>,
    asked: Mutex<Vec<String>>,
    /// The time each call was given, in order.
    given: Mutex<Vec<Duration>>,
}

impl FakeWeb {
    pub fn probing(mut self, url: &str, probe: Probe) -> Self {
        self.probes.insert(url.into(), probe);
        self
    }
    /// A playlist the server calls a playlist (or, with no type, says nothing about).
    pub fn text(self, url: &str, text: &str) -> Self {
        self.page(url, None, text)
    }
    pub fn page(mut self, url: &str, content_type: Option<&str>, text: &str) -> Self {
        self.texts.insert(url.into(), (content_type.map(Into::into), text.into()));
        self
    }
    pub fn slow(mut self, url: &str, delay: Duration) -> Self {
        self.delays.insert(url.into(), delay);
        self
    }
    /// The time each call was given, in order.
    pub fn given(&self) -> Vec<Duration> {
        self.given.lock().unwrap().clone()
    }
    /// Takes its time like a slow server: gives up with the same sentence when given less than that.
    fn wait(&self, url: &str, within: Duration) -> R<()> {
        self.given.lock().unwrap().push(within);
        let delay = self.delays.get(url).copied().unwrap_or_default();
        std::thread::sleep(delay.min(within));
        if delay > within {
            return Err(super::ports::slow().into());
        }
        Ok(())
    }
    /// "probe URL" or "text URL", in the order asked.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// The releases page, answering from a made-up release or failing; counts how often it was asked.
pub struct FakeReleases {
    answer: Result<crate::app::ports::Release, String>,
    asked: std::sync::atomic::AtomicUsize,
}

impl FakeReleases {
    pub fn answering(tag: &str, notes: &str) -> Self {
        FakeReleases { answer: Ok(crate::app::ports::Release { tag: tag.into(), notes: notes.into() }), asked: Default::default() }
    }
    pub fn failing(why: &str) -> Self {
        FakeReleases { answer: Err(why.into()), asked: Default::default() }
    }
    pub fn asked(&self) -> usize {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl crate::app::ports::Releases for FakeReleases {
    fn latest(&self) -> R<crate::app::ports::Release> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.answer.clone().map_err(|e| e.into())
    }
}

impl Web for FakeWeb {
    fn probe(&self, link: &crate::domain::link::Link, within: Duration) -> R<Probe> {
        self.asked.lock().unwrap().push(format!("probe {}", link.url));
        self.wait(&link.url, within)?;
        self.probes.get(&link.url).cloned().ok_or_else(|| format!("Couldn't reach {}. Check the link and your internet connection, then try again.", link.host).into())
    }
    fn read_playlist(&self, link: &crate::domain::link::Link, within: Duration) -> R<WebPage> {
        self.asked.lock().unwrap().push(format!("text {}", link.url));
        self.wait(&link.url, within)?;
        self.texts.get(&link.url).cloned().map(|(content_type, text)| WebPage { content_type, text }).ok_or_else(|| format!("Couldn't reach {}. Check the link and your internet connection, then try again.", link.host).into())
    }
}

pub struct FakeHost {
    pub prefix: String,
    pub fail: bool,
    /// The speaker never asks for what is served (it can't reach us): `first_fetch_ms` stays 0.
    pub unreachable: bool,
    /// Lists being served right now: one more for each `serve_list`, one fewer when it is dropped.
    pub lists: Arc<AtomicUsize>,
    /// Every file list that was served, in order.
    pub served: Arc<Mutex<Vec<Vec<PathBuf>>>>,
}

impl Default for FakeHost {
    fn default() -> Self {
        FakeHost { prefix: "http://192.0.2.9:".into(), fail: false, unreachable: false, lists: Arc::default(), served: Arc::default() }
    }
}

impl FakeHost {
    /// How many lists are being served right now.
    pub fn lists_live(&self) -> usize {
        self.lists.load(Ordering::SeqCst)
    }
}

struct FakeServedList(Vec<String>, Arc<AtomicUsize>);

impl ServedList for FakeServedList {
    fn urls(&self) -> &[String] {
        &self.0
    }
}

impl Drop for FakeServedList {
    fn drop(&mut self) {
        self.1.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A fake speaker that more than one owner can hold, for a test that hands a
/// room to code that opens speakers for itself and then looks at what happened.
impl Speaker for Arc<FakeSpeaker> {
    fn player(&self) -> &Player { (**self).player() }
    fn software(&self) -> Option<String> { (**self).software() }
    fn read(&self) -> R<State> { (**self).read() }
    fn write(&self, s: Setting, v: Value) -> R<()> { (**self).write(s, v) }
    fn input_format(&self) -> R<AudioFormat> { (**self).input_format() }
    fn media(&self) -> R<Media> { (**self).media() }
    fn set_media(&self, m: &Media) -> R<()> { (**self).set_media(m) }
    fn has_line_in(&self) -> Option<bool> { (**self).has_line_in() }
    fn battery(&self) -> crate::domain::battery::Reading { (**self).battery() }
    fn has_fixed_volume(&self) -> Option<bool> { (**self).has_fixed_volume() }
    fn last_known_fixed(&self) -> Option<bool> { (**self).last_known_fixed() }
    fn play_url(&self, u: &str, t: &str) -> R<()> { (**self).play_url(u, t) }
    fn play_web(&self, u: &str, t: &str, live: bool) -> R<()> { (**self).play_web(u, t, live) }
    fn play(&self) -> R<()> { (**self).play() }
    fn resume(&self) -> R<()> { (**self).resume() }
    fn stop(&self) -> R<()> { (**self).stop() }
    fn transport(&self) -> R<String> { (**self).transport() }
    fn now_playing(&self) -> R<NowPlaying> { (**self).now_playing() }
    fn pause(&self) -> R<()> { (**self).pause() }
    fn next(&self) -> R<()> { (**self).next() }
    fn previous(&self) -> R<()> { (**self).previous() }
    fn seek(&self, to: Duration) -> R<()> { (**self).seek(to) }
    fn seek_track(&self, n: usize) -> R<()> { (**self).seek_track(n) }
    fn grouped_with(&self) -> R<Vec<String>> { (**self).grouped_with() }
    fn coordinator_of(&self, uuid: &str) -> R<String> { (**self).coordinator_of(uuid) }
    fn channels(&self) -> R<crate::domain::channels::Channels> { (**self).channels() }
    fn layout_rooms(&self) -> R<Vec<Player>> { (**self).layout_rooms() }
    fn identify(&self, a: &str) -> R<String> { (**self).identify(a) }
    fn identity(&self) -> super::ports::Identity { (**self).identity() }
    fn join(&self, c: &str) -> R<()> { (**self).join(c) }
    fn join_room(&self, r: &Player, c: &str) -> R<()> { (**self).join_room(r, c) }
    fn leave_room(&self, r: &Player) -> R<()> { (**self).leave_room(r) }
    fn hand_over(&self, l: &Player, n: &str) -> R<()> { (**self).hand_over(l, n) }
    fn room_volume(&self, r: &Player) -> R<i64> { (**self).room_volume(r) }
    fn room_has_fixed_volume(&self, r: &Player) -> Option<bool> { (**self).room_has_fixed_volume(r) }
    fn room_last_known_fixed(&self, r: &Player) -> Option<bool> { (**self).room_last_known_fixed(r) }
    fn set_room_volume(&self, r: &Player, v: i64) -> R<()> { (**self).set_room_volume(r, v) }
    fn group_volume(&self, l: &Player) -> R<i64> { (**self).group_volume(l) }
    fn snapshot_group_volume(&self, l: &Player) -> R<()> { (**self).snapshot_group_volume(l) }
    fn set_group_volume(&self, l: &Player, v: i64) -> R<()> { (**self).set_group_volume(l, v) }
    fn step_room_volume(&self, r: &Player, d: i64) -> R<i64> { (**self).step_room_volume(r, d) }
    fn step_group_volume(&self, l: &Player, d: i64) -> R<i64> { (**self).step_group_volume(l, d) }
    fn set_room_mute(&self, r: &Player, m: bool) -> R<()> { (**self).set_room_mute(r, m) }
    fn set_group_mute(&self, l: &Player, m: bool) -> R<()> { (**self).set_group_mute(l, m) }
    fn leave(&self) -> R<()> { (**self).leave() }
    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> { (**self).set_sleep_timer(after) }
    fn sleep_timer(&self) -> R<Option<Duration>> { (**self).sleep_timer() }
    fn play_modes(&self) -> R<crate::domain::playmode::Modes> { (**self).play_modes() }
    fn set_play_mode(&self, m: &crate::domain::playmode::Mode) -> R<()> { (**self).set_play_mode(m) }
    fn set_crossfade(&self, on: bool) -> R<()> { (**self).set_crossfade(on) }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<crate::domain::library::Page> { (**self).browse(id, start, count) }
    fn delete_playlist(&self, id: &str) -> R<()> { (**self).delete_playlist(id) }
    fn play_media(&self, item: &Media) -> R<()> { (**self).play_media(item) }
}

impl QueueSpeaker for Arc<FakeSpeaker> {
    fn queue_size(&self) -> R<usize> { (**self).queue_size() }
    fn clear_queue(&self) -> R<()> { (**self).clear_queue() }
    fn add_to_queue(&self, items: &[QueueEntry]) -> R<()> { (**self).add_to_queue(items) }
    fn add_item_to_queue(&self, item: &Media) -> R<()> { (**self).add_item_to_queue(item) }
    fn insert_item_in_queue(&self, item: &Media, at: usize) -> R<()> { (**self).insert_item_in_queue(item, at) }
    fn play_queue(&self) -> R<()> { (**self).play_queue() }
    fn read_queue(&self, start: usize, count: usize) -> R<QueuePage> { (**self).read_queue(start, count) }
    fn current_track(&self) -> R<Option<usize>> { (**self).current_track() }
    fn remove_tracks(&self, first: usize, count: usize, update_id: u64) -> R<()> { (**self).remove_tracks(first, count, update_id) }
    fn move_tracks(&self, first: usize, count: usize, before: usize, update_id: u64) -> R<()> { (**self).move_tracks(first, count, before, update_id) }
    fn play_track(&self, number: usize) -> R<()> { (**self).play_track(number) }
    fn queue_to_track(&self, number: usize) -> R<()> { (**self).queue_to_track(number) }
    fn save_queue(&self, name: &str) -> R<()> { (**self).save_queue(name) }
    fn add_media_to_queue(&self, items: &[Media]) -> R<()> { (**self).add_media_to_queue(items) }
}

/// A voice that says into a small file, and remembers what it was asked to say.
#[derive(Default)]
pub struct FakeVoice {
    said: Mutex<Vec<String>>,
    fail: bool,
    /// Ctrl-C is pressed while it works.
    press_stop: bool,
}

impl FakeVoice {
    /// A computer with no voice.
    pub fn failing() -> Self {
        FakeVoice { fail: true, ..Default::default() }
    }
    /// A voice that is still working when the person presses Ctrl-C.
    pub fn interrupted() -> Self {
        FakeVoice { press_stop: true, ..Default::default() }
    }
    pub fn said(&self) -> Vec<String> {
        self.said.lock().unwrap().clone()
    }
}

impl super::ports::Voice for FakeVoice {
    fn speak(&self, text: &str, folder: &Path, stop: &std::sync::atomic::AtomicBool) -> R<PathBuf> {
        if self.press_stop {
            stop.store(true, Ordering::SeqCst);
            return Err("cut off".into());
        }
        if self.fail {
            return Err("No voice here.".into());
        }
        self.said.lock().unwrap().push(text.to_string());
        let file = folder.join(format!("sonostune-fake-voice-{}.wav", std::process::id()));
        std::fs::write(&file, b"RIFF")?;
        Ok(file)
    }
}

/// Tags made from the file name: "Artist of <name>" and a 3 minute length.
pub struct FakeTags;

impl Tags for FakeTags {
    fn read(&self, file: &Path) -> TrackInfo {
        let named = TrackInfo::from_file_name(file);
        TrackInfo { artist: format!("Artist of {}", named.title), album: "Fake Album".into(), duration: Some(Duration::from_secs(180)), ..named }
    }
}

struct FakeServed(String, bool);

impl Served for FakeServed {
    fn url(&self) -> &str {
        &self.0
    }
    fn first_fetch_ms(&self) -> u64 {
        if self.1 {
            0
        } else {
            1
        }
    }
}

impl FakeHost {
    fn serve(&self, name: &str) -> R<Box<dyn Served>> {
        if self.fail {
            return Err("couldn't serve the file: no free port".into());
        }
        Ok(Box::new(FakeServed(format!("{}5000/{name}", self.prefix), self.unreachable)))
    }
}

impl MediaHost for FakeHost {
    fn serve_list(&self, files: &[PathBuf], _speaker: &str) -> R<Box<dyn ServedList>> {
        if self.fail {
            return Err("couldn't serve the file: no free port".into());
        }
        self.lists.fetch_add(1, Ordering::SeqCst);
        self.served.lock().unwrap().push(files.to_vec());
        let urls = (0..files.len()).map(|i| format!("{}5000/secret/{i}.mp3", self.prefix)).collect();
        Ok(Box::new(FakeServedList(urls, self.lists.clone())))
    }
    fn serve_file(&self, file: &Path, _speaker: &str) -> R<Box<dyn Served>> {
        self.serve(&file.file_name().unwrap().to_string_lossy())
    }
    fn serve_bytes(&self, name: &str, _bytes: Vec<u8>, _speaker: &str) -> R<Box<dyn Served>> {
        self.serve(name)
    }
    fn url_prefix(&self, _speaker: &str) -> Option<String> {
        Some(self.prefix.clone())
    }
}

/// White noise at 48 kHz, or pure silence (a microphone the system blocks).
/// The first recording is the quiet room, 20 dB below what follows, like a
/// real room before the test noise starts.
#[cfg(feature = "measure")]
#[derive(Default)]
pub struct FakeMic {
    pub silent: bool,
    pub seed: u64,
    pub takes: usize,
}

#[cfg(feature = "measure")]
impl super::ports::Microphone for FakeMic {
    fn name(&self) -> &str {
        "Fake Mic"
    }
    fn rate(&self) -> u32 {
        48_000
    }
    fn capture(&mut self, secs: f64) -> Vec<f32> {
        let n = (secs * 48_000.0) as usize;
        if self.silent {
            return vec![0.0; n];
        }
        let gain = if self.takes == 0 { 0.01 } else { 0.1 };
        self.takes += 1;
        let mut s = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15) | 1;
        self.seed = s;
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                ((s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * gain
            })
            .collect()
    }
}

#[cfg(feature = "measure")]
impl super::ports::CurveStore for MemStore {
    fn save_curve(&self, curve: &crate::domain::measurement::Curve) -> R<std::path::PathBuf> {
        self.curves.lock().unwrap().push(curve.clone());
        Ok(format!("memory/{}.csv", curve.when).into())
    }
    fn curves(&self, max: usize) -> Vec<crate::domain::measurement::Curve> {
        self.curves.lock().unwrap().iter().rev().take(max).cloned().collect()
    }
    fn recent(&self, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        (self.curves(max), self.unreadable.lock().unwrap().clone())
    }
    fn recent_where(&self, keep: &dyn Fn(&crate::domain::measurement::Curve) -> bool, max: usize) -> (Vec<crate::domain::measurement::Curve>, Vec<String>) {
        (self.curves(usize::MAX).into_iter().filter(|c| keep(c)).take(max).collect(), self.unreadable.lock().unwrap().clone())
    }
    fn load_curve(&self, path: &Path) -> R<crate::domain::measurement::Curve> {
        let found = self.curves.lock().unwrap().iter().find(|c| Path::new(&format!("memory/{}.csv", c.when)) == path).cloned();
        found.ok_or_else(|| format!("can't find the measurement {}", path.display()).into())
    }
}

/// The time of day, fixed by a test.
pub struct FixedWall(std::sync::atomic::AtomicU16, std::sync::atomic::AtomicU8);

impl FixedWall {
    /// A Monday at this minute.
    pub fn at(minute: u16) -> Self {
        FixedWall(std::sync::atomic::AtomicU16::new(minute), std::sync::atomic::AtomicU8::new(1))
    }

    /// The same minute on this day of the week (0 is Sunday).
    pub fn on(self, weekday: u8) -> Self {
        self.1.store(weekday, Ordering::SeqCst);
        self
    }

}

impl super::auto::Wall for FixedWall {
    fn when(&self) -> (u16, u8) {
        (self.0.load(Ordering::SeqCst), self.1.load(Ordering::SeqCst))
    }
}

/// A wake-up that always says "something changed" after a moment, and can move a
/// clock along each time, so a test lets minutes pass without waiting for them.
#[derive(Default)]
pub struct FakeWake {
    pub clock: Option<(FakeClock, Duration)>,
}

impl FakeWake {
    pub fn advancing(clock: &FakeClock, step: Duration) -> Self {
        FakeWake { clock: Some((clock.clone(), step)) }
    }
}

impl super::auto::Wake for FakeWake {
    fn wait(&mut self, _max: Duration) -> bool {
        if let Some((clock, step)) = &self.clock {
            clock.advance(*step);
        }
        std::thread::sleep(Duration::from_millis(1));
        true
    }
}

/// A survey where speakers stop answering and come back while a test runs: for the watch for drop-offs.
pub struct FlakySurvey {
    inner: FakeSurvey,
    /// Addresses that do not answer now.
    down: Mutex<Vec<String>>,
    /// Addresses where some other device answers now.
    taken_over: Mutex<Vec<String>>,
    links: Mutex<BTreeMap<String, crate::domain::dropoff::Link>>,
    describes: AtomicUsize,
}

impl FlakySurvey {
    pub fn new(inner: FakeSurvey) -> Self {
        FlakySurvey { inner, down: Mutex::default(), taken_over: Mutex::default(), links: Mutex::default(), describes: AtomicUsize::new(0) }
    }

    fn set(list: &Mutex<Vec<String>>, address: &str, on: bool) {
        let mut list = list.lock().unwrap();
        list.retain(|a| a != address);
        if on {
            list.push(address.to_string());
        }
    }

    pub fn set_down(&self, address: &str, down: bool) {
        Self::set(&self.down, address, down);
    }

    pub fn set_taken_over(&self, address: &str, on: bool) {
        Self::set(&self.taken_over, address, on);
    }

    pub fn set_link(&self, address: &str, link: crate::domain::dropoff::Link) {
        self.links.lock().unwrap().insert(address.to_string(), link);
    }

    /// How many descriptions were asked for.
    pub fn describes(&self) -> usize {
        self.describes.load(Ordering::SeqCst)
    }
}

impl Survey for FlakySurvey {
    fn search(&self) -> Searched {
        self.inner.search()
    }
    fn describe(&self, address: &str) -> R<Described> {
        self.describes.fetch_add(1, Ordering::SeqCst);
        if self.down.lock().unwrap().iter().any(|a| a == address) {
            return Err(self.inner.failure(address));
        }
        if self.taken_over.lock().unwrap().iter().any(|a| a == address) {
            return Ok(Described { unit: "RINCON_SOMETHING_ELSE".into(), ..Described::default() });
        }
        self.inner.describe(address)
    }
    fn pairing(&self, address: &str, unit: &str) -> R<crate::domain::check::Pairing> {
        self.inner.pairing(address, unit)
    }
    fn link(&self, address: &str) -> crate::domain::dropoff::Link {
        self.links.lock().unwrap().get(address).copied().unwrap_or_default()
    }
    fn signal(&self, address: &str) -> Option<crate::domain::check::Signal> {
        self.inner.signal(address)
    }
}

/// A clock that only moves when a test says so.
#[derive(Clone, Default)]
pub struct FakeClock(Arc<Mutex<Duration>>);

impl FakeClock {
    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap()
    }
}

#[derive(Default)]
struct EventLog {
    /// What each subscribe asked for.
    subscribes: Vec<Vec<EventService>>,
    /// When each subscribe came.
    subscribed_at: Vec<std::time::Instant>,
    /// The next this-many subscribes fail.
    refuse_subscribes: usize,
    /// Every subscribe is answered "service unavailable": it does not let us listen.
    wont_listen: bool,
    /// Every subscribe answers 403.
    upnp_off: bool,
    /// Renewals fail while this is set.
    refuse_renewals: bool,
    renews: usize,
    shutdowns: usize,
    /// How long saying goodbye takes.
    goodbye: Duration,
    senders: Vec<(Sender<()>, SyncSender<String>)>,
    /// A notice every new subscription gets at once, as a real speaker sends.
    first_notice: Option<String>,
    /// What every subscription says about a notice it didn't keep.
    refused: Option<Refused>,
    /// The reason for each notice turned away, until a subscription is asked for them.
    pending: Vec<Refused>,
    /// How many notice texts a subscription holds before it drops the next (the window's listener holds four).
    queue: usize,
}

/// A speaker that sends notices when a test says so. Clones share one log.
#[derive(Clone)]
pub struct FakeEvents {
    log: Arc<Mutex<EventLog>>,
    timeout: Duration,
}

impl FakeEvents {
    /// Subscriptions that last `timeout` without a renewal.
    pub fn new(timeout: Duration) -> Self {
        let log: Arc<Mutex<EventLog>> = Arc::default();
        log.lock().unwrap().queue = 4;
        FakeEvents { log, timeout }
    }
    /// Subscriptions that hold up to `slots` notice texts (a listener that keeps bursts).
    pub fn with_queue(self, slots: usize) -> Self {
        self.log.lock().unwrap().queue = slots;
        self
    }
    /// All these notices to every subscription at once: a reader finds none of them until the whole burst is in, so
    /// how many it can hold decides how many it gets.
    pub fn notify_burst(&self, bodies: &[String]) {
        let log = self.log.lock().unwrap();
        for body in bodies {
            for (tx, text) in &log.senders {
                let _ = text.try_send(body.clone());
                let _ = tx.send(());
            }
        }
    }
    /// The speaker does not let us listen (a bonded speaker): every subscribe fails with `WontListen` while this is set.
    pub fn wont_listen(&self, on: bool) {
        self.log.lock().unwrap().wont_listen = on;
    }
    pub fn refuse_subscribes(&self, n: usize) {
        self.log.lock().unwrap().refuse_subscribes = n;
    }
    /// Every subscribe is answered with a 403: the speaker's UPnP switch is off.
    pub fn upnp_off(&self) {
        self.log.lock().unwrap().upnp_off = true;
    }
    pub fn slow_goodbye(&self, takes: Duration) {
        self.log.lock().unwrap().goodbye = takes;
    }
    pub fn refuse_renewals(&self, on: bool) {
        self.log.lock().unwrap().refuse_renewals = on;
    }
    /// A notice to every subscription.
    pub fn notify(&self) {
        self.log.lock().unwrap().senders.iter().for_each(|(tx, _)| {
            let _ = tx.send(());
        });
    }
    /// A notice with this text to every subscription.
    pub fn notify_with(&self, body: &str) {
        self.log.lock().unwrap().senders.iter().for_each(|(tx, text)| {
            let _ = text.try_send(body.to_string());
            let _ = tx.send(());
        });
    }
    /// Every subscription says it turned a notice away for this reason.
    pub fn refused(&self, why: Refused) {
        let mut log = self.log.lock().unwrap();
        log.refused = Some(why);
        log.pending.push(why);
        // a notice that is not text still wakes the reader, as the real listener does; one that is too big does not
        if why == Refused::NotText {
            log.senders.iter().for_each(|(tx, _)| {
                let _ = tx.send(());
            });
        }
    }
    /// A notice turned away whose reason is there before its wake-up: the test sends that with `notify`.
    pub fn refused_without_waking(&self, why: Refused) {
        self.log.lock().unwrap().pending.push(why);
    }
    /// Every subscription from now on starts with a notice with this text.
    pub fn first_notice(&self, body: &str) {
        self.log.lock().unwrap().first_notice = Some(body.to_string());
    }
    /// The way a listener dies: no more notices, ever.
    pub fn hang_up(&self) {
        self.log.lock().unwrap().senders.clear();
    }
    pub fn subscribes(&self) -> Vec<Vec<EventService>> {
        self.log.lock().unwrap().subscribes.clone()
    }
    /// When each subscribe came, oldest first.
    pub fn subscribed_at(&self) -> Vec<std::time::Instant> {
        self.log.lock().unwrap().subscribed_at.clone()
    }
    pub fn renews(&self) -> usize {
        self.log.lock().unwrap().renews
    }
    pub fn shutdowns(&self) -> usize {
        self.log.lock().unwrap().shutdowns
    }
}

impl Events for FakeEvents {
    fn subscribe(&self, services: &[EventService], cancel: &AtomicBool) -> R<Box<dyn Subscription>> {
        if cancel.load(Ordering::SeqCst) {
            return Err("closed".into());
        }
        let mut log = self.log.lock().unwrap();
        log.subscribes.push(services.to_vec());
        log.subscribed_at.push(std::time::Instant::now());
        if log.upnp_off {
            return Err(Box::new(super::upnp_off::UpnpOff));
        }
        if log.wont_listen {
            return Err(Box::new(super::ports::WontListen));
        }
        if log.refuse_subscribes > 0 {
            log.refuse_subscribes -= 1;
            return Err("the speaker said no".into());
        }
        let (tx, rx) = channel();
        let (text, bodies) = sync_channel(log.queue);
        if let Some(first) = log.first_notice.clone() {
            let _ = text.try_send(first);
            let _ = tx.send(());
        }
        log.senders.push((tx, text));
        Ok(Box::new(FakeSubscription { log: self.log.clone(), rx, bodies, timeout: self.timeout, ended: false }))
    }
}

struct FakeSubscription {
    log: Arc<Mutex<EventLog>>,
    rx: Receiver<()>,
    bodies: Receiver<String>,
    timeout: Duration,
    ended: bool,
}

impl Subscription for FakeSubscription {
    fn changes(&self) -> &Receiver<()> {
        &self.rx
    }
    fn bodies(&self) -> &Receiver<String> {
        &self.bodies
    }
    fn refused(&self) -> Option<Refused> {
        self.log.lock().unwrap().refused
    }
    fn next_body(&self, wait: Duration) -> Result<String, std::sync::mpsc::RecvTimeoutError> {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        let end = std::time::Instant::now() + wait;
        loop {
            // reading takes the log's lock, so a burst that is being delivered is whole before any of it is read
            let got = {
                let _log = self.log.lock().unwrap();
                self.bodies.try_recv()
            };
            match got {
                Ok(text) => return Ok(text),
                Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
                Err(TryRecvError::Empty) if std::time::Instant::now() >= end => return Err(RecvTimeoutError::Timeout),
                Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }
    fn try_body(&self) -> Option<String> {
        let _log = self.log.lock().unwrap();
        self.bodies.try_recv().ok()
    }
    fn take_refused(&self) -> Vec<Refused> {
        std::mem::take(&mut self.log.lock().unwrap().pending)
    }
    fn timeout(&self) -> Duration {
        self.timeout
    }
    fn renew(&mut self) -> R<()> {
        let mut log = self.log.lock().unwrap();
        log.renews += 1;
        if log.refuse_renewals {
            return Err("it forgot us".into());
        }
        Ok(())
    }
    fn shutdown(&mut self) {
        if !std::mem::replace(&mut self.ended, true) {
            let takes = self.log.lock().unwrap().goodbye;
            std::thread::sleep(takes);
            self.log.lock().unwrap().shutdowns += 1;
        }
    }
}

impl Drop for FakeSubscription {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// What a fake speaker answers when asked how it is set up.
pub enum FakePairing {
    Answers(crate::domain::check::Pairing),
    /// Its UPnP switch is off: 403 to every control call.
    UpnpOff,
    /// It does not answer.
    Silent,
}

/// One speaker for the system check: its address, its description (None: it does not describe itself) and its layout answer.
pub struct FakeUnit {
    pub address: String,
    pub described: Option<Described>,
    pub pairing: FakePairing,
}

/// The system check's view of a network, kept in memory.
pub struct FakeSurvey {
    pub searched: Searched,
    pub units: Vec<FakeUnit>,
    /// What a speaker that fails says about it, when it is not the plain "no answer". A test puts what must never be shown here.
    pub error_text: String,
    /// How each speaker (by address) says it is connected. A speaker not in the list doesn't say.
    pub links: BTreeMap<String, crate::domain::dropoff::Link>,
    /// The Wi-Fi signal each speaker (by address) reports.
    pub signals: BTreeMap<String, crate::domain::check::Signal>,
    /// The battery each speaker (by address) reports. A speaker not in the list has none.
    pub batteries: BTreeMap<String, crate::domain::battery::Reading>,
    /// Which speaker does which job in the room of each main unit (by address). A speaker not in the list gives no map.
    pub channels: BTreeMap<String, crate::domain::channels::Channels>,
    /// The units the room layout lists with an address (unit id, address), like a real layout lists a sub or a rear. They
    /// need not be in the search: a real sub or rear does not answer a search.
    pub listed: Vec<(String, String)>,
    /// How many of the next descriptions asked of an address fail first (a speaker that is slow to answer).
    pub describe_fails: std::sync::Mutex<BTreeMap<String, u32>>,
}

impl FakeSurvey {
    /// A search that finds these speakers, from one connection.
    pub fn with(units: Vec<FakeUnit>) -> Self {
        let addresses = units.iter().map(|u| u.address.clone()).collect();
        FakeSurvey { searched: Searched { addresses, sources: vec!["192.168.1.20".into()], sources_known: true, vpn_may_be_on: false, failed: false }, units, error_text: String::new(), links: BTreeMap::new(), signals: BTreeMap::new(), batteries: BTreeMap::new(), channels: BTreeMap::new(), listed: Vec::new(), describe_fails: Default::default() }
    }

    /// The addresses the search finds.
    pub fn search_addresses(&self) -> Vec<String> {
        self.searched.addresses.clone()
    }

    fn failure(&self, address: &str) -> Box<dyn std::error::Error + Send + Sync> {
        if self.error_text.is_empty() { format!("no answer from {address}").into() } else { self.error_text.clone().into() }
    }
}

impl Survey for FakeSurvey {
    fn search(&self) -> Searched {
        self.searched.clone()
    }
    fn describe(&self, address: &str) -> R<Described> {
        if let Some(n) = self.describe_fails.lock().unwrap().get_mut(address).filter(|n| **n > 0) {
            *n -= 1;
            return Err(self.failure(address));
        }
        self.units.iter().find(|u| u.address == address).and_then(|u| u.described.clone()).ok_or_else(|| self.failure(address))
    }
    fn link(&self, address: &str) -> crate::domain::dropoff::Link {
        self.links.get(address).copied().unwrap_or_default()
    }
    fn signal(&self, address: &str) -> Option<crate::domain::check::Signal> {
        self.signals.get(address).copied()
    }
    fn battery(&self, address: &str, _model: &str) -> crate::domain::battery::Reading {
        self.batteries.get(address).copied().unwrap_or_default()
    }
    fn mapped(&self, address: &str, _unit: &str) -> super::ports::Mapped {
        super::ports::Mapped { channels: self.channels.get(address).cloned().unwrap_or_default(), listed: self.listed.clone() }
    }
    fn pairing(&self, address: &str, _unit: &str) -> R<crate::domain::check::Pairing> {
        match self.units.iter().find(|u| u.address == address).map(|u| &u.pairing) {
            Some(FakePairing::Answers(p)) => Ok(p.clone()),
            Some(FakePairing::UpnpOff) => Err(Box::new(super::upnp_off::UpnpOff)),
            _ => Err(self.failure(address)),
        }
    }
}

/// The network counters of the speakers, kept in memory, for "stats for nerds". Each address gives its looks one after the
/// other (the last one stays); a speaker with no looks gives nothing.
pub struct FakeWire {
    /// The speakers of the room whose main unit is at each address. A room not in the list can't be read.
    pub rooms: BTreeMap<String, Vec<super::ports::Member>>,
    pub looks: std::sync::Mutex<BTreeMap<String, std::collections::VecDeque<crate::domain::nerds::Look>>>,
    /// The time each address takes to answer, one after the other; None is no answer. The last one stays.
    pub answers: std::sync::Mutex<BTreeMap<String, std::collections::VecDeque<Option<std::time::Duration>>>>,
    /// Every address that was looked at or asked, in order.
    pub touched: std::sync::Mutex<Vec<String>>,
    /// What each address says about its Trueplay tuning. An address not in the list does not say.
    pub tunings: BTreeMap<String, crate::domain::nerds::Tuned>,
    /// Every address that was asked about its tuning, in order.
    pub tuning_asked: std::sync::Mutex<Vec<String>>,
}

impl FakeWire {
    pub fn new() -> Self {
        FakeWire { rooms: BTreeMap::new(), looks: Default::default(), answers: Default::default(), touched: Default::default(), tunings: BTreeMap::new(), tuning_asked: Default::default() }
    }

    pub fn tuned_at(mut self, address: &str, tuning: crate::domain::nerds::Tuned) -> Self {
        self.tunings.insert(address.to_string(), tuning);
        self
    }

    pub fn room(mut self, main: &str, members: Vec<super::ports::Member>) -> Self {
        self.rooms.insert(main.to_string(), members);
        self
    }

    pub fn looks_at(self, address: &str, looks: Vec<crate::domain::nerds::Look>) -> Self {
        self.looks.lock().unwrap().insert(address.to_string(), looks.into());
        self
    }

    pub fn answers_at(self, address: &str, answers: Vec<Option<std::time::Duration>>) -> Self {
        self.answers.lock().unwrap().insert(address.to_string(), answers.into());
        self
    }
}

impl super::ports::Wire for FakeWire {
    fn members(&self, address: &str) -> R<Vec<super::ports::Member>> {
        self.rooms.get(address).cloned().ok_or_else(|| format!("no answer from {address}").into())
    }
    fn look(&self, address: &str) -> crate::domain::nerds::Look {
        self.touched.lock().unwrap().push(address.to_string());
        let mut all = self.looks.lock().unwrap();
        match all.get_mut(address) {
            Some(q) if q.len() > 1 => q.pop_front().unwrap_or_default(),
            Some(q) => q.front().cloned().unwrap_or_default(),
            None => Default::default(),
        }
    }
    fn ask(&self, address: &str) -> Option<std::time::Duration> {
        self.touched.lock().unwrap().push(address.to_string());
        let mut all = self.answers.lock().unwrap();
        match all.get_mut(address) {
            Some(q) if q.len() > 1 => q.pop_front().flatten(),
            Some(q) => q.front().copied().flatten(),
            None => None,
        }
    }
    fn tuning(&self, address: &str) -> Option<crate::domain::nerds::Tuned> {
        self.tuning_asked.lock().unwrap().push(address.to_string());
        self.tunings.get(address).copied()
    }
}

/// Time for "stats for nerds" that only moves when the use case waits, and can be told to stop after some waits.
pub struct FakePace {
    now: std::sync::Mutex<std::time::Duration>,
    waits: std::sync::atomic::AtomicU32,
    /// The wait after which the person has had enough (counted from 1). None: never.
    pub stop_at: Option<u32>,
    /// Extra time that passes with every look and every question (a slow network).
    pub step: std::time::Duration,
}

impl FakePace {
    pub fn new() -> Self {
        FakePace { now: Default::default(), waits: Default::default(), stop_at: None, step: std::time::Duration::ZERO }
    }
    pub fn waits(&self) -> u32 {
        self.waits.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl super::nerds::Pace for FakePace {
    fn now(&self) -> std::time::Duration {
        let mut n = self.now.lock().unwrap();
        *n += self.step;
        *n
    }
    fn wait(&self, by: std::time::Duration) -> bool {
        let k = self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if self.stop_at.is_some_and(|s| k >= s) {
            return false;
        }
        *self.now.lock().unwrap() += by;
        true
    }
}

type Hook = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

/// The room's speakers as the tuning line sees them: a soundbar, a sub and two rear speakers, each holding the message it was
/// last given. Like the real ones, a speaker reports "unavailable" unless every speaker of the set holds a tuning, and clearing
/// them moves both rear distances from far to middle. Calls can be made to fail, and a hook sees every call first.
pub struct FakeLine {
    room: Player,
    pub units: Vec<super::ports::Unit>,
    pub unfit: Mutex<Option<super::ports::Unfit>>,
    /// The channels of each unit, in the order the speaker says them.
    pub channels: Mutex<Vec<Vec<u32>>>,
    held: Mutex<Vec<Option<Vec<u8>>>>,
    on: AtomicBool,
    rears: Mutex<super::ports::Rears>,
    /// Clearing changes far rear distances to middle, as the real speakers do.
    pub clear_moves_rears: AtomicBool,
    /// The status reads as nothing known.
    pub status_unknown: AtomicBool,
    /// The next this many status reads say "off", as if the speakers were slow to change.
    pub status_lag: std::sync::atomic::AtomicUsize,
    /// The rate and the number of biquads every speaker says it takes.
    pub config: Mutex<(u32, u32)>,
    /// The layout the room answers with, instead of its four speakers.
    pub layout_units: Mutex<Option<Vec<super::ports::Unit>>>,
    /// Every call, as a label like "apply sub", in order.
    pub calls: Mutex<Vec<String>>,
    /// Labels that fail, with how many times more.
    failing: Mutex<Vec<(String, usize)>>,
    /// Labels whose nth call (counting from 1) fails, and only that one.
    failing_nth: Mutex<Vec<(String, usize)>>,
    /// Seen at the start of every call, with its label.
    hook: Mutex<Option<Hook>>,
}

impl FakeLine {
    pub fn new() -> FakeLine {
        use crate::domain::tuning::Role;
        let unit = |role: Role, n: u8| super::ports::Unit { role, address: format!("192.0.2.{n}"), uuid: format!("RINCON_FAKE{n:02}01400") };
        FakeLine {
            room: Player { address: "192.0.2.10".into(), uuid: "RINCON_FAKE1001400".into(), room: "Living Room".into() },
            units: vec![unit(Role::Main, 10), unit(Role::Sub, 11), unit(Role::LeftRear, 12), unit(Role::RightRear, 13)],
            unfit: Mutex::new(None),
            channels: Mutex::new(vec![vec![1, 2, 3, 9, 10], vec![4], vec![5, 14], vec![6, 15]]),
            held: Mutex::new(vec![None; 4]),
            on: AtomicBool::new(false),
            rears: Mutex::new(super::ports::Rears { left: Some(Distance::Far), right: Some(Distance::Far) }),
            clear_moves_rears: AtomicBool::new(true),
            status_unknown: AtomicBool::new(false),
            status_lag: std::sync::atomic::AtomicUsize::new(0),
            config: Mutex::new((44100, 16)),
            layout_units: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
            failing: Mutex::new(Vec::new()),
            failing_nth: Mutex::new(Vec::new()),
            hook: Mutex::new(None),
        }
    }

    /// Only the nth call (counting from 1) with this label fails: the first "switch off" can work and the second not.
    pub fn fail_nth(&self, label: &str, nth: usize) {
        self.failing_nth.lock().unwrap().push((label.into(), nth));
    }

    /// The call with this label fails `times` more times (a label is like "apply sub", "clear main", "switch on", "rears").
    pub fn fail(&self, label: &str, times: usize) {
        self.failing.lock().unwrap().push((label.into(), times));
    }

    pub fn fail_always(&self, label: &str) {
        self.fail(label, usize::MAX);
    }

    pub fn on_call(&self, hook: impl Fn(&str) + Send + Sync + 'static) {
        *self.hook.lock().unwrap() = Some(std::sync::Arc::new(hook));
    }

    /// What the speakers hold as if a tuning had been put on them before (a Trueplay one: messages we know nothing about).
    pub fn hold_something(&self, on: bool) {
        *self.held.lock().unwrap() = vec![Some(vec![1]); 4];
        self.on.store(on, Ordering::SeqCst);
    }

    /// The message each unit holds.
    pub fn held(&self) -> Vec<Option<Vec<u8>>> {
        self.held.lock().unwrap().clone()
    }

    pub fn rears_now(&self) -> super::ports::Rears {
        *self.rears.lock().unwrap()
    }

    pub fn set_rears(&self, left: Option<Distance>, right: Option<Distance>) {
        *self.rears.lock().unwrap() = super::ports::Rears { left, right };
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    pub fn called(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn enter(&self, label: String) -> R<usize> {
        let count = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(label.clone());
            calls.iter().filter(|c| **c == label).count()
        };
        let hook = self.hook.lock().unwrap().clone();
        if let Some(h) = hook {
            h(&label);
        }
        if self.failing_nth.lock().unwrap().iter().any(|(l, n)| *l == label && *n == count) {
            return Err(format!("the fake says no to call {count} of {label}").into());
        }
        let mut failing = self.failing.lock().unwrap();
        if let Some(f) = failing.iter_mut().find(|(l, n)| *l == label && *n > 0) {
            f.1 = f.1.saturating_sub(1);
            return Err(format!("the fake says no to {label}").into());
        }
        Ok(0)
    }

    fn index(&self, unit: &super::ports::Unit) -> usize {
        self.units.iter().position(|u| u.uuid == unit.uuid).expect("a unit of this room")
    }

    fn label(&self, what: &str, unit: &super::ports::Unit) -> String {
        format!("{what} {}", unit.role.key())
    }
}

impl super::ports::TuningLine for FakeLine {
    fn room(&self) -> &Player {
        &self.room
    }

    fn layout(&self) -> R<super::ports::Layout> {
        self.enter("layout".into())?;
        Ok(super::ports::Layout { units: self.layout_units.lock().unwrap().clone().unwrap_or_else(|| self.units.clone()), unfit: *self.unfit.lock().unwrap() })
    }

    fn device_config(&self, unit: &super::ports::Unit) -> R<crate::domain::tuning_wire::DeviceConfig> {
        self.enter(self.label("config", unit))?;
        let (rate, biquads) = *self.config.lock().unwrap();
        let channels = self.channels.lock().unwrap()[self.index(unit)].iter().map(|c| crate::domain::tuning_wire::ChannelConfig { channel: *c, rate }).collect();
        Ok(crate::domain::tuning_wire::DeviceConfig { channels, biquads })
    }

    fn apply(&self, unit: &super::ports::Unit, message: &[u8]) -> R<()> {
        self.enter(self.label("apply", unit))?;
        let i = self.index(unit);
        self.held.lock().unwrap()[i] = Some(message.to_vec());
        Ok(())
    }

    fn clear(&self, unit: &super::ports::Unit) -> R<()> {
        self.enter(self.label("clear", unit))?;
        let i = self.index(unit);
        self.held.lock().unwrap()[i] = None;
        if self.clear_moves_rears.load(Ordering::SeqCst) {
            let mut guard = self.rears.lock().unwrap();
            let r = &mut *guard;
            for d in [&mut r.left, &mut r.right] {
                if *d == Some(Distance::Far) {
                    *d = Some(Distance::Middle);
                }
            }
        }
        Ok(())
    }

    fn status(&self, unit: &super::ports::Unit) -> Option<crate::domain::nerds::Tuned> {
        use crate::domain::nerds::Tuned;
        self.enter(self.label("status", unit)).ok()?;
        if self.status_unknown.load(Ordering::SeqCst) {
            return None;
        }
        if self.status_lag.load(Ordering::SeqCst) > 0 {
            self.status_lag.fetch_sub(1, Ordering::SeqCst);
            return Some(Tuned::Off);
        }
        let all = self.held.lock().unwrap().iter().all(|h| h.is_some());
        Some(match (all, self.on.load(Ordering::SeqCst)) {
            (false, _) => Tuned::Unavailable,
            (true, true) => Tuned::On,
            (true, false) => Tuned::Off,
        })
    }

    fn switch(&self, on: bool) -> R<()> {
        self.enter(format!("switch {}", if on { "on" } else { "off" }))?;
        self.on.store(on, Ordering::SeqCst);
        Ok(())
    }

    fn rears(&self) -> R<super::ports::Rears> {
        self.enter("rears".into())?;
        Ok(*self.rears.lock().unwrap())
    }

    fn set_rear(&self, which: Setting, to: Distance) -> R<()> {
        self.enter(format!("set_rear {}", which.name()))?;
        let mut r = self.rears.lock().unwrap();
        if which == Setting::LeftRearDistance {
            r.left = Some(to);
        } else {
            r.right = Some(to);
        }
        Ok(())
    }
}

/// The record of our own tunings, in memory. Every save is kept, in order, so a test can see what the file said at each step.
#[derive(Default)]
pub struct MemOwn {
    records: Mutex<BTreeMap<String, crate::domain::own_tuning_record::Record>>,
    /// Every record as it was written, in order.
    pub saves: Mutex<Vec<crate::domain::own_tuning_record::Record>>,
    /// Saves after this many have worked fail.
    pub fail_after: Mutex<Option<usize>>,
    /// Reading a room's record fails, like a damaged file.
    pub damaged: AtomicBool,
}

impl MemOwn {
    pub fn get(&self, room: &Player) -> Option<crate::domain::own_tuning_record::Record> {
        self.records.lock().unwrap().get(&room.uuid).cloned()
    }
}

impl super::ports::OwnTunings for MemOwn {
    fn load_own(&self, room: &Player) -> R<crate::domain::own_tuning_record::Record> {
        if self.damaged.load(Ordering::SeqCst) {
            return Err("the record is damaged".into());
        }
        Ok(self.get(room).unwrap_or_else(|| crate::domain::own_tuning_record::Record::new(&room.room)))
    }

    fn save_own(&self, room: &Player, record: &crate::domain::own_tuning_record::Record) -> R<()> {
        let mut saves = self.saves.lock().unwrap();
        if self.fail_after.lock().unwrap().is_some_and(|n| saves.len() >= n) {
            return Err("the disk is full".into());
        }
        saves.push(record.clone());
        self.records.lock().unwrap().insert(room.uuid.clone(), record.clone());
        Ok(())
    }

    fn all_own(&self) -> R<(Vec<crate::domain::own_tuning_record::Record>, Vec<String>)> {
        Ok((self.records.lock().unwrap().values().cloned().collect(), Vec::new()))
    }
}
