//! The controls for one speaker.
//!
//! The speaker is read when it says something changed (and every 1.5 s when
//! it can't tell us) and the controls follow it. A change you
//! make wins: it is sent once the control goes quiet (so a drag doesn't flood
//! the speaker, but a click or a typed value still lands), and the reads
//! can't snap it back until a moment after the last touch. Controls for
//! hardware the speaker doesn't have are left out.

use super::store;
use crate::app::ports::{Device, Events};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use crate::i18n::msg;

use super::alarms::Alarms;
use super::announce::{Announcer, Wait};
use super::back;
use super::expert::Extra;
use super::favourites::Favourites;
use super::scenes::Scenes;
use super::history::History;
use super::music::Music;
use super::queue::QueuePanel;
use super::phone::{self, Part, Shell};
use super::phone_chrome;
use super::phone_widgets;
use super::shell;
use super::transitions;
use super::strip::{Chip, Strip};
use super::keys;

mod backup_flow;
mod phone_pages;
use super::theme::{prose, prose_sized, folded_line, hairline, mono, mono_sized, section, section_with_gap, time_box, toggle, ACCENT, ACCENT_DEEP, INK, INK_2, MUTED, PAPER, WARN};
use crate::adapters::clock::LocalWall;
use crate::adapters::store::FileStore;
use crate::adapters::fileserver::LocalServer;
use crate::adapters::tags::FileTags;
use crate::adapters::upnp::discovery::rooms as rooms_on_network;
use crate::adapters::upnp::{UpnpEvents, UpnpSpeaker};
use crate::app::auto::{self, Channel, Ending, Handle};
use crate::app::ceiling;
use crate::app::clock;
use crate::app::leader::Lead;
use crate::app::live::Live;
use crate::app::fast_volume::{key_request, presses_per_burst, Aim, Done, Keeper, Ready, Reading, VolumeActor, Want, STEP};
use crate::app::volume::{self, Levels};
use crate::app::line_in;
use crate::app::move_music::move_music;
use crate::app::ports::MediaHost;
use crate::app::{control, grouping, mute, share};
use crate::domain::now::clean_text;
use crate::adapters::web::WebLinks;
use crate::app::play::play_file;
use crate::app::web;
use crate::app::playlist::{self, is_list, ListPlayer, Step};
use crate::app::queue::{self, Mode, QueuePlayer};
use crate::app::backup::Plan;
use crate::app::pause_all;
use crate::app::ports::Served;
use crate::ui::backup::{new_file_in, read as read_backup, House};
use crate::domain::strip::{show_read_problem, Status};
use crate::domain::auto::{AutoFile, Trigger};
use crate::domain::setting::{Distance, MusicMode};
use crate::domain::{profile, Family, Kind, Player, Setting, Speech, State, Trueplay, Value};

/// Minutes after midnight on the phone's (or computer's) own clock.
fn local_minute() -> u16 {
    use crate::app::auto::Wall;
    LocalWall::new().minute()
}

/// Draw a code black on white with its border, as large as the row allows up to a size a phone reads from an arm's length. White and black
/// whatever the theme: a phone's camera reads dark modules on a light ground. The modules are whole physical pixels, so the edges stay sharp.
/// Returns false, and draws nothing, when there is no room for at least 2 pixels to a module: a code that small can't be read.
fn draw_code(ui: &mut egui::Ui, code: &crate::domain::qr::Code) -> bool {
    let modules = (code.width() + 8) as f32;
    let ppp = ui.ctx().pixels_per_point();
    let pixels = (ui.available_width().min(280.0) * ppp / modules).floor();
    if pixels < 2.0 {
        return false;
    }
    let step = pixels / ppp;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(step * modules, step * modules), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, msg!("window-share-code-label")));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
    for y in 0..code.width() {
        for x in 0..code.width() {
            if code.is_dark(x as isize, y as isize) {
                let at = rect.min + egui::vec2((x + 4) as f32 * step, (y + 4) as f32 * step);
                painter.rect_filled(egui::Rect::from_min_size(at, egui::vec2(step, step)), 0.0, egui::Color32::BLACK);
            }
        }
    }
    true
}

/// What a press in the measure section asks for when the frame is drawn: decided from the three facts alone, so a measurement and a
/// blind test pressed in the same frame never lose a request without a word.
#[cfg(feature = "measure")]
#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    Nothing,
    Restoring,
    /// Start the measurement. `blind_dropped`: the blind test was asked for too, and has to wait: it is said.
    Measure { blind_dropped: bool },
    Blind,
}

#[cfg(feature = "measure")]
fn wanted_start(measure: bool, blind: bool, restoring: bool) -> Wanted {
    match (measure, blind) {
        (false, false) => Wanted::Nothing,
        _ if restoring => Wanted::Restoring,
        (true, blind_dropped) => Wanted::Measure { blind_dropped },
        (false, true) => Wanted::Blind,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Back to the list of rooms.
    SwitchRoom,
    /// Control this room, found on the Rooms page.
    Room(Player),
}

// the backup buttons need a file picker, which a phone does not have yet
#[cfg_attr(target_os = "android", allow(dead_code))]
enum Cmd {
    /// Undo the step a profile made (its identity), and nothing newer: the notice's Undo.
    UndoStep(Option<String>),
    /// Back up every room into a new file in this folder.
    BackUp(PathBuf),
    /// Read this backup file and show what putting it back would change. Nothing is written.
    PlanRestore(PathBuf),
    /// The text of a backup the phone's file picker gave: make the list of what it would change. Nothing is written.
    PlanRestoreText(String),
    /// Read every room and open the phone's picker to save the backup. Nothing is written by us.
    PhoneBackUp,
    /// Write a plan the person agreed to, for the rooms it was made with.
    PutBack(Vec<Player>, Plan, Arc<crate::app::backup::Stopper>),
    /// The change, and whether to keep an undo step first.
    Set(Setting, Value, bool),
    Profile(String),
    Save(String),
    /// Remove a saved profile, after the person said yes to the question.
    Remove(String),
    /// A shared profile text, and the name to save it under if the person typed one.
    Import(String, String),
    /// A shared profile text that becomes the own version of one of the four built-in profiles, after the person said yes.
    ImportOver(String, String),
    Undo,
    /// Try a suggestion from a measurement: the dials are read again first, and an undo step is kept.
    #[cfg(feature = "measure")]
    TrySuggestion(crate::domain::suggest::Suggestion),
    Play(PathBuf),
    /// A web link: a radio stream, an audio file on the internet, or a playlist holding one.
    PlayLink(String),
    /// What another app shared, after the person said yes to this room (#41).
    PlayShared(crate::app::incoming::Thing),
    /// A folder or a playlist file, one track after another.
    PlayList(PathBuf),
    /// A folder or playlist into the speaker's own queue. The flag says the
    /// person already agreed to replace what is in it.
    Queue(PathBuf, Mode, bool),
    /// Stop serving the lists in the speaker's queue. The music is left alone.
    StopSharing,
    NextTrack,
    PreviousTrack,
    /// Every room of the group at this volume.
    LevelAll(i64),
    /// Turn the sound back on, at the volume the speaker has (a tap on the word muted).
    Unmute,
    /// Turn the sound off in the room, or in every room of its group (the speaker beside the volume).
    Mute,
    /// Join the room with this name, or this id or address (the phone's Rooms page names a room by its id: two rooms can have one name).
    Group(String),
    Ungroup,
    /// Bring these rooms (unit ids) to this room, or to the room that leads its group.
    Gather(Vec<String>),
    /// The person said yes to the question about rooms that play something of their own: bring those too.
    GatherAnyway(crate::app::gather_window::Offer),
    /// Every room of the group plays on its own again, except the room that leads.
    Dissolve,
    /// Move what plays here to the room with this name. The flag says the person agreed to go on although what plays can't be put back.
    Move(String, bool),
    /// Move the music of the room with this id (or name) to this room. The flag is the same as for `Move`.
    MoveHere(String, bool),
    /// Play a line-in here: another room's (by name), or this room's own. The flag is the same as for `Move`.
    LineIn(Option<String>, bool),
    /// Pause every room that plays (not the TV), and remember which.
    PauseAll,
    /// Start again the rooms PauseAll paused, except any that someone changed since.
    ResumeAll,
    /// Keep this volume ceiling for the room (None takes it away). Sent to nothing: only the file changes.
    Ceiling(Option<i64>),
}

/// The two folder buttons of the More tab and what each one sends once a folder is picked: adding puts the folder at the end of the queue,
/// replacing empties the queue first (and asks, if it has songs, before anything is sent to the speaker). `pick` is the file picker.
#[cfg(not(target_os = "android"))]
fn folder_buttons(ui: &mut egui::Ui, pick: &mut dyn FnMut() -> Option<PathBuf>) -> Option<Cmd> {
    let mut sends = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        if super::phone_widgets::text_action(ui, &msg!("window-queue-add-folder")).on_hover_text(msg!("window-queue-add-folder-tip")).clicked() {
            sends = pick().map(|path| Cmd::Queue(path, Mode::Add, false));
        }
        if super::phone_widgets::text_action(ui, &msg!("window-queue-folder")).on_hover_text(msg!("window-queue-folder-tip")).clicked() {
            sends = pick().map(|path| Cmd::Queue(path, Mode::Replace, false));
        }
    });
    sends
}

/// Pause or resume every room of the house from the window: the use case over the rooms found now, said in one line.
fn everywhere(sp: &dyn Device, which: pause_all::Which) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    // the demo has one room and no network: nothing to pause everywhere
    if crate::adapters::demo::active() {
        return Err(Box::new(crate::app::ports::SaidNo(msg!("demo-no-everywhere"))));
    }
    everywhere_in(rooms_on_network(&sp.player().address), which, crate::ui::everywhere::run)
}

/// Pause or resume the rooms that were found. Rooms that can't be found are said as such, and that nothing was done.
fn everywhere_in<E>(found: Result<Vec<Player>, E>, which: pause_all::Which, run: impl FnOnce(Vec<Player>, pause_all::Which) -> pause_all::Report) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let found = found.map_err(|_| match which {
        pause_all::Which::Pause => msg!("window-cant-see-rooms-pause"),
        pause_all::Which::Resume => msg!("window-cant-see-rooms-resume"),
    })?;
    let report = run(found, which);
    if report.any_failed() { Err(report.text().into()) } else { Ok(report.text()) }
}

/// What putting a backup back would change, waiting for a yes.
struct RestoreAsk {
    /// The rooms the plan was made for, in the order it needs them.
    players: Vec<Player>,
    plan: Plan,
    /// The preview, made once.
    text: String,
}

/// Read a backup file and the rooms, and give the preview to the window to ask about. Nothing is written.
fn plan_restore(sp: &dyn Device, path: &std::path::Path, ask: &Sender<RestoreAsk>) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    plan_restore_from(sp, read_backup(path)?, ask)
}

/// The same for a backup that was read already (the phone reads its own files).
fn plan_restore_from(sp: &dyn Device, saved: crate::domain::backup::Backup, ask: &Sender<RestoreAsk>) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let players = rooms_on_network(&sp.player().address).map_err(|_| msg!("window-cant-see-rooms"))?;
    let plan = House::new(players.clone()).plan(&saved)?;
    if let Some(why) = plan.refused() {
        return Err(why.to_string().into());
    }
    let text = plan.text();
    let _ = ask.send(RestoreAsk { players, plan, text });
    Ok(String::new())
}

/// What a question about a session from another app (the Spotify app, AirPlay) will do once the person says go on.
enum Then {
    Move(String),
    MoveHere(String),
    LineIn(Option<String>),
    /// The announcement from the "say something" section, asked again.
    Announce,
}

/// Interrupting a session that can't be put back needs a yes first; this is what the dialog shows.
struct SessionAsk {
    question: String,
    then: Then,
}

/// A command that stopped at a session it can't put back: ask the window about it instead of failing, and say nothing.
fn ask_instead(tx: &Sender<SessionAsk>, e: Box<dyn std::error::Error + Send + Sync>, then: Then) -> crate::R<String> {
    match e.downcast_ref::<crate::app::session::CantPutBack>() {
        Some(c) => {
            let _ = tx.send(SessionAsk { question: c.question(), then });
            Ok(String::new())
        }
        None => Err(e),
    }
}

/// Bringing several rooms here, or taking the group apart, as the worker runs it. The answer is a sentence for the status line (an error
/// when the run did not come to what was asked, as on the command line), and rooms that were left out and that a yes would bring go to
/// `offer` for the window to ask about. Anything else is not for this function.
#[allow(clippy::too_many_arguments)]
fn gather_command(sp: &dyn crate::app::ports::QueueSpeaker, rooms: &dyn Fn() -> crate::R<Vec<Player>>, store: &dyn crate::app::ports::Store, offer: &Sender<crate::app::gather_window::Offer>, open: crate::app::playback::Open, stop: &AtomicBool, cmd: Cmd) -> crate::R<String> {
    use crate::app::gather_window as window;
    let went = match cmd {
        Cmd::Gather(ids) => window::gather(sp, &rooms()?, open, store, &ids, stop),
        Cmd::GatherAnyway(offer) => window::gather_agreed(sp, &rooms()?, open, store, &offer, stop),
        Cmd::Dissolve => window::dissolve(sp, &rooms()?, store, stop),
        _ => return Err("not a command for other rooms".into()),
    };
    if let Some(o) = went.offer {
        let _ = offer.send(o);
    }
    if went.ok { Ok(went.text) } else { Err(went.text.into()) }
}

/// `gather_command` on the real house.
fn gather_command_for_real(sp: &dyn crate::app::ports::QueueSpeaker, store: &dyn crate::app::ports::Store, offer: &Sender<crate::app::gather_window::Offer>, stop: &AtomicBool, cmd: Cmd) -> crate::R<String> {
    let rooms = || rooms_on_network(&sp.player().address).map_err(|_| msg!("window-cant-see-rooms").into());
    gather_command(sp, &rooms, store, offer, &|p| Box::new(UpnpSpeaker::new(p)), stop, cmd)
}

/// What the Rooms page asks the speakers to do with another room. The rooms are named by their unit id (two rooms may share a name).
enum RoomsWork<'a> {
    /// Play together with this room.
    Group(&'a str),
    /// Send this room's music to that room.
    Move(&'a str, bool),
    /// Bring the music of that room here.
    MoveHere(&'a str, bool),
    /// The line-in of this room (None) or of that room.
    LineIn(Option<&'a str>, bool),
}

/// A command of the Rooms page that works on other rooms, as the worker runs it: the rooms are read when it is needed, and a command that stops at a
/// session from another app asks the window about it (`ask`) and says nothing. Anything else is not for this function.
#[allow(clippy::too_many_arguments)]
fn rooms_command(sp: &dyn crate::app::ports::QueueSpeaker, rooms: &dyn Fn() -> crate::R<Vec<Player>>, store: &dyn crate::app::ports::Store, ask: &Sender<SessionAsk>, open: crate::app::playback::Open, ours: crate::app::playback::Ours, stop: &AtomicBool, cmd: Cmd) -> crate::R<String> {
    match cmd {
        Cmd::Group(to) => rooms().and_then(|list| rooms_work_with(sp, &list, store, open, ours, RoomsWork::Group(&to), stop)),
        Cmd::Move(to, anyway) => rooms()
            .and_then(|list| rooms_work_with(sp, &list, store, open, ours, RoomsWork::Move(&to, anyway), stop))
            .or_else(|e| ask_instead(ask, e, Then::Move(to.clone()))),
        Cmd::MoveHere(from, anyway) => rooms()
            .and_then(|list| rooms_work_with(sp, &list, store, open, ours, RoomsWork::MoveHere(&from, anyway), stop))
            .or_else(|e| ask_instead(ask, e, Then::MoveHere(from.clone()))),
        Cmd::LineIn(from, anyway) => match &from {
            None => rooms_work_with(sp, &[], store, open, ours, RoomsWork::LineIn(None, anyway), stop),
            Some(other) => rooms().and_then(|list| rooms_work_with(sp, &list, store, open, ours, RoomsWork::LineIn(Some(other), anyway), stop)),
        }
        .or_else(|e| ask_instead(ask, e, Then::LineIn(from.clone()))),
        _ => Err("not a command for other rooms".into()),
    }
}

/// `rooms_command` on the real house.
fn rooms_command_for_real(sp: &dyn crate::app::ports::QueueSpeaker, store: &dyn crate::app::ports::Store, ask: &Sender<SessionAsk>, stop: &AtomicBool, cmd: Cmd) -> crate::R<String> {
    let rooms = || rooms_on_network(&sp.player().address).map_err(|_| msg!("window-cant-see-rooms").into());
    rooms_command(sp, &rooms, store, ask, &|p| Box::new(UpnpSpeaker::new(p)), &|s| LocalServer.url_prefix(&s.player().address), stop, cmd)
}

/// Lets the Rooms page's button go when the work ends, however it ends: a panic in the work is an answer too (a failed one).
struct Answering<'a> {
    tx: &'a Sender<(super::phone_rooms::Key, bool)>,
    key: Option<super::phone_rooms::Key>,
}

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            let _ = self.tx.send((key, false));
        }
    }
}

/// Run the work of a command, then answer for the button it came from (`key`; none for a command from somewhere else). A question about a session
/// from another app is an answer too: the work said nothing and did not fail.
fn answer_rooms(tx: &Sender<(super::phone_rooms::Key, bool)>, key: Option<super::phone_rooms::Key>, run: impl FnOnce() -> crate::R<String>) -> crate::R<String> {
    let mut answering = Answering { tx, key };
    let res = run();
    if let Some(key) = answering.key.take() {
        let _ = tx.send((key, res.is_ok()));
    }
    res
}

/// How long the page waits for the answer to a button before it lets the buttons go anyway.
const ROOMS_WAIT_LIMIT: Duration = Duration::from_secs(60);

/// What the page is waiting for, unless it has waited too long.
fn rooms_waiting(working: &Option<(super::phone_rooms::Working, Instant)>, now: Instant) -> Option<super::phone_rooms::Working> {
    working.as_ref().filter(|(_, since)| now.saturating_duration_since(*since) < ROOMS_WAIT_LIMIT).map(|(w, _)| w.clone())
}

/// What the working line says while a button's action runs.
fn rooms_working_said(key: &super::phone_rooms::Key) -> String {
    use super::phone_rooms::Key;
    match key {
        Key::PauseAll => msg!("window-rooms-working-pause"),
        Key::ResumeAll => msg!("window-rooms-working-resume"),
        Key::Join(_) => msg!("window-rooms-working-join"),
        Key::Leave => msg!("window-rooms-working-leave"),
        Key::Gather | Key::GatherAnyway => msg!("window-rooms-working-join"),
        Key::Dissolve => msg!("window-rooms-working-dissolve"),
        Key::MoveHere(_) | Key::MoveTo(_) => msg!("window-rooms-working-move"),
        Key::LineIn(_) => msg!("window-rooms-working-line-in"),
    }
}

fn rooms_work_with(sp: &dyn crate::app::ports::QueueSpeaker, list: &[Player], store: &dyn crate::app::ports::Store, open: crate::app::playback::Open, ours: crate::app::playback::Ours, work: RoomsWork, stop: &AtomicBool) -> crate::R<String> {
    match work {
        RoomsWork::Group(to) => grouping::group(sp, list, to),
        RoomsWork::Move(to, anyway) => move_music(sp, list, ours, open, to, store, anyway, stop),
        RoomsWork::MoveHere(from, anyway) => move_here(&sp.player().uuid, list, from, open, ours, store, anyway, stop),
        RoomsWork::LineIn(from, anyway) => line_in::select_line_in_with(sp, list, open, from, anyway),
    }
}

/// The music of the room `from` (named by its unit id, or a name) moves to the room `here`. A name that two rooms share is refused, not guessed.
#[allow(clippy::too_many_arguments)]
fn move_here(here: &str, list: &[Player], from: &str, open: crate::app::playback::Open, ours: crate::app::playback::Ours, store: &dyn crate::app::ports::Store, anyway: bool, stop: &AtomicBool) -> crate::R<String> {
    use crate::domain::player::{find_room, Found};
    match find_room(list, from) {
        Found::One(source) => move_music(&*open(source.clone()), list, ours, open, here, store, anyway, stop),
        Found::Several(same) => Err(crate::app::connect::several_called(from, &same)),
        Found::Nobody => {
            let (rooms, twins) = crate::app::connect::pick_list(list, &Player { address: String::new(), uuid: here.into(), room: String::new() });
            Err(crate::app::connect::noted(msg!("rooms-no-room", wanted = from, rooms = rooms.as_str()), twins).into())
        }
    }
}

/// The Rooms page's button a command came from, to say which answer is its own. None for a command that came from somewhere else.
fn rooms_key_of(cmd: &Cmd) -> Option<super::phone_rooms::Key> {
    use super::phone_rooms::Key;
    match cmd {
        Cmd::PauseAll => Some(Key::PauseAll),
        Cmd::ResumeAll => Some(Key::ResumeAll),
        Cmd::Group(id) => Some(Key::Join(id.clone())),
        Cmd::Ungroup => Some(Key::Leave),
        Cmd::Gather(_) => Some(Key::Gather),
        Cmd::GatherAnyway(_) => Some(Key::GatherAnyway),
        Cmd::Dissolve => Some(Key::Dissolve),
        Cmd::MoveHere(id, _) => Some(Key::MoveHere(id.clone())),
        Cmd::Move(id, _) => Some(Key::MoveTo(id.clone())),
        Cmd::LineIn(from, _) => Some(Key::LineIn(from.clone())),
        _ => None,
    }
}

/// The worker answered the Rooms page's button `key`: only the button that is waiting is let go (its menu closes), and a join that failed is not counted as together.
/// True when it was the one that waits.
fn rooms_answered(key: &super::phone_rooms::Key, worked: bool, working: &mut Option<(super::phone_rooms::Working, Instant)>, joined: &mut Vec<String>, menu: &mut Option<super::phone_rooms::Menu>) -> bool {
    if let (false, super::phone_rooms::Key::Join(id)) = (worked, key) {
        joined.retain(|j| j != id);
    }
    if working.as_ref().is_some_and(|(w, _)| &w.key == key) {
        *working = None;
        *menu = None;
        return true;
    }
    false
}

/// What runs again, with the yes, once the person agrees to interrupt a session. `None` for an announcement: it goes on by itself.
fn go_on_with(then: Then) -> Option<Cmd> {
    match then {
        Then::Move(to) => Some(Cmd::Move(to, true)),
        Then::MoveHere(from) => Some(Cmd::MoveHere(from, true)),
        Then::LineIn(from) => Some(Cmd::LineIn(from, true)),
        Then::Announce => None,
    }
}

/// The room menu's "Pause everywhere" and, while some rooms wait for it, "Resume what I paused". Which was pressed, if any. The demo has one
/// room: it has neither.
fn room_menu_everywhere(ui: &mut egui::Ui, blocked: bool, demo: bool, paused_any: bool) -> Option<Cmd> {
    if demo {
        return None;
    }
    let mut cmd = None;
    if ui.add_enabled(!blocked, egui::Button::new(msg!("window-room-menu-pause"))).on_hover_text(msg!("window-pause-everywhere-tip")).clicked() {
        cmd = Some(Cmd::PauseAll);
    }
    if paused_any && ui.add_enabled(!blocked, egui::Button::new(msg!("window-room-menu-resume"))).on_hover_text(msg!("window-resume-everywhere-tip")).clicked() {
        cmd = Some(Cmd::ResumeAll);
    }
    cmd
}

/// What a press on the Rooms page sets going, in the order it is sent.
struct RoomsDo {
    cmds: Vec<Cmd>,
    /// The rooms are looked at again a moment later, when the speakers have settled.
    look_soon: bool,
    /// The room just asked to join: the page counts it as together before the look says so.
    joined: Option<String>,
    /// "Look again" was pressed: look now.
    look_now: bool,
}

fn rooms_do(reply: &super::phone_rooms::Reply) -> RoomsDo {
    let mut cmds = Vec::new();
    if reply.pause_all {
        cmds.push(Cmd::PauseAll);
    }
    if reply.resume_all {
        cmds.push(Cmd::ResumeAll);
    }
    if let Some(id) = &reply.join {
        cmds.push(Cmd::Group(id.clone()));
    }
    if reply.leave {
        cmds.push(Cmd::Ungroup);
    }
    if let Some(ids) = &reply.gather {
        cmds.push(Cmd::Gather(ids.clone()));
    }
    if let Some(offer) = &reply.gather_anyway {
        cmds.push(Cmd::GatherAnyway(offer.clone()));
    }
    if reply.dissolve {
        cmds.push(Cmd::Dissolve);
    }
    if let Some(id) = &reply.move_here {
        cmds.push(Cmd::MoveHere(id.clone(), false));
    }
    if let Some(id) = &reply.move_to {
        cmds.push(Cmd::Move(id.clone(), false));
    }
    if let Some(from) = &reply.line_in {
        cmds.push(Cmd::LineIn(from.clone(), false));
    }
    let look_soon = reply.pause_all || reply.resume_all || reply.join.is_some() || reply.leave || reply.gather.is_some() || reply.gather_anyway.is_some() || reply.dissolve || reply.move_here.is_some() || reply.move_to.is_some() || reply.line_in.is_some();
    RoomsDo { cmds, look_soon, joined: reply.join.clone(), look_now: reply.look_again }
}

/// The last block of the Rooms page: the group's levels, or why there are none.
fn rooms_volume(levels: Option<&Levels>, group_mirror: i64, room_mirror: &BTreeMap<String, i64>, grouped: bool, levels_seen: bool, own_level: i64) -> Option<super::phone_rooms::Volume> {
    use super::phone_rooms as pr;
    match levels {
        Some(l) if !l.group_can_change() => Some(pr::Volume::FixedGroup),
        Some(l) => Some(pr::Volume::Group {
            group: group_mirror,
            rooms: l.rooms.iter().map(|(p, _)| pr::RoomLevel { id: p.uuid.clone(), name: clean_text(&p.room), level: room_mirror.get(&p.uuid).copied().unwrap_or(0), fixed: l.is_fixed(p) }).collect(),
        }),
        None if grouped && levels_seen => Some(pr::Volume::ThisRoomOnly { level: own_level }),
        None => None,
    }
}

/// Pause everywhere is shown unless the demo has only one room.
fn pause_everywhere_shown(demo: bool, rooms: usize) -> bool {
    !demo || rooms > 1
}

/// The room a tap on the Rooms page named, by its unit id (two rooms may share a name).
fn room_picked(id: &str, seen: &[Player], known: &[Player]) -> Option<Player> {
    seen.iter().chain(known.iter()).find(|p| p.uuid == id).cloned()
}

/// Replacing the queue needs a yes first; this is what the dialog shows.
struct QueueAsk {
    path: PathBuf,
    notice: String,
}

/// Two flags the window and its worker share. A restore never counts as a measurement: its own stopper reads the
/// measuring flag, so a restore that set it would block itself and roll back.
#[derive(Clone, Default)]
struct Busy {
    measuring: Arc<AtomicBool>,
    restoring: Arc<AtomicBool>,
    /// How many restores are over, done or not: what a page read before the last one is old. A count and not the end of `restoring`, which can
    /// come and go between two frames.
    restores_over: Arc<AtomicUsize>,
    /// Set when the person leaves the app (the phone's stop callback, see `app/leave.rs`) while a restore runs: it stops and puts back.
    left: Arc<AtomicBool>,
    /// A restore that runs is told to the registry of `leave.rs`, so `Bridge.windowStopped` reaches it even while the loop is not turning.
    registered: Arc<std::sync::Mutex<Option<crate::app::leave::Running>>>,
    /// How many commands on other rooms (a move, a grouping, a line-in, pause or play everywhere) are sent to the worker or running: a window that closes
    /// (or an app that is left) must not end the program in the middle of one. They run one after the other, so a second can be sent while the first runs.
    moving: Arc<AtomicUsize>,
    /// Raised to stop a move: before the hand-over it puts both rooms back, after it the move is finished. The other commands are short and let finish.
    /// Told to the registry of `leave.rs` too.
    move_stop: Arc<AtomicBool>,
    move_registered: Arc<std::sync::Mutex<Option<crate::app::leave::Running>>>,
}

/// The worker's end of the line. The fields end in this order: first nobody can hand in a command any more, then `_after` says
/// that nothing is left to wait for. The other way round, a command handed in between the two would be waited for by nobody.
struct Inbox<T, G> {
    rx: Receiver<T>,
    _after: G,
}

/// Takes one command off the count when dropped (it is over, or the worker panicked), and lets `leave` go when it was the last. The last field says it
/// takes them all off: a worker that ends has nothing left to run.
pub(super) struct MoveDone(Arc<AtomicUsize>, Arc<std::sync::Mutex<Option<crate::app::leave::Running>>>, bool);

impl Drop for MoveDone {
    fn drop(&mut self) {
        // the count and the registration change together, so a command sent right now does not lose its registration
        let mut registered = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let left = if self.2 { 0 } else { self.0.load(Ordering::SeqCst).saturating_sub(1) };
        self.0.store(left, Ordering::SeqCst);
        if left == 0 {
            registered.take();
        }
    }
}

/// Clears the restoring flag when dropped, so a worker that panics can't leave it set. A restore that is over is no longer for `leave` to wait for.
struct RestoreDone(Arc<AtomicBool>, Arc<std::sync::Mutex<Option<crate::app::leave::Running>>>, Arc<AtomicUsize>);

impl Drop for RestoreDone {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
        self.1.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.2.fetch_add(1, Ordering::SeqCst);
    }
}

impl Busy {
    /// Every frame: is a measurement running?
    fn frame(&self, measuring: bool) {
        self.measuring.store(measuring, Ordering::SeqCst);
    }

    fn measuring(&self) -> bool {
        self.measuring.load(Ordering::SeqCst)
    }

    fn restoring(&self) -> bool {
        self.restoring.load(Ordering::SeqCst)
    }

    /// A restore is sent to the worker: its stopper holds still while a measurement runs.
    fn begin_restore(&self) -> Arc<crate::app::backup::Stopper> {
        self.restoring.store(true, Ordering::SeqCst);
        self.left.store(false, Ordering::SeqCst);
        // before the worker starts: a leave that comes straight after the press still finds it
        *self.registered.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::app::leave::global().register(&self.left));
        Arc::new(crate::app::backup::Stopper::blocked_by(self.measuring.clone()).left_by(self.left.clone()))
    }

    /// Is a command on other rooms (a move, a grouping, a line-in, pause or play everywhere) sent or running?
    fn moving(&self) -> bool {
        self.moving.load(Ordering::SeqCst) > 0
    }

    /// A command on other rooms is sent to the worker. Before the worker starts: a close or a leave that comes straight after the press still finds it.
    /// Only the first of a row lowers the stop and registers: a second one sent while the first runs must not undo a stop that was asked for.
    fn begin_move(&self) {
        let mut registered = self.move_registered.lock().unwrap_or_else(|e| e.into_inner());
        if self.moving.fetch_add(1, Ordering::SeqCst) == 0 {
            self.move_stop.store(false, Ordering::SeqCst);
            *registered = Some(crate::app::leave::global().register(&self.move_stop));
        }
    }

    /// The worker has the command: this takes it off the count when it is dropped, whichever way it ends.
    fn move_done(&self) -> MoveDone {
        MoveDone(self.moving.clone(), self.move_registered.clone(), false)
    }

    /// The worker itself: when it ends, whatever is still in its queue is never run, so nothing is left to wait for.
    fn worker_done(&self) -> MoveDone {
        MoveDone(self.moving.clone(), self.move_registered.clone(), true)
    }

    /// Stop a move: before the hand-over it is put back, after it the move is finished.
    fn stop_move(&self) {
        self.move_stop.store(true, Ordering::SeqCst);
    }

    /// Stop a move and wait, for a while at most, until it is over (the program is on its way out).
    fn finish_move(&self, wait: Duration) {
        self.stop_move();
        let until = Instant::now() + wait;
        while self.moving() && Instant::now() < until {
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn restore_ended(&self) {
        self.restoring.store(false, Ordering::SeqCst);
        self.registered.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    fn restore_done(&self) -> RestoreDone {
        RestoreDone(self.restoring.clone(), self.registered.clone(), self.restores_over.clone())
    }
}

/// What the window does with a request to close it (the close button, Cmd-W, a signal).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Close {
    /// Nothing of ours is changing the speaker, or the person said to close anyway: close.
    Now,
    /// A measurement runs: stop it, put everything back, and close when that is done.
    StopMeasuring,
    /// Automatic profiles changed the sound: put it back, with the window still open, then close.
    WaitForSound,
    /// A restore is being written: stop it, let it put back what it wrote, and close when that is done.
    StopRestoring,
    /// Closing was already asked and the speaker is not back yet: ask whether to close anyway.
    AskToQuit,
}

/// Measuring comes first: the loop is already out of the way while it runs. A second request, while the first
/// is still waiting for the speaker, is the person getting impatient: that asks instead of waiting again.
pub fn close_plan(measuring: bool, stopping: bool, sound_pending: bool, closing: bool, quit_anyway: bool, restoring: bool) -> Close {
    if quit_anyway {
        Close::Now
    } else if measuring {
        if stopping {
            Close::AskToQuit
        } else {
            Close::StopMeasuring
        }
    } else if restoring {
        // a restore is stopped once; asking again means the put-back is taking long
        if closing {
            Close::AskToQuit
        } else {
            Close::StopRestoring
        }
    } else if sound_pending {
        if closing {
            Close::AskToQuit
        } else {
            Close::WaitForSound
        }
    } else {
        Close::Now
    }
}

/// What closing the window presses, behind a trait so the order can be tested with a recorder.
trait Stops {
    fn stop_restore(&self);
    fn restoring(&self) -> bool;
    /// Wait for a stopped restore to be put back, for a while at most.
    fn wait_restore(&self);
    fn stop_autopilot(&self);
    /// Stop the automatic profiles and wait until they have put the sound back, for a while at most.
    fn finish_autopilot(&self);
}

/// The order of the stops. A restore goes first and the rules after it: a rule that put its value back while the
/// restore was still being rolled back could leave either one's value on the speaker.
#[derive(Default)]
struct CloseOrder {
    autopilot_after_restore: bool,
}

impl CloseOrder {
    /// A close request starts to wait.
    fn begin(&mut self, close: Close, s: &dyn Stops) {
        match close {
            Close::StopRestoring => {
                s.stop_restore();
                self.autopilot_after_restore = true;
            }
            Close::WaitForSound => s.stop_autopilot(),
            _ => {}
        }
    }

    /// Every pass while the window waits to close: the rules are stopped once the restore is done.
    fn frame(&mut self, s: &dyn Stops) {
        if self.autopilot_after_restore && !s.restoring() {
            self.autopilot_after_restore = false;
            s.stop_autopilot();
        }
    }

    /// Cmd-Q: the same order, and everything waited for.
    fn shut_down(s: &dyn Stops) {
        if s.restoring() {
            s.stop_restore();
            s.wait_restore();
        }
        s.finish_autopilot();
    }
}

/// The real presses.
struct Presses<'a> {
    stop: &'a crate::app::backup::Stopper,
    busy: &'a Busy,
    autopilot: Option<&'a Handle>,
}

impl Stops for Presses<'_> {
    fn stop_restore(&self) {
        self.stop.stop();
    }
    fn restoring(&self) -> bool {
        self.busy.restoring()
    }
    fn wait_restore(&self) {
        let until = Instant::now() + auto::PUT_BACK_WAIT;
        while self.busy.restoring() && Instant::now() < until {
            thread::sleep(Duration::from_millis(50));
        }
    }
    fn stop_autopilot(&self) {
        if let Some(h) = self.autopilot {
            h.stop();
        }
    }
    fn finish_autopilot(&self) {
        if let Some(h) = self.autopilot {
            h.finish_within(auto::PUT_BACK_WAIT);
        }
    }
}

/// The worker's put back: the flag is cleared when this ends, also by a panic. Nothing is written in the demo, and
/// not while a measurement owns the rooms. On a phone the processor and Wi-Fi stay awake until it is all written and put back, and
/// are let go on every way out (done, failed or panicked): it goes on after the window leaves the screen (`Stopper::left` makes it
/// stop and undo what it wrote).
fn run_put_back(busy: &Busy, demo: bool, phone: Option<&dyn crate::app::phone_voice::PhoneVoice>, put: impl FnOnce() -> crate::R<String>) -> crate::R<String> {
    let _done = busy.restore_done();
    if demo {
        Err(crate::app::ports::SaidNo(msg!("demo-no-backup")).into())
    } else if busy.measuring() {
        Err(msg!("window-restore-measuring").into())
    } else {
        let _awake = phone.map(crate::app::phone_voice::Awake::hold);
        put()
    }
}

/// A window that was asked to close keeps waiting while the sound is not back or a restore is not done.
pub fn still_waiting(sound_pending: bool, restoring: bool) -> bool {
    sound_pending || restoring
}

/// Why a restore may not start now.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Refusal {
    Measuring,
    Closing,
    Rules,
}

impl Refusal {
    fn message(self) -> String {
        match self {
            Refusal::Measuring => msg!("window-restore-measuring"),
            Refusal::Closing => msg!("window-restore-closing"),
            Refusal::Rules => msg!("window-restore-rules-on", off = msg!("window-auto-not-switching")),
        }
    }
}

/// The cause that is told, when several hold: a measurement first, then the window closing, then the rules.
fn restore_refusal(measuring: bool, closing: bool, rules: bool) -> Option<Refusal> {
    if measuring {
        Some(Refusal::Measuring)
    } else if closing {
        Some(Refusal::Closing)
    } else if rules {
        Some(Refusal::Rules)
    } else {
        None
    }
}

/// What is shown next to a Put back that is grey: the cause, or nothing when it is not grey for a cause.
fn restore_disabled_reason(refusal: Option<Refusal>, restoring: bool) -> Option<String> {
    match (refusal, restoring) {
        (Some(why), _) => Some(why.message()),
        (None, true) => Some(msg!("window-restore-working")),
        (None, false) => None,
    }
}

/// Said while the window waits for the sound to come back.
pub fn closing() -> String {
    msg!("window-closing")
}

/// What is being put back when the window is asked to close, which decides what to check by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    Measuring,
    Restoring,
    Sound,
    /// A move, a grouping or another command on other rooms is running.
    Rooms,
}

/// What to check by hand when the window closes before the speaker is back.
fn check_by_hand(waiting: Waiting) -> String {
    match waiting {
        Waiting::Measuring => msg!("window-check-measuring"),
        Waiting::Restoring => msg!("window-check-restoring"),
        Waiting::Sound => msg!("window-check-sound"),
        Waiting::Rooms => msg!("window-check-rooms"),
    }
}

/// The question for the person who asks to close twice while the speaker is being put back:
/// `Some(true)` close anyway, `Some(false)` keep waiting.
pub fn quit_dialog(ui: &mut egui::Ui, waiting: Waiting) -> Option<bool> {
    let mut choice = None;
    egui::Frame::new().fill(INK_2).stroke(egui::Stroke::new(1.0, ACCENT_DEEP)).corner_radius(2).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(mono(msg!("window-quit-title")).color(ACCENT));
        ui.add(egui::Label::new(RichText::new(msg!("window-quit-question", check = check_by_hand(waiting))).color(PAPER)).wrap());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if toggle(ui, &msg!("window-keep-waiting"), false).clicked() {
                choice = Some(false);
            }
            if toggle(ui, &msg!("window-close-anyway"), false).clicked() {
                choice = Some(true);
            }
        });
    });
    ui.add_space(6.0);
    choice
}

/// The person chose to close with the speaker not back: nothing waits any more, and the terminal says what to check.
pub fn close_anyway(ctx: &egui::Context, waiting: Waiting) {
    QUIT_ANYWAY.store(true, Ordering::SeqCst);
    let _ = writeln!(std::io::stderr(), "{}", msg!("window-closed-early", check = check_by_hand(waiting)));
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

/// Did the person choose to close anyway?
pub fn quit_anyway() -> bool {
    QUIT_ANYWAY.load(Ordering::SeqCst)
}

/// The line Playing shows under the room: what a profile tap did is left out, the notice on the screen says it (Sound and the computer's window
/// show it in their status line).
fn playing_status(status: &Option<Status>) -> Option<(String, bool)> {
    status.as_ref().filter(|s| s.origin != crate::domain::strip::Origin::ProfileApplied).map(|s| match &s.result {
        Ok(m) => (m.clone(), false),
        Err(e) => (e.clone(), true),
    })
}

/// Is a held profile still running? `handle_done` is None when the window has no run (a measurement took it).
fn hold_alive(held: bool, handle_done: Option<bool>) -> bool {
    held && handle_done == Some(false)
}

/// A profile that is on for a while, and when it ends.
struct Held {
    profile: String,
    ends: Instant,
}

/// A tap on the mute button, shown until the speaker has answered and the reads that began before the answer are past.
struct MuteHold {
    /// The sound is off (true) or on (false) as the last tap asked.
    muted: bool,
    /// How many taps the speaker has not answered yet.
    out: usize,
    /// How many reads are still ignored after the last answer.
    skip: u8,
}

/// The reads that may have started before an answer came: one is in flight, so two are not trusted.
const MUTE_READS_TO_SKIP: u8 = 2;

pub struct Session {
    pub sp: Arc<dyn Device>,
    state: Option<State>,
    /// Was the room muted the last time the speaker was read: what a mute tap that fails goes back to.
    read_mute: bool,
    /// Why the last read failed, while it keeps failing.
    lost: Option<super::Trouble>,
    /// The thread that reads the speaker, or the one that runs the commands, ended: it crashed.
    broken: bool,
    /// The window was asked to close while automatic profiles had the sound changed: it waits for them.
    closing: bool,
    /// Closing was asked twice while the speaker is not back: the window asks whether to close anyway.
    quit_asked: bool,
    state_rx: Receiver<Result<State, super::Trouble>>,
    /// How loud the group and each room are, read after every state; None while the room plays alone.
    levels_rx: Receiver<Option<Levels>>,
    levels: Option<Levels>,
    /// The reader has said at least once how loud the group is (or that it can't tell).
    levels_seen: bool,
    /// What the group slider and each room's slider show (by unit id); follow the speaker unless you're touching them.
    group_mirror: i64,
    room_mirror: BTreeMap<String, i64>,
    /// Every volume change goes through this: one request at a time to the speaker, the last level wins.
    volume: Keeper,
    /// What the speaker says after the last change of a run, so a level it did not take is put right.
    volume_rx: Receiver<Done>,
    /// The sound did not come back after a tap on muted.
    still_muted_rx: Receiver<()>,
    /// What the mute button and the word muted asked for, and whether the speaker did it: (turned off, it worked).
    mute_done_rx: Receiver<(bool, bool)>,
    /// A tap on the mute button or on muted is shown at once and held while it is out and for the next reads, which may have started before it.
    mute_hold: Option<MuteHold>,
    /// The most the phone's volume keys may reach (None: no limit).
    key_limit: Option<i64>,
    /// The language chosen in this window and kept in the settings (None: follow the computer's language).
    #[cfg_attr(target_os = "android", allow(dead_code))]
    language_saved: Option<String>,
    /// The settings folder the language choice is kept in (a test gives it a folder of its own).
    settings: FileStore,
    /// The switch "Expert settings" under More (#269): off until the person turns it on, and kept in the settings folder. It only decides
    /// what is drawn (see `expert.rs`); it is never sent to the speaker.
    expert: bool,
    /// The highest volume this room may have while sonostune runs (None: no ceiling).
    ceiling: Option<i64>,
    /// What the reading thread last found in the ceilings file for this room: 0 for none, -1 when it can't be read. A
    /// change made from the command line shows up through this.
    ceiling_seen: Arc<std::sync::atomic::AtomicI64>,
    /// When the person last changed the ceiling here: what the file says is not believed for a few seconds after.
    ceiling_edit: Instant,
    status_rx: Receiver<Result<String, String>>,
    /// A profile was applied (its name).
    profile_rx: Receiver<(String, String, u64, Option<String>)>,
    /// What the rules loop (and the loop that holds a profile) says, on its way to the status line: a report is news that the sound
    /// may have been switched, so the notice goes (see `ui`).
    auto_rx: Receiver<Result<String, String>>,
    /// Where the rules' reports go on to: the status line's own channel.
    status_fwd: Sender<Result<String, String>>,
    /// The switch that starts the small remote at sign-in (what the system has is read on a thread of its own).
    #[cfg(feature = "tray")]
    remote_login: super::remote_login::LoginSwitch,
    /// The switch for the keyboard's media keys with the small remote.
    #[cfg(feature = "tray")]
    remote_keys: super::remote_keys::KeysSwitch,
    /// Tests: changes wait for as long as the test likes, however late its frames come.
    #[cfg(test)]
    keep_pending: bool,
    /// What the phone's Playing says after a profile tap, for a few seconds.
    notice: Option<super::phone_playing::Notice>,
    /// The TV page's "what to check" is open.
    tv_check_open: bool,
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): how Playing is made to look.
    looks: Vec<String>,
    /// Only for a picture: what is folded out on the Rooms page was set once.
    picture_rooms_open: bool,
    /// A picture of a room without a TV input (see `phone_rooms::picture`).
    picture_no_tv: bool,
    /// What the Rooms page is doing for the button just pressed, until the worker answers (or a minute has passed).
    rooms_working: Option<(super::phone_rooms::Working, Instant)>,
    /// The answers to what the Rooms page started: which button, and whether it worked.
    rooms_done: Receiver<(super::phone_rooms::Key, bool)>,
    /// Rooms that bringing rooms here left out, and that a yes would bring: the worker says so here, the Rooms page asks.
    gather_offer_rx: Receiver<crate::app::gather_window::Offer>,
    gather_offer: Option<crate::app::gather_window::Offer>,
    /// The way the worker of this room says an offer (tests send a late one on it, after another room was chosen).
    #[cfg(test)]
    gather_offer_tx: Sender<crate::app::gather_window::Offer>,
    /// The rooms switched on in the list of Bring rooms here (unit ids).
    gather_ticked: Vec<String>,
    /// Every room on the network, for the join menu.
    rooms_rx: Receiver<Vec<Player>>,
    rooms: Vec<Player>,
    /// The other rooms that have a line-in, asked with the room lookup.
    line_in_rx: Receiver<Vec<Player>>,
    line_in_rooms: Vec<Player>,
    /// The phone's Rooms page: the look at the house, and what is folded out.
    rooms_page: super::phone_rooms::Watch,
    cmd_tx: Sender<(u64, Cmd)>,
    /// The number of the last change a person made, counted at the one place every command and every queued setting goes through. A notice
    /// on Playing is for the change that had this number, and is only there, and its Undo only works, while no newer change has been made.
    changes: u64,
    /// Reads of the speaker are thrown away, so a state a test made stays (tests).
    #[cfg(test)]
    hold_reads: bool,
    /// What the Rooms page would wait for, for every command sent to the worker (tests): which button of the room menu sent what.
    #[cfg(test)]
    sent_keys: Vec<Option<super::phone_rooms::Key>>,
    /// Some rooms were paused by "pause everywhere" and are waiting to be started again.
    paused_any: Arc<AtomicBool>,
    /// What a test says about it, whatever the reader finds in the store at its next round.
    #[cfg(test)]
    paused_pretended: Option<bool>,
    /// Whether a measurement or a restore runs, shared with the worker.
    busy: Busy,
    /// Stops that restore (closing the window) and puts back what it wrote.
    restore_stop: Arc<crate::app::backup::Stopper>,
    /// What closing the window still has to press, and when.
    close_order: CloseOrder,
    stop: Arc<AtomicBool>,
    /// A folder or playlist is playing: the track buttons show.
    listing: Arc<AtomicBool>,
    /// How many lists are being served for the speaker's queue right now.
    sharing: Arc<AtomicUsize>,
    /// The worker asks here before it replaces a queue; the dialog answers with a command.
    ask_rx: Receiver<QueueAsk>,
    asking: Option<QueueAsk>,
    /// The worker asks here before it interrupts a session that can't be put back; the dialog answers with a command.
    session_rx: Receiver<SessionAsk>,
    session_asking: Option<SessionAsk>,
    /// The worker shows what a restore would change here; the dialog answers with a command.
    restore_rx: Receiver<RestoreAsk>,
    /// The backup page of the phone: the picker, what waits for it, and what the worker handed over.
    backup: backup_flow::Flow,
    restoring: Option<RestoreAsk>,
    status: Option<Status>,
    strip: Strip,
    alarms: Alarms,
    favourites: Favourites,
    /// The scenes on the Rooms page.
    scenes: Scenes,
    /// The restores that were over when the scenes were read last (`Busy::restores_over`).
    scenes_read_at: usize,
    announcer: Announcer,
    history: History,
    music: Music,
    queue_panel: QueuePanel,
    /// The speaker's notices: while it lives, the readers wake on them.
    live: Live,
    /// What `live` said, until the status line has room for it.
    live_note: Option<String>,
    /// The strip's own read problem is in the status line.
    strip_said: Option<String>,

    /// What the controls show; follows the speaker unless you're touching it.
    mirror: State,
    /// Changes waiting for their control to go quiet; the newest per setting wins.
    pending: BTreeMap<Setting, (Value, Instant)>,
    /// When the last change went out: decides where an undo step begins.
    last_sent: Option<Instant>,
    last_edit: Instant,
    synced: bool,

    saved: Vec<String>,
    /// The built-in profiles that have your own version, as the window last read them.
    changed: Vec<String>,
    /// The question before one of the four is changed to a sound (`save:`, `import:`) or put back to the original (`back:`), with the name after the colon.
    builtin_asking: super::profile_remove::Remove,
    /// The shared text that waits for the answer to the `import:` question, and the names typed in the two boxes when the question came
    /// up. A yes uses them; Keep and Back give them back to their boxes, so nothing the person typed or pasted is lost.
    import_waiting: String,
    import_name_waiting: String,
    save_name_waiting: String,
    /// The question before a saved profile is removed.
    removing: super::profile_remove::Remove,
    /// The question about removing a clock rule on the phone.
    rule_asking: super::profile_remove::Remove,
    /// The report of Check my system, while its page is open on the phone.
    check_page: Option<super::check::Page>,
    /// A profile that a rule still uses was asked to be removed: its name and the refusal (which names the rule), shown under its row.
    remove_refused: Option<(String, String)>,
    /// Only for a picture: the question about removing a profile has been put up once.
    picture_asked: bool,
    new_name: String,
    /// The room and the profile a tag is being written for (#145), so what the phone says about it can name them.
    tag_for: Option<(String, String)>,
    /// The text of the profile last shared, shown so it can be copied by hand too (a phone has no copy button).
    shared_text: String,
    /// The code of the same profile for a phone to scan (#213).
    shared_code: Option<(String, crate::domain::qr::Code)>,
    /// Sharing: the pasted text and the name to save it under.
    import_text: String,
    import_name: String,
    /// The web link being typed in the footer.
    link: String,
    /// The footer's "check for a new version".
    version: super::version::VersionCheck,
    /// The rules for switching profiles by themselves, and the form for a new one.
    auto_file: AutoFile,
    auto_trigger: Trigger,
    auto_from: String,
    auto_to: String,
    auto_profile: String,
    auto_what: AutoWhat,
    auto_rooms: String,
    auto_regroup: bool,
    /// The status light and the button lock the new rule sets (None leaves them alone).
    auto_light: Option<bool>,
    auto_lock: Option<bool>,
    /// The favourite a clock rule starts, and the volume to start it at (both as typed).
    auto_play: String,
    auto_volume: String,
    /// The volume ceiling the new rule sets, as typed (empty is none).
    auto_ceiling: String,
    /// "More options" of the form for a new rule was opened because it already held a value (it is not opened again for the same one).
    auto_more_forced: bool,
    /// Switches profiles by itself while the window is open; stopping it puts the sound back.
    autopilot: Option<Handle>,
    /// Another sonostune runs the loop for this room: this window shows its switch as off and
    /// doesn't try again until the switch is pressed. The switch in the file is left alone.
    auto_refused: bool,
    /// A loop that was switched off and is still putting the sound back on its own thread.
    retiring: Option<Ending>,
    /// Keeps the room's volume ceilings while the rules' loop does not run (the switch is off): a ceiling holds
    /// whether or not the rules are on. It changes nothing but a volume above its ceiling, so it puts nothing back.
    ceiling_loop: Option<Handle>,
    /// The earliest the ceilings' loop is started again after it was turned away (something else in this sonostune
    /// had the room for a moment, or another sonostune keeps the ceilings).
    ceiling_retry: Instant,
    /// Does the background service run? Looked at every few seconds, not every frame: it is a look at a lock file.
    service_on: bool,
    service_room: Option<String>,
    /// What the service could not put back, until the person has pressed the button.
    service_left: Vec<crate::domain::left::Left>,
    service_left_at: Option<Instant>,
    /// What to tell the person when taking an entry away failed; gone when it works.
    service_left_failed: crate::app::service::Failed,
    service_seen: Instant,
    /// The earliest the rules' loop is started again after it was turned away by something in this sonostune.
    rules_retry: Instant,
    /// A profile held for a while: its run is the `autopilot` handle, so closing the window, measuring and the
    /// restore treat it like the rules' loop. The rules wait until it ends.
    held: Option<Held>,
    /// The length the "for a while" row will use, in minutes.
    hold_minutes: u64,
    auto_say: Sender<Result<String, String>>,
    /// Clock rules that did not run while the app was closed, for the person to apply or skip (#88).
    clock_missed: Vec<clock::Waiting>,
    auto_store: Arc<dyn crate::app::ports::Store>,
    /// Of the rules file when we last read it, and when we last looked.
    auto_version: u64,
    auto_checked: Instant,
    scroll: Option<f32>,
    /// The page goes to the top the next time it is drawn (once): an action on the Rooms page started or ended, and its line is up there.
    rooms_to_top: bool,
    /// How far the page was scrolled when it was last drawn (tests).
    #[cfg(test)]
    scrolled_to: f32,
    /// The furthest the phone's page can scroll when it was last drawn: its content height less its view (tests).
    #[cfg(test)]
    #[cfg_attr(not(feature = "measure"), allow(dead_code))]
    scroll_reach: f32,
    /// The Rooms page's button that sent the last command, if the last command came from it. A question about another app's session that follows
    /// is the page's only when this says so: the window's own Move and Line-in buttons send the same commands.
    rooms_origin: Option<super::phone_rooms::Key>,
    /// Which screen of the room the phone layout shows. It is not looked at by the wide layout and does not
    /// depend on the width, so turning the phone keeps the person where they were.
    nav: phone::Nav,
    /// The tab of the computer's window that is open, and the one whose folding parts were last set open.
    desk_tab: super::desktop::Tab,
    desk_opened: Option<super::desktop::Tab>,
    #[cfg(feature = "measure")]
    room: super::room::Room,
    /// The blind listening test and the seat map: their own parts of the measure section (#203).
    #[cfg(feature = "measure")]
    blind: super::blind::Blind,
    #[cfg(feature = "measure")]
    seats: super::seats::SeatsView,
}

/// The least a sound slider is worth next to its word and its number. With less room the word goes above its slider.
/// The least width of one of the Sound tab's two columns, and the space between them.
const DESK_COLUMN_LEAST: f32 = 240.0;
const DESK_COLUMN_GAP: f32 = 32.0;
/// The least a slider shrinks to. Below this a row would be useless, and the screen is too small for it anyway.
const SLIDER_MIN: f32 = 40.0;
/// The most presses of the phone's volume keys one turn of the window acts on. A held key or a burst of presses is
/// folded anyway; this keeps a pile-up (the window was busy, a stuck key) from becoming a big jump.
fn presses_per_turn(presses: i64) -> i64 {
    presses_per_burst(presses)
}

/// How long undo, a profile or "same level for every room" waits for a volume change that is still on its way.
const VOLUME_WAIT: Duration = Duration::from_secs(3);

/// The loop of a room we left: the next window waits for it to finish putting the sound back.
static LAST_LOOP: std::sync::Mutex<Option<Ending>> = std::sync::Mutex::new(None);

/// Measurements and blind tests of rooms we left, still putting the speaker back. Several can end at once, so a list.
static LEFT_RUNS: std::sync::Mutex<Vec<Ending>> = std::sync::Mutex::new(Vec::new());

/// Moves of the music of rooms we left. The person asked for the move, so choosing another room lets it run on; the program does not end
/// before it is over.
static LEFT_MOVES: std::sync::Mutex<Vec<Busy>> = std::sync::Mutex::new(Vec::new());

/// The work of scenes of rooms we left that is not over (their count of work). Ended ones are forgotten.
static LEFT_SCENES: std::sync::Mutex<Vec<Arc<AtomicUsize>>> = std::sync::Mutex::new(Vec::new());

/// What a command on other rooms said when it failed after its window was gone (the person chose another room): the next room shows it in its
/// status line. It is the failure's own text, never a notice from the speaker.
static LEFT_SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The failures nobody was there to hear, taken for the next room's status line.
pub fn take_left_said() -> Vec<String> {
    std::mem::take(&mut *LEFT_SAID.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Keep a sentence for the next room's status line: something that failed after its room was left.
pub(super) fn keep_left_said(text: String) {
    LEFT_SAID.lock().unwrap_or_else(|e| e.into_inner()).push(text);
}

/// The same, to show without taking (the window that waits to close has no room to put them in).
pub fn left_said() -> Vec<String> {
    LEFT_SAID.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The answer of a command goes to the room's status line. When that room is gone, a failure of a command on other rooms is kept for the
/// next one, with the name of the room it was for: a person who chose another room still has to hear that the rooms were not changed. A success
/// says nothing to nobody. `rooms_work` is the room the command was given in, for a command on other rooms.
fn say_to_window(tx: &Sender<Result<String, String>>, said: Result<String, String>, rooms_work: Option<&str>) {
    if let Err(std::sync::mpsc::SendError(Err(failed))) = tx.send(said) {
        if let Some(room) = rooms_work {
            keep_left_said(msg!("window-left-said", room = clean_text(room), said = failed));
        }
    }
}

/// What to check by hand while the window waits: the rooms when a command on other rooms runs, else the sound. A measurement or a restore says more.
fn waiting_for(measuring: bool, restoring: bool, rooms: bool) -> Waiting {
    if measuring {
        Waiting::Measuring
    } else if restoring {
        Waiting::Restoring
    } else if rooms {
        Waiting::Rooms
    } else {
        Waiting::Sound
    }
}

/// What to check by hand when a room we left still runs something.
pub fn left_waiting() -> Waiting {
    waiting_for(false, false, left_moves_pending() || left_scenes_pending())
}

/// Is a move of a room we left still running? Ended ones are forgotten.
fn left_moves_pending() -> bool {
    LEFT_MOVES.lock().is_ok_and(|mut l| {
        l.retain(|b| b.moving());
        !l.is_empty()
    })
}

/// Is a scene of a room we left still changing rooms?
fn left_scenes_pending() -> bool {
    LEFT_SCENES.lock().is_ok_and(|mut l| {
        l.retain(|n| n.load(Ordering::SeqCst) > 0);
        !l.is_empty()
    })
}

/// A thread of a part we let go of (a fade, a climb) that is still putting the volume back: the window does not wait for it, and
/// the way out of the program does (the same list as the measurements). Nothing on the drawing thread joins a thread.
pub(super) fn finish_in_background(thread: thread::JoinHandle<()>) {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let _ = thread.join();
        let _ = tx.send(());
    });
    if let Ok(mut runs) = LEFT_RUNS.lock() {
        runs.push(Ending::new(rx));
    }
}

/// The two lists above belong to the whole process, so the tests that look at them take turns.
#[cfg(test)]
pub(super) fn endings_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether everything we left is back within `wait` (another test may leave something for a moment too).
#[cfg(test)]
pub(super) fn all_back_within(wait: Duration) -> bool {
    let end = Instant::now() + wait;
    loop {
        if !last_loop_pending() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// "Close anyway" was chosen: nothing waits for the speaker any more, anywhere.
static QUIT_ANYWAY: AtomicBool = AtomicBool::new(false);

/// Is the loop of a room we left still putting the sound back?
pub fn last_loop_pending() -> bool {
    LAST_LOOP.lock().is_ok_and(|l| l.as_ref().is_some_and(|e| !e.is_done())) || left_runs_pending() || left_moves_pending()
}

/// Is a measurement or blind test of a room we left still putting the speaker back? Ended ones are forgotten.
fn left_runs_pending() -> bool {
    LEFT_RUNS.lock().is_ok_and(|mut l| {
        l.retain(|e| !e.is_done());
        !l.is_empty()
    })
}

/// The last chance: wait up to `wait` for the loop of a room we left, unless the person said to close anyway.
pub fn wait_last_loop(wait: Duration) {
    if QUIT_ANYWAY.load(Ordering::SeqCst) {
        return;
    }
    let end = Instant::now() + wait;
    if let Ok(l) = LAST_LOOP.lock() {
        if let Some(e) = l.as_ref() {
            e.wait(wait);
        }
    }
    if let Ok(l) = LEFT_RUNS.lock() {
        for e in l.iter() {
            e.wait(end.saturating_duration_since(Instant::now()));
        }
    }
    let moves = LEFT_MOVES.lock().map(|l| l.clone()).unwrap_or_default();
    for b in moves.iter().filter(|b| b.moving()) {
        b.finish_move(end.saturating_duration_since(Instant::now()));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // no speaker any more: the phone's volume keys are the phone's again
        keys::set_ours(false, None);
        back::set_can_go_back(false, None);
        // the window stays free: the loop puts the sound back on its own thread
        // one way out for every room we leave: a measurement or blind test is told to stop here, whatever dropped the session
        // (another room, a lost speaker, the window closing), and puts the speaker back on its own thread
        #[cfg(feature = "measure")]
        if let Ok(mut runs) = LEFT_RUNS.lock() {
            runs.extend(self.room.hand_over().into_iter().chain(self.blind.hand_over()).map(Ending::new));
        }
        // a scene that runs is let finish too, and the way out of the program waits for it
        if let Some(scene) = self.scenes.hand_over() {
            finish_in_background(scene);
            if let Ok(mut left) = LEFT_SCENES.lock() {
                left.push(self.scenes.busy_count());
            }
        }
        if let (true, Ok(mut moves)) = (self.busy.moving(), LEFT_MOVES.lock()) {
            moves.push(self.busy.clone());
        }
        let leaving = self
            .autopilot
            .take()
            .map(|h| Ending::new(h.release()))
            .or_else(|| self.retiring.take())
            .or_else(|| self.ceiling_loop.take().map(|h| Ending::new(h.release())));
        if let (Some(rx), Ok(mut last)) = (leaving, LAST_LOOP.lock()) {
            *last = Some(rx);
        }
    }
}

/// A second question never replaces the first: the first stays, and the new one is dropped. True when it was dropped.
fn keep_first<T>(open: &mut Option<T>, new: T) -> bool {
    if open.is_some() {
        return true;
    }
    *open = Some(new);
    false
}

/// The line shown while the speaker can't be reached. When a measurement or a test is running, it also says what leaving the room does to it.
fn lost_line(lost: &str, measuring: bool) -> String {
    if measuring {
        format!("{lost} {}", msg!("window-lost-measuring"))
    } else {
        lost.to_string()
    }
}

/// Draw a part greyed out, with the hint under it, while an announcement holds the room (#223).
fn while_held(ui: &mut egui::Ui, held: bool, part: impl FnOnce(&mut egui::Ui)) {
    ui.add_enabled_ui(!held, part);
    if held {
        ui.label(prose_sized(msg!("window-announcing-hold"), 12.0).color(MUTED));
    }
}

/// What a volume change may do: None while an announcement holds the room (the speaker is not asked at all), else
/// what the thread that sends volume changes says.
fn volume_gate(held: bool, ready: impl FnOnce() -> Ready) -> Option<Ready> {
    if held {
        None
    } else {
        Some(ready())
    }
}

/// Are the phone's volume keys ours? While a speaker is shown and nothing else is changing its volume: not during a
/// measurement, the window closing or an announcement.
fn keys_ours(has_speaker: bool, closing: bool, measuring: bool, announcing: bool) -> bool {
    has_speaker && !closing && !measuring && !announcing
}

/// What the desk page keeps of its last frame (for the line under the tabs), one per page.
#[derive(Clone, Copy, Debug)]
pub(super) struct PageSeen {
    /// The height of the page's view.
    pub high: f32,
    /// Where the page was scrolled to.
    pub offset: f32,
    /// How far above the bottom of the view the lowest control wholly in view ended.
    pub slack: f32,
    /// How much of the window the line took.
    pub line: f32,
    /// The place before the first line came, while a line is up (-1 when there is none).
    pub base: f32,
    /// Where the page is being moved to, until it is there (-1 when it is not moving).
    pub aim: f32,
    /// The height of the page's content.
    pub content: f32,
}

impl Session {
    pub fn start(ctx: &egui::Context, player: Player) -> Session {
        // in the demo the speaker is made up, and nothing listens for its notices
        let (sp, events): (Arc<dyn Device>, Arc<dyn Events>) = if crate::adapters::demo::active() {
            (crate::adapters::demo::shared_speaker(), Arc::new(crate::adapters::demo::DemoEvents))
        } else {
            // a test that gets here has no demo and no switch against the network: it would search, connect and listen on a real network
            #[cfg(test)]
            assert!(crate::adapters::demo::network_off(), "a test starts a real speaker only with SONOSTUNE_NO_NETWORK set: use Session::start_offline");
            let events = Arc::new(UpnpEvents::new(&player.address));
            (Arc::new(UpnpSpeaker::new(player.clone())), events)
        };
        Session::start_with(ctx, player, sp, events)
    }

    /// A session that is not the demo (its rooms menu, its history and its More tab are those of a real speaker) on the made-up speaker:
    /// nothing in it can search, connect or listen, with or without `SONOSTUNE_NO_NETWORK` (tests).
    #[cfg(test)]
    pub(super) fn start_offline(ctx: &egui::Context, player: Player) -> Session {
        Session::start_with(ctx, player, crate::adapters::demo::shared_speaker(), Arc::new(crate::adapters::demo::DemoEvents))
    }

    fn start_with(ctx: &egui::Context, player: Player, sp: Arc<dyn Device>, events: Arc<dyn Events>) -> Session {
        // a new room is a new thing on the screen, not a change of the old one: no slider glides from the last room's value
        crate::ui::gui::motion::everything_at_its_end(ctx);
        // the phone may show a media notification for this speaker (no effect on a computer)
        crate::app::find::speaker_chosen(&player);
        // a new room's first screen is just there
        transitions::forget(ctx);
        let uuid_now = player.uuid.clone();
        let live = Live::start(events);
        let strip = Strip::start(ctx, sp.clone(), &live);
        let alarms = Alarms::start(ctx, sp.clone());
        let favourites = Favourites::start(ctx, sp.clone());
        let demo_now = crate::adapters::demo::active();
        let scenes = Scenes::start(ctx, sp.clone(), store(), if demo_now { Arc::new(|_| Box::new((*crate::adapters::demo::shared_speaker()).clone())) } else { Arc::new(|p| Box::new(UpnpSpeaker::new(p))) }, demo_now);
        let announcer = Announcer::start(ctx, sp.clone());
        let history = History::start(ctx);
        let music = Music::start(ctx, sp.clone());
        let queue_panel = QueuePanel::start(ctx, sp.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let listing = Arc::new(AtomicBool::new(false));
        let sharing = Arc::new(AtomicUsize::new(0));
        let (ask_tx, ask_rx) = channel::<QueueAsk>();
        let (session_tx, session_rx) = channel::<SessionAsk>();
        let (restore_tx, restore_rx) = channel::<RestoreAsk>();
        let backup = backup_flow::Flow::new();
        let backup_tx = backup.sender();
        let (state_tx, state_rx) = channel();
        let (levels_tx, levels_rx) = channel();
        let (status_tx, status_rx) = channel();
        let (rooms_done_tx, rooms_done_rx) = channel();
        let (offer_tx, offer_rx) = channel::<crate::app::gather_window::Offer>();
        #[cfg(test)]
        let offer_tx_kept = offer_tx.clone();
        // a profile that was applied, by name: the phone says so on Playing (never read from the status text)
        let (profile_tx, profile_rx) = channel::<(String, String, u64, Option<String>)>();
        let (rooms_tx, rooms_rx) = channel();
        let (line_in_tx, line_in_rx) = channel();
        let (cmd_tx, cmd_rx) = channel::<(u64, Cmd)>();
        // volume has its own thread: a slider, plus and minus and the phone's keys never wait behind a song or a queue
        let (volume_tx, volume_rx) = channel::<Done>();
        // a tap on muted that did not bring the sound back
        let (still_muted_tx, still_muted_rx) = channel::<()>();
        let (mute_done_tx, mute_done_rx) = channel::<(bool, bool)>();
        let volume = {
            let (sp, ctx) = (sp.clone(), ctx.clone());
            Keeper::new(move |gauge| {
                let (tx, ctx) = (volume_tx.clone(), ctx.clone());
                VolumeActor::start_with(gauge, sp.clone(), store(), move |done| {
                    let _ = tx.send(done);
                    ctx.request_repaint();
                })
            })
        };
        let settle = volume.gauge();
        let (auto_say, auto_rx) = channel::<Result<String, String>>();
        let status_fwd = status_tx.clone();
        // nothing runs, and nothing is said, for someone who never switched it on
        // a loop from the room we just left may still be putting its sound back: wait for it first
        let after = LAST_LOOP.lock().ok().and_then(|mut l| l.take());
        let (autopilot, retiring) = if store().load_auto().is_ok_and(|f| f.on) {
            (launch_autopilot(&sp, &live, &auto_say, ctx, after.map(Ending::into_receiver)), None)
        } else {
            (None, after)
        };
        // a run that was killed left a note: put the speaker back now, off the window's thread (the loop does it itself when it runs)
        if autopilot.is_none() {
            let (sp, say, ctx) = (sp.clone(), status_tx.clone(), ctx.clone());
            thread::spawn(move || {
                use crate::app::recover::Looked;
                // a clock rule on the phone switched this room and its time is still on: that is not a dead run's leftover (#88)
                let store = store();
                if clock::holds(&*store, &sp.player().uuid, local_minute()) {
                    return;
                }
                // a clock rule's profile whose time is over (or whose rule was taken out) is put back now, never started late
                match clock::put_back_if_over(&*sp, &*store, local_minute(), crate::app::recover::unix_now()) {
                    clock::Outcome::PutBack(m) => {
                        let _ = say.send(Ok(m));
                        ctx.request_repaint();
                        return;
                    }
                    clock::Outcome::Problem(m) | clock::Outcome::Away(m) | clock::Outcome::Busy(m) => {
                        let _ = say.send(Err(m));
                        ctx.request_repaint();
                        return;
                    }
                    _ => {}
                }
                match crate::app::recover::recover(&*sp, &*store) {
                    // a speaker that is not back is a problem, not news
                    Looked::Said(m) => {
                        let _ = say.send(Ok(m));
                        ctx.request_repaint();
                    }
                    Looked::Stuck(m) | Looked::LockFailed(m) => {
                        let _ = say.send(Err(m));
                        ctx.request_repaint();
                    }
                    Looked::Nothing | Looked::Busy => {}
                }
            });
        }

        // rooms are waiting to be started again by "resume what I paused": read again on every round of the reader,
        // so a `pause --all` or `resume --all` from the command line shows up too
        let busy = Busy::default();
        let paused_any = Arc::new(AtomicBool::new(pause_all::waiting(&*store(), crate::app::recover::unix_now())));
        let ceiling_seen = Arc::new(std::sync::atomic::AtomicI64::new(ceiling::standing(&*store(), &uuid_now).ok().flatten().unwrap_or(0)));
        {
            let (sp, stop, ctx, paused_any, ceiling_seen, uuid_now) = (sp.clone(), stop.clone(), ctx.clone(), paused_any.clone(), ceiling_seen.clone(), uuid_now.clone());
            let (wake_tx, wake_rx) = channel::<()>();
            live.wake_on(wake_tx);
            let pace = live.pace();
            thread::spawn(move || {
                let mut round = 0u32;
                let looking = Arc::new(AtomicBool::new(false));
                // which rooms have a line-in: kept between lookups, so a room is asked once
                let known = Arc::new(std::sync::Mutex::new(line_in::LineIns::default()));
                while !stop.load(Ordering::SeqCst) {
                    // the rooms change rarely: look every 9 s, not every read. A lookup can take
                    // seconds when the speaker is slow, so it runs on its own thread and a round
                    // is skipped while the last one is still going.
                    if round.is_multiple_of(6) && !looking.swap(true, Ordering::SeqCst) {
                        let (me, tx, line_tx, looking, known) = (sp.player().clone(), rooms_tx.clone(), line_in_tx.clone(), looking.clone(), known.clone());
                        thread::spawn(move || {
                            if let Ok(list) = rooms_on_network(&me.address) {
                                let _ = tx.send(list.clone());
                                let found = line_in::rooms_with_line_in(&list, &me, &|p| Box::new(UpnpSpeaker::new(p)), &mut known.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
                                let _ = line_tx.send(found);
                            }
                            looking.store(false, Ordering::SeqCst);
                        });
                    }
                    round = round.wrapping_add(1);
                    let read = sp.read();
                    // the group's levels are asked only for a room that plays with others: a room alone costs nothing
                    let grouped = read.as_ref().is_ok_and(|st| !st.grouped_with.is_empty());
                    if state_tx.send(read.map_err(|e| super::Trouble::of(&*e))).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    if levels_tx.send(if grouped { volume::levels(&*sp) } else { None }).is_err() {
                        break;
                    }
                    paused_any.store(pause_all::waiting(&*store(), crate::app::recover::unix_now()), Ordering::SeqCst);
                    ceiling_seen.store(ceiling::standing(&*store(), &uuid_now).map_or(-1, |c| c.unwrap_or(0)), Ordering::SeqCst);
                    ctx.request_repaint();
                    match wake_rx.recv_timeout(pace.every(Duration::from_millis(1500))) {
                        // a burst of notices is one read
                        Ok(()) => while wake_rx.try_recv().is_ok() {},
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        }
        {
            let (sp, ctx, listing, sharing, paused_any, busy) = (sp.clone(), ctx.clone(), listing.clone(), sharing.clone(), paused_any.clone(), busy.clone());
            thread::spawn(move || {
                // a worker that ends (or panics) with a command still in its queue leaves nothing to wait for
                let cmd_rx = Inbox { rx: cmd_rx, _after: busy.worker_done() };
                let store = store();
                // whatever file is playing; replacing it stops the old one
                let mut serving: Option<Box<dyn Served>> = None;
                // the list that is playing, asked about once a second
                let mut list: Option<ListPlayer> = None;
                // lists in the speaker's queue that we keep serving; each is asked about once a second too
                // each with the room it was sent to: the one that leads the group, when the room we picked is a member
                let mut queues: Vec<(QueuePlayer, Arc<dyn Device>)> = Vec::new();
                // the room the list plays on, which is watched and stopped
                let mut list_sp = sp.clone();
                let mut asked = Instant::now();
                loop {
                    let cmd = if list.is_some() || !queues.is_empty() {
                        match cmd_rx.rx.recv_timeout(Duration::from_millis(500)) {
                            Ok(c) => Some(c),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match cmd_rx.rx.recv() {
                            Ok(c) => Some(c),
                            Err(_) => break,
                        }
                    };
                    // `made` is the number of the change the command was made with: a profile's answer carries it back
                    let Some((made, cmd)) = cmd else {
                        if asked.elapsed() >= Duration::from_secs(1) {
                            asked = Instant::now();
                            if let Some(l) = list.as_mut() {
                                let step = l.poll(&*list_sp, &LocalServer, Instant::now());
                                finish_step(step, &mut list, &listing, &status_tx, &ctx);
                            }
                            poll_queues(&mut queues, &sharing, &status_tx, &ctx);
                        }
                        continue;
                    };
                    let mut applied = if let Cmd::Profile(n) = &cmd { Some(n.clone()) } else { None };
                    let rooms_key = rooms_key_of(&cmd);
                    // a command on other rooms counts as running until it is over, so the window waits for it instead of ending the program in the middle
                    let _rooms_work = rooms_key.as_ref().map(|_| busy.move_done());
                    let unmuting = matches!(cmd, Cmd::Unmute);
                    let mute_asked = match cmd {
                        Cmd::Mute => Some(true),
                        Cmd::Unmute => Some(false),
                        _ => None,
                    };
                    // the identity of the undo step a profile made: the notice's Undo is for that step and no other
                    let mut step_made: Option<String> = None;
                    // (the commands of the Rooms page answer for their button, however the work ends)
                    let res = match cmd {
                        Cmd::PlayList(path) => {
                            serving = None;
                            list = None;
                            listing.store(false, Ordering::SeqCst);
                            let started = playlist::load(&path, None).and_then(|found| {
                                let left = found.left_out();
                                let (lead, who) = direct(&sp)?;
                                let together = who.playing(&path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                                ListPlayer::start(&*lead, &LocalServer, found.tracks, Instant::now()).map(|(l, first)| (l, first, left, lead, together))
                            });
                            started.map(|(l, first, left, lead, together)| {
                                (list, list_sp) = (Some(l), lead);
                                listing.store(true, Ordering::SeqCst);
                                asked = Instant::now();
                                [first.say(), left, together].into_iter().flatten().collect::<Vec<_>>().join(". ")
                            })
                        }
                        Cmd::Queue(path, mode, agreed) => playlist::load(&path, None)
                            .and_then(|found| {
                                let (lead, who) = direct(&sp)?;
                                let together = who.queue().or_else(|| who.playing(&path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                                if mode == Mode::Replace && !agreed {
                                    if let Some(replacing) = queue::prepare(&*lead, mode, false)? {
                                        let _ = ask_tx.send(QueueAsk { path: path.clone(), notice: replacing.notice() });
                                        return Ok(None);
                                    }
                                }
                                let left = found.left_out();
                                let q = queue::load(&*lead, &LocalServer, &FileTags, &found.tracks, mode)?;
                                let said = q.started();
                                if mode == Mode::Replace {
                                    // the queue is ours now: what played before is gone, and so are the old lists
                                    (serving, list, queues) = (None, None, Vec::new());
                                    listing.store(false, Ordering::SeqCst);
                                }
                                queues.push((q, lead));
                                sharing.store(queues.len(), Ordering::SeqCst);
                                asked = Instant::now();
                                Ok(Some([Some(said), together, left, Some(msg!("window-sharing"))].into_iter().flatten().collect::<Vec<_>>().join(" ")))
                            })
                            .map(Option::unwrap_or_default),
                        Cmd::StopSharing => {
                            let said = queues.iter_mut().map(|(q, _)| q.stop_sharing()).next();
                            queues.clear();
                            sharing.store(0, Ordering::SeqCst);
                            Ok(said.unwrap_or_default())
                        }
                        Cmd::NextTrack | Cmd::PreviousTrack => match list.as_mut() {
                            Some(l) => {
                                let now = Instant::now();
                                let step = if matches!(cmd, Cmd::NextTrack) { l.next(&*list_sp, &LocalServer, now) } else { l.previous(&*list_sp, &LocalServer, now) };
                                asked = Instant::now();
                                finish_step(step, &mut list, &listing, &status_tx, &ctx);
                                continue;
                            }
                            None => Ok(String::new()),
                        },
                        Cmd::Set(s, v, undoable) => control::change(&*sp, &*store, s, v, undoable),
                        // "Tried it" is said only once the write went through
                        #[cfg(feature = "measure")]
                        Cmd::TrySuggestion(s) => crate::app::suggest::try_it(&*sp, &*store, &s).map(|done| msg!("window-suggest-tried", change = done)),
                        Cmd::LevelAll(v) => {
                            settle.once_settled(VOLUME_WAIT, || volume::set(&*sp, &*store, v, volume::Way::LevelAll, true))
                        }
                        // after a volume change that is still on its way: it carries its own unmute
                        Cmd::Unmute => settle.once_settled(VOLUME_WAIT, || mute::set(&*sp, &*store, false, volume::Way::Group)),
                        Cmd::Mute => settle.once_settled(VOLUME_WAIT, || mute::set(&*sp, &*store, true, volume::Way::Group)),
                        Cmd::Profile(n) => {
                            settle.once_settled(VOLUME_WAIT, || {
                                control::apply_profile_step(&*sp, &*store, &n).map(|done| {
                                    step_made = done.step;
                                    // nothing in it is used any more: what was said is an ordinary line, and no notice says the sound changed
                                    if !done.applied {
                                        applied = None;
                                    }
                                    done.said
                                })
                            })
                        }
                        Cmd::Save(n) => control::save_profile_in_window(&*sp, &*store, &n),
                        Cmd::Remove(n) => control::remove_profile(&*store, &n),
                        Cmd::Import(text, name) => share::import(Some(&*sp), &*store, &text, Some(&name)),
                        Cmd::ImportOver(text, name) => share::import_over(Some(&*sp), &*store, &text, &name),
                        Cmd::BackUp(_) | Cmd::PlanRestore(_) if crate::adapters::demo::active() => Err(crate::app::ports::SaidNo(msg!("demo-no-backup")).into()),
                        Cmd::BackUp(folder) => rooms_on_network(&sp.player().address)
                            .map_err(|_| msg!("window-cant-see-rooms").into())
                            .and_then(|players| House::new(players).back_up(&new_file_in(&folder))),
                        Cmd::PlanRestore(path) => plan_restore(&*sp, &path, &restore_tx),
                        Cmd::PhoneBackUp => backup_flow::make_and_pick(&*sp, &backup_tx),
                        Cmd::PlanRestoreText(text) => backup_flow::plan_picked(&*sp, &text, &restore_tx, &backup_tx),
                        Cmd::PutBack(players, plan, stop) => {
                            // a measurement may have started since the dialog came up: it owns the room. The stopper
                            // checks again before every step, and closing the window presses it.
                            run_put_back(&busy, crate::adapters::demo::active(), crate::app::phone_voice::phone().map(|p| &**p), || House::new(players).put_back(&plan, &stop))
                        },
                        // a volume change still on its way must not land on top of the undo
                        Cmd::Undo => {
                            settle.once_settled(VOLUME_WAIT, || control::undo(&*sp, &*store))
                        }
                        // the notice's Undo: only if the saved step is still the one the profile made
                        Cmd::UndoStep(step) => {
                            settle.once_settled(VOLUME_WAIT, || control::undo_step(&*sp, &*store, step.as_deref()))
                        }
                        cmd @ (Cmd::Group(_) | Cmd::Move(..) | Cmd::MoveHere(..) | Cmd::LineIn(..)) => {
                            answer_rooms(&rooms_done_tx, rooms_key.clone(), || rooms_command_for_real(&*sp, &*store, &session_tx, &busy.move_stop, cmd))
                        }
                        Cmd::Ungroup => answer_rooms(&rooms_done_tx, rooms_key.clone(), || grouping::ungroup(&*sp)),
                        cmd @ (Cmd::Gather(_) | Cmd::GatherAnyway(_) | Cmd::Dissolve) => answer_rooms(&rooms_done_tx, rooms_key.clone(), || gather_command_for_real(&*sp, &*store, &offer_tx, &busy.move_stop, cmd)),
                        Cmd::Ceiling(level) => ceiling::set(&*sp, &*store, level, if cfg!(target_os = "android") { ceiling::Via::Phone } else { ceiling::Via::Window }),
                        Cmd::PauseAll | Cmd::ResumeAll => answer_rooms(&rooms_done_tx, rooms_key.clone(), || {
                            let said = everywhere(&*sp, if matches!(cmd, Cmd::PauseAll) { pause_all::Which::Pause } else { pause_all::Which::Resume });
                            paused_any.store(pause_all::waiting(&*store, crate::app::recover::unix_now()), Ordering::SeqCst);
                            said
                        }),
                        Cmd::PlayLink(text) => web::prepare(&WebLinks, &text).and_then(|ready| {
                            direct(&sp).and_then(|(lead, who)| {
                                web::start(&*lead, &ready)?;
                                // the speaker takes it from the internet now: nothing of ours is served for it
                                (serving, list) = (None, None);
                                listing.store(false, Ordering::SeqCst);
                                Ok(who.playing(&ready.title).unwrap_or_else(|| msg!("window-playing-name", name = ready.title.as_str())))
                            })
                        }),
                        Cmd::PlayShared(thing) => direct(&sp).and_then(|(lead, who)| {
                            let files = crate::app::incoming::files();
                            // what plays from here now is let go only when the new file is open and its size is fine, just before it is read,
                            // so a share that fails leaves the music alone and two files are never held at once. A failure that another try can
                            // pass on puts the share back for the question; one that can't is forgotten and its error stays.
                            match crate::app::incoming::play_or_keep(&*lead, &LocalServer, &WebLinks, files.as_deref(), thing, &mut || serving = None)? {
                                crate::app::incoming::Played::Link { title } => {
                                    // the speaker takes it from the internet now: nothing of ours is served for it
                                    (serving, list) = (None, None);
                                    listing.store(false, Ordering::SeqCst);
                                    Ok(who.playing(&title).unwrap_or_else(|| msg!("window-playing-name", name = title.as_str())))
                                }
                                crate::app::incoming::Played::File { served, title } => {
                                    list = None;
                                    listing.store(false, Ordering::SeqCst);
                                    serving = Some(served);
                                    Ok(who.playing(&title).unwrap_or_else(|| msg!("window-playing-name", name = title.as_str())))
                                }
                            }
                        }),
                        Cmd::Play(path) => direct(&sp).and_then(|(lead, who)| {
                            play_file(&*lead, &LocalServer, &path).map(|served| {
                                list = None;
                                listing.store(false, Ordering::SeqCst);
                                serving = Some(served);
                                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                who.playing(&name).unwrap_or_else(|| msg!("window-playing-name", name = name.as_str()))
                            })
                        }),
                    };
                    if unmuting && res.is_err() {
                        let _ = still_muted_tx.send(());
                    }
                    if let Some(muted) = mute_asked {
                        let _ = mute_done_tx.send((muted, res.is_ok()));
                    }
                    match (res, applied) {
                        // a profile that applied: its name and what was said, for the status line (as always) and the notice on Playing
                        (Ok(said), Some(name)) => {
                            let _ = profile_tx.send((name, said, made, step_made));
                        }
                        (res, _) => say_to_window(&status_tx, res.map_err(|e| control::window_text(&*e)), rooms_key.is_some().then(|| sp.player().room.as_str())),
                    }
                    ctx.request_repaint();
                }
            });
        }

        let shot = std::env::var_os("SONOSTUNE_SHOT").is_some();
        Session {
            sp,
            state: None,
            read_mute: false,
            lost: None,
            broken: false,
            closing: false,
            quit_asked: false,
            state_rx,
            levels_rx,
            levels: None,
            levels_seen: false,
            group_mirror: 0,
            room_mirror: BTreeMap::new(),
            volume,
            volume_rx,
            still_muted_rx,
            mute_done_rx,
            mute_hold: None,
            key_limit: store().load_key_limit(),
            language_saved: if crate::adapters::demo::active() { None } else { FileStore::open().saved_language() },
            expert: expert_at_start(crate::adapters::demo::active(), &FileStore::open(), shot && std::env::var("SONOSTUNE_LOOK").is_ok_and(|v| v.split(',').any(|w| w.trim() == "expert"))),
            settings: FileStore::open(),
            ceiling: ceiling::standing(&*store(), &uuid_now).ok().flatten(),
            ceiling_seen,
            ceiling_edit: Instant::now() - Duration::from_secs(60),
            status_rx,
            profile_rx,
            auto_rx,
            #[cfg(feature = "tray")]
            remote_login: super::remote_login::LoginSwitch::new(crate::adapters::demo::active(), status_fwd.clone(), {
                let ctx = ctx.clone();
                Arc::new(move || ctx.request_repaint())
            }),
            #[cfg(feature = "tray")]
            remote_keys: super::remote_keys::KeysSwitch::new(store(), status_fwd.clone()),
            status_fwd,
            #[cfg(test)]
            keep_pending: false,
            notice: None,
            tv_check_open: false,
            looks: if shot { std::env::var("SONOSTUNE_LOOK").map(|v| v.split(',').map(|w| w.trim().to_string()).collect()).unwrap_or_default() } else { Vec::new() },
            picture_rooms_open: false,
            picture_no_tv: false,
            rooms_working: None,
            rooms_done: rooms_done_rx,
            gather_offer_rx: offer_rx,
            gather_offer: None,
            #[cfg(test)]
            gather_offer_tx: offer_tx_kept,
            gather_ticked: Vec::new(),
            rooms_rx,
            rooms: Vec::new(),
            line_in_rx,
            line_in_rooms: Vec::new(),
            rooms_page: super::phone_rooms::Watch::new(),
            cmd_tx,
            changes: 0,
            #[cfg(test)]
            hold_reads: false,
            #[cfg(test)]
            sent_keys: Vec::new(),
            #[cfg(test)]
            paused_pretended: None,
            paused_any,
            busy,
            restore_stop: Arc::new(crate::app::backup::Stopper::default()),
            close_order: CloseOrder::default(),
            stop,
            listing,
            sharing,
            ask_rx,
            asking: None,
            session_rx,
            session_asking: None,
            restore_rx,
            backup,
            restoring: None,
            status: None,
            strip,
            alarms,
            favourites,
            scenes,
            scenes_read_at: 0,
            announcer,
            history,
            music,
            queue_panel,
            live,
            live_note: None,
            strip_said: None,
            mirror: State::default(),
            pending: BTreeMap::new(),
            last_sent: None,
            last_edit: Instant::now() - Duration::from_secs(10),
            synced: false,
            saved: saved_profiles(),
            changed: changed_built_ins(),
            builtin_asking: Default::default(),
            import_waiting: String::new(),
            import_name_waiting: String::new(),
            save_name_waiting: String::new(),
            removing: Default::default(),
            rule_asking: Default::default(),
            check_page: None,
            remove_refused: None,
            picture_asked: false,
            new_name: String::new(),
            tag_for: None,
            shared_text: String::new(),
            shared_code: None,
            import_text: String::new(),
            import_name: String::new(),
            link: String::new(),
            version: super::version::VersionCheck::new(),
            auto_file: store().load_auto().unwrap_or_default(),
            auto_version: store().auto_version(),
            auto_checked: Instant::now(),
            auto_store: store(),
            auto_say,
            auto_trigger: Trigger::Tv,
            auto_from: String::new(),
            auto_to: String::new(),
            auto_profile: String::new(),
            auto_what: AutoWhat::Profile,
            auto_rooms: String::new(),
            auto_regroup: false,
            auto_light: None,
            auto_lock: None,
            auto_play: String::new(),
            auto_volume: String::new(),
            auto_ceiling: String::new(),
            auto_more_forced: false,
            autopilot,
            ceiling_loop: None,
            ceiling_retry: Instant::now(),
            service_on: false,
            service_room: None,
            service_left: Vec::new(),
            service_left_at: None,
            service_left_failed: None,
            service_seen: Instant::now() - Duration::from_secs(60),
            rules_retry: Instant::now(),
            auto_refused: false,
            held: None,
            hold_minutes: 120,
            clock_missed: Vec::new(),
            retiring,
            rooms_to_top: false,
            #[cfg(test)]
            scrolled_to: 0.0,
            #[cfg(test)]
            scroll_reach: 0.0,
            rooms_origin: None,
            scroll: std::env::var("SONOSTUNE_SCROLL").ok().filter(|_| shot).and_then(|v| v.parse().ok()),
            nav: picture_nav(shot),
            // the same words pick the computer's tab (the pages under More are in the tab More)
            desk_tab: super::desktop::Tab::for_screen(picture_nav(shot).screen()),
            desk_opened: None,
            #[cfg(feature = "measure")]
            room: super::room::Room::load(),
            #[cfg(feature = "measure")]
            blind: Default::default(),
            #[cfg(feature = "measure")]
            seats: Default::default(),
        }
    }

    /// Keep the language choice in this folder, not the person's settings folder (tests).
    #[cfg(test)]
    pub(super) fn keep_settings_in(&mut self, dir: &std::path::Path) {
        self.settings = FileStore::at(dir);
    }

    /// The computer's tab that is open (tests).
    #[cfg(test)]
    pub(super) fn desk_tab(&self) -> super::desktop::Tab {
        self.desk_tab
    }

    /// Open a tab of the computer's window (tests).
    #[cfg(test)]
    pub(super) fn open_tab(&mut self, tab: super::desktop::Tab) {
        self.desk_pick(tab);
    }

    /// The phone screen a test wants drawn.
    #[cfg(test)]
    pub fn open_screen(&mut self, screen: phone::Screen) {
        self.nav.start_at(screen);
        self.desk_tab = super::desktop::Tab::for_screen(screen);
    }

    /// The window asks about a session another app plays before a move here from that room (tests).
    #[cfg(test)]
    pub(super) fn ask_before_a_move_here(&mut self, from: &str) {
        self.session_asking = Some(SessionAsk { question: "Go on?".into(), then: Then::MoveHere(from.into()) });
    }

    /// How far the page was scrolled when it was last drawn (tests).
    #[cfg(test)]
    pub(super) fn scrolled_to(&self) -> f32 {
        self.scrolled_to
    }

    /// The furthest the phone's page could scroll when it was last drawn (tests).
    #[cfg(test)]
    #[cfg_attr(not(feature = "measure"), allow(dead_code))]
    pub(super) fn scroll_reach(&self) -> f32 {
        self.scroll_reach
    }

    /// The speaker has a TV input, or not, for a frame (tests).
    #[cfg(test)]
    pub(super) fn pretend_tv(&mut self, tv: bool) {
        self.pretend_state(|st| st.caps.tv = tv);
    }

    /// The Rooms page shows the list of rooms to play together with (tests).
    #[cfg(test)]
    pub(super) fn open_the_join_list(&mut self) {
        self.rooms_page.open = super::phone_rooms::Open { actions: true, menu: Some(super::phone_rooms::Menu::Join) };
    }

    /// A button of the window itself sends a command (tests).
    #[cfg(test)]
    pub(super) fn send_a_move_here_from_the_window(&mut self, from: &str) {
        self.send(Cmd::MoveHere(from.into(), false));
    }

    /// The wait for a button began this long ago (tests).
    #[cfg(test)]
    pub(super) fn rooms_wait_began(&mut self, ago: Duration) {
        if let Some((_, since)) = &mut self.rooms_working {
            *since = Instant::now() - ago;
        }
    }

    /// The person answered that question (tests).
    #[cfg(test)]
    pub(super) fn answer_the_session_question(&mut self, yes: bool) {
        self.session_answered(yes);
    }

    /// The button the Rooms page waits for (tests).
    #[cfg(test)]
    pub(super) fn rooms_waiting_key(&self) -> Option<super::phone_rooms::Key> {
        self.rooms_working.as_ref().map(|(w, _)| w.key.clone())
    }

    /// The answers that came from the worker are taken in (tests).
    #[cfg(test)]
    pub(super) fn rooms_answer(&mut self, key: super::phone_rooms::Key, worked: bool) {
        self.rooms_took(key, worked);
    }

    /// The page will go to the top the next time it is drawn (tests).
    #[cfg(test)]
    pub(super) fn rooms_goes_to_top(&self) -> bool {
        self.rooms_to_top
    }

    /// Scroll the page to this place the next time it is drawn: 0 is the start, a very large number the end (tests).
    #[cfg(test)]
    pub(super) fn scroll_to(&mut self, y: Option<f32>) {
        self.scroll = y;
    }

    /// Leave the navigation at a screen without moving the tab, as a window that was a phone a moment ago does (tests).
    #[cfg(test)]
    pub(super) fn leave_navigation_at(&mut self, screen: phone::Screen) {
        self.nav.start_at(screen);
    }

    /// The device has a voice to read a message with, or has none (tests).
    #[cfg(test)]
    pub(super) fn pretend_voice(&mut self, on: bool) {
        self.announcer.pretend_voice(on);
    }

    /// The tab whose first-time work was done last (tests).
    #[cfg(test)]
    pub(super) fn desk_opened(&self) -> Option<super::desktop::Tab> {
        self.desk_opened
    }

    /// The screen the phone shows (tests).
    #[cfg(test)]
    pub(super) fn screen(&self) -> phone::Screen {
        self.nav.screen()
    }

    /// The question before the queue is replaced with a folder is up, as the worker asks it when the queue has songs (tests).
    #[cfg(test)]
    pub(super) fn pretend_replace_question(&mut self) {
        self.asking = Some(QueueAsk { path: PathBuf::from("/no/such/folder"), notice: "This replaces the queue in Den (3 tracks).".into() });
    }

    /// Is the question before the queue is replaced up (tests)?
    #[cfg(test)]
    pub(super) fn replace_question_up(&self) -> bool {
        self.asking.is_some()
    }

    /// A question from another app's session is up (tests).
    #[cfg(test)]
    pub(super) fn pretend_asking(&mut self) {
        self.session_asking = Some(SessionAsk { question: "Go on?".into(), then: Then::Announce });
    }

    /// Change what the speaker last said (tests). Later reads are dropped, or the reader on its own thread could put the old
    /// state back before the next frame is drawn.
    #[cfg(test)]
    pub(super) fn pretend_state(&mut self, change: impl FnOnce(&mut crate::domain::State)) {
        self.hold_reads = true;
        if let Some(st) = &mut self.state {
            change(st);
            self.mirror = st.clone();
        }
    }

    /// The window has read this much of a speaker that is not the demo (tests). Later reads are dropped.
    #[cfg(test)]
    pub(super) fn pretend_read(&mut self, state: crate::domain::State) {
        self.hold_reads = true;
        self.state = Some(state);
    }

    /// The speaker plays, or does not, as far as the window shows (tests). Later reads are dropped.
    #[cfg(test)]
    pub(super) fn pretend_play(&mut self, play: crate::domain::Play) {
        self.hold_reads = true;
        self.strip.pretend_play(play);
    }

    /// The other rooms of the house, and the rooms this one plays together with (tests): the demo has one room.
    #[cfg(test)]
    pub(super) fn pretend_rooms(&mut self, others: &[&str], together: &[&str]) {
        self.rooms = others.iter().enumerate().map(|(i, r)| Player::new(&format!("192.0.2.{}", 20 + i), &format!("RINCON_TEST{i}"), r)).collect();
        self.pretend_state(|st| st.grouped_with = together.iter().map(|r| r.to_string()).collect());
    }

    /// The question about rooms that were left out is open (tests).
    #[cfg(test)]
    pub(super) fn pretend_gather_offer(&mut self, offer: crate::app::gather_window::Offer) {
        self.gather_offer = Some(offer);
    }

    /// The actions under this room's row are unfolded, as after a tap on the row (tests).
    #[cfg(test)]
    pub(super) fn open_rooms_actions(&mut self) {
        self.rooms_page.open.actions = true;
    }

    /// What the worker of this room sends an offer on (tests).
    #[cfg(test)]
    pub(super) fn gather_offer_sender(&self) -> Sender<crate::app::gather_window::Offer> {
        self.gather_offer_tx.clone()
    }

    /// Whether the question about rooms that were left out is open (tests).
    #[cfg(test)]
    pub(super) fn gather_offer_open(&self) -> bool {
        self.gather_offer.is_some()
    }

    /// How many times "Look again" made the Rooms page look (tests).
    #[cfg(test)]
    pub(super) fn rooms_looks_asked(&self) -> usize {
        self.rooms_page.forced
    }

    /// An announcement holds the room, as one that runs does (tests).
    #[cfg(test)]
    pub(super) fn pretend_announcing(&mut self, on: bool) {
        self.announcer.pretend_running(on);
    }

    /// Read the rules file again now, as the window does when its version changes (the demo's store has no version) (tests).
    #[cfg(test)]
    pub(super) fn read_rules_again(&mut self) {
        self.auto_file = self.auto_store.load_auto().unwrap_or_default();
    }

    /// Forget the report of Check my system, so the page makes it again (tests).
    #[cfg(test)]
    pub(super) fn forget_check_page(&mut self) {
        self.check_page = None;
    }

    /// Words typed on the Say page (tests).
    #[cfg(test)]
    pub(super) fn pretend_say_text(&mut self, text: &str) {
        self.announcer.pretend_text(text);
    }

    /// What the Say page is doing (tests).
    #[cfg(test)]
    pub(super) fn say_state(&self) -> super::announce::State {
        self.announcer.state()
    }

    /// A measurement runs, as far as the window can tell (tests).
    #[cfg(all(test, feature = "measure"))]
    pub(super) fn pretend_measuring(&mut self, on: bool) {
        self.room.pretend_running(on);
    }

    /// The measurement part and the blind test part, to start a run by hand (tests).
    #[cfg(all(test, feature = "measure"))]
    pub(super) fn runs_mut(&mut self) -> (&mut super::room::Room, &mut super::blind::Blind) {
        (&mut self.room, &mut self.blind)
    }

    /// The line under every tab says this (tests).
    #[cfg(test)]
    pub(super) fn pretend_status(&mut self, text: &str) {
        // (no text: no line)
        self.status = (!text.is_empty()).then(|| Status::action(Ok(text.to_string())));
    }

    /// The same for something that went wrong (tests).
    #[cfg(test)]
    pub(super) fn pretend_problem(&mut self, text: &str) {
        self.status = Some(Status::action(Err(text.to_string())));
    }

    /// The room's name as the page shows it (tests).
    #[cfg(test)]
    pub(super) fn room_name(&self) -> String {
        clean_text(&self.sp.player().room)
    }

    /// The line under the room (tests): a slow machine gets the "updates every 2 seconds" note in the middle of a test.
    #[cfg(test)]
    pub(super) fn forget_status(&mut self) {
        self.status = None;
        self.live_note = None;
    }

    /// Is `part` in the window with the switch as it is now? Every place that draws a part behind the switch asks this (see `expert.rs`).
    pub(super) fn shows(&self, part: super::expert::Extra) -> bool {
        super::expert::shown(part, self.expert)
    }

    /// A person pressed the switch "Expert settings": it works at once, is kept in the settings folder (the demo keeps nothing), and sends nothing
    /// to the speaker. Turning it off clears what the form for a new rule holds of the status light and the button lock, so they are not saved
    /// unseen; what runs (a measurement, a blind test, shared songs, rules) is not touched.
    pub(super) fn set_expert(&mut self, ctx: &egui::Context, on: bool) {
        self.expert = on;
        super::expert::set_in(ctx, on);
        if !on {
            self.auto_light = None;
            self.auto_lock = None;
            self.shared_text.clear();
            self.shared_code = None;
            // a wait for a tag has its Cancel behind the switch: it ends with it
            self.tag_for = None;
            if let Some(phone) = crate::app::tag::phone() {
                if crate::app::tag::Writing::from_code(phone.state()) == crate::app::tag::Writing::Waiting {
                    phone.cancel();
                }
            }
        }
        if !crate::adapters::demo::active() {
            if let Err(e) = self.settings.save_expert(on) {
                self.status = Some(Status::action(Err(e.to_string())));
            }
        }
        ctx.request_repaint();
    }

    /// A page of a part that is hidden (the switch went off in another window, or a picture asked for it) goes back to More. Not while a
    /// measurement or a blind test runs: those take the page over and keep their Stop in view.
    fn leave_hidden_page(&mut self) {
        let hidden = super::expert::extra_of(self.nav.screen()).is_some_and(|e| !self.shows(e));
        if hidden && !self.measuring() {
            self.nav.start_at(phone::Screen::More);
        }
    }

    /// Songs are being shared from this computer (`lists` of them), and a folder or a list is being played (`listing`): the More tab then has their buttons (tests).
    #[cfg(test)]
    pub(super) fn pretend_sharing(&mut self, lists: usize, listing: bool) {
        self.sharing.store(lists, Ordering::SeqCst);
        self.listing.store(listing, Ordering::SeqCst);
    }

    /// The rules of the Automatic tab, from their words (tests).
    #[cfg(test)]
    pub(super) fn pretend_rules(&mut self, rules: &[&[&str]]) {
        self.auto_file.rules = rules.iter().map(|words| crate::domain::auto::Rule::parse(words).expect("a rule")).collect();
    }

    /// The switch "Expert settings" is as it is (tests).
    #[cfg(test)]
    pub(super) fn expert(&self) -> bool {
        self.expert
    }

    /// Turn the switch on or off, as a person does it under More (tests: the same call, nothing else).
    #[cfg(test)]
    pub(super) fn pretend_expert(&mut self, on: bool) {
        self.expert = on;
    }

    /// Playing is made to look like a state the demo does not have (tests; the same words as SONOSTUNE_LOOK).
    #[cfg(test)]
    pub(super) fn pretend_looks(&mut self, looks: &[&str]) {
        self.looks = looks.iter().map(|l| l.to_string()).collect();
    }

    /// The scenes on the Rooms page as a look of a picture gives them (tests).
    #[cfg(test)]
    pub(super) fn pretend_scenes(&mut self, looks: &[&str]) {
        let looks: Vec<String> = looks.iter().map(|l| l.to_string()).collect();
        self.scenes.for_a_picture(&looks);
    }

    /// Is the list of scenes still being read (tests)?
    #[cfg(test)]
    pub(super) fn scenes_reading(&self) -> bool {
        self.scenes.busy()
    }

    /// A restore from start to end that adds this scene (tests).
    #[cfg(test)]
    pub(super) fn pretend_restore_that_adds(&mut self, scene: crate::domain::scene::Scene) {
        self.busy.begin_restore();
        let done = self.busy.restore_done();
        let mut all = store().load_scenes().unwrap();
        all.push(scene);
        store().save_scenes(&all).unwrap();
        drop(done);
    }

    /// Work on a scene that is not over until the answer is dropped (tests).
    #[cfg(test)]
    pub(super) fn pretend_scene_work(&self) -> super::scenes::Ticket {
        self.scenes.pretend_work()
    }

    /// The text in the name box of Save this sound (tests).
    #[cfg(test)]
    pub(super) fn pretend_name(&mut self, text: &str) {
        self.new_name = text.to_string();
    }

    /// Put a shared text and a name in the Import boxes and press Import (tests).
    #[cfg(test)]
    pub(super) fn pretend_import(&mut self, text: &str, name: &str) {
        (self.import_text, self.import_name) = (text.to_string(), name.to_string());
        self.import_pressed();
    }

    /// A profile came in through a link or a scan and was said yes to (tests).
    #[cfg(test)]
    pub(super) fn pretend_shared(&mut self, text: &str) {
        self.import_text(text.to_string(), String::new());
    }

    /// Type a text in the Import box without pressing Import (tests).
    #[cfg(test)]
    pub(super) fn type_in_import_box(&mut self, text: &str) {
        self.import_text = text.to_string();
    }

    /// The shared profile that waits behind the question about a built-in name (tests).
    #[cfg(test)]
    pub(super) fn shared_waiting(&self) -> &str {
        &self.import_waiting
    }

    /// What is in the Import boxes: the text and the name (tests).
    #[cfg(test)]
    pub(super) fn import_boxes(&self) -> (&str, &str) {
        (&self.import_text, &self.import_name)
    }

    /// What is in the name box of Save this sound (tests).
    #[cfg(test)]
    pub(super) fn name_box(&self) -> &str {
        &self.new_name
    }

    /// The built-in profiles that have your own sound, as the window last read them (tests).
    #[cfg(test)]
    pub(super) fn pretend_changed(&mut self, names: &[&str]) {
        self.changed = names.iter().map(|n| n.to_string()).collect();
    }

    /// Put up the question about putting the original of one of the four back, as a tap on its row does (tests).
    #[cfg(test)]
    pub(super) fn pretend_asking_to_put_back(&mut self, key: &str) {
        self.ask_to_change(key, "back", egui::Id::NULL);
    }

    /// The question about changing one of the four, or putting its original back, is up (tests).
    #[cfg(test)]
    pub(super) fn builtin_asked(&self) -> bool {
        self.builtin_asking.is_open()
    }

    /// The profiles you saved, as the window last read them (tests): the window is told by a change of the folder only after a command.
    #[cfg(test)]
    pub(super) fn pretend_saved(&mut self, names: &[&str]) {
        self.saved = names.iter().map(|n| n.to_string()).collect();
    }

    /// How many changes a person has made (tests): a tap that changes nothing leaves it where it was.
    #[cfg(test)]
    pub(super) fn changes_made(&self) -> u64 {
        self.changes
    }

    /// The question about removing a profile is up (tests).
    #[cfg(test)]
    pub(super) fn removing_asked(&self) -> bool {
        self.removing.is_open()
    }

    /// A profile was applied `seconds` ago (tests).
    #[cfg(test)]
    pub(super) fn pretend_notice(&mut self, name: &str, seconds: u64) {
        self.notice = Some(super::phone_playing::Notice::new(name.to_string(), Instant::now() - Duration::from_secs(seconds)).with_step(Some("pretend-step".into())));
    }

    /// The same for a profile that left no undo step (tests).
    #[cfg(test)]
    pub(super) fn pretend_notice_without_step(&mut self, name: &str) {
        self.notice = Some(super::phone_playing::Notice::new(name.to_string(), Instant::now()));
    }

    /// The line a window says after a few seconds without notices from the speaker, put there on purpose (tests).
    #[cfg(test)]
    pub(super) fn pretend_live_note(&mut self) {
        self.status = Some(Status::action(Ok(crate::app::live::no_live())));
    }

    /// What the form for a new rule on the Automatic tab already holds (tests): the status light, the button lock and the ceiling as typed.
    #[cfg(test)]
    pub(super) fn pretend_rule_form(&mut self, light: Option<bool>, lock: Option<bool>, ceiling: &str) {
        self.auto_light = light;
        self.auto_lock = lock;
        self.auto_ceiling = ceiling.to_string();
    }

    /// What the sharing forms already hold (tests): the shared text, whether its code is kept, and the profile a tag is being written for.
    #[cfg(test)]
    pub(super) fn pretend_share_form(&mut self, text: &str, tag_for: (&str, &str)) {
        self.shared_text = text.to_string();
        self.shared_code = crate::domain::qr::Code::of(text).ok().map(|c| (tag_for.1.to_string(), c));
        self.tag_for = Some((tag_for.0.to_string(), tag_for.1.to_string()));
    }

    /// The sharing forms as they are now (tests).
    #[cfg(test)]
    pub(super) fn share_form(&self) -> (String, bool, Option<(String, String)>) {
        (self.shared_text.clone(), self.shared_code.is_some(), self.tag_for.clone())
    }

    /// The box that puts the room back in its group, ticked or not, in the form for a new rule (tests).
    #[cfg(test)]
    pub(super) fn pretend_regroup(&mut self, on: bool) {
        self.auto_regroup = on;
    }

    /// The rooms typed in the form for a new rule (tests).
    #[cfg(test)]
    pub(super) fn pretend_rule_rooms(&mut self, rooms: &str) {
        self.auto_rooms = rooms.to_string();
    }

    /// The form's values as they are now (tests).
    #[cfg(test)]
    pub(super) fn rule_form(&self) -> (Option<bool>, Option<bool>, String) {
        (self.auto_light, self.auto_lock, self.auto_ceiling.clone())
    }

    /// The switch for automatic profiles is on or off (tests).
    #[cfg(test)]
    pub(super) fn pretend_auto_on(&mut self, on: bool) {
        self.auto_file.on = on;
    }

    /// Nothing is waiting to be sent (tests).
    #[cfg(test)]
    pub(super) fn clear_pending(&mut self) {
        self.pending.clear();
    }

    /// What is waiting to be sent stays waiting, or is sent when it is due again (tests).
    #[cfg(test)]
    pub(super) fn keep_pending(&mut self, keep: bool) {
        self.keep_pending = keep;
    }

    /// A person moves a slider of Sound (tests): the change is queued, and sent when it is due.
    #[cfg(test)]
    pub(super) fn edit_for_test(&mut self, s: Setting, v: Value) {
        self.edit(s, v);
    }

    /// A person moves the volume slider (tests).
    #[cfg(test)]
    pub(super) fn slide_volume_for_test(&mut self, level: i64) {
        self.change_volume(Aim::Own, level);
    }

    /// The limit for the phone's volume keys (tests).
    #[cfg(test)]
    pub(super) fn pretend_key_limit(&mut self, limit: Option<i64>) {
        self.key_limit = limit;
    }

    /// How loud the main slider says it is (tests).
    #[cfg(test)]
    pub(super) fn shown(&self) -> i64 {
        self.shown_volume()
    }

    /// One step of the volume, as the minus and the plus take it (tests).
    #[cfg(test)]
    pub(super) fn step_for_test(&mut self, delta: i64) {
        self.step_volume(delta);
    }

    /// Undo as a tap on it sends it (tests).
    #[cfg(test)]
    pub(super) fn undo_for_test(&mut self) {
        self.send(Cmd::Undo);
    }

    /// A tap on a profile (tests).
    #[cfg(test)]
    pub(super) fn profile_for_test(&mut self, name: &str) {
        self.send(Cmd::Profile(name.to_string()));
    }

    /// The line under the controls and whether it is a problem (tests).
    #[cfg(test)]
    pub(super) fn status_for_test(&self) -> Option<(String, bool)> {
        self.status.as_ref().map(|s| match &s.result { Ok(m) => (m.clone(), false), Err(e) => (e.clone(), true) })
    }

    /// The speaker is read or not, and lost or not, as it is when the room has just opened or went away (tests). Gives back what was read.
    #[cfg(test)]
    pub(super) fn pretend_unread(&mut self, unread: bool, lost: bool) -> Option<State> {
        self.hold_reads = unread || lost;
        self.lost = lost.then(|| super::Trouble { why: "the speaker is not there".into(), upnp_off: false, not_found: false, details: None });
        if unread { self.state.take() } else { None }
    }

    /// Give back what [pretend_unread] took (tests).
    #[cfg(test)]
    pub(super) fn give_back_state(&mut self, state: Option<State>) {
        if state.is_some() {
            self.state = state;
        }
        self.hold_reads = false;
        self.lost = None;
    }

    /// The Rooms keys of the commands sent so far (tests).
    #[cfg(test)]
    pub(super) fn sent_keys(&self) -> &[Option<super::phone_rooms::Key>] {
        &self.sent_keys
    }

    /// Do some rooms wait to be started again?
    fn any_paused(&self) -> bool {
        #[cfg(test)]
        if let Some(on) = self.paused_pretended {
            return on;
        }
        self.paused_any.load(Ordering::SeqCst)
    }

    /// The profile that is held for a while and how long is left (tests).
    #[cfg(test)]
    pub(super) fn held_for_test(&self) -> Option<(String, Duration)> {
        self.held.as_ref().map(|h| (h.profile.clone(), h.ends.saturating_duration_since(Instant::now())))
    }

    /// A move of the music is sent, as the press of a button sends it (tests). Dropping the answer is the move being over.
    #[cfg(test)]
    pub(super) fn pretend_move(&self) -> MoveDone {
        self.busy.begin_move();
        self.busy.move_done()
    }

    /// Was a move told to stop (tests)?
    #[cfg(test)]
    pub(super) fn move_stop_raised(&self) -> bool {
        self.busy.move_stop.load(Ordering::SeqCst)
    }

    /// Is the window waiting for something before it closes (tests)?
    #[cfg(test)]
    pub(super) fn waiting_to_close(&self) -> bool {
        self.closing
    }

    /// Some rooms wait to be started again, or none (tests).
    #[cfg(test)]
    pub(super) fn pretend_paused_any(&mut self, on: bool) {
        self.paused_pretended = Some(on);
    }

    /// Throw the speaker's reads away, or take them again (tests): a level the test made stays what the window shows.
    #[cfg(test)]
    pub(super) fn hold_reads_for_test(&mut self, on: bool) {
        self.hold_reads = on;
    }

    /// The rules' loop says something, as it does when it switches the sound (tests).
    #[cfg(test)]
    pub(super) fn rules_say_for_test(&mut self, said: &str) {
        let _ = self.auto_say.send(Ok(said.to_string()));
    }

    /// Take the notice away (tests).
    #[cfg(test)]
    pub(super) fn forget_notice(&mut self) {
        self.notice = None;
    }

    /// Is the notice up (tests)?
    #[cfg(test)]
    pub(super) fn notice_up(&self) -> bool {
        self.notice.is_some()
    }

    /// What the small player shows (tests).
    #[cfg(test)]
    pub(super) fn mini(&self) -> Option<phone_chrome::Mini> {
        self.strip.mini()
    }

    /// What the sound screen's slider for this setting shows, and what is waiting to be sent for it (tests).
    #[cfg(test)]
    pub(super) fn sound_level(&self, s: Setting) -> (i64, Option<i64>) {
        (self.mirror.level(s), self.pending.get(&s).and_then(|(v, _)| if let Value::Level(l) = v { Some(*l) } else { None }))
    }

    /// Change what the sound screen believes of the speaker, and keep the next read of it from putting it back for a while (tests).
    #[cfg(test)]
    pub(super) fn pretend(&mut self, change: impl FnOnce(&mut crate::domain::State)) {
        change(&mut self.mirror);
        self.last_edit = Instant::now();
    }

    /// The window has read the room as muted or not (tests).
    #[cfg(test)]
    pub(super) fn pretend_muted(&mut self, on: bool) {
        self.mute_hold = None;
        self.read_mute = on;
        if let Some(st) = self.state.as_mut() {
            st.mute = on;
        }
    }

    /// The computer's word muted was clicked (tests).
    #[cfg(test)]
    pub(super) fn click_muted_for_test(&mut self) {
        self.unmute();
    }

    /// Does the window show the room as muted (tests).
    #[cfg(test)]
    pub(super) fn shows_muted(&self) -> bool {
        self.muted_now()
    }

    /// What is waiting to be sent for a setting (tests).
    #[cfg(test)]
    pub(super) fn waiting(&self, s: Setting) -> Option<Value> {
        self.pending.get(&s).map(|(v, _)| *v)
    }

    pub fn has_read(&self) -> bool {
        self.state.is_some()
    }

    /// Has the queue been read (or said why it can't be)? It is read on a thread of its own, after the room is.
    #[cfg(test)]
    pub(super) fn queue_read(&self) -> bool {
        self.queue_panel.has_read()
    }

    pub fn measuring(&self) -> bool {
        #[cfg(feature = "measure")]
        return self.room.running() || self.blind.running();
        #[cfg(not(feature = "measure"))]
        false
    }

    /// Is a question or a menu open that Back should close first? The questions the window asks (replace the queue, interrupt another app's
    /// session, close anyway, the restore preview) and a menu that is open (join, move, line-in).
    pub(super) fn question_open(&self, ctx: &egui::Context) -> bool {
        self.asking.is_some() || self.session_asking.is_some() || self.restoring.is_some() || self.removing.is_open() || self.builtin_asking.is_open() || self.rule_asking.is_open() || self.alarms.question_open() || self.favourites.question_open() || self.scenes.question_open() || (self.nav.screen() == phone::Screen::Queue && self.queue_panel.row_open()) || (self.quit_asked && (self.closing || self.measuring())) || egui::Popup::is_any_open(ctx)
    }

    /// What Back does with an open question: the answer is no, and the person stays on the page. A menu is closed.
    fn close_question(&mut self, ctx: &egui::Context) {
        if egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
            return;
        }
        if self.asking.take().is_some() || self.session_asking.take().is_some() || self.restoring.take().is_some() {
            return;
        }
        // the question about removing a profile: the answer is Keep
        if self.removing.is_open() {
            self.removing.close();
            return;
        }
        if self.builtin_asking.is_open() {
            self.builtin_asking.close();
            self.give_back_typing();
            return;
        }
        // the questions of the pages under More: the answer is no
        if self.rule_asking.is_open() {
            self.rule_asking.close();
            return;
        }
        if self.alarms.question_open() {
            self.alarms.close_question();
            return;
        }
        if self.favourites.question_open() {
            self.favourites.close_question();
            return;
        }
        if self.scenes.question_open() {
            self.scenes.close_question();
            return;
        }
        // a row of the queue that is open on the phone
        self.queue_panel.close_row();
        self.quit_asked = false;
    }

    /// Is a restore preview open, or a restore running? The rules' switch is not touched then.
    fn restore_open(&self) -> bool {
        self.restoring.is_some() || self.restoring()
    }

    /// Do automatic profiles run, or still hold a value in a room? A restore must not start then.
    fn rules_busy(&self) -> bool {
        self.auto_file.on || self.autopilot.is_some() || self.sound_pending()
    }

    /// Is a restore being written, or put back after a stop?
    fn restoring(&self) -> bool {
        self.busy.restoring()
    }

    /// Is some loop still changing or putting back the sound, or is a command on other rooms (a move, a grouping) still running? A loop that crashed counts as finished.
    fn sound_pending(&self) -> bool {
        self.autopilot.as_ref().is_some_and(|h| !h.is_done()) || self.retiring.as_ref().is_some_and(|r| !r.is_done()) || self.announcer.running() || self.scenes.busy() || self.busy.moving()
    }

    /// A measurement was told to stop and has not finished putting things back.
    fn stopping(&self) -> bool {
        #[cfg(feature = "measure")]
        return self.room.stopping() || self.blind.stopping();
        #[cfg(not(feature = "measure"))]
        false
    }

    /// The window was asked to close. True when it must stay open for now (the caller sends CancelClose):
    /// the window closes by itself once the speaker is back the way it was.
    pub fn close_requested(&mut self, ctx: &egui::Context) -> bool {
        let stopping = self.stopping();
        match close_plan(self.measuring(), stopping, self.sound_pending(), self.closing, QUIT_ANYWAY.load(Ordering::SeqCst), self.restoring()) {
            Close::Now => false,
            Close::AskToQuit => {
                self.quit_asked = true;
                true
            }
            Close::StopMeasuring => {
                #[cfg(feature = "measure")]
                {
                    self.room.stop(true);
                    self.blind.stop(true);
                }
                true
            }
            Close::StopRestoring => {
                self.closing = true;
                // the restore first; the rules' sound is put back after it, and the window closes once both are done
                self.close_order.begin(Close::StopRestoring, &Presses { stop: &self.restore_stop, busy: &self.busy, autopilot: self.autopilot.as_ref() });
                ctx.request_repaint_after(Duration::from_millis(200));
                true
            }
            Close::WaitForSound => {
                self.closing = true;
                // an announcement in the middle of playing ends, and the room is put back, before the window closes
                self.announcer.stop();
                // a move of the music: before the hand-over both rooms are put back, after it the move is finished
                self.busy.stop_move();
                self.close_order.begin(Close::WaitForSound, &Presses { stop: &self.restore_stop, busy: &self.busy, autopilot: self.autopilot.as_ref() });
                ctx.request_repaint_after(Duration::from_millis(200));
                true
            }
        }
    }

    /// Runs on every pass, also while the window is hidden (when `ui` doesn't): a measurement that ends
    /// and a window waiting to close must not wait for someone to look at it.
    pub fn logic(&mut self, ctx: &egui::Context) {
        #[cfg(feature = "measure")]
        if let Some(m) = self.room.drain(ctx) {
            self.status = Some(Status::action(m));
            // a measurement may have been of a seat: the seat map reads the files again
            self.seats.refresh();
        }
        #[cfg(feature = "measure")]
        if let Some(m) = self.blind.drain(ctx) {
            self.status = Some(Status::action(m));
        }
        // The phone's volume keys are ours while a speaker is shown and nothing else is changing its volume
        // (a measurement, or the window closing); they move the speaker, and not the phone.
        keys::set_ours(keys_ours(self.state.is_some(), self.closing, self.measuring(), self.announcer.holds_room()), Some(ctx));
        // Back goes one page back, or closes the question or menu that is open
        let shell = phone::shell_in(ctx);
        let running = self.running();
        let question = self.question_open(ctx);
        if phone::take_back(&mut self.nav, shell, running, question, Some(ctx)) == phone::Back::CloseQuestion {
            self.close_question(ctx);
        }
        let presses = keys::take();
        if presses != 0 {
            self.press_keys(presses);
        }
        // the question is about a wait that is over now (the stop finished, or the sound is back)
        if !self.closing && !self.stopping() {
            self.quit_asked = false;
        }
        if self.closing {
            // an open preview goes: nothing new starts while the window closes
            self.restoring = None;
            self.close_order.frame(&Presses { stop: &self.restore_stop, busy: &self.busy, autopilot: self.autopilot.as_ref() });
            if still_waiting(self.sound_pending(), self.restoring()) {
                ctx.request_repaint_after(Duration::from_millis(200));
            } else {
                self.closing = false;
                self.quit_asked = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// The last chance, when the process is on its way out without a close request (Cmd-Q on a Mac):
    /// stop what changes the speaker and wait, longer than anywhere else, until it is back.
    pub fn shut_down(&mut self) {
        if QUIT_ANYWAY.load(Ordering::SeqCst) {
            return;
        }
        // a fade stops and puts the volume back on this path too, not only when the strip is dropped
        self.strip.end_fade();
        // a soft alarm that is climbing stops too (it stays where it got to)
        self.alarms.end_climb();
        self.announcer.stop_and_wait(auto::PUT_BACK_WAIT);
        // a scene that runs is let finish: it puts nothing back by itself, and Undo works after it
        self.scenes.stop_and_wait(auto::PUT_BACK_WAIT);
        self.busy.finish_move(auto::PUT_BACK_WAIT);
        #[cfg(feature = "measure")]
        {
            self.room.stop_and_wait(auto::PUT_BACK_WAIT);
            self.blind.stop_and_wait(auto::PUT_BACK_WAIT);
        }
        CloseOrder::shut_down(&Presses { stop: &self.restore_stop, busy: &self.busy, autopilot: self.autopilot.as_ref() });
        if let Some(r) = &self.retiring {
            r.wait(auto::PUT_BACK_WAIT);
        }
    }

    /// What the window waits for, so that the question can say what to check by hand. A scene changes rooms, as a move or a grouping does.
    fn waits_for(&self) -> Waiting {
        waiting_for(self.measuring(), self.restoring(), self.busy.moving() || self.scenes.busy())
    }

    /// The choice shown when closing is asked a second time: keep waiting, or close with the speaker not back.
    fn quit_dialog(&mut self, ui: &mut egui::Ui) {
        let waiting = self.waits_for();
        match quit_dialog(ui, waiting) {
            Some(true) => close_anyway(ui.ctx(), waiting),
            Some(false) => self.quit_asked = false,
            None => {}
        }
    }
    fn edit(&mut self, s: Setting, v: Value) {
        let now = Instant::now();
        self.stamp();
        self.last_edit = now;
        self.pending.insert(s, (v, now));
    }

    /// A volume slider moved: send the new level at once. The speaker is asked one thing at a time and the last
    /// level wins, so there is nothing to wait for here.
    fn change_volume(&mut self, aim: Aim, level: i64) {
        if !self.volume_ready() {
            return;
        }
        let now = Instant::now();
        self.stamp();
        self.last_edit = now;
        let undoable = starts_burst(self.last_sent, now);
        self.last_sent = Some(now);
        if self.unmutes_with(&aim) {
            self.mark_unmuted();
            self.volume.actor().set_and_unmute(aim, level, undoable);
        } else {
            self.volume.actor().set(aim, level, undoable);
        }
    }

    /// Does a volume change for this aim turn the sound back on too? When this room is muted, as the window last read it, and the change is
    /// for it or its group. The window marks the room as unmuted when the change goes out, so the next steps of a drag do not ask again; a minus leaves the room muted, so a plus right after it still does.
    fn unmutes_with(&self, aim: &Aim) -> bool {
        let muted = self.muted_now();
        muted && match aim {
            Aim::Own | Aim::Group => true,
            Aim::Room(p) => p.uuid == self.sp.player().uuid,
        }
    }

    /// Show the room as no longer muted, until the next read of the speaker says what it really is.
    fn mark_unmuted(&mut self) {
        if let Some(st) = self.state.as_mut() {
            st.mute = false;
        }
        // a tap on mute may still be held: the window says what the sound is now, not what the tap asked for
        if let Some(h) = self.mute_hold.as_mut() {
            h.muted = false;
            h.skip = MUTE_READS_TO_SKIP;
        }
    }

    /// Show the room as muted, as it is.
    fn mark_muted(&mut self) {
        if let Some(st) = self.state.as_mut() {
            st.mute = true;
        }
    }

    /// A tap on the word muted: the sound comes back at the volume the speaker has. Not while an announcement runs, which puts the sound back by itself.
    fn unmute(&mut self) {
        if self.announcer.holds_room() {
            self.status = Some(Status::action(Err(msg!("window-announcing-hold"))));
            return;
        }
        self.mark_unmuted();
        self.hold_mute(false);
        self.send(Cmd::Unmute);
    }

    /// A tap on the speaker beside the volume: the sound goes off in the room, or in every room of its group. The same use case as `mute`.
    fn mute(&mut self) {
        if self.announcer.holds_room() {
            self.status = Some(Status::action(Err(msg!("window-announcing-hold"))));
            return;
        }
        self.mark_muted();
        self.hold_mute(true);
        self.send(Cmd::Mute);
    }

    /// Show the sound as turned off (or on) until the speaker has answered and a read that began after the answer says the same: a read that
    /// was on its way when the button was tapped must not flip it back, and a second tap goes on from what is shown.
    fn hold_mute(&mut self, muted: bool) {
        let out = self.mute_hold.as_ref().map_or(0, |h| h.out) + 1;
        self.mute_hold = Some(MuteHold { muted, out, skip: MUTE_READS_TO_SKIP });
    }

    /// Is the sound off, as shown: what a tap asked for while it is held, else what the speaker said.
    fn muted_now(&self) -> bool {
        match &self.mute_hold {
            Some(h) => h.muted,
            None => self.state.as_ref().is_some_and(|s| s.mute),
        }
    }

    /// The speaker answered the last mute or unmute. An answer for a change that is not the last one shown changes nothing.
    fn mute_answered(&mut self, worked: bool) {
        let Some(h) = self.mute_hold.as_mut() else { return };
        h.out = h.out.saturating_sub(1);
        if !worked && h.out == 0 {
            // it did not happen: the room is what it was, as far as it is known (the status line says what to do)
            self.mute_hold = None;
            // not the opposite of the last tap: two taps that both failed leave the room as the speaker last said
            let was = self.read_mute;
            if let Some(st) = self.state.as_mut() {
                st.mute = was;
            }
        }
    }

    /// A read of the speaker arrived. Once nothing is out, the hold ends after the reads that may have started before the answer.
    fn mute_read(&mut self) {
        if let Some(h) = self.mute_hold.as_mut().filter(|h| h.out == 0) {
            if h.skip == 0 {
                self.mute_hold = None;
            } else {
                h.skip -= 1;
            }
        }
    }

    /// Can a volume change be sent? When the thread that sends them died, it is started again once, and the window
    /// reads the speaker again; if it dies a second time nothing is sent any more. Either way this change is not
    /// sent and the sliders go back to what the speaker said last, so they never show a level that was not set.
    fn volume_ready(&mut self) -> bool {
        // an announcement puts the volume back when it ends: a change now would fight it (#223)
        let said = match volume_gate(self.announcer.holds_room(), || self.volume.ready()) {
            Some(Ready::Go) => return true,
            Some(Ready::Restarted) => msg!("volume-restarted"),
            Some(Ready::Dead) => msg!("volume-stopped"),
            None => {
                self.resync_volume();
                return false;
            }
        };
        self.status = Some(Status::action(Err(said)));
        self.resync_volume();
        false
    }

    /// Show what the speaker said last, and let the next read of it settle the rest.
    fn resync_volume(&mut self) {
        if let Some(st) = &self.state {
            self.mirror.volume = st.volume;
        }
        if let Some(l) = &self.levels {
            self.group_mirror = l.group;
            self.room_mirror = l.rooms.iter().map(|(p, v)| (p.uuid.clone(), *v)).collect();
        }
        self.last_edit = Instant::now() - Duration::from_secs(10);
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): the rooms and levels the Rooms page shows, which the demo (one room, alone) does not have.
    /// Called after the reads are taken in, so a read does not put the demo's own state back over it.
    fn rooms_for_a_picture(&mut self) {
        if let Some(pic) = super::phone_rooms::picture(&self.looks, self.sp.player()) {
            // (the reader puts the real state back on every read, so this is said again each frame)
            self.rooms_page.glance = pic.glance;
            self.rooms_page.pretend_searching = pic.searching;
            self.rooms_page.failed = pic.stale;
            self.picture_no_tv = pic.no_tv;
            if !pic.ticked.is_empty() {
                self.gather_ticked = pic.ticked;
            }
            if let Some(o) = pic.offer {
                self.gather_offer = Some(o);
            }
            if !self.picture_rooms_open {
                self.picture_rooms_open = true;
                self.rooms_page.open = pic.open;
            }
            self.line_in_rooms = pic.line_in;
            if let Some(st) = self.state.as_mut().filter(|_| !pic.together.is_empty()) {
                st.grouped_with = pic.together;
            }
            if let Some((group, rooms)) = pic.levels {
                self.levels = Some(Levels { group, rooms: rooms.iter().map(|(p, v, _)| (p.clone(), *v)).collect(), fixed: rooms.iter().filter(|(_, _, f)| *f).map(|(p, _, _)| p.uuid.clone()).collect() });
                self.group_mirror = group;
                self.room_mirror = rooms.iter().map(|(p, v, _)| (p.uuid.clone(), *v)).collect();
            } else if pic.unreadable {
                self.levels = None;
            }
            if pic.unreadable || self.levels.is_some() {
                self.levels_seen = true;
            }
            if let Some(key) = pic.working {
                let said = if key == super::phone_rooms::Key::PauseAll { msg!("window-rooms-working-pause") } else { msg!("window-rooms-working-move") };
                self.rooms_working = Some((super::phone_rooms::Working { said, key }, Instant::now()));
            } else {
                self.rooms_working = None;
            }
            if let Some(said) = pic.status {
                self.status = Some(Status::action(said));
            }
            if pic.resume {
                self.paused_any.store(true, Ordering::SeqCst);
            }
            if pic.gone {
                self.lost = Some(super::Trouble { why: String::new(), upnp_off: false, not_found: false, details: None });
            }
        }
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `own` gives the window profiles of its own, which the demo does not keep, and `ask`
    /// puts up the question about removing the first of them.
    fn for_a_picture(&mut self) {
        // `lost`: the speaker can't be reached (the rows that need it are dimmed); set again each frame, as a read that works would clear it
        if self.looks.iter().any(|l| l == "lost") && self.state.is_some() {
            self.lost.get_or_insert(super::Trouble { why: "the speaker is not there".into(), upnp_off: false, not_found: false, details: None });
        }
        self.for_a_picture_backup();
        self.strip.for_a_picture(&self.looks);
        self.queue_panel.for_a_picture(&self.looks);
        self.alarms.for_a_picture(&self.looks);
        self.favourites.for_a_picture(&self.looks);
        self.scenes.for_a_picture(&self.looks);
        self.music.for_a_picture(&self.looks);
        // a running announcement holds the room's reads, so it starts only once the first read is in
        if self.state.is_some() {
            self.announcer.for_a_picture(&self.looks);
        }
        #[cfg(feature = "measure")]
        {
            self.seats.for_a_picture(&self.looks);
            self.blind.for_a_picture(&self.looks);
            self.room.for_a_picture(&self.looks);
        }
        if self.looks.iter().any(|l| l == "rules") {
            let rule = |words: &[&str]| crate::domain::auto::Rule::parse(words).expect("a rule for a picture");
            self.auto_file.rules = vec![rule(&["tv", "film"]), rule(&["any", "22:00-07:00", "late"]), rule(&["any", "06:00-09:30", "film"])];
            if self.looks.iter().any(|l| l == "ruleask") && !self.rule_asking.is_open() {
                let second = self.auto_file.rules[1].clone();
                let says = second.says();
                self.rule_asking.ask_about(&second.to_line(), msg!("window-phone-auto-remove-title"), "", move |_| msg!("window-phone-auto-remove-question", rule = says.as_str()), egui::Id::NULL.with("picture"));
            }
        }
        // `ceiling`: the new rule's form already holds a volume ceiling, so More options is open
        if self.looks.iter().any(|l| l == "ceiling") && self.auto_ceiling.is_empty() {
            self.auto_ceiling = "30".to_string();
        }
        // `changed`: music has your own sound (Sound shows it, with Put the original back); with `changeask` the question about changing it,
        // with `backask` the question about putting the original back
        if self.looks.iter().any(|l| l == "changed" || l == "changeask" || l == "backask") {
            self.changed = vec!["music".to_string()];
            if !self.picture_asked && !self.builtin_asking.is_open() {
                if self.looks.iter().any(|l| l == "changeask") {
                    self.picture_asked = true;
                    self.ask_to_change("late", "save", egui::Id::NULL);
                } else if self.looks.iter().any(|l| l == "backask") {
                    self.picture_asked = true;
                    self.ask_to_change("music", "back", egui::Id::NULL);
                }
            }
        }
        if self.looks.iter().any(|l| l == "own") {
            self.saved = super::phone_playing::OWN_FOR_PICTURE.map(String::from).to_vec();
            if self.looks.iter().any(|l| l == "longname") {
                self.saved[0] = "word ".repeat(60).trim().to_string();
            }
            if self.looks.iter().any(|l| l == "ask") && !self.picture_asked {
                self.picture_asked = true;
                self.removing.ask(&self.saved[0], egui::Id::NULL);
            }
        }
    }

    /// A tap on plus or minus, or a press of a phone key: go `delta` up or down from wherever the speaker is. What
    /// the window shows moves at once; the speaker says where it really got to when it is done. With a limit for
    /// the keys, a step up stops there, and the speaker's own level decides, not what the window shows.
    fn step_volume(&mut self, delta: i64) {
        if !self.volume_ready() {
            return;
        }
        let shown = self.shown_volume();
        let Some(want) = key_request(shown, delta, self.key_limit) else {
            self.status = Some(Status::action(Err(msg!("window-keys-at-limit", limit = self.key_limit.unwrap_or(100)))));
            return;
        };
        let to = match want {
            Want::Shift(d) => (shown + d).clamp(0, 100),
            Want::Level(v) => v,
        };
        let aim = if self.levels.is_some() { Aim::Group } else { Aim::Own };
        self.set_shown_volume(to);
        let now = Instant::now();
        self.stamp();
        self.last_edit = now;
        let undoable = starts_burst(self.last_sent, now);
        self.last_sent = Some(now);
        // plus on a muted room brings the sound back; minus changes the volume and leaves it muted
        if delta > 0 && self.unmutes_with(&aim) {
            self.mark_unmuted();
            self.volume.actor().step_and_unmute(aim, delta, self.key_limit, undoable);
        } else {
            self.volume.actor().step(aim, delta, self.key_limit, undoable);
        }
    }

    /// How loud the main slider says it is.
    fn shown_volume(&self) -> i64 {
        if self.levels.is_some() {
            self.group_mirror
        } else {
            self.mirror.volume
        }
    }

    /// The phone's volume keys: `presses` is up minus down since the last look, held to a few a turn.
    fn press_keys(&mut self, presses: i64) {
        self.step_volume(presses_per_turn(presses) * STEP);
    }

    /// Move the main slider to `v`, and the rooms of a group with it.
    fn set_shown_volume(&mut self, v: i64) {
        if self.levels.is_some() {
            let before = self.group_mirror;
            self.group_mirror = v;
            for level in self.room_mirror.values_mut() {
                *level = scaled(*level, before, v);
            }
        } else {
            self.mirror.volume = v;
        }
    }

    /// The speaker said how loud it is after the last change of a run. Put the sliders right, unless a newer
    /// change is already on its way (its own answer comes after).
    fn volume_said(&mut self, done: Done) {
        let failed = done.said.is_err();
        // the sound did not come back: show the room muted again at once, not when the next read says so
        if done.still_muted {
            self.mark_muted();
        }
        self.status = Some(Status::action(done.said));
        // a newer change for the same aim is on its way: its own answer comes after. Another aim's does not matter.
        if self.volume.actor().busy_for(&done.aim) {
            return;
        }
        // the thread died with this change on its way: what the window shows was never set
        if done.now.is_none() && failed {
            self.resync_volume();
            return;
        }
        match done.now {
            Some(Reading::Own(v)) => self.mirror.volume = v,
            Some(Reading::Group(l)) => {
                self.group_mirror = l.group;
                self.room_mirror = l.rooms.iter().map(|(p, v)| (p.uuid.clone(), *v)).collect();
                self.levels = Some(l);
            }
            Some(Reading::Room(uuid, v)) => {
                self.room_mirror.insert(uuid, v);
            }
            None => {}
        }
    }

    fn flush(&mut self, ctx: &egui::Context) {
        if self.pending.is_empty() {
            return;
        }
        // a test that looks at what is waiting must not find it sent on a slow machine because a frame came late
        #[cfg(test)]
        if self.keep_pending {
            return;
        }
        let (now, down) = (Instant::now(), ctx.input(|i| i.pointer.any_down()));
        let ready: Vec<Setting> = self.pending.iter().filter(|(_, (_, t))| due(*t, now, down)).map(|(s, _)| *s).collect();
        for s in ready {
            if let Some((v, _)) = self.pending.remove(&s) {
                let undoable = starts_burst(self.last_sent, now);
                self.last_sent = Some(now);
                let _ = self.dispatch(Cmd::Set(s, v, undoable));
            }
        }
        if !self.pending.is_empty() {
            // nothing else may wake us before the quiet period ends
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    /// The worker answered for the Rooms page's button `key`. The working, done or failed line is at the top: the page goes there to show it.
    pub(super) fn rooms_took(&mut self, key: super::phone_rooms::Key, worked: bool) {
        if rooms_answered(&key, worked, &mut self.rooms_working, &mut self.rooms_page.joined, &mut self.rooms_page.open.menu) {
            self.rooms_to_top = self.nav.screen() == phone::Screen::Rooms;
        }
    }

    /// A wait that has lasted too long is let go for real: its answer, if it comes at all, is not the page's business any more.
    fn let_go_of_a_long_wait(&mut self) {
        if rooms_waiting(&self.rooms_working, Instant::now()).is_none() {
            self.rooms_working = None;
        }
    }

    /// The Rooms page's button `key` started something: the page shows the working line and dims the rest until the answer, and goes to the top to show it.
    pub(super) fn wait_for_rooms(&mut self, key: super::phone_rooms::Key) {
        let said = rooms_working_said(&key);
        self.rooms_working = Some((super::phone_rooms::Working { said, key: key.clone() }, Instant::now()));
        self.rooms_origin = Some(key);
        // only the Rooms page has a line up there to show
        self.rooms_to_top = self.nav.screen() == phone::Screen::Rooms;
    }

    fn send(&mut self, cmd: Cmd) {
        // a command from anywhere else than the Rooms page's button (which says so right after, in `wait_for_rooms`)
        self.rooms_origin = None;
        self.last_sent = None; // these keep their own undo step; the next change starts fresh
        let _ = self.dispatch(cmd);
    }

    /// The next change number: every change a person makes takes one, here and nowhere else.
    fn stamp(&mut self) -> u64 {
        self.changes += 1;
        // a notice belongs to the change that made it: any newer change takes it away (and a profile answer that comes late brings none)
        self.notice = None;
        self.changes
    }

    /// The one place every command goes through to the worker, with the number of the change it is.
    fn dispatch(&mut self, cmd: Cmd) -> Option<Cmd> {
        #[cfg(test)]
        self.sent_keys.push(rooms_key_of(&cmd));
        let made = self.stamp();
        if rooms_key_of(&cmd).is_some() {
            self.busy.begin_move();
        }
        match self.cmd_tx.send((made, cmd)) {
            Ok(()) => None,
            Err(std::sync::mpsc::SendError((_, cmd))) => {
                self.broken = true;
                // no worker any more, so no command either: nothing waits for it, here or in `leave`
                drop(self.busy.move_done());
                Some(cmd)
            }
        }
    }

    /// Say something in the status line: what another app shared couldn't be used.
    pub fn tell(&mut self, said: String) {
        self.status = Some(Status::action(Err(said)));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Leave> {
        let ctx = ui.ctx().clone();
        let mut fresh = false;
        #[cfg(test)]
        if self.hold_reads {
            while self.state_rx.try_recv().is_ok() {}
        }
        loop {
            match self.state_rx.try_recv() {
                Ok(Ok(mut st)) => {
                    // a picture of a room in a group (SONOSTUNE_GROUP=Kitchen, only with SONOSTUNE_SHOT): the demo has one room
                    if let Some(room) = std::env::var_os("SONOSTUNE_SHOT").and_then(|_| std::env::var("SONOSTUNE_GROUP").ok()) {
                        st.grouped_with = vec![room];
                    }
                    // joining or leaving a group: what the reader says about levels starts over, so the note doesn't flash
                    if self.state.as_ref().is_none_or(|old| old.grouped_with != st.grouped_with) {
                        self.levels_seen = false;
                    }
                    self.read_mute = st.mute;
                    self.state = Some(st);
                    self.mute_read();
                    self.lost = None;
                    fresh = true;
                }
                Ok(Err(e)) => self.lost = Some(e),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                // the reading thread is the only one that sends: it ended, so it crashed
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.broken = true;
                    break;
                }
            }
        }
        while let Ok(list) = self.rooms_rx.try_recv() {
            self.rooms = list;
        }
        self.for_a_picture();
        super::expert::set_in(ui.ctx(), self.expert);
        self.leave_hidden_page();
        // a ceiling changed from the command line shows here too, unless the person is changing it right now
        let seen = self.ceiling_seen.load(Ordering::SeqCst);
        if seen >= 0 && self.ceiling_edit.elapsed() > Duration::from_secs(3) {
            self.ceiling = (seen > 0).then_some(seen);
        }
        while let Ok(list) = self.line_in_rx.try_recv() {
            self.line_in_rooms = list;
        }
        let mut levels_fresh = false;
        while let Ok(l) = self.levels_rx.try_recv() {
            self.levels = l;
            self.levels_seen = true;
            levels_fresh = true;
        }
        // a job (a measurement, a restore, a move) is waiting for the background service to let go of a room
        if let Some(line) = crate::app::service::take_asking() {
            self.status = Some(Status::action(Ok(line)));
        }
        // the answer to what the Rooms page started: only the button that is waiting is let go, and a join that failed is not counted as together
        self.let_go_of_a_long_wait();
        while let Ok((key, worked)) = self.rooms_done.try_recv() {
            self.rooms_took(key, worked);
        }
        while let Ok(m) = self.status_rx.try_recv() {
            self.status = Some(Status::action(m));
            self.saved = saved_profiles();
            self.changed = changed_built_ins();
        }
        // the rules' loop reported: when it saved an undo step (a switch) that one is newer than the notice's, and the notice goes. A report
        // that saved none (a volume ceiling, other news) leaves the notice, and its Undo still works. A notice with no step has no Undo, and keeps
        // to its 8 seconds.
        while let Ok(report) = self.auto_rx.try_recv() {
            if self.notice.as_ref().and_then(|n| n.step.as_ref()).is_some_and(|step| store().undo_id(&self.sp.player().uuid).as_ref() != Some(step)) {
                self.notice = None;
            }
            let _ = self.status_fwd.send(report);
        }
        while let Ok((name, said, made, step)) = self.profile_rx.try_recv() {
            self.saved = saved_profiles();
            self.changed = changed_built_ins();
            if made == self.changes {
                self.status = Some(Status::profile_applied(said));
                self.notice = Some(super::phone_playing::Notice::new(name, Instant::now()).with_step(step));
            } else if !self.status.as_ref().is_some_and(|s| s.result.is_err()) {
                // the answer came after something newer was done: it says what it did, but is no news and never covers a problem
                self.status = Some(Status::profile_applied(said));
            }
        }
        if let Some(left) = self.notice.as_ref().map(|n| n.left(Instant::now())) {
            match left {
                Some(d) => ctx.request_repaint_after(d),
                None => self.notice = None,
            }
        }
        while let Ok(done) = self.volume_rx.try_recv() {
            self.volume_said(done);
        }
        while self.still_muted_rx.try_recv().is_ok() {
            self.mark_muted();
        }
        while let Ok((_, worked)) = self.mute_done_rx.try_recv() {
            self.mute_answered(worked);
        }
        for m in self.strip.drain(&ctx) {
            self.status = Some(Status::action(m));
        }
        for m in self.alarms.drain() {
            self.status = Some(Status::action(m));
        }
        for m in self.favourites.drain() {
            self.status = Some(Status::action(m));
        }
        self.scenes.drain();
        // a restore can add and replace scenes, and profiles the form offers
        let over = self.busy.restores_over.load(Ordering::SeqCst);
        if std::mem::replace(&mut self.scenes_read_at, over) != over {
            self.scenes.read_again();
        }
        for m in self.announcer.drain() {
            self.status = Some(Status::action(m));
        }
        if let Some(question) = self.announcer.take_ask() {
            self.offer_session(SessionAsk { question, then: Then::Announce });
        }
        for m in self.history.drain() {
            self.status = Some(Status::action(m));
        }
        for m in self.music.drain() {
            self.status = Some(Status::action(m));
        }
        for m in self.queue_panel.drain() {
            self.status = Some(Status::action(m));
        }
        // a calm line, and never over what someone just did
        if let Some(m) = self.live.note() {
            self.live_note = Some(m);
        }
        if self.status.is_none() {
            if let Some(m) = self.live_note.take() {
                self.status = Some(Status::action(Ok(m)));
            }
        }
        self.strip_problem();
        let first = fresh && !self.synced;
        let quiet = self.pending.is_empty()
            && !self.volume.actor().busy()
            && !ctx.input(|i| i.pointer.any_down())
            && self.last_edit.elapsed() > Duration::from_millis(2500);
        if fresh && (first || quiet) {
            if let Some(st) = &self.state {
                self.mirror = st.clone();
                self.synced = true;
            }
        }

        // the sliders of a group follow the speakers the same way, and are dropped when the room is alone again
        if levels_fresh && (quiet || self.room_mirror.is_empty()) {
            match &self.levels {
                Some(l) => {
                    self.group_mirror = l.group;
                    self.room_mirror = l.rooms.iter().map(|(p, v)| (p.uuid.clone(), *v)).collect();
                }
                None => self.room_mirror.clear(),
            }
        }

        self.rooms_for_a_picture();
        while let Ok(ask) = self.ask_rx.try_recv() {
            self.offer_replace(ask);
        }
        self.replace_dialog(&ctx);
        if let Some(name) = self.removing.dialog(&ctx) {
            self.send(Cmd::Remove(name));
        }
        match self.builtin_asking.dialog(&ctx) {
            Some(answer) => self.builtin_answered(&answer),
            // Keep: the question is closed and nothing was done
            None if !self.builtin_asking.is_open() => self.give_back_typing(),
            None => {}
        }
        while let Ok(ask) = self.session_rx.try_recv() {
            self.offer_session(ask);
        }
        while let Ok(offer) = self.gather_offer_rx.try_recv() {
            self.gather_offer = Some(offer);
        }
        self.session_dialog(&ctx);
        while let Ok(ask) = self.restore_rx.try_recv() {
            // a preview that comes in while the window closes is dropped
            if !self.closing {
                self.restoring = Some(ask);
            }
        }
        let restoring = self.restoring();
        let busy = self.measuring() || restoring;
        // an announcement puts the volume back when it ends: no fade starts meanwhile (#223)
        self.strip.set_announcing(self.announcer.holds_room());
        // only a measurement counts here: the restore's own stopper reads this flag, and must not block itself
        self.busy.frame(self.measuring());
        self.restore_dialog(&ctx, self.measuring() || self.closing || restoring || self.rules_busy());

        // what another app shared waits for a yes that names this room (#41); the window being closed starts nothing
        let mut switch_room = false;
        if !self.closing {
            // while a question about a built-in name is open, what was shared waits: its text must not take the place of the one the question holds
            let answer = if self.builtin_asking.is_open() { crate::app::incoming::Answer::Wait } else { super::incoming::dialog(&ctx, &self.sp.player().room, busy) };
            switch_room = self.incoming_answered(answer);
        }
        let dropped: Option<PathBuf> = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            if self.closing || restoring {
                // the speaker is being put back: nothing new starts
            } else if busy {
                self.status = Some(Status::action(Err(msg!("window-measuring-drop"))));
            } else if is_list(&path) {
                self.send(Cmd::PlayList(path));
            } else {
                self.send(Cmd::Play(path));
            }
        }

        let mut leave = switch_room.then_some(Leave::SwitchRoom);
        let shell = phone::shell_in(&ctx);
        if shell != Shell::Phone {
            // a screen reader is told that the page is cut off at its edges (see below)
            let to = ui.scope_builder(egui::UiBuilder::new().id_salt("clipped-page"), |ui| {
                phone_chrome::cut_off_at_the_edges(ui);
                self.desktop(ui, busy, restoring)
            });
            if let Some(to) = to.inner {
                leave = Some(to);
            }
            self.sync_auto(&ctx, false);
            self.flush(&ctx);
            return leave;
        }
        // Playing draws its own loading, and its own line for a speaker that went away
        // the screen comes in with a small movement: only what is painted from here on is moved, what can be pressed is where the screen put it
        let (layer, look) = (ui.layer_id(), if shell == Shell::Phone { transitions::step(&ctx, self.nav.screen()) } else { transitions::Look::REST });
        let moved_from = transitions::mark(&ctx, layer);
        let on_player = shell == Shell::Phone && self.nav.screen() == phone::Screen::Playing && !self.measuring() && !self.closing;
        if shell == Shell::Phone && self.nav.screen() == phone::Screen::Sound && !self.measuring() && self.state.is_some() {
            egui::Panel::top("sound-header").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| self.sound_header(ui));
        }
        // the queue's way back and heading stay at the top too: its rows scroll under them, not up to the status bar
        if shell == Shell::Phone && self.nav.screen() == phone::Screen::Queue && !self.measuring() && self.state.is_some() {
            phone_chrome::set_back(&ctx, phone::Screen::Queue.has_back_arrow().then(|| self.nav.back_target()).flatten().and_then(|to| to.back_name()));
            egui::Panel::top("queue-header").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| self.queue_panel.phone_title(ui));
        }
        // the pages under More and Sleep keep their way back and heading at the top the same way
        let page = self.nav.screen();
        if shell == Shell::Phone && page.fixed_heading() && !self.measuring() && self.state.is_some() {
            phone_chrome::set_back(&ctx, page.has_back_arrow().then(|| self.nav.back_target()).flatten().and_then(|to| to.back_name()));
            egui::Panel::top("page-header").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
                phone_chrome::screen_title(ui, &page.title());
                ui.add_space(8.0);
            });
        }
        // each phone screen keeps its own place in the scroll
        let mut area = egui::ScrollArea::vertical().id_salt(self.nav.screen() as u8).auto_shrink([false, false]);
        if shell == Shell::Phone {
            // a small window with a tall heading (the largest text) must not push the page past the bar: the scroll takes what is left
            area = area.min_scrolled_height(0.0);
            // no scroll bar: a finger drags the page itself, and the bar's strip at the edge lay so close to the plus of a slider that a tap
            // could land on it. The fade at the foot says that there is more
            area = area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        if let Some(y) = self.scroll {
            area = area.vertical_scroll_offset(y);
        }
        // used up on whatever page is open: a page the person left is not scrolled when they come back
        if std::mem::take(&mut self.rooms_to_top) && self.nav.screen() == phone::Screen::Rooms {
            area = area.vertical_scroll_offset(0.0);
        }
        let show = |ui: &mut egui::Ui| {
        let out = area.show(ui, |ui| {
            if shell == Shell::Phone {
                phone_widgets::keep_flinging(ui);
            }
            if self.closing {
                ui.label(RichText::new(closing()).color(ACCENT));
                ui.add_space(6.0);
            } else if restoring {
                ui.label(RichText::new(msg!("window-restore-working")).color(ACCENT));
                ui.add_space(6.0);
            }
            if self.quit_asked && (self.closing || self.measuring()) {
                self.quit_dialog(ui);
            }
            if self.broken {
                ui.label(RichText::new(super::worker_gone()).color(PAPER));
                ui.add_space(6.0);
            }
            // nothing else may be touched while the speaker is being put back
            if self.closing {
                ui.disable();
            }
            if let Some(e) = self.lost.as_ref().filter(|_| !on_player) {
                ui.label(RichText::new(e.lost_text()).color(PAPER)).on_hover_text(&e.why);
                ui.add_space(6.0);
            }
            if self.state.is_none() && !on_player {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(mono(msg!("window-reading-speaker")));
                });
                return;
            }
            self.service_left_ui(ui);
            if let Some(to) = self.phone_parts(ui, busy) {
                leave = Some(to);
            }
        });
        if shell == Shell::Phone {
            #[cfg(test)]
            {
                self.scrolled_to = out.state.clamped_offset().y;
                self.scroll_reach = (out.content_size.y - out.inner_rect.height()).max(0.0);
            }
            phone_widgets::scroll_fade(ui, out.inner_rect, out.state.clamped_offset().y, out.content_size.y);
        }
        };
        // a screen reader is told that the page is cut off at its edges: what is scrolled out of sight (under the bar and the small player on the
        // phone, under the system bars on a phone turned sideways) is not offered as there. The computer's window says so too: it costs nothing
        ui.scope_builder(egui::UiBuilder::new().id_salt("clipped-page"), |ui| {
            phone_chrome::cut_off_at_the_edges(ui);
            show(ui)
        });

        if shell == Shell::Phone {
            let insets = shell::insets(&ctx);
            transitions::paint_page(&ctx, layer, moved_from, shell::layout(ctx.content_rect(), insets, shell::chrome_of(&ctx)).content, INK, look);
        }
        self.sync_auto(&ctx, false);
        self.flush(&ctx);
        leave
    }

    /// The computer's window: the player is always in view (a column at the left from 900 points wide, a strip on top under that), and under it
    /// a row of tabs with the page of the open one, which is the only part that scrolls. What must be seen on every tab (a closing or restoring
    /// line, a question, a failure, the status line) is outside the scroll.
    fn desktop(&mut self, ui: &mut egui::Ui, busy: bool, restoring: bool) -> Option<Leave> {
        use super::desktop as dk;
        use super::phone_playing as pp;
        let ctx = ui.ctx().clone();
        let mut leave = None;
        let blocked = busy || self.closing;
        // Space plays and pauses, when no control has the keyboard (a text box, a button that Space would press) and nothing is going on
        if dk::space_plays(ctx.memory(|m| m.focused().is_some()), blocked || self.announcer.holds_room(), ctx.input(|i| i.key_pressed(egui::Key::Space))) {
            self.strip.toggle_play();
        }
        // the navigation follows the tab (a window that was a phone a moment ago, or a picture, may have left it elsewhere)
        if dk::Tab::for_screen(self.nav.screen()) != self.desk_tab {
            self.nav.start_at(self.desk_tab.screen());
        }
        // Escape on a page under More goes back to its list, unless something that uses Escape itself is open (a question, a menu, a text box) or
        // was a moment ago: egui takes the keyboard from a text box in the frame the Escape comes in, so what had it is kept from the frame before
        // (the first Escape leaves the box, a second one leaves the page). Only the keyboard is kept: a question or a menu is still open when this runs.
        let held_key = egui::Id::NULL.with("desk-escape-held");
        let held_before = ctx.data(|d| d.get_temp::<bool>(held_key)).unwrap_or(false);
        let uses_escape = held_before || self.question_open(&ctx);
        if self.desk_tab == dk::Tab::More
            && self.nav.screen() != phone::Screen::More
            && !blocked
            && !self.announcer.holds_room()
            && !uses_escape
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.nav.start_at(self.nav.screen().back_to().unwrap_or(phone::Screen::More));
            if self.nav.screen() == phone::Screen::More {
                self.desk_opened = None;
            }
        }
        let (model, length) = self.player_model(blocked);
        let env = pp::Env::now();
        let held = self.announcer.holds_room();
        let mut reply = pp::Reply::default();
        // what the last action did, under every tab (drawn first: what is left for the player and the page is what is left of the window)
        let mut status_height = 0.0;
        if self.status.is_some() {
            let panel = egui::Panel::bottom("desk-status").frame(egui::Frame::new().fill(INK)).show_separator_line(false).show(ui, |ui| {
                hairline(ui);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(dk::CONTENT_SIDE);
                    super::status_line(ui, &self.status);
                });
                ui.add_space(6.0);
            });
            // (the bottom panel is placed from a guess in the first frame: what it takes is what is left under its top)
            status_height = (ctx.content_rect().bottom() - panel.response.rect.top()).max(0.0);
        }

        let width = ctx.content_rect().width();
        let side = dk::SIDE as i8;
        match dk::place_for(width) {
            dk::Place::Column => {
                let frame = egui::Frame::new().fill(INK).inner_margin(egui::Margin { left: side, right: side, top: 20, bottom: 12 });
                let panel = egui::Panel::left("desk-player").exact_size(dk::COLUMN).resizable(false).frame(frame).show_separator_line(false).show(ui, |ui| {
                    // the cover shrinks and goes first; when the rest still does not fit, the column scrolls, so every profile can be reached
                    let key = egui::Id::NULL.with("desk-column-height");
                    let height = ui.available_height();
                    ctx.data_mut(|d| d.insert_temp(key, height));
                    egui::ScrollArea::vertical().id_salt("desk-column-scroll").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
                        reply = pp::show_in(ui, &model, env, pp::Geo::desk());
                    });
                });
                dk::divider(ui, panel.response.rect, true);
            }
            dk::Place::Strip => {
                let side = dk::CONTENT_SIDE as i8;
                let frame = egui::Frame::new().fill(INK).inner_margin(egui::Margin { left: side, right: side, top: 16, bottom: 0 });
                // when the strip is more than the window can spare, it, and only it, scrolls, so the tabs stay and MIN_PAGE points (the tab row in them) of the page
                // under the player (what is above them, the demo's line and a line about a restore, and below, the status line, is counted out first). It
                // never gets less than STRIP_LEAST, which has the transport and the volume in view at the top
                let over = if self.closing || restoring || self.broken || self.quit_asked { 30.0 } else { 0.0 };
                // (what runs has its progress, its answers and its Stop at the top of the page: a little more room for it)
                let running = if self.measuring() || self.announcer.holds_room() { dk::RUNNING_EXTRA } else { 0.0 };
                let cap = (ui.available_height() - dk::MIN_PAGE - dk::STRIP_FRAME - running - over).max(dk::STRIP_LEAST);
                // too little for the strip as it stands: the transport goes beside the title and the volume under it, as on a short phone
                let geo = if cap < dk::STRIP_TALL { pp::Geo { tight: true, strip_cover: (72.0, 64.0), ..pp::Geo::desk() } } else { pp::Geo::desk() };
                let panel = egui::Panel::top("desk-player").frame(frame).show_separator_line(false).show(ui, |ui| {
                    // (its height is what the strip was the last time: a scroll area in a panel that sizes itself would only ever shrink)
                    let key = egui::Id::NULL.with("desk-strip-height");
                    let h = ctx.data(|d| d.get_temp::<f32>(key)).unwrap_or(cap).min(cap);
                    let out = egui::ScrollArea::vertical().id_salt("desk-strip-scroll").min_scrolled_height(h).max_height(h).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
                        reply = dk::strip(ui, &model, env, geo);
                    });
                    // the strip scrolls when the window is short: a fade at its foot says there is more
                    super::phone_widgets::scroll_fade(ui, out.inner_rect, out.state.clamped_offset().y, out.content_size.y);
                    if (out.content_size.y - h).abs() > 0.5 && out.content_size.y.min(cap) != h {
                        ctx.data_mut(|d| d.insert_temp(key, out.content_size.y.min(cap)));
                        ctx.request_repaint();
                    }
                });
                dk::divider(ui, panel.response.rect, false);
            }
        }
        let reply = pp::gate(reply, held);
        if reply.queue {
            self.desk_pick(dk::Tab::Queue);
        }
        if reply.favourites {
            self.desk_pick(dk::Tab::Favourites);
        }
        if self.player_reply(&reply, length) {
            leave = Some(Leave::SwitchRoom);
        }
        // the room's name opens its menu: switch room, pause everywhere, and the Rooms tab
        if let Some(at) = reply.rooms_at {
            let anchor = ui.interact(at, ui.scope_id().with("desk-room-anchor"), egui::Sense::hover());
            let mut cmd = None;
            egui::Popup::menu(&anchor).open_memory(reply.rooms.then_some(egui::SetOpenCommand::Toggle)).show(|ui| {
                ui.set_min_width(200.0);
                if ui.add_enabled(!blocked, egui::Button::new(msg!("window-room-menu-switch"))).clicked() {
                    leave = Some(Leave::SwitchRoom);
                }
                if ui.add_enabled(!blocked, egui::Button::new(msg!("window-room-menu-rooms"))).clicked() {
                    self.desk_pick(dk::Tab::Rooms);
                }
                cmd = room_menu_everywhere(ui, blocked, crate::adapters::demo::active(), self.any_paused());
            });
            if let Some(cmd) = cmd {
                self.send(cmd);
            }
        }

        // what has to be seen over any tab
        egui::Frame::new().inner_margin(egui::Margin::symmetric(dk::CONTENT_SIDE as i8, 0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.closing {
                ui.label(RichText::new(closing()).color(ACCENT));
                ui.add_space(6.0);
            } else if restoring {
                ui.label(RichText::new(msg!("window-restore-working")).color(ACCENT));
                ui.add_space(6.0);
            }
            if self.quit_asked && (self.closing || self.measuring()) {
                self.quit_dialog(ui);
            }
            if self.broken {
                ui.label(RichText::new(super::worker_gone()).color(PAPER));
                ui.add_space(6.0);
            }
            self.service_left_ui(ui);
        });
        if let Some(tab) = dk::tab_row(ui, self.desk_tab, !blocked && self.state.is_some()) {
            self.desk_pick(tab);
        }
        let tab = self.desk_tab;
        // (a page under More has its own place, apart from More's list: the scroll and what is kept for the status line are not shared)
        let page_of = if tab == dk::Tab::More { self.nav.screen() as u8 } else { 0 };
        let mut area = egui::ScrollArea::vertical().id_salt(("desk-tab", tab as u8, page_of)).auto_shrink([false, false]);
        // The page ends where the line under every tab starts. While the line is up the page moves only when a taller line would cover the lowest
        // control that was in view: it scrolls up just far enough to keep that control in view. When the line is gone the page goes back to where
        // it was before the first line came (the person's own place, also when the page was at its end and the offset was cut short for a while),
        // unless the person scrolled meanwhile. A window made smaller, or a player that grows, moves nothing.
        let seen_key = egui::Id::NULL.with(("desk-page-seen", tab as u8, page_of));
        let room = ui.available_height();
        let seen = ctx.data(|d| d.get_temp::<PageSeen>(seen_key));
        // (the wheel, the trackpad or a drag on the page: the place is the person's from then on)
        let by_hand = ctx.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO || i.pointer.is_decidedly_dragging());
        // base: the place before the first line came. aim: where the page is being moved to, until it is there (the page can only
        // be moved as far as it was long a frame ago, so a larger move takes a second frame).
        let (mut base, mut aim) = (-1.0f32, -1.0f32);
        if let Some(PageSeen { high, offset, slack, line, base: was_base, aim: was_aim, content }) = seen {
            base = if by_hand { -1.0 } else { was_base };
            aim = if by_hand { -1.0 } else { was_aim };
            if status_height > 0.5 && line <= 0.5 {
                base = offset;
            }
            if status_height <= 0.5 {
                if base >= 0.0 {
                    aim = base;
                    base = -1.0;
                }
            } else if status_height > line + 0.5 {
                let hidden = (high - room) - slack + 8.0;
                if high - room > 0.5 && hidden > 0.0 {
                    aim = offset + hidden;
                }
            }
            if aim >= 0.0 {
                let to = aim.min((content - room).max(0.0));
                // (there when it is at the place and the page was known to be that long: a page shorter than its view has no more to go)
                if (offset - to).abs() < 0.5 && (content - high).max(0.0) >= to - 0.5 {
                    aim = -1.0;
                } else {
                    area = area.vertical_scroll_offset(to);
                    // (a place past the end of the page the last frame knew would make it bounce)
                    ui.style_mut().spacing.scroll.kinetic.rubber_band = false;
                }
            }
        }
        if let Some(y) = self.scroll {
            area = area.vertical_scroll_offset(y);
        }
        let slack = std::cell::Cell::new(0.0f32);
        let out = area.show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: dk::CONTENT_SIDE as i8, right: dk::CONTENT_SIDE as i8, top: 8, bottom: 20 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(to) = self.desk_page(ui, tab, busy, restoring) {
                    leave = Some(to);
                }
                // how far above the bottom of the view the lowest control that is wholly in view ends (the page's own width: not the player beside it, nor the scroll bar)
                let view = ui.clip_rect();
                let own = ui.max_rect();
                let layer = ui.layer_id();
                let lowest = ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).filter(|w| w.sense.interactive() && w.rect.top() >= view.top() - 0.5 && w.rect.bottom() <= view.bottom() + 0.5 && w.rect.left() >= own.left() - 0.5 && w.rect.right() <= own.right() + 0.5).map(|w| w.rect.bottom()).fold(f32::MIN, f32::max));
                slack.set(if lowest == f32::MIN { 0.0 } else { (view.bottom() - lowest).max(0.0) });
            });
        });
        ctx.data_mut(|d| d.insert_temp(seen_key, PageSeen { high: out.inner_rect.height(), offset: out.state.clamped_offset().y, slack: slack.get(), line: status_height, base, aim, content: out.content_size.y }));
        #[cfg(test)]
        {
            self.scrolled_to = out.state.clamped_offset().y;
        }
        let _ = out;
        let keyboard_held = ctx.egui_wants_keyboard_input();
        ctx.data_mut(|d| d.insert_temp(held_key, keyboard_held));
        leave
    }

    /// Open a tab. The parts that fold away start open the first time the tab is drawn after this (see `desk_page`): the tab is their page.
    fn desk_pick(&mut self, tab: super::desktop::Tab) {
        // (the tab that is open already keeps the parts the person folded)
        if tab != self.desk_tab {
            self.desk_tab = tab;
            self.desk_opened = None;
        }
        // a tab is a page of the navigation too (and a tab picked again goes back to its first page: More from a page under it)
        self.nav.start_at(tab.screen());
    }

    /// What one tab shows, from what the window showed on its single page before.
    #[cfg_attr(not(feature = "measure"), allow(unused_variables))]
    fn desk_page(&mut self, ui: &mut egui::Ui, tab: super::desktop::Tab, busy: bool, restoring: bool) -> Option<Leave> {
        use super::desktop::Tab;
        let ctx = ui.ctx().clone();
        let mut leave = None;
        // the report of Check my system is made again each time that page is opened, as on the phone (`phone_parts`)
        if tab != Tab::More || self.nav.screen() != phone::Screen::Check {
            self.check_page = None;
        }
        if self.state.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(mono(msg!("window-reading-speaker")));
            });
            return None;
        }
        if self.desk_opened != Some(tab) {
            self.desk_opened = Some(tab);
            let keys: &[&str] = match tab {
                Tab::More => &["music"],
                _ => &[],
            };
            for key in keys {
                super::theme::set_open(&ctx, key, true);
            }
        }
        // a measurement or a blind test that runs takes the page over, whatever tab was open
        #[cfg(feature = "measure")]
        if self.measuring() {
            self.running_parts(ui);
            self.start_wanted(&ctx, restoring);
            return None;
        }
        let demo = crate::adapters::demo::active();
        // so does an announcement, from its start until everything is put back: its progress and its Stop are the page
        if !demo && self.announcer.holds_room() {
            let parts = phone::parts(phone::Screen::Say, phone::Running::default());
            ui.add_enabled_ui(!busy && !self.closing, |ui| super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.draw_parts(ui, parts, busy, false)));
            return None;
        }
        ui.add_enabled_ui(!busy && !self.closing, |ui| match tab {
            Tab::Sound => {
                self.desk_sound(ui);
                self.held_while_announcing(ui, |p, ui| p.profiles(ui));
                self.held_while_announcing(ui, |p, ui| p.desk_limits(ui));
            }
            Tab::Queue => {
                super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.queue_panel.desk_list(ui));
                if !demo {
                    super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.history.ui(ui));
                }
            }
            Tab::Favourites => {
                if demo && !self.favourites.has_list() {
                    ui.add_space(8.0);
                    ui.label(prose(if self.expert { msg!("window-demo-no-music") } else { msg!("window-demo-no-favourites") }));
                } else {
                    let room = clean_text(&self.sp.player().room);
                    super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.favourites.phone_ui(ui, &room));
                }
            }
            Tab::Alarms => {
                if let Some(m) = super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.alarms.phone_ui(ui)) {
                    self.status = Some(Status::action(m));
                }
            }
            Tab::Sleep => super::phone_playing::Geo::desk().size.draw_with(ui, |ui| {
                self.strip.phone_sleep(ui);
                self.strip.phone_fade(ui);
            }),
            Tab::Automatic => super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.automatic(ui)),
            Tab::Rooms => {
                // the phone's Rooms page, at the computer's size: switch room, group volumes, join, leave, move, line-in, pause everywhere
                let parts = phone::parts(phone::Screen::Rooms, phone::Running::default());
                if let Some(to) = super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.draw_parts(ui, parts, busy, false)) {
                    leave = Some(to);
                }
            }
            Tab::More => {
                if let Some(to) = self.desk_more(ui, busy, demo) {
                    leave = Some(to);
                }
            }
        });
        leave
    }

    /// The More tab: the list of the phone's pages that have no tab of their own (a spoken message, language, backup, check, measuring), what only
    /// a computer has (music servers, files, folders and links to play) and the version; or one page of the list, with the way back above it.
    /// 
    fn desk_more(&mut self, ui: &mut egui::Ui, busy: bool, demo: bool) -> Option<Leave> {
        use super::phone::Screen;
        let size = super::phone_playing::Geo::desk().size;
        let mut leave = None;
        let page = self.nav.screen();
        if page != Screen::More {
            let back = page.back_to().unwrap_or(Screen::More);
            let name = back.back_name().unwrap_or_else(|| msg!("window-phone-back-to-more"));
            if toggle(ui, &name, false).clicked() {
                self.nav.start_at(back);
                if back == Screen::More {
                    self.desk_opened = None;
                }
                return None;
            }
            ui.add_space(6.0);
            section(ui, &page.title(), None);
            let parts = phone::parts(page, phone::Running::default());
            if let Some(to) = size.draw_with(ui, |ui| self.draw_parts(ui, parts, busy, false)) {
                leave = Some(to);
            }
            return leave;
        }
        size.draw_with(ui, |ui| self.desk_more_list(ui, demo));
        // the music server is behind the switch (the demo has none and says so; only a picture asked for with SONOSTUNE_LOOK shows the made-up library)
        if self.shows(Extra::MusicServer) {
            if demo && !self.looks.iter().any(|l| l.starts_with("music")) {
                ui.add_space(8.0);
                ui.label(prose(msg!("window-demo-no-music")));
            } else {
                self.music.ui(ui);
            }
        }
        ui.add_enabled_ui(!busy && !self.closing, |ui| self.footer(ui));
        leave
    }

    /// The rows of More on the computer: the phone's, without the pages that are tabs here.
    fn desk_more_list(&mut self, ui: &mut egui::Ui, demo: bool) {
        self.alarms.count_is_drawn();
        let offer = phone::Offer { favourites: false, automatic: false, measure: cfg!(feature = "measure") && self.shows(Extra::Measure), language: !demo, backup: !demo };
        let facts = self.more_facts();
        let tabs = [phone::Screen::Rooms, phone::Screen::Alarms, phone::Screen::Favourites, phone::Screen::Automatic];
        let help = self.expert_help(false);
        let (opened, pressed) = super::phone_more::list_with_switch(ui, offer, &facts, self.lost.is_none(), &tabs, Some((self.expert, &help)));
        if let Some(screen) = opened {
            self.nav.open(screen);
        }
        if pressed {
            self.set_expert(ui.ctx(), !self.expert);
        }
    }

    /// The line under the switch: what the switch brings up in this layout (`phone`: the phone's screens, also in a narrow window on a computer),
    /// from what is drawn there and what this device and this speaker have. A part this layout never draws is not named.
    pub(super) fn expert_help(&self, phone: bool) -> String {
        use crate::i18n::msg;
        let mut items = Vec::new();
        if cfg!(feature = "measure") {
            items.push(msg!("window-expert-item-measure"));
        }
        if !phone {
            // a phone or tablet has no file picker: it plays a link only
            items.push(if cfg!(target_os = "android") { msg!("window-expert-item-play-link") } else { msg!("window-expert-item-play-files") });
            items.push(msg!("window-expert-item-music"));
        }
        items.push(msg!("window-expert-item-share"));
        if crate::app::tag::phone().is_some_and(|p| crate::app::tag::Writing::from_code(p.state()) != crate::app::tag::Writing::Missing) {
            items.push(msg!("window-expert-item-nfc"));
        }
        if !phone {
            // one part each, so the list joins them ("a, b and c") and no part holds an "and" of its own
            if self.mirror.value(Setting::Light).is_some() {
                items.push(msg!("window-expert-item-light"));
            }
            if self.mirror.value(Setting::Lock).is_some() {
                items.push(msg!("window-expert-item-lock"));
            }
        }
        super::expert::help(&items)
    }

    /// The equaliser and the modes, side by side when the page is wide enough for both (the equaliser first), else one under the other: the
    /// phone's rows and sliders at the computer's size (36 high).
    fn desk_sound(&mut self, ui: &mut egui::Ui) {
        use super::phone_playing as pp;
        let size = pp::Geo::desk().size;
        let width = ui.available_width();
        if width >= 2.0 * DESK_COLUMN_LEAST + DESK_COLUMN_GAP {
            let each = (width - DESK_COLUMN_GAP) / 2.0;
            let top = ui.cursor().top();
            let left = ui.max_rect().left();
            let mut bottom = top;
            for (n, at) in [left, left + each + DESK_COLUMN_GAP].into_iter().enumerate() {
                let mut column = ui.new_child(egui::UiBuilder::new().id_salt(("sound-column", n)).max_rect(egui::Rect::from_min_size(egui::pos2(at, top), egui::vec2(each, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                // (the first thing under the tab row: the design has no hairline over it)
                super::theme::first_section(&column);
                size.draw_with(&mut column, |ui| if n == 0 { self.phone_eq(ui) } else { self.phone_modes(ui) });
                bottom = bottom.max(column.min_rect().bottom());
            }
            ui.advance_cursor_after_rect(egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(left + width, bottom)));
        } else {
            super::theme::first_section(ui);
            size.draw_with(ui, |ui| {
                self.phone_eq(ui);
                self.phone_modes(ui);
            });
        }
    }

    /// The volume's limits, on the Sound tab: the highest volume of this room, and how far the keys go (on a phone).
    fn desk_limits(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-volume"), None);
        if self.mirror.caps.fixed_volume {
            ui.add(egui::Label::new(RichText::new(msg!("window-volume-fixed")).color(MUTED)).wrap());
            return;
        }
        self.key_limit_row(ui);
        self.ceiling_row(ui);
    }

    /// Say it in the status line when the strip can't read the speaker, and take it
    /// back once it can. Only a line that came from the strip is taken back.
    fn strip_problem(&mut self) {
        show_read_problem(&mut self.status, &mut self.strip_said, self.strip.problem());
    }

    /// What the window is doing to the speaker, as the phone screens need to know it.
    fn running(&self) -> phone::Running {
        phone::Running { measuring: self.measuring(), automatic: self.auto_file.on || self.autopilot.is_some(), clock: clock::may_be_late().is_some() }
    }

    /// One screen of the room on a phone. What is on it comes from `phone::parts`. True when the person asked for another room.
    fn phone_parts(&mut self, ui: &mut egui::Ui, busy: bool) -> Option<Leave> {
        let mut leave = None;
        // a page under More, and the queue, have a way back at the top, drawn with their heading
        let page = self.nav.screen();
        // the report is made again each time the page is opened
        if page != phone::Screen::Check {
            self.check_page = None;
        }
        phone_chrome::set_back(ui.ctx(), page.has_back_arrow().then(|| self.nav.back_target()).flatten().and_then(|to| to.back_name()));
        let parts = phone::parts(page, self.running());
        if let Some(to) = self.draw_parts(ui, parts, busy, true) {
            leave = Some(to);
        }
        phone_chrome::set_back(ui.ctx(), None);
        if phone_chrome::back_pressed(ui.ctx()) {
            self.nav.back();
        }
        leave
    }

    /// The blocks of a page, top to bottom: the phone's screens, and the pages under the computer's Rooms and More tabs, draw them the same way.
    /// `status` is false on the computer, which has its line under every tab.
    fn draw_parts(&mut self, ui: &mut egui::Ui, parts: &[Part], busy: bool, status: bool) -> Option<Leave> {
        let mut leave = None;
        for part in parts {
            // each block has its own ids: a block that comes or goes (own profiles, a slider that appears) must not shift the ids of what
            // follows, or the keyboard closes under a text box
            ui.push_id(*part as u8, |ui| match part {
                Part::Player => {
                    if self.phone_player(ui, busy) {
                        leave = Some(Leave::SwitchRoom);
                    }
                    ui.response()
                }
                Part::RoomsPage => {
                    if let Some(to) = ui.add_enabled_ui(!busy, |ui| self.phone_rooms(ui)).inner {
                        leave = Some(to);
                    }
                    ui.response()
                }
                Part::MoreList => {
                    self.alarms.count_is_drawn();
                    self.phone_more(ui);
                    ui.response()
                }
                Part::LanguageList => {
                    self.phone_language(ui);
                    ui.response()
                }
                Part::CheckReport => {
                    self.phone_check(ui);
                    ui.response()
                }
                Part::BackupPage => {
                    self.backup_page(ui);
                    ui.response()
                }
                // the form may be dimmed, but a running announcement can always be stopped: only the button that starts one is held back
                Part::SayForm => {
                    let held_back = busy || self.lost.is_some();
                    ui.scope(|ui| self.phone_say(ui, held_back)).response
                }
                Part::FavouritesList => {
                    let room = clean_text(&self.sp.player().room);
                    ui.add_enabled_ui(!busy, |ui| self.favourites.phone_ui(ui, &room)).response
                }
                Part::SleepTimer => ui.add_enabled_ui(!busy, |ui| self.strip.phone_sleep(ui)).response,
                Part::FadeByHand => ui.add_enabled_ui(!busy, |ui| self.strip.phone_fade(ui)).response,
                Part::AlarmList => ui
                    .add_enabled_ui(!busy, |ui| {
                        if let Some(m) = self.alarms.phone_ui(ui) {
                            self.status = Some(Status::action(m));
                        }
                    })
                    .response,
                Part::QueueList => ui.add_enabled_ui(!busy, |ui| self.queue_panel.phone_list(ui)).response,
                Part::SoundProfiles => ui.add_enabled_ui(!busy, |ui| self.held_while_announcing(ui, |p, ui| p.phone_sound_profiles(ui))).response,
                Part::YourProfiles => ui.add_enabled_ui(!busy, |ui| self.held_while_announcing(ui, |p, ui| p.phone_profiles(ui))).response,
                Part::Limits => ui.add_enabled_ui(!busy, |ui| self.phone_limits(ui)).response,
                Part::Automatic => ui.add_enabled_ui(!busy, |ui| self.phone_automatic(ui)).response,
                Part::Clock => ui.add_enabled_ui(!busy, |ui| self.phone_clock(ui)).response,
                // the one place where the phone's own controls are chosen: the computer's window never comes through here (see `phone_widgets`)
                Part::Eq => ui.add_enabled_ui(!busy, |ui| self.held_while_announcing(ui, |p, ui| p.phone_eq(ui))).response,
                Part::Modes => ui.add_enabled_ui(!busy, |ui| self.held_while_announcing(ui, |p, ui| p.phone_modes(ui))).response,
                Part::Measurement => {
                    #[cfg(feature = "measure")]
                    {
                        // a measurement that runs takes the window over, with its own heading; the page has the screen's title otherwise
                        if self.blind.running() {
                            // a blind test that runs is the whole page: no introduction to measuring, no button that measures
                            self.blind.phone_running_ui(ui);
                        } else if self.running().measuring {
                            // and a measurement that runs shows no blind test
                            if let Some(st) = &self.state {
                                self.room.ui(ui, &self.sp, st, false, true);
                            }
                            if let Some(s) = self.room.take_try() {
                                self.send(Cmd::TrySuggestion(s));
                            }
                        } else {
                            self.phone_measure(ui);
                        }
                        let (ctx, restoring) = (ui.ctx().clone(), self.restoring());
                        self.start_wanted(&ctx, restoring);
                    }
                    ui.response()
                }
                Part::MeasureRows => {
                    #[cfg(feature = "measure")]
                    self.phone_measure_rows(ui);
                    ui.response()
                }
                Part::SeatsBody => {
                    #[cfg(feature = "measure")]
                    self.seats.phone_ui(ui);
                    ui.response()
                }
                Part::BlindBody => {
                    #[cfg(feature = "measure")]
                    {
                        if let Some(st) = &self.state {
                            self.blind.phone_ui(ui, &self.sp, st, self.room.running() || self.room.setting_sub());
                        }
                        let (ctx, restoring) = (ui.ctx().clone(), self.restoring());
                        self.start_wanted(&ctx, restoring);
                    }
                    ui.response()
                }
                Part::Status if !status => ui.response(),
                Part::Status => {
                    ui.add_space(8.0);
                    if self.nav.screen() == phone::Screen::Rooms {
                        super::status_line_sized(ui, &self.status, 14.0, Some(PAPER));
                    } else {
                        super::status_line(ui, &self.status);
                    }
                    ui.response()
                }
            });
                }
        leave
    }

    /// What the Rooms page shows, from what the speakers said, and what was pressed on it. `Some` when the person picked another room.
    fn phone_rooms(&mut self, ui: &mut egui::Ui) -> Option<Leave> {
        use super::phone_rooms as pr;
        let ctx = ui.ctx().clone();
        self.rooms_page.poll(&ctx, &self.sp, false);
        let me = self.sp.player().clone();
        let lost = self.lost.is_some();
        let here_group = self.state.as_ref().map(|s| s.grouped_with.clone()).unwrap_or_default();
        let members = crate::app::room_list::members(&me, &here_group, &self.rooms_page.glance, &self.rooms, &self.rooms_page.joined, lost);
        let lines = pr::lines_of(&members);
        let own_line_in = self.state.as_ref().is_some_and(|s| s.caps.line_in);
        // a room that can't be reached has nothing to do: its actions would all fail
        let mut actions = if lost { pr::Actions::default() } else { pr::actions_from(&me.uuid, &lines, &crate::app::room_list::choices(&members, &me.uuid, &self.line_in_rooms, self.strip.can_move()), own_line_in) };
        actions.tv = self.state.as_ref().is_some_and(|s| s.caps.tv) && !self.picture_no_tv;
        let grouped = !here_group.is_empty();
        let volume = rooms_volume(self.levels.as_ref(), self.group_mirror, &self.room_mirror, grouped, self.levels_seen, self.mirror.volume);
        let held = self.announcer.holds_room();
        let model = pr::Model {
            here: me.uuid.clone(),
            pause_all: pause_everywhere_shown(crate::adapters::demo::active(), lines.len()),
            resume_all: self.any_paused(),
            searching: self.rooms_page.searching(),
            lines,
            actions,
            volume,
            volume_held: held,
            stale: self.rooms_page.failed,
            working: rooms_waiting(&self.rooms_working, Instant::now()),
            ticked: self.gather_ticked.clone(),
            offer: self.gather_offer.as_ref().map(|o| pr::OfferShown { text: o.text(), offer: o.clone() }),
        };
        let reply = pr::show(ui, &model, &mut self.rooms_page.open);
        if let Some(id) = &reply.tick {
            pr::toggled(&mut self.gather_ticked, id);
        }
        // an answer or a new press ends the question; the switches go off when the rooms are sent
        if reply.gather.is_some() || reply.gather_anyway.is_some() || reply.dissolve || reply.gather_no {
            self.gather_offer = None;
        }
        if reply.gather.is_some() {
            self.gather_ticked.clear();
        }
        self.scenes.ui(ui);
        let to_do = rooms_do(&reply);
        if to_do.look_now {
            self.rooms_page.poll(&ctx, &self.sp, true);
        }
        if let Some(id) = to_do.joined {
            self.rooms_page.joined_room(id);
        }
        for cmd in to_do.cmds {
            self.send(cmd);
        }
        if let Some(key) = reply.key.clone() {
            self.wait_for_rooms(key);
        }
        if to_do.look_soon {
            self.rooms_page.look_soon();
        }
        if !held {
            if let Some(v) = reply.group_volume {
                self.set_shown_volume(v);
                self.change_volume(Aim::Group, v);
            }
            if let Some((id, v)) = reply.room_volume {
                let room = self.levels.as_ref().and_then(|l| l.rooms.iter().find(|(p, _)| p.uuid == id).map(|(p, _)| p.clone()));
                if let Some(room) = room {
                    self.room_mirror.insert(id, v);
                    self.change_volume(Aim::Room(room), v);
                }
            }
            if let Some(v) = reply.this_room_volume {
                self.mirror.volume = v;
                self.change_volume(Aim::Own, v);
            }
            if reply.level_all {
                let level = self.group_mirror;
                self.room_mirror.values_mut().for_each(|v| *v = level);
                self.last_edit = Instant::now();
                self.send(Cmd::LevelAll(level));
            }
        }
        // another room: control it, and go to Playing there
        reply.switch.and_then(|id| room_picked(&id, &self.rooms_page.glance.iter().map(|l| l.room.clone()).collect::<Vec<_>>(), &self.rooms)).map(Leave::Room)
    }

    /// What Playing shows, from what the speaker said, and what was pressed on it. True when the person asked for another room.
    fn phone_player(&mut self, ui: &mut egui::Ui, busy: bool) -> bool {
        use super::phone_playing as pp;
        let (model, length) = self.player_model(busy);
        let held = self.announcer.holds_room();
        let reply = if phone::sideways(ui.ctx()) { pp::gate(super::desktop::strip(ui, &model, pp::Env::now(), pp::Geo::sideways(ui.clip_rect().height())), held) } else { pp::gate(pp::show(ui, &model), held) };
        if reply.rooms {
            self.nav.open(phone::Screen::Rooms);
        }
        if reply.queue {
            self.nav.open(phone::Screen::Queue);
        }
        if reply.favourites {
            self.nav.open(phone::Screen::Favourites);
        }
        self.player_reply(&reply, length)
    }

    /// What the player shows (the phone's Playing screen and the computer's player), from what the speaker said, and the length of the song.
    fn player_model(&mut self, busy: bool) -> (super::phone_playing::Model, Option<Duration>) {
        use super::phone_playing as pp;
        let track = self.strip.track();
        let lost = self.lost.is_some();
        let read = self.state.is_some();
        let tv = track.as_ref().is_some_and(|t| t.is_tv);
        let look = pp::look_of(lost, read, tv, track.is_some());
        let st = self.state.clone();
        let muted = self.muted_now();
        let mut chips: Vec<String> = Vec::new();
        let mut alert: Option<String> = None;
        if let Some(st) = &st {
            chips.push(match st.trueplay {
                Trueplay::On => msg!("window-trueplay-on"),
                Trueplay::Off => msg!("window-trueplay-off"),
                Trueplay::NotTuned => msg!("window-trueplay-not-tuned"),
            });
            if tv && st.night {
                chips.insert(0, msg!("window-mode-night"));
            }
            chips.extend(battery_chip(st));
            alert = battery_is_low(st).then(|| battery_chip(st)).flatten();
        }
        let first = match (&track, &st) {
            (Some(t), Some(st)) if t.is_tv => {
                let (word, _, line) = hud_words(st);
                if line.is_empty() { word } else { line }
            }
            (Some(t), _) => t.source.clone(),
            _ => String::new(),
        };
        let source_line = std::iter::once(first).chain(chips).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(super::phone_playing::CHIP_GAP);
        let mates: Vec<String> = st.as_ref().map(|s| s.grouped_with.iter().map(|m| clean_text(m)).collect()).unwrap_or_default();
        let held = self.announcer.holds_room();
        let fixed = self.mirror.caps.fixed_volume;
        let grouped = self.levels.is_some();
        let volume = if fixed {
            Err(msg!("window-volume-fixed"))
        } else if self.levels.as_ref().is_some_and(|l| !l.group_can_change()) {
            Err(msg!("window-volume-fixed-group"))
        } else {
            Ok(pp::Volume { name: if grouped { msg!("window-section-volume-group") } else { msg!("window-section-volume") }, value: self.shown_volume(), muted, grouped: !mates.is_empty() })
        };
        let mut profiles: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        profiles.extend(self.saved.iter().cloned());
        let length = track.as_ref().and_then(|t| t.length);
        // shuffle and repeat only where the speaker has a queue
        let modes = self.strip.play_modes().map(|m| pp::ModeButtons { shuffle: m.mode.shuffle(), repeat: m.mode.repeat() });
        let mut model = pp::Model {
            look,
            room: clean_text(&self.sp.player().room),
            group_line: (!mates.is_empty()).then(|| msg!("window-plays-together", rooms = crate::i18n::list_and(&mates))),
            lost: self.lost.as_ref().map(|e| lost_line(&e.lost_text(), self.measuring())),
            // what a profile tap did is said by the notice on this screen, and by the status line on Sound
            status: playing_status(&self.status),
            notice: self.notice.as_ref().map(|n| msg!("window-profile-changed", name = n.name.as_str())),
            undo_enabled: !held,
            undo_offered: self.notice.as_ref().is_some_and(|n| n.step.is_some()),
            title: track.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
            by: track.as_ref().map(|t| t.by.clone()).unwrap_or_default(),
            source_line,
            alert,
            cover: track.as_ref().and_then(|t| t.cover),
            progress: track.as_ref().filter(|t| !t.is_tv).and_then(|t| {
                let (pos, len) = (t.position?, t.length.filter(|l| !l.is_zero())?);
                Some(pp::Progress { fraction: crate::domain::strip::fraction(Some(pos), Some(len)).unwrap_or(0.0), position: crate::domain::now::clock(pos), length: crate::domain::now::clock(len), seek: t.buttons.seek })
            }),
            transport: track.as_ref().filter(|t| !t.is_tv && t.buttons.play_pause).map(|t| pp::Transport { previous: t.buttons.previous, next: t.buttons.next, playing: t.buttons.playing, modes }),
            volume,
            profiles,
            moving: pp::moving(track.as_ref().is_some_and(|t| t.buttons.playing), lost, track.as_ref().is_some_and(|t| t.stale)),
            stale: track.as_ref().is_some_and(|t| t.stale),
            enabled: !busy && !held && look != pp::Look::Gone && look != pp::Look::Loading,
            tv_check: st.as_ref().filter(|_| tv).and_then(crate::app::atmos::why).map(|w| (w.summary, w.causes)),
            tv_check_open: self.tv_check_open,
        };
        pp::look_for_picture(&mut model, &self.looks);
        (model, length)
    }

    /// What was pressed on the player. True when the person asked for another room.
    fn player_reply(&mut self, reply: &super::phone_playing::Reply, length: Option<Duration>) -> bool {
        let held = self.announcer.holds_room();
        let mut switch_room = false;
        if reply.previous {
            self.strip.press_action(crate::app::playback::Action::Previous);
        }
        if reply.next {
            self.strip.press_action(crate::app::playback::Action::Next);
        }
        if reply.toggle {
            self.strip.toggle_play();
        }
        if let (Some(f), Some(len)) = (reply.seek, length) {
            self.strip.press_action(crate::app::playback::Action::Seek(crate::domain::strip::seek_target(f, len)));
        }
        if reply.unmute {
            self.unmute();
        }
        if reply.mute {
            if self.muted_now() {
                self.unmute();
            } else {
                self.mute();
            }
        }
        if let Some(change) = reply.mode.filter(|_| !held) {
            self.strip.change_mode(change);
        }
        // the minus and the plus: one step from where the speaker is, stopping at the limit for the keys, as they did before
        if let Some(d) = reply.step {
            self.step_volume(d * STEP);
        }
        if let Some(v) = reply.volume {
            if self.levels.is_some() {
                let before = self.group_mirror;
                self.group_mirror = v;
                for r in self.room_mirror.values_mut() {
                    *r = scaled(*r, before, v);
                }
                self.change_volume(Aim::Group, v);
            } else {
                self.mirror.volume = v;
                self.change_volume(Aim::Own, v);
            }
        }
        if let Some(name) = reply.profile.clone().filter(|_| !held) {
            self.send(Cmd::Profile(name));
        }
        if reply.undo {
            // the notice's Undo is for the step its profile made: if another change saved a newer one meanwhile, it says so and does nothing
            let step = self.notice.as_ref().and_then(|n| n.step.clone());
            self.send(Cmd::UndoStep(step));
        }
        if reply.toggle_check {
            self.tv_check_open = !self.tv_check_open;
        }
        if reply.choose_room {
            switch_room = true;
        }
        switch_room
    }

    /// The bar at the bottom and the small player above it, outside the page: they reach the edges of the window, and the page ends where
    /// they start. Called before the page is drawn, so the page is what is left. Nothing on the computer's window, and nothing while a
    /// measurement takes the window over or the keyboard is up (see `shell::chrome`).
    pub fn chrome(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let shell = phone::shell_in(&ctx);
        let insets = shell::insets(&ctx);
        let song = self.strip.mini();
        let on = shell::chrome(shell, self.measuring(), insets.keyboard_up(), self.nav.screen() == phone::Screen::Playing, song.is_some());
        if !on.bar {
            return;
        }
        shell::set_chrome(&ctx, on);
        let layout = shell::layout(ctx.content_rect(), insets, on);
        let (from, to) = (layout.content.left(), layout.content.right());
        let bar = layout.bar.expect("a bar was asked for");
        let mut tapped = None;
        egui::Panel::bottom("phone-bar").exact_size(bar.height()).frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
            tapped = phone_chrome::bar(ui, ui.max_rect(), from, to, self.nav.screen().tab());
        });
        let mut reply = phone_chrome::MiniReply::Nothing;
        let look = transitions::step(&ctx, self.nav.screen());
        if let (Some(mini), Some(rect)) = (song, layout.mini) {
            // the speaker is not touched while it is being put back or measured, or while an announcement holds the room
            let enabled = shell::mini_enabled(self.closing, self.measuring(), self.restoring(), self.announcer.holds_room());
            egui::Panel::bottom("phone-mini").exact_size(rect.height()).frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
                let ground = ui.max_rect();
                reply = phone_chrome::mini_player(ui, ground, egui::Rect::from_min_max(egui::pos2(from, ground.top()), egui::pos2(to, ground.bottom())), &mini, enabled);
            });
            transitions::paint_rise(&ctx, ui.layer_id(), rect, INK_2, look);
        }
        if let Some(tab) = tapped {
            self.nav.select(tab);
        }
        match reply {
            phone_chrome::MiniReply::Open => {
                transitions::opened_from_mini(&ctx);
                self.nav.select(phone::Tab::Playing);
            }
            phone_chrome::MiniReply::Toggle => self.strip.toggle_play(),
            phone_chrome::MiniReply::Nothing => {}
        }
    }

    /// Draw a part that changes the volume or the sound, greyed out with a hint while an announcement runs: its put-back
    /// would fight the change (#223). The fade buttons do the same through the strip.
    fn held_while_announcing(&mut self, ui: &mut egui::Ui, part: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let held = self.announcer.holds_room();
        while_held(ui, held, |ui| part(self, ui));
    }

    /// The last block of the phone's Sound: the highest volume for this room, and (on a phone) how far the volume keys may go.
    fn phone_limits(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-volume"), None);
        let tip = if cfg!(target_os = "android") { msg!("window-ceiling-tip-phone") } else { msg!("window-ceiling-tip") };
        let on = self.ceiling.is_some();
        if phone_widgets::switch(ui, &msg!("window-ceiling"), on).on_hover_text(tip).clicked() {
            // a little above where it is now, so turning it on does not turn the room down by itself
            self.ceiling = if on { None } else { Some((self.shown_volume() + 10).clamp(10, 100)) };
            self.save_ceiling();
        }
        if let Some(level) = self.ceiling {
            let mut v = level;
            let r = phone_widgets::slider(ui, &msg!("window-ceiling"), &mut v, 1, 100, &|x| x.to_string());
            if r.changed() {
                self.ceiling = Some(v);
            }
            // kept when the thumb is let go, not on every step of the drag
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.save_ceiling();
            }
        }
        if cfg!(target_os = "android") {
            let on = self.key_limit.is_some();
            if phone_widgets::switch(ui, &msg!("window-keys-limit"), on).on_hover_text(msg!("window-keys-limit-tip")).clicked() {
                self.key_limit = if on { None } else { Some((self.shown_volume() + 10).clamp(10, 100)) };
                self.save_key_limit();
            }
            if let Some(level) = self.key_limit {
                let mut v = level;
                let r = phone_widgets::slider(ui, &msg!("window-keys-limit"), &mut v, 10, 100, &|x| x.to_string());
                if r.changed() {
                    self.key_limit = Some(v);
                    self.save_key_limit();
                }
            }
        }
    }

    /// The top of the phone's Sound, outside the scroll so Undo is always in view: the heading, and Undo at the right.
    fn sound_header(&mut self, ui: &mut egui::Ui) {
        let held = self.announcer.holds_room();
        let label = msg!("window-undo");
        let w = super::theme::width_of(ui, super::theme::prose_sized(&label, 16.0)).max(phone::TOUCH);
        let full = ui.available_width();
        let top = ui.cursor().min;
        let name = phone::Screen::Sound.title();
        // the heading and Undo side by side while the heading's longest word fits beside it; else Undo on its own line under it, still at the right
        let beside = (full - w - 12.0).max(40.0);
        let side_by_side = super::theme::width_of(ui, super::theme::big(&name, 24.0)) <= beside || name.split_whitespace().map(|word| super::theme::width_of(ui, super::theme::big(word, 24.0))).fold(0.0, f32::max) <= beside;
        let title = ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(top, egui::vec2(if side_by_side { beside } else { full }, 1000.0))), |ui| {
            phone_chrome::screen_title(ui, &name);
        });
        let undo_top = if side_by_side { top.y + 2.0 } else { title.response.rect.bottom() };
        let undo_rect = egui::Rect::from_min_size(egui::pos2(top.x + full - w, undo_top), egui::vec2(w, phone::TOUCH));
        let undo = ui
            .scope_builder(egui::UiBuilder::new().max_rect(undo_rect), |ui| ui.add_enabled_ui(!held, |ui| phone_widgets::text_action(ui, &label).on_hover_text(msg!("window-undo-tip"))).inner)
            .inner;
        if held {
            undo.clone().on_disabled_hover_text(msg!("window-announcing-hold"));
        }
        if undo.clicked() {
            self.send(Cmd::Undo);
        }
        // the title has moved the cursor to its own bottom already: only what Undo reaches further down is left to take
        let more = undo_rect.bottom() - ui.cursor().top();
        if more > 0.0 {
            ui.allocate_space(egui::vec2(full, more));
        }    }

    /// Only on a phone: how far the volume keys may take the volume. Off unless the person turns it on.
    fn key_limit_row(&mut self, ui: &mut egui::Ui) {
        if !cfg!(target_os = "android") {
            return;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let on = self.key_limit.is_some();
            if toggle(ui, &msg!("window-keys-limit"), on).on_hover_text(msg!("window-keys-limit-tip")).clicked() {
                // a little above where it is now, so the first press is not refused
                self.key_limit = if on { None } else { Some((self.shown_volume() + 10).clamp(10, 100)) };
                self.save_key_limit();
            }
        });
        if let Some(mut limit) = self.key_limit {
            // on a row of its own, so the switch and the slider never push each other off a narrow screen
            ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(SLIDER_MIN);
            if ui.add(egui::Slider::new(&mut limit, 10..=100).trailing_fill(true)).changed() {
                self.key_limit = Some(limit);
                self.save_key_limit();
            }
        }
    }

    /// The highest volume for this room. Off unless the person turns it on. It works while the window is open.
    fn ceiling_row(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let on = self.ceiling.is_some();
            if toggle(ui, &msg!("window-ceiling"), on).on_hover_text(if cfg!(target_os = "android") { msg!("window-ceiling-tip-phone") } else { msg!("window-ceiling-tip") }).clicked() {
                // a little above where it is now, so turning it on does not turn the room down by itself
                self.ceiling = if on { None } else { Some((self.shown_volume() + 10).clamp(10, 100)) };
                self.save_ceiling();
            }
        });
        if let Some(mut level) = self.ceiling {
            ui.spacing_mut().slider_width = (ui.available_width() - 60.0).max(SLIDER_MIN);
            let r = ui.add(egui::Slider::new(&mut level, 1..=100).trailing_fill(true));
            if r.changed() {
                self.ceiling = Some(level);
            }
            // kept when the slider is let go, not on every step of the drag
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.save_ceiling();
            }
        }
    }

    /// Keep the ceiling: the worker writes the file and says what it did, so the window never waits on the disk.
    fn save_ceiling(&mut self) {
        self.ceiling_edit = Instant::now();
        self.send(Cmd::Ceiling(self.ceiling));
    }

    fn save_key_limit(&mut self) {
        if let Err(e) = store().save_key_limit(self.key_limit) {
            self.status = Some(Status::action(Err(e.to_string())));
        }
    }

    /// The sliders of the sound, and then the home theatre levels: only for a speaker that has them, with a value inside the range.
    fn eq_rows(&mut self) -> Vec<(Setting, i64, i64, i64)> {
        let caps = self.mirror.caps;
        let m = &mut self.mirror;
        let mut rows: Vec<(Setting, i64, i64, i64)> = Vec::new();
        for s in [Setting::Sub, Setting::Bass, Setting::Treble, Setting::Surround, Setting::Height] {
            if let (true, Kind::Level { min, max }) = (phone::eq_shown(&caps, s), s.kind()) {
                rows.push((s, m.level(s), min, max));
            }
        }
        for s in [Setting::MusicSurround, Setting::AudioDelay, Setting::Crossover] {
            if let (true, Kind::Level { min, max }) = (m.supports(s), s.kind()) {
                if let Some(val) = m.level_mut(s) {
                    rows.push((s, *val, min, max));
                }
            }
        }
        rows
    }

    /// The sound sliders as the phone draws them: one row each, with a minus and a plus. The values go to the speaker the way the
    /// computer's sliders send them: every change is kept in `pending`, and the speaker is written to when it has settled.
    fn phone_eq(&mut self, ui: &mut egui::Ui) {
        // the first slider's name belongs to the slider: no band of empty space under the heading
        section_with_gap(ui, &msg!("window-section-eq"), Some(mono(msg!("window-eq-flat"))), 2.0);
        let mut rows = self.eq_rows();
        let mut changed = None;
        for (s, val, min, max) in rows.iter_mut() {
            let min = *min;
            let r = phone_widgets::slider(ui, &setting_label(*s), val, min, *max, &|v| if min < 0 { signed(v) } else { v.to_string() });
            if let Some(tip) = setting_tip(*s) {
                r.clone().on_hover_text(tip);
            }
            if r.changed() {
                changed = Some((*s, *val));
            }
        }
        for (s, val, ..) in rows {
            self.mirror.set_level(s, val);
        }
        if let Some((s, v)) = changed {
            self.edit(s, Value::Level(v));
        }
    }

    /// The modes as the phone draws them: a switch for each (it says On or Off), and a row of choices for the music at the back and for
    /// the speech. The same ones as on the computer, for the same speakers.
    fn phone_modes(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-modes"), None);
        let tv = self.mirror.caps.tv;
        if phone_widgets::switch(ui, &msg!("window-mode-loudness"), self.mirror.loudness).on_hover_text(msg!("window-mode-loudness-tip")).clicked() {
            self.mirror.loudness = !self.mirror.loudness;
            self.edit(Setting::Loudness, Value::On(self.mirror.loudness));
        }
        if tv && phone_widgets::switch(ui, &msg!("window-mode-night"), self.mirror.night).on_hover_text(msg!("window-mode-night-tip")).clicked() {
            self.mirror.night = !self.mirror.night;
            self.edit(Setting::Night, Value::On(self.mirror.night));
        }
        let tuned = self.mirror.trueplay != Trueplay::NotTuned;
        let on = self.mirror.trueplay == Trueplay::On;
        let r = ui.add_enabled_ui(tuned, |ui| phone_widgets::switch(ui, &msg!("window-mode-trueplay"), on)).inner;
        let r = if tuned { r.on_hover_text(msg!("window-mode-trueplay-tip")) } else { r.on_disabled_hover_text(crate::domain::setting::not_tuned()) };
        if r.clicked() {
            self.mirror.trueplay = if on { Trueplay::Off } else { Trueplay::On };
            self.edit(Setting::Trueplay, Value::On(!on));
        }
        if let Some(on) = self.mirror.surrounds_on.filter(|_| self.mirror.supports(Setting::SurroundsOn)) {
            if phone_widgets::switch(ui, &msg!("window-mode-surrounds"), on).on_hover_text(msg!("window-mode-surrounds-tip")).clicked() {
                self.mirror.surrounds_on = Some(!on);
                self.edit(Setting::SurroundsOn, Value::On(!on));
            }
        }
        if let Some(now) = self.mirror.music_mode.filter(|_| self.mirror.supports(Setting::MusicMode)) {
            ui.add_space(6.0);
            let labels: Vec<String> = MusicMode::ALL.iter().map(|o| music_mode_label(*o)).collect();
            let at = MusicMode::ALL.iter().position(|o| *o == now).unwrap_or(0);
            if let Some(i) = phone_widgets::choices_tip(ui, &msg!("window-mode-music"), &labels, at, &msg!("window-mode-music-tip")) {
                if MusicMode::ALL[i] != now {
                    self.mirror.music_mode = Some(MusicMode::ALL[i]);
                    self.edit(Setting::MusicMode, Value::MusicMode(MusicMode::ALL[i]));
                }
            }
        }
        // how far each rear speaker is from where you sit: only when the bar said so
        for setting in [Setting::LeftRearDistance, Setting::RightRearDistance] {
            let now = match setting {
                Setting::LeftRearDistance => self.mirror.left_rear,
                _ => self.mirror.right_rear,
            };
            let Some(now) = now.filter(|_| self.mirror.supports(setting)) else { continue };
            ui.add_space(6.0);
            let labels: Vec<String> = Distance::ALL.iter().map(|o| distance_label(*o)).collect();
            let at = Distance::ALL.iter().position(|o| *o == now).unwrap_or(0);
            if let Some(i) = phone_widgets::choices_tip(ui, &setting_label(setting), &labels, at, &msg!("window-setting-rear-tip")) {
                if Distance::ALL[i] != now {
                    match setting {
                        Setting::LeftRearDistance => self.mirror.left_rear = Some(Distance::ALL[i]),
                        _ => self.mirror.right_rear = Some(Distance::ALL[i]),
                    }
                    self.edit(setting, Value::Distance(Distance::ALL[i]));
                }
            }
        }
        if tv {
            ui.add_space(6.0);
            let labels: Vec<String> = Speech::ALL.iter().map(|o| speech_label(*o)).collect();
            let at = Speech::ALL.iter().position(|o| *o == self.mirror.speech).unwrap_or(0);
            if let Some(i) = phone_widgets::choices_tip(ui, &msg!("window-mode-speech"), &labels, at, &msg!("window-mode-speech-tip")) {
                if self.mirror.speech != Speech::ALL[i] {
                    self.mirror.speech = Speech::ALL[i];
                    self.edit(Setting::Speech, Value::Speech(Speech::ALL[i]));
                }
            }
        }
    }

    fn profiles(&mut self, ui: &mut egui::Ui) {
        self.profiles_block(ui)
    }

    /// The top of the phone's Sound: the four fixed profiles and your own, as the buttons of Playing (two to a row when a name does not fit four).
    fn phone_sound_profiles(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-profiles"), None);
        let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        names.extend(self.saved.iter().cloned());
        let ctx = ui.ctx().clone();
        let compact = super::phone_playing::compact(ctx.zoom_factor(), ctx.content_rect().width());
        let per = super::phone_playing::per_row_for(ui, &names, compact, ui.available_width());
        if let Some(i) = phone_widgets::profile_buttons(ui, &names, per) {
            // the part is greyed out while an announcement holds the room (see `held_while_announcing`)
            self.send(Cmd::Profile(names[i].clone()));
        }
    }

    /// Under the sound on the phone's Sound: save this sound, remove a profile of your own (after a question), for a while, share and the tag.
    fn phone_profiles(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-phone-your-profiles"), None);
        self.profiles_body(ui, None);
    }

    /// Save this sound, your profiles with Remove, for a while, share and the tag: what the phone and the computer both show under the sound.
    /// `desk`: on the computer, the name box, Save, Switch for a while and Undo stand on one line when `Some(true)` (there is room), else
    /// the name box and Save on one line and the other two under them.
    fn profiles_body(&mut self, ui: &mut egui::Ui, desk: Option<bool>) {
        // its own id and its own block: profiles that come and go around it must not close the keyboard
        let mut save = false;
        let mut undo = false;
        let mut start = None;
        ui.push_id("sound-save", |ui| {
            let Some(wide) = desk else {
                let field = ui.add(super::theme::line_edit(&mut self.new_name).id_salt("sound-profile-name").hint_text(msg!("window-phone-profile-name-hint")).desired_width(ui.available_width()));
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                save = phone_widgets::text_action(ui, &msg!("window-phone-save-sound")).clicked() || entered;
                return;
            };
            let (save_label, hold_label, undo_label) = (msg!("window-phone-save-sound"), msg!("window-hold-switch"), msg!("window-undo"));
            let word = |ui: &egui::Ui, t: &str| super::theme::width_of(ui, super::theme::prose_sized(t, 16.0)).max(phone::TOUCH);
            let gap = ui.spacing().item_spacing.x;
            let others = if self.held.is_some() { word(ui, &undo_label) } else { word(ui, &hold_label) + word(ui, &undo_label) + gap };
            // one line only when the name box keeps a usable width at this text size, otherwise the link and Undo go under it
            let wide = wide && ui.available_width() >= word(ui, &save_label) + gap + others + gap + 140.0;
            let tail = word(ui, &save_label) + gap + if wide { others + gap } else { 0.0 };
            ui.horizontal(|ui| {
                let field = ui.add(super::theme::line_edit(&mut self.new_name).id_salt("sound-profile-name").hint_text(msg!("window-phone-profile-name-hint")).desired_width((ui.available_width() - tail).max(80.0)));
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                save = phone_widgets::text_action(ui, &save_label).clicked() || entered;
                if wide {
                    start = self.hold_link(ui, &hold_label);
                    undo = phone_widgets::text_action(ui, &undo_label).on_hover_text(msg!("window-undo-tip")).clicked();
                }
            });
            if !wide {
                ui.horizontal(|ui| {
                    start = self.hold_link(ui, &hold_label);
                    undo = phone_widgets::text_action(ui, &undo_label).on_hover_text(msg!("window-undo-tip")).clicked();
                });
            }
        });
        if undo {
            self.send(Cmd::Undo);
        }
        if let Some(n) = start {
            self.start_hold(&ui.ctx().clone(), n);
        }
        if save && !self.new_name.trim().is_empty() {
            let name = self.new_name.trim().to_string();
            self.new_name.clear();
            // one of the four, in any capitals: the same question as the buttons under it, not a refusal. The name waits for the answer
            match profile::built_in_key(&name) {
                Some(key) => {
                    self.save_name_waiting = name;
                    self.ask_to_change(key, "save", egui::Id::NULL.with("sound-profile-name"));
                }
                None => self.send(Cmd::Save(name)),
            }
        }
        self.built_in_rows(ui);
        self.phone_remove_rows(ui);
        if desk.is_none() {
            self.hold(ui);
        } else {
            self.hold_running(ui);
        }
        // sharing a profile and writing it to a tag are behind the switch; a profile link or a tap on a tag that came from outside works anyway
        if self.shows(Extra::ShareProfile) {
            self.share(ui);
        }
        if self.shows(Extra::NfcTag) {
            self.tag(ui);
        }
        // a profile somebody sent you can always be pasted: only sharing one is behind the switch
        self.import_box(ui);
    }

    /// The computer's "Switch for a while": a link that opens the length and the profile. While a hold runs there is no link (the line under
    /// the profiles says how long is left, with its end). The profile that was picked, if any.
    fn hold_link(&mut self, ui: &mut egui::Ui, label: &str) -> Option<String> {
        if self.held.is_some() {
            return None;
        }
        let link = phone_widgets::text_action(ui, label);
        let mut pick = None;
        // a click inside does not close it: the length is picked first, then the profile (that closes it), or a click outside, or Escape
        egui::Popup::menu(&link).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_min_width(240.0);
            ui.label(mono(msg!("window-hold-length")));
            ui.horizontal_wrapped(|ui| {
                for m in crate::domain::hold::MENU_MINUTES {
                    if toggle(ui, &crate::domain::sleep::menu_label(m), self.hold_minutes == m).clicked() {
                        self.hold_minutes = m;
                    }
                }
            });
            ui.label(mono(msg!("window-hold-start")));
            ui.horizontal_wrapped(|ui| {
                for name in self.pickable() {
                    if toggle(ui, &name, false).on_hover_text(msg!("window-hold-tip")).clicked() {
                        pick = Some(name);
                        ui.close();
                    }
                }
            });
            ui.add(egui::Label::new(prose(msg!("window-hold-needs-open"))).wrap());
        });
        pick
    }

    /// A hold that runs: how long is left, with its end. Nothing when there is none.
    fn hold_running(&mut self, ui: &mut egui::Ui) {
        if !hold_alive(self.held.is_some(), self.autopilot.as_ref().map(|h| h.is_done())) {
            self.held = None;
        }
        let Some(h) = &self.held else { return };
        let left = h.ends.saturating_duration_since(Instant::now());
        let text = msg!("window-hold-running", profile = h.profile.as_str(), left = crate::domain::sleep::left(left));
        let mut end = false;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(text);
            end = toggle(ui, &msg!("window-hold-end"), false).clicked();
        });
        ui.label(prose(msg!("window-hold-needs-open")));
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        if end {
            self.end_hold(&ui.ctx().clone());
        }
    }

    /// The question about one of the four built-in profiles. `kind` is `save` (the sound you have now), `import` (the sound you were sent) or `back` (the
    /// original again). The safe answer, Keep, is the one that has focus.
    fn ask_to_change(&mut self, key: &str, kind: &str, back_to: egui::Id) {
        // the names of the buttons start with a capital: so do the questions
        let shown = key.chars().next().map(|c| c.to_uppercase().chain(key.chars().skip(1)).collect::<String>()).unwrap_or_default();
        let key_shown = shown.as_str();
        let answers = if kind == "back" { (msg!("window-builtin-put-back"), msg!("window-profile-keep-it")) } else { (msg!("window-builtin-change-it"), msg!("window-profile-keep-it")) };
        let (title, question): (String, fn(&str) -> String) = match kind {
            "back" => (msg!("window-builtin-back-title", name = key_shown), |_| msg!("window-builtin-back-question")),
            "import" => (msg!("window-builtin-save-title", name = key_shown), |n| msg!("window-builtin-import-question", name = n)),
            _ => (msg!("window-builtin-save-title", name = key_shown), |n| msg!("window-builtin-save-question", name = n)),
        };
        self.builtin_asking.ask_about_with(&format!("{kind}:{key}"), title, key_shown, question, back_to, answers);
    }

    /// The question of [Self::ask_to_change] was closed with Keep or Back: the text and the names it took out of their boxes go back, unless
    /// the person has typed something new there since.
    fn give_back_typing(&mut self) {
        let mut lost = false;
        for (waiting, shown) in [(&mut self.import_waiting, &mut self.import_text), (&mut self.import_name_waiting, &mut self.import_name), (&mut self.save_name_waiting, &mut self.new_name)] {
            let text = std::mem::take(waiting);
            if shown.is_empty() {
                *shown = text;
            } else if !text.is_empty() && *shown != text {
                // a shared profile found text the person had typed: that stays, and the person is told the shared one is not kept
                lost = true;
            }
        }
        if lost {
            self.status = Some(Status::action(Err(msg!("window-import-shared-not-kept"))));
        }
    }

    /// Import was pressed with this text and name (the boxes are emptied). One of the four, by the typed name or else the name the text came
    /// with, is asked about first and the text waits; any other name goes on.
    fn import_pressed(&mut self) {
        let (text, name) = (std::mem::take(&mut self.import_text), std::mem::take(&mut self.import_name));
        self.import_text(text, name);
    }

    /// The question about something shared (a link, a scan) was answered. True when the person wants another room.
    fn incoming_answered(&mut self, answer: crate::app::incoming::Answer) -> bool {
        match answer {
            crate::app::incoming::Answer::Play(thing) => {
                self.last_sent = None;
                // the worker is gone: the share is not lost, and the window says it broke as for any other command
                if let Some(Cmd::PlayShared(thing)) = self.dispatch(Cmd::PlayShared(thing)) {
                    crate::app::incoming::give_back(thing);
                }
            }
            // a scanned profile is saved like an import, under the name it came with
            crate::app::incoming::Answer::Save(text) => self.import_text(text, String::new()),
            crate::app::incoming::Answer::OtherRoom => return true,
            crate::app::incoming::Answer::Wait => {}
        }
        false
    }

    /// A text to save as a profile, from the Import boxes or from a link or a scan that was said yes to (the same question for both).
    fn import_text(&mut self, text: String, name: String) {
        match share::built_in_named(&text, &name) {
            Some(key) => {
                self.import_waiting = text;
                self.import_name_waiting = name;
                self.ask_to_change(key, "import", egui::Id::NULL.with("import-name"));
            }
            None => self.send(Cmd::Import(text, name)),
        }
    }

    /// The answer was yes to a question of [Self::ask_to_change]: `kind:name`.
    fn builtin_answered(&mut self, answer: &str) {
        let Some((kind, key)) = answer.split_once(':') else { return };
        match kind {
            "save" => {
                self.save_name_waiting.clear();
                self.send(Cmd::Save(key.to_string()))
            }
            "back" => self.send(Cmd::Remove(key.to_string())),
            "import" => {
                let text = std::mem::take(&mut self.import_waiting);
                self.import_name_waiting.clear();
                self.send(Cmd::ImportOver(text, key.to_string()));
            }
            _ => {}
        }
    }

    /// On Sound, under Save this sound: the four names to change to the sound you have now, and a row for each of the four that you changed, with
    /// its Put the original back. Playing keeps its four buttons clean: nothing there says a profile was changed.
    fn built_in_rows(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(prose_sized(msg!("window-builtin-save-heading"), 13.0).color(MUTED));
        ui.add_space(4.0);
        let names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        let ctx = ui.ctx().clone();
        let compact = super::phone_playing::compact(ctx.zoom_factor(), ctx.content_rect().width());
        let per = super::phone_playing::per_row_for(ui, &names, compact, ui.available_width());
        if let Some(i) = phone_widgets::profile_buttons(ui, &names, per) {
            self.ask_to_change(&names[i], "save", egui::Id::NULL.with("builtin-save").with(i));
        }
        for key in self.changed.clone() {
            ui.add_space(4.0);
            let r = phone_widgets::name_detail_action(ui, &key, &msg!("window-builtin-changed"), &msg!("window-builtin-original-back"), &msg!("window-builtin-original-back-tip", name = key.as_str()));
            if r.clicked() {
                self.ask_to_change(&key, "back", r.id);
            }
        }
    }

    /// A row for each profile you saved, with Remove. Remove asks first (the same question as on the computer); a profile an automatic rule
    /// still uses is not asked about, and the refusal, which names the rule, stands under its row where the finger was.
    fn phone_remove_rows(&mut self, ui: &mut egui::Ui) {
        if self.saved.is_empty() {
            return;
        }
        ui.add_space(8.0);
        let remove = msg!("window-profile-remove-it");
        let mut asked = None;
        for name in self.saved.clone() {
            let about = msg!("window-profile-remove-tip", name = name.as_str());
            let r = phone_widgets::name_with_action(ui, &name, &remove, &about);
            if r.clicked() {
                asked = Some((name.clone(), r.id));
            }
            if let Some((_, said)) = self.remove_refused.as_ref().filter(|(n, _)| *n == name) {
                ui.add_space(4.0);
                ui.label(prose_sized(said, 13.0).color(PAPER));
                ui.add_space(4.0);
            }
        }
        if let Some((name, id)) = asked {
            match control::can_remove_profile(&*store(), &name) {
                Ok(()) => {
                    self.remove_refused = None;
                    self.removing.ask(&name, id);
                }
                Err(e) => self.remove_refused = Some((name, e.to_string())),
            }
        }
        // a profile that is gone takes its refusal with it
        if let Some((n, _)) = &self.remove_refused {
            if !self.saved.contains(n) {
                self.remove_refused = None;
            }
        }
    }

    /// The computer's profiles: the heading with Undo at its right, then save this sound, remove one of your own, for a while, share and the tag.
    /// The four fixed profiles and yours are in the player (its buttons), so they are not repeated here.
    fn profiles_block(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        super::theme::hairline(ui);
        ui.add_space(8.0);
        ui.label(mono(msg!("window-section-profiles")));
        ui.add_space(6.0);
        let wide = ui.available_width() >= 600.0;
        super::phone_playing::Geo::desk().size.draw_with(ui, |ui| self.profiles_body(ui, Some(wide)));
    }

    /// Write a profile to an NFC tag (#145), only on a phone that has NFC. The tag holds this room's name and the profile's name; the phone's
    /// side waits for a tag, writes it, and says how it went. Tapping the tag later switches the room, with the window closed.
    fn tag(&mut self, ui: &mut egui::Ui) {
        let Some(phone) = crate::app::tag::phone() else { return };
        let state = crate::app::tag::Writing::from_code(phone.state());
        if state == crate::app::tag::Writing::Missing {
            return;
        }
        if !folded_line(ui, "tag", &msg!("window-tag-title")) {
            return;
        }
        ui.label(msg!("window-tag-hint"));
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
            names.extend(self.saved.iter().cloned());
            for name in names {
                if toggle(ui, &name, false).on_hover_text(msg!("window-tag-tip")).clicked() {
                    chosen = Some(name);
                }
            }
        });
        if let Some(name) = chosen {
            let room = self.sp.player().room.clone();
            match crate::app::tag::link_for_tag(&*store(), &room, &name) {
                Ok(link) => {
                    // the old answer goes first, so a "done" from the last write is never shown for this one
                    self.tag_for = None;
                    phone.write(&link);
                    self.tag_for = Some((room, name));
                    ui.ctx().request_repaint();
                }
                Err(e) => self.status = Some(Status::action(Err(e.to_string()))),
            }
        }
        if let Some((room, name)) = &self.tag_for {
            if let Some(text) = state.text(room, name) {
                ui.label(text);
            }
        }
        if state == crate::app::tag::Writing::Waiting {
            if toggle(ui, &msg!("window-tag-cancel"), false).clicked() {
                phone.cancel();
            }
            // the phone says when a tag was written: look again soon
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
    }

    /// Share a profile as a text, and take one in. Importing only saves it: the person applies it with the buttons above.
    fn share(&mut self, ui: &mut egui::Ui) {
        // the phone has a short name: the rest is what the screen under it says
        let title = if phone::shell_in(ui.ctx()) == Shell::Phone { msg!("window-phone-share-title") } else { msg!("window-share-title") };
        if !folded_line(ui, "share", &title) {
            return;
        }
        let mut shared = None;
        ui.horizontal_wrapped(|ui| {
            let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
            names.extend(self.saved.iter().cloned());
            for name in names {
                if toggle(ui, &name, false).on_hover_text(msg!("window-share-tip")).clicked() {
                    shared = Some(name);
                }
            }
        });
        if let Some(name) = shared {
            // the text is the main thing: a profile too long for a code is still shared as text, and says why there is no code
            // a share that fails must not leave the last profile's text and code on the screen
            self.shared_text.clear();
            self.shared_code = None;
            let made = share::export_code(&*store(), &name);
            self.status = Some(Status::action(match made {
                Ok(shared) => {
                    let copied = super::field::copy(ui.ctx(), &shared.text);
                    self.shared_text = shared.text;
                    self.shared_code = Some((name.clone(), shared.code));
                    // "copied" only when the clipboard took it: the text stays on the screen either way
                    if copied { Ok(msg!("window-share-copied", name = name.as_str())) } else { Err(msg!("window-share-not-copied", name = name.as_str())) }
                }
                Err(e) => match share::export(&*store(), &name) {
                    Ok(text) => {
                        super::field::copy(ui.ctx(), &text);
                        self.shared_text = text;
                        self.shared_code = None;
                        Err(control::window_text(&*e))
                    }
                    Err(e) => Err(control::window_text(&*e)),
                },
            }));
        }
        if !self.shared_text.is_empty() {
            // read only: it shows the text to copy by hand, and a change by typing is thrown away
            let mut shown = self.shared_text.clone();
            ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(2).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
        }
        if let Some((name, code)) = &self.shared_code {
            if draw_code(ui, code) {
                ui.label(msg!("window-share-code", name = name.as_str()));
            } else {
                ui.label(msg!("window-share-code-small"));
            }
        }
    }

    /// The box to paste a profile that somebody sent, under a title of its own (it stays with the switch off).
    fn import_box(&mut self, ui: &mut egui::Ui) {
        if !folded_line(ui, "import", &msg!("window-import-title")) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            // each box is wide enough for its hint, and goes on a line of its own when the row has no room for it
            let row = ui.available_width();
            let paste = msg!("window-share-paste-hint");
            let name = msg!("window-share-name-hint");
            super::theme::hinted_edit(ui, &mut self.import_text, &paste, phone::field_width(row, 90.0), row);
            super::theme::hinted_edit(ui, &mut self.import_name, &name, 0.0, row);
            if toggle(ui, &msg!("window-share-import"), false).clicked() && !self.import_text.trim().is_empty() {
                self.import_pressed();
            }
        });
    }

    /// The clock rules that did not run (only where the phone's alarms exist: on a computer there are none).
    fn refresh_clock(&mut self) {
        if clock::may_be_late().is_some() {
            self.clock_missed = clock::missed(&*self.auto_store, local_minute(), crate::app::recover::unix_now());
        }
    }

    /// Read the rules again when the file changed (looking once a second), and run the loop
    /// exactly while the switch is on. Turning it off stops the loop, which puts the sound back on its own thread.
    fn sync_auto(&mut self, ctx: &egui::Context, force: bool) {
        // a measurement owns the room: the loop starts again once it is over
        // a restore owns the rules and the rooms until it is done
        if self.measuring() || self.closing || self.restoring() || (!force && self.auto_checked.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.auto_checked = Instant::now();
        self.refresh_clock();
        let version = self.auto_store.auto_version();
        if force || version != self.auto_version {
            self.auto_version = version;
            self.auto_file = self.auto_store.load_auto().unwrap_or_default();
        }
        // a profile held for a while has the room until it ends: the rules wait, and start again after
        if self.held.is_some() {
            if self.autopilot.as_ref().is_none_or(|h| h.is_done()) {
                self.held = None;
                self.autopilot = None;
            } else {
                return;
            }
        }
        // another sonostune runs the loop for this room: say so (the loop did) and leave the switch off
        if self.autopilot.as_ref().is_some_and(|h| h.refused()) {
            if self.autopilot.as_ref().is_some_and(|h| h.refused_here()) {
                // something in this sonostune has the room for now (a fade, a loop that is ending): try again soon
                self.rules_retry = Instant::now() + CEILING_RETRY;
            } else {
                self.auto_refused = true;
            }
            self.autopilot = None;
        }
        // the old loop is still putting the sound back: wait for it before a new one switches anything
        if let Some(r) = &self.retiring {
            if r.is_done() {
                self.retiring = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
                return;
            }
        }
        // the rules are about to start: the loop that only keeps the ceilings lets go of the room first, and the rules'
        // loop starts once it is out (the rules' loop keeps the ceilings too)
        if self.auto_file.on && !self.auto_refused && self.autopilot.is_none() {
            if let Some(h) = self.ceiling_loop.take() {
                self.retiring = Some(Ending::new(h.release()));
                ctx.request_repaint_after(Duration::from_millis(250));
                return;
            }
        }
        match (self.auto_file.on, self.autopilot.is_some()) {
            (false, false) => self.auto_refused = false,
            (true, false) if self.auto_refused => {}
            (true, false) if Instant::now() < self.rules_retry => ctx.request_repaint_after(CEILING_RETRY),
            (true, false) => self.autopilot = launch_autopilot(&self.sp, &self.live, &self.auto_say, ctx, None),
            (false, true) => {
                if let Some(h) = self.autopilot.take() {
                    // the loop puts the sound back on its own thread; the window stays free
                    if h.switched() {
                        self.status = Some(Status::action(Ok(msg!("window-putting-back"))));
                    }
                    self.retiring = Some(Ending::new(h.release()));
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
            _ => {}
        }
        self.sync_ceilings(ctx);
    }

    /// Keep the room's volume ceilings while the rules' loop does not run: a ceiling holds whether or not the
    /// automatic profiles switch is on. (The rules' loop keeps them too, so there is only ever one of the two.)
    fn sync_ceilings(&mut self, ctx: &egui::Context) {
        // a file that can't be read counts as "there are ceilings": the loop says what is wrong, once
        let any = self.auto_store.load_ceilings().map_or(true, |c| !c.is_empty());
        let rules_loop = self.autopilot.is_some() || (self.auto_file.on && !self.auto_refused);
        let want = ceiling_loop_wanted(any, rules_loop, self.retiring.is_some());
        match (want, self.ceiling_loop.is_some()) {
            (true, false) if Instant::now() >= self.ceiling_retry => {
                let (wake_tx, wake_rx) = channel::<()>();
                self.live.wake_on(wake_tx);
                let (say, ctx2) = (self.auto_say.clone(), ctx.clone());
                self.ceiling_loop = Some(Handle::start_ceilings(
                    self.sp.clone(),
                    store(),
                    Box::new(Channel::new(wake_rx, self.live.pace())),
                    Box::new(move |told| {
                        let _ = say.send(told.into_result());
                        ctx2.request_repaint();
                    }),
                    None,
                ));
            }
            (true, true) => {
                // Turned away (something else had the room, or another sonostune keeps the ceilings): try again in a while.
                // A fade or an announcement holds the room for a minute or so; the retry every CEILING_RETRY
                // picks the ceilings up again soon after, and nothing is shown to the person meanwhile.
                if self.ceiling_loop.as_ref().is_some_and(|h| h.refused() || h.is_done()) {
                    self.ceiling_loop = None;
                    self.ceiling_retry = Instant::now() + CEILING_RETRY;
                }
            }
            (false, true) => {
                if let Some(h) = self.ceiling_loop.take() {
                    self.retiring = Some(Ending::new(h.release()));
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
            _ => {}
        }
    }

    /// What the page shows while a measurement or a blind test runs, whatever tab was open: the progress, the answers and the Stop come first. The
    /// rest of the measuring (the button that starts one, the seats, the blind test) is on the pages under More, which a running one replaces.
    #[cfg(feature = "measure")]
    fn running_parts(&mut self, ui: &mut egui::Ui) {
        if let Some(st) = &self.state {
            // a blind test that runs has changed the speaker: its round, its answers and its Stop come first
            let blind = self.blind.running();
            if blind {
                self.blind.running_ui(ui, &self.sp, st);
            } else {
                self.room.ui(ui, &self.sp, st, false, true);
                self.seats.ui(ui);
            }
        }
        if let Some(s) = self.room.take_try() {
            self.send(Cmd::TrySuggestion(s));
        }
    }

    /// A button in the measure section asked to start: "play the noise", "find the best sub level" or the blind test.
    #[cfg(feature = "measure")]
    fn start_wanted(&mut self, ctx: &egui::Context, restoring: bool) {
        let (measure, blind) = (self.room.take_wanted(), self.blind.take_wanted());
        match wanted_start(measure, blind, restoring) {
            Wanted::Nothing => {}
            // the restore owns the rooms until it is done
            Wanted::Restoring => self.status = Some(Status::action(Err(msg!("window-restore-blocks-measuring")))),
            Wanted::Measure { blind_dropped } => {
                self.start_measuring(ctx);
                // never dropped without a word: the measurement has the room, so the test says why it did not start
                if blind_dropped && self.status.is_none() {
                    self.status = Some(Status::action(Err(msg!("window-blind-busy"))));
                }
            }
            Wanted::Blind => {
                let ending = self.free_the_room();
                self.blind.start(ctx, &self.sp, ending);
            }
        }
    }

    /// "play the noise": stop our own automatic loop (it puts the sound back as it ends), and let the
    /// measurement take the room once that is done. The loop starts again after the measurement.
    #[cfg(feature = "measure")]
    fn start_measuring(&mut self, ctx: &egui::Context) {
        let ending = self.free_the_room();
        self.room.start(ctx, &self.sp, ending);
    }

    /// Stop what this window's own loops do to the room, so a job that takes the room's lock can have it: the end of the loop
    /// (it puts the sound back as it ends) comes back, for the job to wait for.
    #[cfg(feature = "measure")]
    fn free_the_room(&mut self) -> Option<Receiver<()>> {
        let ending = match self.autopilot.take() {
            Some(h) => {
                if h.switched() {
                    self.status = Some(Status::action(Ok(msg!("window-putting-back-before-measuring"))));
                }
                Some(h.release())
            }
            None => self.retiring.take().map(Ending::into_receiver).or_else(|| self.ceiling_loop.take().map(Handle::release)),
        };
        // the job takes the hold's handle, which ends it: the window shows no hold from here
        self.held = None;
        ending
    }

    /// Switch to `profile` for `hold_minutes`: the rules' loop (if it runs) puts the sound back first, then the hold
    /// takes the room. It ends by itself, or with the button, and puts back what is still as the profile left it.
    fn start_hold(&mut self, ctx: &egui::Context, profile: String) {
        let ending = match self.autopilot.take() {
            Some(h) => {
                if h.switched() {
                    self.status = Some(Status::action(Ok(msg!("window-putting-back"))));
                }
                Some(h.release())
            }
            None => self.retiring.take().map(Ending::into_receiver).or_else(|| self.ceiling_loop.take().map(Handle::release)),
        };
        let length = Duration::from_secs(self.hold_minutes * 60);
        let (say, ctx2) = (self.auto_say.clone(), ctx.clone());
        self.autopilot = Some(Handle::start_hold(
            self.sp.clone(),
            store(),
            profile.clone(),
            length,
            Box::new(move |told| {
                let _ = say.send(told.into_result());
                ctx2.request_repaint();
            }),
            ending,
        ));
        self.held = Some(Held { profile, ends: Instant::now() + length });
        ctx.request_repaint();
    }

    /// "end now": the run puts the sound back on its own thread; the window stays free.
    fn end_hold(&mut self, ctx: &egui::Context) {
        self.held = None;
        if let Some(h) = self.autopilot.take() {
            self.status = Some(Status::action(Ok(msg!("window-hold-ending"))));
            self.retiring = Some(Ending::new(h.release()));
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    /// The profiles a person can pick: the built-in ones, then the saved ones. A saved profile that has the name of a
    /// built-in one is never reached (the built-in one wins), so it is not listed twice.
    fn pickable(&self) -> Vec<String> {
        let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        names.extend(self.saved.iter().filter(|s| !profile::BUILT_IN.contains(&s.to_lowercase().as_str())).cloned());
        names
    }

    /// A profile for a while, then back.
    fn hold(&mut self, ui: &mut egui::Ui) {
        /// The space between the parts of one block on the phone's page.
        const PHONE_PART_GAP: f32 = 12.0;
        let phone_shell = phone::shell_in(ui.ctx()) == phone::Shell::Phone;
        if phone_shell {
            // a block of the phone's page like the others: the same space above it and between its parts
            section(ui, &msg!("window-hold-title"), None);
        } else {
            ui.add_space(6.0);
            ui.label(mono(msg!("window-hold-title")));
        }
        // whatever took the run away (a measurement, the end of it) ends the hold on the screen too
        if !hold_alive(self.held.is_some(), self.autopilot.as_ref().map(|h| h.is_done())) {
            self.held = None;
        }
        if let Some(h) = &self.held {
            let left = h.ends.saturating_duration_since(Instant::now());
            let text = msg!("window-hold-running", profile = h.profile.as_str(), left = crate::domain::sleep::left(left));
            let mut end = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(text);
                end = toggle(ui, &msg!("window-hold-end"), false).clicked();
            });
            ui.label(prose(msg!("window-hold-needs-open")));
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            if end {
                self.end_hold(&ui.ctx().clone());
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(mono(msg!("window-hold-length")));
            for m in crate::domain::hold::MENU_MINUTES {
                let label = crate::domain::sleep::menu_label(m);
                let pick = if phone_shell { super::theme::choice(ui, &label, self.hold_minutes == m) } else { toggle(ui, &label, self.hold_minutes == m) };
                if pick.clicked() {
                    self.hold_minutes = m;
                }
            }
        });
        if phone_shell {
            ui.add_space(PHONE_PART_GAP);
        }
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(mono(msg!("window-hold-start")));
            for name in self.pickable() {
                if toggle(ui, &name, false).on_hover_text(msg!("window-hold-tip")).clicked() {
                    pick = Some(name);
                }
            }
        });
        if phone_shell {
            ui.add_space(PHONE_PART_GAP);
        }
        ui.label(prose(msg!("window-hold-needs-open")));
        if let Some(n) = pick {
            self.start_hold(&ui.ctx().clone(), n);
        }
    }

    /// What the background service could not put back, above the sections so a folded one can't hide it. It stays until the
    /// person presses **Got it**: nobody sees what the service says on its own.
    fn service_left_ui(&mut self, ui: &mut egui::Ui) {
        if self.service_left_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            self.service_left_at = Some(Instant::now());
            self.service_left = self.auto_store.load_left();
        }
        crate::app::service::keep_failure(&mut self.service_left_failed, &self.service_left);
        if self.service_left.is_empty() {
            return;
        }
        ui.label(prose(msg!("service-left-title")));
        let mut seen = None;
        for (i, l) in self.service_left.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(prose(crate::app::service::left_text(l)));
                if ui.button(msg!("window-service-left-ok")).clicked() {
                    seen = Some(i);
                }
            });
        }
        if let Some(i) = seen {
            match crate::app::service::got_it(&*self.auto_store, &self.service_left[i]) {
                None => {
                    self.service_left.remove(i);
                    self.service_left_failed = None;
                }
                Some(why) => self.service_left_failed = Some((self.service_left[i].clone(), why)),
            }
        }
        if let Some((_, why)) = &self.service_left_failed {
            ui.label(prose(why));
        }
        ui.add_space(8.0);
    }

    fn automatic(&mut self, ui: &mut egui::Ui) {
        if self.service_seen.elapsed() >= Duration::from_secs(5) {
            self.service_seen = Instant::now();
            self.service_on = crate::app::service::running(&*self.auto_store);
            self.service_room = crate::app::service::rules_room(&*self.auto_store);
        }
        // one line: does the background service run, so the rules, ceilings and soft alarms outlive this window
        ui.label(prose(crate::app::service::window_line(self.service_on, self.service_room.as_deref())));
        ui.add_space(8.0);
        // the switch and the rules there are (a rule's Remove asks first), as the phone has them
        self.phone_automatic(ui);
        // the phone makes its rules on the clock only: the computer's form also has what plays (the TV, music), the rooms, the light and the lock
        let caps = self.mirror.caps;
        let mut result: Option<crate::R<String>> = None;
        let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        names.extend(self.saved.iter().cloned());
        if self.auto_profile.is_empty() || !names.contains(&self.auto_profile) {
            self.auto_profile = names[0].clone();
        }
        // only what this speaker has: no TV choice without a TV input, no line-in without one
        let options: Vec<Trigger> = [Trigger::Tv, Trigger::Atmos, Trigger::Surround, Trigger::Stereo, Trigger::Music, Trigger::LineIn, Trigger::Any]
            .into_iter()
            .filter(|t| match t {
                Trigger::Tv | Trigger::Atmos | Trigger::Surround | Trigger::Stereo => caps.tv,
                Trigger::LineIn => caps.line_in,
                _ => true,
            })
            .collect();
        if !options.contains(&self.auto_trigger) {
            self.auto_trigger = Trigger::Music;
        }
        // the form is as compact as the alarm's: each line is a name, then the choices or boxes beside it, wrapping only when there is no room
        let name = |ui: &mut egui::Ui, text: String| ui.label(mono_sized(text, 12.0).color(MUTED));
        phone_widgets::group_label(ui, &msg!("window-auto-new-rule"));
        let words: Vec<String> = options.iter().map(|t| trigger_label(*t)).collect();
        ui.horizontal_wrapped(|ui| {
            name(ui, msg!("window-auto-when"));
            if let Some(i) = phone_widgets::choices_inline(ui, &msg!("window-auto-when"), &words, options.iter().position(|t| *t == self.auto_trigger).unwrap_or(0)) {
                self.auto_trigger = options[i];
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            name(ui, msg!("window-auto-between"));
            time_box(ui, &mut self.auto_from, "22:00");
            ui.label(mono(msg!("window-auto-and")));
            time_box(ui, &mut self.auto_to, "07:00");
            ui.label(prose_sized(msg!("window-auto-both-or-empty"), 12.0).color(MUTED));
        });
        ui.add_space(4.0);
        // a TV can't join a group without losing its sound
        let whats: Vec<(AutoWhat, String)> = [(AutoWhat::Profile, msg!("window-auto-use")), (AutoWhat::Join, msg!("window-auto-join")), (AutoWhat::Lead, msg!("window-auto-lead")), (AutoWhat::Nothing, msg!("window-auto-keep"))]
            .into_iter()
            .filter(|(w, _)| !(*w == AutoWhat::Join && self.auto_trigger.is_tv()))
            .collect();
        if self.auto_what == AutoWhat::Join && self.auto_trigger.is_tv() {
            self.auto_what = AutoWhat::Profile;
        }
        let labels: Vec<String> = whats.iter().map(|(_, l)| l.clone()).collect();
        ui.horizontal_wrapped(|ui| {
            name(ui, msg!("window-auto-then"));
            if let Some(i) = phone_widgets::choices_inline(ui, &msg!("window-auto-then"), &labels, whats.iter().position(|(w, _)| *w == self.auto_what).unwrap_or(0)) {
                self.auto_what = whats[i].0;
                // a TV rule with no profile and no light or lock is for putting the room back
                if self.auto_what == AutoWhat::Nothing && self.auto_trigger == Trigger::Tv && self.auto_light.is_none() && self.auto_lock.is_none() {
                    self.auto_regroup = true;
                }
            }
        });
        ui.add_space(4.0);
        if self.auto_what == AutoWhat::Profile {
            let at = names.iter().position(|n| *n == self.auto_profile).unwrap_or(0);
            if let Some(i) = phone_widgets::choices_inline(ui, &msg!("window-auto-use"), &names, at) {
                self.auto_profile = names[i].clone();
            }
        } else if self.auto_what != AutoWhat::Nothing {
            ui.add(super::theme::line_edit(&mut self.auto_rooms).hint_text(msg!("window-auto-room-hint")).desired_width(240.0_f32.max(super::theme::hint_room(ui, &msg!("window-auto-room-hint")))));
        }
        // the rarest rows, behind one "More options" row: the light and the lock (only what this speaker reports, and not for a rule that groups
        // rooms) and a ceiling (it needs a volume the speaker lets us change, and it holds for rules that group rooms too)
        let groups = matches!(self.auto_what, AutoWhat::Join | AutoWhat::Lead);
        let (light_row, lock_row) = (!groups && self.shows(Extra::RuleLight) && self.mirror.value(Setting::Light).is_some(), !groups && self.shows(Extra::RuleLock) && self.mirror.value(Setting::Lock).is_some());
        let ceiling_row = !self.mirror.caps.fixed_volume;
        // a row that is not offered keeps no value
        if !light_row {
            self.auto_light = None;
        }
        if !lock_row {
            self.auto_lock = None;
        }
        if !ceiling_row {
            self.auto_ceiling.clear();
        }
        let more_row = light_row || lock_row || ceiling_row;
        if more_row {
            // the form that already has a value in one of them comes open (once: the person may close it, and then the row says how many are set)
            let set = usize::from(self.auto_light.is_some()) + usize::from(self.auto_lock.is_some()) + usize::from(!self.auto_ceiling.trim().is_empty());
            if set == 0 {
                self.auto_more_forced = false;
            } else if !std::mem::replace(&mut self.auto_more_forced, true) {
                super::theme::set_open(ui.ctx(), AUTO_MORE, true);
            }
            let title = if set > 0 && !super::theme::is_open(ui.ctx(), AUTO_MORE) { msg!("window-auto-more-count", count = (set as i64)) } else { msg!("window-auto-more") };
            ui.add_space(4.0);
            if super::theme::folded_line(ui, AUTO_MORE, &title) {
                for (label, slot, on, off, offered) in [
                    (msg!("window-auto-light"), &mut self.auto_light, msg!("window-auto-light-on"), msg!("window-auto-light-off"), light_row),
                    (msg!("window-auto-lock"), &mut self.auto_lock, msg!("window-auto-lock-on"), msg!("window-auto-lock-off"), lock_row),
                ] {
                    if !offered {
                        continue;
                    }
                    ui.add_space(4.0);
                    let choices = [(None, msg!("window-auto-leave")), (Some(true), on), (Some(false), off)];
                    let words: Vec<String> = choices.iter().map(|(_, t)| t.clone()).collect();
                    ui.horizontal_wrapped(|ui| {
                        name(ui, label.clone());
                        if let Some(i) = phone_widgets::choices_inline(ui, &label, &words, choices.iter().position(|(c, _)| c == slot).unwrap_or(0)) {
                            *slot = choices[i].0;
                        }
                    });
                }
                if ceiling_row {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        name(ui, msg!("window-auto-ceiling"));
                        ui.add(super::theme::line_edit(&mut self.auto_ceiling).kind(super::field::Kind::Number).hint_text(msg!("window-auto-ceiling-hint")).desired_width(54.0_f32.max(super::theme::hint_room(ui, &msg!("window-auto-ceiling-hint"))))).on_hover_text(msg!("window-auto-ceiling-tip"));
                    });
                }
            }
        } else {
            self.auto_more_forced = false;
        }
        // music for a clock rule: a time and no source, and not in the demo, which has no favourites
        if self.auto_trigger == Trigger::Any && !self.auto_from.trim().is_empty() && self.auto_what != AutoWhat::Join && !crate::adapters::demo::active() {
            ui.add_space(8.0);
            phone_widgets::field_label(ui, &msg!("window-auto-play"));
            ui.horizontal_wrapped(|ui| {
                ui.add(super::theme::line_edit(&mut self.auto_play).hint_text(msg!("window-auto-play-hint")).desired_width(180.0_f32.max(super::theme::hint_room(ui, &msg!("window-auto-play-hint")))));
                ui.add(super::theme::line_edit(&mut self.auto_volume).kind(super::field::Kind::Number).hint_text(msg!("window-auto-play-volume-hint")).desired_width(70.0_f32.max(super::theme::hint_room(ui, &msg!("window-auto-play-volume-hint")))));
            });
        } else {
            self.auto_play.clear();
            self.auto_volume.clear();
        }
        ui.add_space(4.0);
        let mut add = false;
        ui.horizontal_wrapped(|ui| {
            if self.auto_trigger == Trigger::Tv {
                let was = self.auto_regroup;
                if phone_widgets::switch_inline(ui, &msg!("window-auto-regroup"), was).on_hover_text(msg!("window-auto-regroup-tip")).clicked() {
                    self.auto_regroup = !was;
                }
                ui.add_space(16.0);
            }
            add = phone_widgets::form_button(ui, &msg!("window-auto-add")).on_hover_text(msg!("window-auto-add-tip")).clicked();
        });
        if add {
            let what = match self.auto_what {
                AutoWhat::Profile => auto::Choice::Profile(&self.auto_profile),
                AutoWhat::Join => auto::Choice::Join(&self.auto_rooms),
                AutoWhat::Lead => auto::Choice::Lead(&self.auto_rooms),
                AutoWhat::Nothing => auto::Choice::Nothing,
            };
            let regroup = self.auto_regroup && self.auto_trigger == Trigger::Tv;
            let music = auto::Music { favourite: &self.auto_play, volume: &self.auto_volume, ceiling: &self.auto_ceiling, no_options: !more_row };
            result = Some(auto::add_rule_from_form_with_music(&*self.auto_store, self.auto_trigger, &self.auto_from, &self.auto_to, what, regroup, auto::Switches { light: self.auto_light, lock: self.auto_lock }, music));
            if result.as_ref().is_some_and(|r| r.is_ok()) {
                self.auto_from.clear();
                self.auto_to.clear();
                self.auto_rooms.clear();
                self.auto_light = None;
                self.auto_lock = None;
                self.auto_play.clear();
                self.auto_volume.clear();
                self.auto_ceiling.clear();
            }
        }
        if let Some(r) = result {
            self.status = Some(Status::action(r.map_err(|e| control::window_text(&*e))));
            self.sync_auto(ui.ctx(), true);
        }
    }

    /// The question before a queue is replaced: the old one can't be put back.
    fn replace_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.asking else { return };
        let mut answer = None;
        egui::Window::new(msg!("window-replace-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(msg!("window-replace-question", notice = ask.notice.as_str()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-replace-it"), false).clicked() {
                    answer = Some(true);
                }
                if toggle(ui, &msg!("window-cancel"), false).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            if let Some(ask) = self.asking.take().filter(|_| yes) {
                self.send(Cmd::Queue(ask.path, Mode::Replace, true));
            }
        }
    }

    /// A question about replacing the queue comes in. One that is open stays; the new one is not asked, and the status line says so.
    fn offer_replace(&mut self, ask: QueueAsk) {
        if keep_first(&mut self.asking, ask) {
            self.status = Some(Status::action(Err(msg!("window-question-open"))));
        }
    }

    /// A question about another app's session comes in. The same rule as for the queue.
    fn offer_session(&mut self, ask: SessionAsk) {
        if keep_first(&mut self.session_asking, ask) {
            self.status = Some(Status::action(Err(msg!("window-question-open"))));
        }
    }

    /// The question before a session another app started is interrupted: it can't be put back afterwards.
    fn session_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.session_asking else { return };
        let mut answer = None;
        egui::Window::new(msg!("window-session-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(ask.question.as_str());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-session-go-on"), false).clicked() {
                    answer = Some(true);
                }
                if toggle(ui, &msg!("window-cancel"), false).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.session_answered(yes);
        }
    }

    /// The person answered the question about a session from another app. A yes goes on, with the yes.
    fn session_answered(&mut self, yes: bool) {
        if let Some(ask) = self.session_asking.take().filter(|_| yes) {
            match go_on_with(ask.then) {
                Some(cmd) => {
                    // the question's answer let the button go: when the question came from the Rooms page, the move that follows waits for
                    // its own answer. A question from the window's own buttons has no such page to show it on.
                    let key = rooms_key_of(&cmd).filter(|k| self.rooms_origin.as_ref() == Some(k));
                    self.send(cmd);
                    if let Some(key) = key {
                        self.wait_for_rooms(key);
                    }
                }
                None => self.announcer.go_on(),
            }
        }
    }

    /// What a restore would change, and the question. Nothing is written until the answer is yes.
    fn restore_dialog(&mut self, ctx: &egui::Context, busy: bool) {
        self.backup_frame(ctx);
        // on a phone, and on a tablet, the question is on the Backup page, not in a window over it
        if self.question_is_on_the_page(ctx) {
            return;
        }
        let refusal = restore_refusal(self.measuring(), self.closing, self.rules_busy());
        let reason = restore_disabled_reason(refusal, self.restoring());
        let Some(ask) = &self.restoring else { return };
        let mut answer = None;
        egui::Window::new(msg!("window-restore-title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            super::phone_backup::long_list(ui, egui::ScrollArea::vertical().max_height(320.0).max_width(520.0), ask.text.as_str(), |ui| {
                ui.add(egui::Label::new(ask.text.as_str()).wrap());
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                // a restore that has nothing to write has nothing to agree to
                if ui.add_enabled(ask.plan.can_apply() && !busy, egui::Button::new(msg!("window-restore-yes"))).clicked() {
                    answer = Some(true);
                }
                if toggle(ui, &msg!("window-restore-no"), false).clicked() {
                    answer = Some(false);
                }
            });
            // the button is grey for a reason: say it, in words, under the buttons
            if let Some(why) = &reason {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(why.as_str()).color(ACCENT)).wrap());
            }
        });
        self.answer_restore(answer);
    }

    /// The answer to the question about a restore: no drops it, yes starts the restore when nothing forbids it. The window's dialog and the phone's
    /// Backup page both come here.
    fn answer_restore(&mut self, answer: Option<bool>) {
        // checked again at the click: the rules may have started while the preview was open. The preview stays.
        let refusal = restore_refusal(self.measuring(), self.closing, self.rules_busy());
        match (answer, refusal) {
            (Some(false), _) => self.restoring = None,
            (Some(true), Some(why)) => self.status = Some(Status::action(Err(why.message()))),
            (Some(true), None) => {
                let Some(ask) = self.restoring.take() else { return };
                self.restore_stop = self.busy.begin_restore();
                self.send(Cmd::PutBack(ask.players, ask.plan, self.restore_stop.clone()));
                if self.broken {
                    self.busy.restore_ended();
                }
            }
            (None, _) => {}
        }
    }

    /// The Backup page: the phone's (its file picker) where there is one (a phone, a tablet), the computer's two buttons on a computer, in a window of any width.
    fn backup_page(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_os = "android"))]
        if crate::app::phone_backup::phone().is_none() {
            self.computer_backup(ui);
            return;
        }
        self.phone_backup(ui);
    }

    /// The Backup page on a computer (the phone's page is `phone_backup`): the two buttons, with the folder and the file picked in a window of the
    /// system. A restore shows what would change, and asks, in its own window (`restore_dialog`).
    #[cfg(not(target_os = "android"))]
    fn computer_backup(&mut self, ui: &mut egui::Ui) {
        let busy = self.measuring() || self.restoring();
        ui.add(egui::Label::new(prose(msg!("window-backup-computer-intro"))).wrap());
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                if toggle(ui, &msg!("window-backup"), false).on_hover_text(msg!("window-backup-tip")).clicked() {
                    if let Some(folder) = rfd::FileDialog::new().set_title(msg!("window-backup-title")).pick_folder() {
                        self.send(Cmd::BackUp(folder));
                    }
                }
                if toggle(ui, &msg!("window-put-back"), false).on_hover_text(msg!("window-put-back-tip")).clicked() {
                    // automatic profiles hold values in the rooms: they must be off, and the sound back, first
                    if self.rules_busy() {
                        self.status = Some(Status::action(Err(Refusal::Rules.message())));
                    } else if let Some(file) = rfd::FileDialog::new().set_title(msg!("window-put-back-title")).pick_file() {
                        self.send(Cmd::PlanRestore(file));
                    }
                }
            });
        });
    }

    /// What More has under its list, in the phone's look (text actions 36 high, a heading over each group): playing from this computer
    /// (a file, a folder, a link, a folder for the queue), what is being shared or listed, and under "this app" the check for a new version.
    fn footer(&mut self, ui: &mut egui::Ui) {
        use super::phone_widgets::{group_label, note, text_action};
        let size = super::phone_playing::Geo::desk().size;
        ui.add_space(14.0);
        hairline(ui);
        // what plays from this computer is behind the switch; songs being shared and the track buttons stay with it off, so they can be stopped
        let play = self.shows(Extra::PlayFromComputer);
        let running = self.sharing.load(Ordering::SeqCst) > 0 || self.listing.load(Ordering::SeqCst);
        size.draw_with(ui, |ui| {
            if play || running {
                group_label(ui, &msg!("window-more-play"));
            }
            // no file picker on a phone (picking files comes later)
            #[cfg(not(target_os = "android"))]
            if play {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    if text_action(ui, &msg!("window-play-file")).on_hover_text(msg!("window-play-file-tip")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter(msg!("window-audio-files"), crate::domain::tracklist::AUDIO_EXTENSIONS).pick_file() {
                            self.send(Cmd::Play(path));
                        }
                    }
                    if text_action(ui, &msg!("window-play-folder")).on_hover_text(msg!("window-play-folder-tip")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.send(Cmd::PlayList(path));
                        }
                    }
                });
                note(ui, &msg!("window-drop-hint"));
                ui.add_space(8.0);
            }
            if play {
            ui.horizontal_wrapped(|ui| {
                // the hint is read whole: the button goes under the box when the box beside it would cut the hint short
                let hint_width = super::theme::width_of(ui, prose(msg!("window-link-hint"))) * 1.3 + 24.0;
                let action = super::phone_widgets::galley(ui, prose_sized(msg!("window-play-link"), 16.0), None).size().x.max(size.touch) + ui.spacing().item_spacing.x;
                let beside = ui.available_width() - action;
                let field = ui.add(
                    super::theme::line_edit(&mut self.link)
                        .kind(super::field::Kind::Address)
                        .hint_text(msg!("window-link-hint"))
                        .desired_width(if beside >= hint_width { beside } else { ui.available_width() }.max(120.0)),
                );
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if text_action(ui, &msg!("window-play-link")).on_hover_text(msg!("window-play-link-tip")).clicked() || entered {
                    // an empty box is answered by the same sentence the command line gives
                    let text = self.link.trim().to_string();
                    if self.measuring() {
                        self.status = Some(Status::action(Err(msg!("window-measuring-link"))));
                    } else {
                        self.send(Cmd::PlayLink(text));
                    }
                }
            });
            }
            // folders are picked with the file picker, which a phone does not have yet
            #[cfg(not(target_os = "android"))]
            if play {
                if let Some(cmd) = folder_buttons(ui, &mut || rfd::FileDialog::new().pick_folder()) {
                    self.send(cmd);
                }
            }
            if self.sharing.load(Ordering::SeqCst) > 0 {
                ui.add_space(6.0);
                ui.label(prose(msg!("window-sharing-label")));
                if text_action(ui, &msg!("window-stop-sharing")).on_hover_text(msg!("window-stop-sharing-tip")).clicked() {
                    self.send(Cmd::StopSharing);
                }
            }
            if self.listing.load(Ordering::SeqCst) {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    if text_action(ui, &msg!("window-previous-track")).on_hover_text(msg!("window-previous-track-tip")).clicked() {
                        self.send(Cmd::PreviousTrack);
                    }
                    if text_action(ui, &msg!("window-next-track")).clicked() {
                        self.send(Cmd::NextTrack);
                    }
                });
            }
            // the small remote is a program of its own: the window only starts it
            #[cfg(feature = "tray")]
            {
                group_label(ui, &msg!("window-more-remote"));
                note(ui, &msg!("window-more-remote-about"));
                if text_action(ui, &msg!("window-more-remote-start")).clicked() {
                    // says "starting" now and the result later, from a thread: the window never waits for the icon
                    let (say, ctx) = (self.status_fwd.clone(), ui.ctx().clone());
                    super::super::tray::start_remote(move |m| {
                        let _ = say.send(m);
                        ctx.request_repaint();
                    });
                }
                // the switch for the sign-in item: shows what the system really has, read off this thread
                self.remote_login.ui(ui);
                // the keyboard's media keys: a switch in the settings folder that the small remote reads
                self.remote_keys.ui(ui);
            }
            group_label(ui, &msg!("window-more-version"));
            self.version.ui(ui);
        });
    }
}

/// Is the switch "Expert settings" on when the window starts? The demo keeps nothing: it starts off, and a picture asks for it with the
/// look `expert`. Otherwise what the settings folder says, which is off when the file is missing or unreadable.
fn expert_at_start(demo: bool, settings: &FileStore, look: bool) -> bool {
    if demo {
        look
    } else {
        settings.expert_on()
    }
}

/// Keep the language the person picked (`None`: follow the computer) and say when it starts to apply: the language is
/// chosen once when sonostune starts, so the window in front of them stays as it is until then.
fn change_language(store: &FileStore, choice: Option<&str>, device: &str) -> Result<String, String> {
    store.save_language(choice).map_err(|e| e.to_string())?;
    Ok(match choice {
        Some(code) => msg!("window-language-restart", language = crate::i18n::name_of(code)),
        None => msg!("window-language-restart-auto", device = device),
    })
}

/// `SONOSTUNE_SCREEN=sound` (or favourites, sleep, alarms, queue...) with `SONOSTUNE_SHOT`: a picture of that screen, or of that tab on the computer.
fn picture_nav(shot: bool) -> phone::Nav {
    let mut nav = phone::Nav::default();
    if let Some(screen) = shot.then(|| std::env::var("SONOSTUNE_SCREEN").ok()).flatten().and_then(|v| phone::screen_named(&v)) {
        nav.start_at(screen);
    }
    nav
}

/// The speaker to ask to play something directly: the room that leads the
/// group when `sp` plays together with others (asking a member would take it
/// out of the group), else `sp` itself. With who plays, for the line to say.
pub(super) fn direct(sp: &Arc<dyn Device>) -> crate::R<(Arc<dyn Device>, Lead)> {
    let lead = crate::app::leader::lead(super::network(), &**sp)?;
    // the room we picked leads (or plays alone): ask it. Otherwise the room that leads the group.
    Ok(if lead.player == *sp.player() { (sp.clone(), lead) } else { (Arc::new(UpnpSpeaker::new(lead.player.clone())), lead) })
}

/// Ask each list in the speaker's queue what it sees; one that is over is dropped (and stops being served).
fn poll_queues(queues: &mut Vec<(QueuePlayer, Arc<dyn Device>)>, sharing: &AtomicUsize, status: &Sender<Result<String, String>>, ctx: &egui::Context) {
    let mut said = Vec::new();
    queues.retain_mut(|(q, sp)| match q.poll(&**sp) {
        Ok(step) => {
            said.extend(q.say(&step).map(Ok));
            !step.is_over()
        }
        Err(e) => {
            said.push(Err(e.to_string()));
            false
        }
    });
    sharing.store(queues.len(), Ordering::SeqCst);
    for m in said {
        let _ = status.send(m);
    }
    ctx.request_repaint();
}

/// Report what a list did; when it is over, drop it and hide the track buttons.
fn finish_step(step: crate::R<Step>, list: &mut Option<ListPlayer>, listing: &AtomicBool, status: &Sender<Result<String, String>>, ctx: &egui::Context) {
    let msg = match step {
        Ok(s) => {
            if s.is_over() {
                *list = None;
                listing.store(false, Ordering::SeqCst);
            }
            s.say().map(Ok)
        }
        Err(e) => {
            *list = None;
            listing.store(false, Ordering::SeqCst);
            Some(Err(e.to_string()))
        }
    };
    if let Some(m) = msg {
        let _ = status.send(m);
        ctx.request_repaint();
    }
}

/// How long the window waits before it starts the ceilings' loop again after it was turned away.
const CEILING_RETRY: Duration = Duration::from_secs(5);

/// Should the window run a loop of its own that only keeps the ceilings? When a room has a ceiling and no rules'
/// loop runs or is still ending (that loop keeps the ceilings too, and holds the room's lock).
fn ceiling_loop_wanted(any_ceiling: bool, rules_loop: bool, ending: bool) -> bool {
    any_ceiling && !rules_loop && !ending
}

/// The loop that switches profiles, if the switch is on.
fn launch_autopilot(sp: &Arc<dyn Device>, live: &Live, say: &Sender<Result<String, String>>, ctx: &egui::Context, after: Option<Receiver<()>>) -> Option<Handle> {
    let (wake_tx, wake_rx) = channel::<()>();
    live.wake_on(wake_tx);
    let (say, ctx) = (say.clone(), ctx.clone());
    Handle::start_when_on(
        sp.clone(),
        store(),
        Box::new(Channel::new(wake_rx, live.pace())),
        Arc::new(LocalWall::new()),
        Box::new(move |told| {
            // a speaker that is not back (a note from a killed loop that can't be dealt with yet) is a problem, not news
            let _ = say.send(told.into_result());
            ctx.request_repaint();
        }),
        after,
    )
}

fn changed_built_ins() -> Vec<String> {
    control::changed_built_ins(&*store())
}

fn saved_profiles() -> Vec<String> {
    control::profiles(&*store()).into_iter().filter(|(_, saved)| *saved).map(|(n, _)| n).collect()
}

/// Send a change once its control has been still long enough: a short pause
/// after a click or key press, a longer one mid-drag, so holding a slider in
/// place applies without waiting for the release.
fn due(changed: Instant, now: Instant, pointer_down: bool) -> bool {
    let quiet = now.saturating_duration_since(changed);
    quiet >= if pointer_down { Duration::from_millis(400) } else { Duration::from_millis(120) }
}

/// Where a room's level goes when the group moves from `from` to `to`: every room moves by the same factor.
fn scaled(level: i64, from: i64, to: i64) -> i64 {
    if from <= 0 {
        return to.clamp(0, 100);
    }
    ((level as f64) * (to as f64) / (from as f64)).round().clamp(0.0, 100.0) as i64
}

/// Keep an undo step only at the start of a burst of changes, so one drag
/// (sent in several steps) is one undo, not just its last moment.
fn starts_burst(last_sent: Option<Instant>, now: Instant) -> bool {
    last_sent.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(2500))
}


/// The box for a speaker that plays nothing is drawn only while the card is not.
pub fn hud_wanted(card_shows: bool) -> bool {
    !card_shows
}

/// Is the TV input what the speaker is on? Having a TV input is not enough: a soundbar playing music is not on it.
pub fn on_tv_input(st: &State) -> bool {
    st.caps.tv && st.now_is_tv
}

/// The battery of a Move or a Roam as a label next to the room's status, on the computer and on the phone. None for a speaker without one.
/// A battery that is low and not charging says so in its own words ("battery low: ..."), so a phone, which has no hover, shows it too.
fn battery_chip(st: &State) -> Option<String> {
    let words = st.battery.words()?;
    let low = battery_is_low(st);
    Some(if low { msg!("window-battery-low", words = words.as_str()) } else { msg!("window-battery", words = words.as_str()) })
}

/// Is the battery chip a warning: low and not charging.
fn battery_is_low(st: &State) -> bool {
    st.battery.battery().is_some_and(|b| b.is_low())
}

/// The labels on the card: whether Trueplay is on, and whether the speaker is muted.
fn status_words(st: &State) -> Vec<Chip> {
    let (text, colour) = match st.trueplay {
        Trueplay::On => (msg!("window-trueplay-on"), ACCENT),
        Trueplay::Off => (msg!("window-trueplay-off"), MUTED),
        Trueplay::NotTuned => (msg!("window-trueplay-not-tuned"), MUTED),
    };
    let mut out = vec![Chip { text, colour, tip: None, unmute: false, grouped: false }];
    if st.mute {
        let grouped = !st.grouped_with.is_empty();
        out.push(Chip { text: msg!("window-muted"), colour: PAPER, tip: Some(if grouped { msg!("window-muted-tip-group") } else { msg!("window-muted-tip") }), unmute: true, grouped });
    }
    // only a Move or a Roam has one; a speaker without a battery shows nothing, and one that did not answer says so quietly
    if let Some(text) = battery_chip(st) {
        let low = battery_is_low(st);
        let colour = if st.battery == crate::domain::battery::Reading::Unreadable { MUTED } else if low { WARN } else { PAPER };
        out.push(Chip { text, colour, tip: low.then(|| msg!("window-battery-low-tip")), unmute: false, grouped: false });
    }
    out
}

/// The one card for what plays: the speaker's status, and the TV's format while the TV input is the source.
pub fn build_card(st: &State, source_is_tv: bool) -> super::strip::Card {
    let tv = (st.caps.tv && source_is_tv).then(|| {
        let (word, colour, line) = tv_words(st);
        let why = crate::app::atmos::why(st).map(|w| (w.summary, w.causes));
        super::strip::TvCard { word, colour, line, live: st.format.family() == Family::Atmos, why }
    });
    super::strip::Card { status: status_words(st), tv }
}

/// The big word of the box at the top and the line under it, with the colour of the word.
pub fn hud_words(st: &State) -> (String, egui::Color32, String) {
    if on_tv_input(st) {
        tv_words(st)
    } else {
        // the speaker's own transport states, not words we show
        match st.transport.as_str() {
            "PLAYING" => (msg!("window-hud-playing"), ACCENT, String::new()),
            "PAUSED_PLAYBACK" => (msg!("window-hud-paused"), MUTED, String::new()),
            "TRANSITIONING" => (msg!("window-hud-loading"), MUTED, String::new()),
            _ => (msg!("window-hud-stopped"), MUTED, String::new()),
        }
    }
}

/// The TV's format: the big word, its colour and the line under it.
fn tv_words(st: &State) -> (String, egui::Color32, String) {
    let line = if st.format.family() == Family::Silent { msg!("window-hud-no-tv-sound") } else { st.format.name() };
    match st.format.family() {
        Family::Atmos => (msg!("window-hud-atmos"), ACCENT, line),
        Family::Dolby => (msg!("window-hud-dolby"), PAPER, line),
        Family::Pcm => (msg!("window-hud-pcm"), PAPER, line),
        Family::Silent => (msg!("window-hud-idle"), MUTED, line),
        Family::Other => (msg!("window-hud-signal"), PAPER, line),
    }
}

/// The name of a sound setting next to its slider.
fn setting_label(s: Setting) -> String {
    match s {
        Setting::Sub => msg!("window-setting-sub"),
        Setting::Bass => msg!("window-setting-bass"),
        Setting::Treble => msg!("window-setting-treble"),
        Setting::Surround => msg!("window-setting-surround"),
        Setting::Height => msg!("window-setting-height"),
        Setting::MusicSurround => msg!("window-setting-music-surround"),
        Setting::AudioDelay => msg!("window-setting-delay"),
        Setting::Crossover => msg!("window-setting-crossover"),
        Setting::LeftRearDistance => msg!("window-setting-left-rear"),
        Setting::RightRearDistance => msg!("window-setting-right-rear"),
        // the window shows no slider for the others
        other => other.key().to_string(),
    }
}

/// Hover help for the sliders that need a word of explanation.
fn setting_tip(s: Setting) -> Option<String> {
    match s {
        Setting::Crossover => Some(msg!("window-setting-crossover-tip")),
        Setting::AudioDelay => Some(msg!("window-setting-delay-tip")),
        _ => None,
    }
}

/// One way the surround speakers play music.
fn music_mode_label(m: MusicMode) -> String {
    match m {
        MusicMode::Ambient => msg!("window-music-ambient"),
        MusicMode::Full => msg!("window-music-full"),
    }
}

/// One step of how far a rear speaker is from where you sit.
fn distance_label(d: Distance) -> String {
    match d {
        Distance::Far => msg!("window-distance-far"),
        Distance::Middle => msg!("window-distance-middle"),
        Distance::Near => msg!("window-distance-near"),
    }
}

/// One strength of the speech setting.
fn speech_label(s: Speech) -> String {
    match s {
        Speech::Off | Speech::OffAt(_) => msg!("window-speech-off"),
        Speech::Low => msg!("window-speech-low"),
        Speech::Medium => msg!("window-speech-med"),
        Speech::High => msg!("window-speech-high"),
        Speech::Max => msg!("window-speech-max"),
    }
}

/// What the new rule in the form does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AutoWhat {
    Profile,
    Join,
    Lead,
    /// A TV rule that only puts the room back in its group.
    Nothing,
}

/// The key of the fold "More options" in the form for a new rule.
const AUTO_MORE: &str = "automatic-more";

/// What an automatic profile rule listens to.
fn trigger_label(t: Trigger) -> String {
    match t {
        Trigger::Tv => msg!("window-trigger-tv"),
        Trigger::Music => msg!("window-trigger-music"),
        Trigger::LineIn => msg!("window-trigger-line-in"),
        Trigger::Atmos => msg!("window-trigger-atmos"),
        Trigger::Surround => msg!("window-trigger-surround"),
        Trigger::Stereo => msg!("window-trigger-stereo"),
        Trigger::Any => msg!("window-trigger-any"),
    }
}

/// `+4`, `-2`, `0`: the way a mixing desk shows them.
fn signed(v: i64) -> String {
    if v == 0 {
        "0".into()
    } else {
        format!("{v:+}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn playing_leaves_out_the_line_a_profile_tap_made_and_every_other_line_stays() {
        use crate::domain::strip::Status;
        let said = Some(Status::profile_applied("Sound changed to Film.".into()));
        assert_eq!(super::playing_status(&said), None, "the notice says it");
        assert_eq!(super::playing_status(&Some(Status::action(Ok("Saved.".into())))), Some(("Saved.".into(), false)));
        assert_eq!(super::playing_status(&Some(Status::action(Err("No.".into())))), Some(("No.".into(), true)));
        assert_eq!(super::playing_status(&Some(Status::read_problem("Gone."))), Some(("Gone.".into(), true)));
        assert_eq!(super::playing_status(&None), None);
    }

    #[cfg(feature = "measure")]
    #[test]
    fn a_measurement_and_a_blind_test_pressed_together_never_lose_a_request_unsaid() {
        use super::{wanted_start, Wanted};
        assert_eq!(wanted_start(false, false, false), Wanted::Nothing);
        assert_eq!(wanted_start(true, false, false), Wanted::Measure { blind_dropped: false });
        assert_eq!(wanted_start(false, true, false), Wanted::Blind);
        assert_eq!(wanted_start(true, true, false), Wanted::Measure { blind_dropped: true }, "the test is told to wait, not dropped silently");
        for (m, b) in [(true, false), (false, true), (true, true)] {
            assert_eq!(wanted_start(m, b, true), Wanted::Restoring, "a restore owns the rooms");
        }
        assert_eq!(wanted_start(false, false, true), Wanted::Nothing);
    }

    use super::*;
    use crate::i18n::tests::in_language;
    use crate::app::ports::Speaker as _;

    fn kitchen_at(uuid: &str, address: &str) -> Player {
        Player { address: address.into(), uuid: uuid.into(), room: "Kitchen".into() }
    }

    fn pressed() -> super::super::phone_rooms::Reply {
        super::super::phone_rooms::Reply::default()
    }

    /// Does this list of commands hold exactly one command, and does `check` accept it?
    fn only(cmds: &[Cmd], check: impl Fn(&Cmd) -> bool) -> bool {
        cmds.len() == 1 && check(&cmds[0])
    }

    #[test]
    fn each_press_on_the_rooms_page_sends_its_own_command_with_the_room_that_was_named() {
        let id = || "RINCON_K2".to_string();
        let one = |reply: super::super::phone_rooms::Reply| rooms_do(&reply);
        let d = one(super::super::phone_rooms::Reply { join: Some(id()), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::Group(to) if to == "RINCON_K2")), "join asks for the room by its id, not an empty one");
        assert_eq!(d.joined.as_deref(), Some("RINCON_K2"));
        let d = one(super::super::phone_rooms::Reply { move_here: Some(id()), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::MoveHere(from, false) if from == "RINCON_K2")), "music toward this room is MoveHere, not Move");
        let d = one(super::super::phone_rooms::Reply { move_to: Some(id()), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::Move(to, false) if to == "RINCON_K2")), "music away from this room is Move");
        let d = one(super::super::phone_rooms::Reply { leave: true, ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::Ungroup)));
        let d = one(super::super::phone_rooms::Reply { line_in: Some(Some(id())), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::LineIn(Some(from), false) if from == "RINCON_K2")));
        let d = one(super::super::phone_rooms::Reply { line_in: Some(None), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::LineIn(None, false))), "this room's own line-in");
        let d = one(super::super::phone_rooms::Reply { pause_all: true, ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::PauseAll)));
        assert!(d.look_soon, "the rooms say Paused a moment after, not only at the next timed look");
        let d = one(super::super::phone_rooms::Reply { resume_all: true, ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::ResumeAll)));
        assert!(d.look_soon);
        assert!(one(pressed()).cmds.is_empty() && !one(pressed()).look_soon && !one(pressed()).look_now, "no press, nothing sent");
        let d = one(super::super::phone_rooms::Reply { look_again: true, ..pressed() });
        assert!(d.look_now && d.cmds.is_empty() && !d.look_soon, "Look again looks now and sends nothing");
    }

    #[test]
    fn bringing_rooms_and_taking_the_group_apart_send_their_own_commands_with_the_rooms_that_were_named() {
        use super::super::phone_rooms::Reply;
        let ids = || vec!["RINCON_K1".to_string(), "RINCON_K2".to_string()];
        let offered = || crate::app::gather_window::Offer::new(vec![("RINCON_K1".into(), "Kitchen".into(), crate::app::gather::Why::Playing)]);
        let d = rooms_do(&Reply { gather: Some(ids()), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::Gather(r) if *r == ids())), "the first run never says anyway");
        assert!(d.look_soon && d.joined.is_none());
        let d = rooms_do(&Reply { gather_anyway: Some(offered()), ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::GatherAnyway(o) if *o == offered())), "a yes is the only thing that says anyway");
        assert!(d.look_soon);
        let d = rooms_do(&Reply { dissolve: true, ..pressed() });
        assert!(only(&d.cmds, |c| matches!(c, Cmd::Dissolve)) && d.look_soon);
        // a tick, and the answer no, send nothing and look at nothing
        for reply in [Reply { tick: Some("RINCON_K1".into()), ..pressed() }, Reply { gather_no: true, ..pressed() }] {
            let d = rooms_do(&reply);
            assert!(d.cmds.is_empty() && !d.look_soon && !d.look_now, "{reply:?}");
        }
    }

    #[test]
    fn the_new_buttons_have_their_own_keys_and_their_own_working_line_and_nothing_else_is_taken_for_them() {
        use super::super::phone_rooms::Key;
        assert_eq!(rooms_key_of(&Cmd::Gather(vec![])), Some(Key::Gather));
        assert_eq!(rooms_key_of(&Cmd::GatherAnyway(crate::app::gather_window::Offer::new(vec![]))), Some(Key::GatherAnyway));
        assert_eq!(rooms_key_of(&Cmd::Dissolve), Some(Key::Dissolve));
        assert_eq!(rooms_working_said(&Key::Gather), msg!("window-rooms-working-join"));
        assert_eq!(rooms_working_said(&Key::GatherAnyway), msg!("window-rooms-working-join"));
        assert_eq!(rooms_working_said(&Key::Dissolve), msg!("window-rooms-working-dissolve"));
    }

    /// Rooms of the house that the worker's gather runs on: this room (the fake), and Kitchen 1 and 2.
    fn gather_run(plays: &[&str], cmd: Cmd, stop: &AtomicBool) -> (crate::R<String>, Vec<crate::app::gather_window::Offer>, Vec<String>) {
        let (sp, mut list) = with_twins();
        // (two rooms with one name are never offered, since a name does not say which: these two have their own)
        list[2].room = "Pantry".into();
        let store = crate::app::fakes::MemStore::default();
        let (tx, rx) = channel();
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> {
            let other = crate::app::fakes::FakeSpeaker::with_player(p.clone());
            let state = if plays.contains(&p.uuid.as_str()) { crate::domain::Play::Playing } else { crate::domain::Play::Stopped };
            other.set_now(crate::domain::NowPlaying { state, source: crate::domain::Source::Queue, ..Default::default() });
            Box::new(other)
        };
        let answer = gather_command(&sp, &|| Ok(list.clone()), &store, &tx, &open, stop, cmd);
        (answer, rx.try_iter().collect(), sp.changes())
    }

    #[test]
    fn the_worker_brings_the_rooms_and_answers_with_a_sentence_and_no_offer() {
        let (answer, offers, changes) = gather_run(&[], Cmd::Gather(vec!["RINCON_K1".into(), "RINCON_K2".into()]), &AtomicBool::new(false));
        let text = answer.expect("it worked");
        assert!(text.contains("joined Fake Room"), "{text}");
        assert!(offers.is_empty());
        assert_eq!(changes, ["RINCON_K1 joins RINCON_ME", "RINCON_K2 joins RINCON_ME"]);
    }

    #[test]
    fn a_room_that_plays_is_an_error_for_the_status_line_with_an_offer_on_the_side_and_only_a_yes_brings_it() {
        let first = Cmd::Gather(vec!["RINCON_K1".into(), "RINCON_K2".into()]);
        let (answer, offers, changes) = gather_run(&["RINCON_K1"], first, &AtomicBool::new(false));
        assert!(answer.is_err(), "a run that left a room out did not come to what was asked");
        assert_eq!(changes, ["RINCON_K2 joins RINCON_ME"], "the playing room was not touched");
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].ids(), ["RINCON_K1"]);
        let (answer, offers, changes) = gather_run(&["RINCON_K1"], Cmd::GatherAnyway(offers[0].clone()), &AtomicBool::new(false));
        assert!(answer.is_ok() && offers.is_empty(), "{answer:?}");
        assert_eq!(changes, ["RINCON_K1 joins RINCON_ME"]);
    }

    #[test]
    fn the_worker_takes_a_group_apart_and_refuses_what_is_not_for_it() {
        let (answer, _, _) = gather_run(&[], Cmd::Dissolve, &AtomicBool::new(false));
        assert!(answer.is_ok(), "{answer:?}");
        let (answer, offers, changes) = gather_run(&[], Cmd::PauseAll, &AtomicBool::new(false));
        assert!(answer.is_err() && offers.is_empty() && changes.is_empty());
    }

    #[test]
    fn a_run_that_the_window_stops_while_a_room_is_being_reached_changes_nothing_and_says_which_rooms_were_not_tried() {
        // the run is held at its first room until the test has raised the stop, so nothing here depends on timing
        let busy = Busy::default();
        busy.begin_move();
        let (held_tx, held_rx) = channel::<()>();
        let (reached_tx, reached_rx) = channel::<()>();
        let (stop, done) = (busy.move_stop.clone(), busy.move_done());
        let worker = thread::spawn(move || {
            let _done = done;
            let (sp, list) = with_twins();
            let store = crate::app::fakes::MemStore::default();
            let (tx, _rx) = channel();
            let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> {
                let _ = reached_tx.send(());
                let _ = held_rx.recv();
                let other = crate::app::fakes::FakeSpeaker::with_player(p);
                other.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
                Box::new(other)
            };
            let answer = gather_command(&sp, &|| Ok(list.clone()), &store, &tx, &open, &stop, Cmd::Gather(vec!["RINCON_K1".into(), "RINCON_K2".into()]));
            (answer, sp.changes())
        });
        reached_rx.recv_timeout(Duration::from_secs(10)).expect("the run reached its first room");
        assert!(busy.moving(), "closing the window waits for it");
        busy.stop_move();
        // (the held room may be asked for again by a later step: let every open go)
        drop(held_tx);
        let (answer, changes) = worker.join().unwrap();
        let said = answer.unwrap_err().to_string();
        assert!(said.contains("Kitchen"), "{said}");
        assert!(!said.contains("sonostune") && !said.contains("--"), "{said}");
        assert!(changes.len() < 2, "the run stopped before it joined every room: {changes:?}");
        assert!(!busy.moving(), "and it is not waited for any more");
    }

    #[test]
    fn everything_that_changes_what_the_rooms_do_makes_a_new_look_soon() {
        use super::super::phone_rooms::Reply;
        for reply in [
            Reply { pause_all: true, ..pressed() },
            Reply { resume_all: true, ..pressed() },
            Reply { join: Some("A".into()), ..pressed() },
            Reply { leave: true, ..pressed() },
            Reply { move_here: Some("A".into()), ..pressed() },
            Reply { move_to: Some("A".into()), ..pressed() },
            Reply { line_in: Some(None), ..pressed() },
        ] {
            assert!(rooms_do(&reply).look_soon);
        }
    }

    #[test]
    fn pause_everywhere_is_there_for_a_real_house_and_for_a_demo_with_more_than_one_room() {
        assert!(pause_everywhere_shown(false, 1), "a real house with one room");
        assert!(pause_everywhere_shown(true, 2));
        assert!(!pause_everywhere_shown(true, 1), "the demo alone has nothing to pause everywhere");
    }

    #[test]
    fn the_volume_block_follows_what_the_levels_say() {
        use super::super::phone_rooms::Volume;
        let a = kitchen_at("A", "192.0.2.1");
        let mirror: BTreeMap<String, i64> = [("A".to_string(), 20)].into();
        let free = Levels { group: 30, rooms: vec![(a.clone(), 20)], fixed: vec![] };
        let fixed = Levels { group: 30, rooms: vec![(a.clone(), 20)], fixed: vec!["A".into()] };
        assert!(matches!(rooms_volume(Some(&fixed), 30, &mirror, true, true, 5), Some(Volume::FixedGroup)));
        match rooms_volume(Some(&free), 33, &mirror, true, true, 5) {
            Some(Volume::Group { group, rooms }) => {
                assert_eq!(group, 33);
                assert_eq!((rooms[0].id.as_str(), rooms[0].level), ("A", 20));
            }
            _ => panic!("the group's levels"),
        }
        assert!(matches!(rooms_volume(None, 0, &mirror, true, true, 7), Some(Volume::ThisRoomOnly { level: 7 })), "grouped, levels unreadable");
        assert!(rooms_volume(None, 0, &mirror, false, true, 7).is_none(), "alone: the Playing slider is enough");
        assert!(rooms_volume(None, 0, &mirror, true, false, 7).is_none(), "levels not asked yet");
    }

    #[test]
    fn a_tap_on_a_room_switches_to_the_room_with_that_id_when_two_share_a_name() {
        let (a, b) = (kitchen_at("RINCON_K1", "192.0.2.1"), kitchen_at("RINCON_K2", "192.0.2.2"));
        let seen = vec![a.clone()];
        let known = vec![a, b];
        assert_eq!(room_picked("RINCON_K2", &seen, &known).unwrap().address, "192.0.2.2");
        assert_eq!(room_picked("RINCON_K1", &seen, &known).unwrap().address, "192.0.2.1");
        assert!(room_picked("RINCON_NONE", &seen, &known).is_none());
    }

    /// Two rooms called Kitchen, and this room. The one called by its id plays from a queue; `playing` is its source.
    fn two_kitchens(session: Option<&str>) -> (Vec<Player>, Arc<crate::app::fakes::FakeSpeaker>, Player) {
        use crate::app::fakes::FakeSpeaker;
        let me = Player { address: "192.0.2.9".into(), uuid: "RINCON_ME".into(), room: "Fake Room".into() };
        let (k1, k2) = (kitchen_at("RINCON_K1", "192.0.2.1"), kitchen_at("RINCON_K2", "192.0.2.2"));
        let source = FakeSpeaker::with_player(k2.clone());
        source.set_now(crate::domain::NowPlaying { source: crate::domain::Source::Queue, state: crate::domain::Play::Playing, ..Default::default() });
        source.set_room_volume(&me, 10).unwrap();
        source.set_room_volume(&k1, 10).unwrap();
        if let Some(uri) = session {
            source.plays_session(uri);
        }
        (vec![me.clone(), k1, k2], Arc::new(source), me)
    }

    #[test]
    fn music_moves_here_from_the_room_with_that_id_and_not_from_its_namesake() {
        let (list, source, me) = two_kitchens(None);
        let seen = std::sync::Mutex::new(Vec::new());
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> {
            seen.lock().unwrap().push(p.uuid.clone());
            if p.uuid == "RINCON_K2" {
                Box::new(source.clone())
            } else {
                let other = crate::app::fakes::FakeSpeaker::with_player(p);
                other.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
                Box::new(other)
            }
        };
        let here = crate::app::fakes::FakeSpeaker::with_player(me.clone());
        let said = rooms_work_with(&here, &list, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::MoveHere("RINCON_K2", false), &AtomicBool::new(false));
        assert!(said.is_ok(), "{:?}", said.err().map(|e| e.to_string()));
        assert_eq!(source.coordinator_of("RINCON_ME").unwrap(), "RINCON_ME", "the music went toward this room, which leads now");
        assert!(seen.lock().unwrap().iter().all(|u| u != "RINCON_K1"), "the other Kitchen was never touched: {:?}", seen.lock().unwrap());
    }

    #[test]
    fn a_name_two_rooms_share_is_refused_for_a_move_here() {
        let (list, _source, me) = two_kitchens(None);
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> { Box::new(crate::app::fakes::FakeSpeaker::with_player(p)) };
        let e = move_here(&me.uuid, &list, "Kitchen", &open, &|_| None, &crate::app::fakes::MemStore::default(), false, &AtomicBool::new(false)).unwrap_err();
        assert!(e.to_string().contains("Kitchen"), "{e}");
    }

    /// This room ("Fake Room", playing from its queue) and two rooms called Kitchen. Every room but this one is a quiet fake; `opened` says which were opened.
    fn with_twins() -> (crate::app::fakes::FakeSpeaker, Vec<Player>) {
        use crate::app::fakes::FakeSpeaker;
        let me = Player { address: "192.0.2.9".into(), uuid: "RINCON_ME".into(), room: "Fake Room".into() };
        let (k1, k2) = (kitchen_at("RINCON_K1", "192.0.2.1"), kitchen_at("RINCON_K2", "192.0.2.2"));
        let sp = FakeSpeaker::with_player(me.clone());
        sp.set_now(crate::domain::NowPlaying { source: crate::domain::Source::Queue, state: crate::domain::Play::Playing, ..Default::default() });
        sp.set_room_volume(&k1, 10).unwrap();
        sp.set_room_volume(&k2, 10).unwrap();
        (sp, vec![me, k1, k2])
    }

    fn quiet_rooms(opened: &std::sync::Mutex<Vec<String>>) -> impl Fn(Player) -> Box<dyn crate::app::ports::Speaker> + '_ {
        move |p| {
            opened.lock().unwrap().push(p.uuid.clone());
            let other = crate::app::fakes::FakeSpeaker::with_player(p);
            other.set_now(crate::domain::NowPlaying { state: crate::domain::Play::Stopped, ..Default::default() });
            Box::new(other)
        }
    }

    #[test]
    fn playing_together_joins_the_room_with_that_id_and_not_its_namesake() {
        let (sp, list) = with_twins();
        let opened = std::sync::Mutex::new(Vec::new());
        let open = quiet_rooms(&opened);
        rooms_work_with(&sp, &list, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::Group("RINCON_K2"), &AtomicBool::new(false)).unwrap();
        assert_eq!(sp.changes(), ["join RINCON_K2"], "this room joined the second Kitchen");
    }

    #[test]
    fn a_stop_reaches_a_move_started_from_the_window_or_the_phone() {
        let (sp, list) = with_twins();
        let opened = std::sync::Mutex::new(Vec::new());
        let open = quiet_rooms(&opened);
        let up = AtomicBool::new(true);
        let e = rooms_work_with(&sp, &list, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::Move("RINCON_K2", false), &up).unwrap_err().to_string();
        assert_eq!(e, msg!("move-stopped-nothing", room = "Fake Room"), "{e}");
        assert!(sp.changes().is_empty(), "nothing changed: {:?}", sp.changes());
    }

    #[test]
    fn a_move_that_runs_is_stopped_and_waited_for_and_the_wait_has_an_end() {
        let busy = Busy::default();
        assert!(!busy.moving());
        busy.begin_move();
        assert!(busy.moving() && !busy.move_stop.load(Ordering::SeqCst));
        busy.stop_move();
        assert!(busy.move_stop.load(Ordering::SeqCst));
        // the next move starts with the stop down again
        drop(busy.move_done());
        assert!(!busy.moving(), "the move is over, however it ended");
        busy.begin_move();
        assert!(!busy.move_stop.load(Ordering::SeqCst));
        drop(busy.move_done());
        // closing stops it and waits until the worker has put things right
        let busy = Busy::default();
        busy.begin_move();
        let (done, seen) = (busy.move_done(), busy.move_stop.clone());
        let worker = thread::spawn(move || {
            while !seen.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(100));
            drop(done);
        });
        busy.finish_move(Duration::from_secs(10));
        assert!(!busy.moving(), "it waited for the move to be over");
        worker.join().unwrap();
        // a move that never ends is not waited for forever
        let busy = Busy::default();
        busy.begin_move();
        let _stuck = busy.move_done();
        let t0 = Instant::now();
        busy.finish_move(Duration::from_millis(150));
        assert!(busy.moving() && busy.move_stop.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn moving_the_music_to_a_room_goes_to_the_room_with_that_id_and_not_its_namesake() {
        let (sp, list) = with_twins();
        let opened = std::sync::Mutex::new(Vec::new());
        let open = quiet_rooms(&opened);
        rooms_work_with(&sp, &list, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::Move("RINCON_K2", false), &AtomicBool::new(false)).unwrap();
        assert_eq!(sp.coordinator_of("RINCON_K2").unwrap(), "RINCON_K2", "the second Kitchen leads now");
        assert!(opened.lock().unwrap().iter().all(|u| u != "RINCON_K1"), "the first Kitchen was never opened: {:?}", opened.lock().unwrap());
        assert!(sp.changes().iter().all(|c| !c.contains("RINCON_K1")), "{:?}", sp.changes());
    }

    #[test]
    fn the_line_in_of_the_room_with_that_id_plays_here() {
        let (sp, list) = with_twins();
        let opened = std::sync::Mutex::new(Vec::new());
        let open = quiet_rooms(&opened);
        rooms_work_with(&sp, &list, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::LineIn(Some("RINCON_K2"), false), &AtomicBool::new(false)).unwrap();
        assert_eq!(sp.media().unwrap().uri, "x-rincon-stream:RINCON_K2", "the line-in of the second Kitchen");
        let own = with_twins();
        rooms_work_with(&own.0, &own.1, &crate::app::fakes::MemStore::default(), &open, &|_| None, RoomsWork::LineIn(None, false), &AtomicBool::new(false)).unwrap();
        assert_eq!(own.0.media().unwrap().uri, "x-rincon-stream:RINCON_ME", "its own line-in");
    }

    #[test]
    fn a_join_that_failed_leaves_no_id_behind_and_one_that_worked_keeps_it() {
        use super::super::phone_rooms::{Key, Menu};
        let (mut working, mut menu) = (None, Some(Menu::Join));
        let mut joined = vec!["RINCON_K1".to_string(), "RINCON_K2".to_string()];
        rooms_answered(&Key::Join("RINCON_K2".into()), false, &mut working, &mut joined, &mut menu);
        assert_eq!(joined, ["RINCON_K1"], "the failed one is gone, the other stays");
        rooms_answered(&Key::Join("RINCON_K1".into()), true, &mut working, &mut joined, &mut menu);
        assert_eq!(joined, ["RINCON_K1"], "a join that worked stays until the next good look");
        assert_eq!(menu, Some(Menu::Join), "nothing was waiting: the menu stays");
    }

    #[test]
    fn only_the_answer_to_the_waiting_button_lets_it_go() {
        use super::super::phone_rooms::{Key, Menu, Working};
        let waiting = || Some((Working { said: "Moving the music...".into(), key: Key::MoveTo("RINCON_K2".into()) }, Instant::now()));
        let (mut working, mut menu, mut joined) = (waiting(), Some(Menu::MoveTo), Vec::new());
        // a volume change, a pause and a move to another room answer too: none of them is this button's answer
        for other in [Key::PauseAll, Key::ResumeAll, Key::Leave, Key::MoveTo("RINCON_K1".into()), Key::MoveHere("RINCON_K2".into())] {
            rooms_answered(&other, true, &mut working, &mut joined, &mut menu);
            assert!(working.is_some() && menu.is_some(), "{other:?} is not the answer to the move");
        }
        rooms_answered(&Key::MoveTo("RINCON_K2".into()), false, &mut working, &mut joined, &mut menu);
        assert!(working.is_none() && menu.is_none(), "its own answer, good or bad, ends the wait");
    }

    #[test]
    fn every_button_of_the_rooms_page_has_its_own_key_and_nothing_else_has() {
        use super::super::phone_rooms::Key;
        assert_eq!(rooms_key_of(&Cmd::Group("A".into())), Some(Key::Join("A".into())));
        assert_eq!(rooms_key_of(&Cmd::MoveHere("A".into(), false)), Some(Key::MoveHere("A".into())));
        assert_eq!(rooms_key_of(&Cmd::Move("A".into(), true)), Some(Key::MoveTo("A".into())));
        assert_eq!(rooms_key_of(&Cmd::LineIn(None, false)), Some(Key::LineIn(None)));
        assert_eq!(rooms_key_of(&Cmd::Ungroup), Some(Key::Leave));
        assert_eq!(rooms_key_of(&Cmd::PauseAll), Some(Key::PauseAll));
        assert_eq!(rooms_key_of(&Cmd::ResumeAll), Some(Key::ResumeAll));
        assert_eq!(rooms_key_of(&Cmd::Ceiling(Some(5))), None);
    }

    #[test]
    fn leaving_a_page_for_a_room_controls_that_room_and_a_switch_searches_again() {
        let p = kitchen_at("RINCON_K2", "192.0.2.2");
        assert!(matches!(crate::ui::gui::after_leave(Some(Leave::Room(p.clone()))), (false, Some(q)) if q.uuid == "RINCON_K2"));
        assert!(matches!(crate::ui::gui::after_leave(Some(Leave::SwitchRoom)), (true, None)));
        assert!(matches!(crate::ui::gui::after_leave(None), (false, None)));
    }

    #[test]
    fn a_session_from_another_app_asks_first_and_the_yes_runs_the_same_move_here_again() {
        let (list, source, me) = two_kitchens(Some("x-sonos-vli:RINCON_K2:2,spotify:6f3a9c"));
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> {
            if p.uuid == "RINCON_K2" { Box::new(source.clone()) } else { Box::new(crate::app::fakes::FakeSpeaker::with_player(p)) }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let ran = move_here(&me.uuid, &list, "RINCON_K2", &open, &|_| None, &crate::app::fakes::MemStore::default(), false, &AtomicBool::new(false))
            .or_else(|e| ask_instead(&tx, e, Then::MoveHere("RINCON_K2".into())));
        assert_eq!(ran.unwrap(), "", "the failure became a question, nothing said");
        let ask = rx.try_recv().expect("the window is asked");
        assert!(!ask.question.is_empty());
        assert!(source.changes().is_empty(), "nothing changed before the yes: {:?}", source.changes());
        assert!(matches!(go_on_with(ask.then), Some(Cmd::MoveHere(from, true)) if from == "RINCON_K2"), "the yes moves toward this room, with the yes");
        assert!(go_on_with(Then::Announce).is_none());
        assert!(matches!(go_on_with(Then::Move("X".into())), Some(Cmd::Move(to, true)) if to == "X"));
        assert!(matches!(go_on_with(Then::LineIn(None)), Some(Cmd::LineIn(None, true))));
    }

    /// A house of three rooms where `Fake Room` (this one) plays a session from another app, and so does the second Kitchen.
    fn a_house_with_a_session_from_another_app() -> (Vec<Player>, Arc<crate::app::fakes::FakeSpeaker>, Arc<crate::app::fakes::FakeSpeaker>) {
        let (list, source, me) = two_kitchens(Some("x-sonos-vli:RINCON_K2:2,spotify:6f3a9c"));
        let mine = crate::app::fakes::FakeSpeaker::with_player(me);
        mine.set_now(crate::domain::NowPlaying { source: crate::domain::Source::Queue, state: crate::domain::Play::Playing, ..Default::default() });
        mine.plays_session("x-sonos-vli:RINCON_ME:2,spotify:6f3a9c");
        (list, source, Arc::new(mine))
    }

    #[test]
    fn the_worker_asks_about_a_session_from_another_app_for_a_move_a_move_here_and_a_line_in_through_one_function() {
        use super::super::phone_rooms::Key;
        let (list, source, mine) = a_house_with_a_session_from_another_app();
        let open = |p: Player| -> Box<dyn crate::app::ports::Speaker> {
            if p.uuid == "RINCON_K2" { Box::new(source.clone()) } else { Box::new(crate::app::fakes::FakeSpeaker::with_player(p)) }
        };
        let rooms = || -> crate::R<Vec<Player>> { Ok(list.clone()) };
        let store = crate::app::fakes::MemStore::default();
        let cases = [
            (Cmd::MoveHere("RINCON_K2".into(), false), Key::MoveHere("RINCON_K2".into()), "MoveHere"),
            (Cmd::Move("RINCON_K2".into(), false), Key::MoveTo("RINCON_K2".into()), "Move"),
            (Cmd::LineIn(None, false), Key::LineIn(None), "LineIn"),
        ];
        for (cmd, key, name) in cases {
            let (ask_tx, ask_rx) = std::sync::mpsc::channel();
            let (done_tx, done_rx) = std::sync::mpsc::channel();
            let sp: &dyn crate::app::ports::QueueSpeaker = &*mine;
            let said = answer_rooms(&done_tx, rooms_key_of(&cmd), || rooms_command(sp, &rooms, &store, &ask_tx, &open, &|_| None, &AtomicBool::new(false), cmd));
            assert_eq!(said.unwrap_or_else(|e| panic!("{name}: {e}")), "", "{name}: the failure became a question, nothing said");
            let ask = ask_rx.try_recv().unwrap_or_else(|_| panic!("{name}: the window is asked"));
            assert!(!ask.question.is_empty());
            assert_eq!(done_rx.try_recv().unwrap(), (key, true), "{name}: the question answers for its button, and did not fail");
            assert!(go_on_with(ask.then).is_some_and(|c| matches!(c, Cmd::MoveHere(_, true) | Cmd::Move(_, true) | Cmd::LineIn(_, true))), "{name}: the yes goes on with the yes");
        }
    }

    #[test]
    fn a_command_that_is_not_for_other_rooms_is_refused_by_the_rooms_function() {
        let (ask_tx, _ask_rx) = std::sync::mpsc::channel();
        let sp = crate::app::fakes::FakeSpeaker::new();
        let rooms = || -> crate::R<Vec<Player>> { Ok(Vec::new()) };
        let said = rooms_command(&sp, &rooms, &crate::app::fakes::MemStore::default(), &ask_tx, &|p| Box::new(crate::app::fakes::FakeSpeaker::with_player(p)), &|_| None, &AtomicBool::new(false), Cmd::PauseAll);
        assert!(said.is_err());
    }

    #[test]
    fn a_rooms_button_is_answered_when_the_work_works_when_it_fails_and_when_it_panics() {
        use super::super::phone_rooms::Key;
        let (tx, rx) = std::sync::mpsc::channel();
        assert_eq!(answer_rooms(&tx, Some(Key::Leave), || Ok("done".into())).unwrap(), "done");
        assert_eq!(rx.try_recv().unwrap(), (Key::Leave, true));
        assert!(answer_rooms(&tx, Some(Key::Join("A".into())), || Err("no".into())).is_err());
        assert_eq!(rx.try_recv().unwrap(), (Key::Join("A".into()), false));
        // a panic in the work: the button still goes free, as a failure, and the panic goes on
        let gone = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer_rooms(&tx, Some(Key::PauseAll), || panic!("the work broke"))));
        assert!(gone.is_err());
        assert_eq!(rx.try_recv().unwrap(), (Key::PauseAll, false));
        assert!(rx.try_recv().is_err(), "one answer each");
        // a command from somewhere else has no button to answer
        assert_eq!(answer_rooms(&tx, None, || Ok("x".into())).unwrap(), "x");
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer_rooms(&tx, None, || panic!("again"))));
        assert!(rx.try_recv().is_err(), "nothing was sent for it");
    }

    #[test]
    fn the_buttons_are_let_go_after_sixty_seconds_without_an_answer() {
        use super::super::phone_rooms::{Key, Working};
        let working = |ago: u64| Some((Working { said: "x".into(), key: Key::Leave }, Instant::now() - Duration::from_secs(ago)));
        assert!(rooms_waiting(&None, Instant::now()).is_none());
        assert!(rooms_waiting(&working(0), Instant::now()).is_some());
        assert!(rooms_waiting(&working(59), Instant::now()).is_some(), "still waiting");
        assert!(rooms_waiting(&working(61), Instant::now()).is_none(), "let go");
        assert_eq!(ROOMS_WAIT_LIMIT, Duration::from_secs(60));
    }

    #[test]
    fn pause_and_resume_everywhere_say_nothing_was_done_when_the_rooms_cannot_be_seen() {
        let cant = || -> Result<Vec<Player>, ()> { Err(()) };
        let run = |_: Vec<Player>, _: pause_all::Which| -> pause_all::Report { panic!("no room was found: nothing to run") };
        let paused = everywhere_in(cant(), pause_all::Which::Pause, run).unwrap_err().to_string();
        let resumed = everywhere_in(cant(), pause_all::Which::Resume, run).unwrap_err().to_string();
        assert!(paused.contains("nothing was paused"), "{paused}");
        assert!(resumed.contains("nothing was resumed"), "{resumed}");
        assert!(paused.contains("try again") && resumed.contains("try again"), "it says what to do next");
        let nl = crate::i18n::tests::in_language("nl", || everywhere_in(cant(), pause_all::Which::Pause, run).unwrap_err().to_string());
        assert!(nl.contains("niets op pauze"), "{nl}");
    }

    #[test]
    fn a_volume_change_is_refused_while_an_announcement_holds_the_room_and_goes_after() {
        let asked = std::cell::Cell::new(0);
        let ready = || {
            asked.set(asked.get() + 1);
            Ready::Go
        };
        assert_eq!(volume_gate(true, ready), None, "refused");
        assert_eq!(asked.get(), 0, "and the sender is not even started again");
        assert_eq!(volume_gate(false, ready), Some(Ready::Go), "allowed once the room is back");
        assert_eq!(volume_gate(false, || Ready::Dead), Some(Ready::Dead), "the sender's own answer still counts");
    }

    #[test]
    fn the_phones_volume_keys_are_not_ours_while_an_announcement_plays() {
        assert!(keys_ours(true, false, false, false));
        assert!(!keys_ours(true, false, false, true), "a key would change the volume the put-back restores");
        assert!(!keys_ours(false, false, false, false), "no speaker shown");
        assert!(!keys_ours(true, true, false, false), "the window closes");
        assert!(!keys_ours(true, false, true, false), "a measurement plays");
    }

    /// The room menu's two entries each send their own command, and the demo and a busy speaker have none.
    #[test]
    fn the_room_menu_sends_pause_everywhere_and_resume_each_as_its_own_command() {
        use super::super::phone::narrow;
        // (demo, paused_any, busy): what a tap on each button that is there sends
        let taps = |demo: bool, paused: bool, blocked: bool| -> Vec<Option<&'static str>> {
            let window = narrow::Window::new();
            let shown = window.frame(vec![], &mut |ui| {
                room_menu_everywhere(ui, blocked, demo, paused);
            });
            shown.pressable.iter().map(|r| {
                let mut sent = None;
                let mut draw = |ui: &mut egui::Ui| {
                    if let Some(cmd) = room_menu_everywhere(ui, blocked, demo, paused) {
                        sent = Some(match cmd {
                            Cmd::PauseAll => "pause",
                            Cmd::ResumeAll => "resume",
                            _ => "other",
                        });
                    }
                };
                window.tap(r.center(), &mut draw);
                sent
            }).collect()
        };
        assert_eq!(taps(false, false, false), vec![Some("pause")], "Pause everywhere is there, and Resume only when some rooms wait");
        assert_eq!(taps(false, true, false), vec![Some("pause"), Some("resume")], "each sends its own command");
        assert_eq!(taps(true, true, false), Vec::<Option<&str>>::new(), "the demo has one room");
        assert!(taps(false, true, true).iter().all(|s| s.is_none()), "nothing is sent while the speaker is busy");
    }

    /// The two folder buttons on More: the one that adds sends `Mode::Add` and the one that replaces sends `Mode::Replace`, each with the folder the
    /// picker gave and no "already agreed" flag (so a queue with songs in it is asked about first), and neither sends a thing when the picker is
    /// closed without a folder. Swapping them would cost somebody their queue.
    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_folder_button_that_adds_sends_add_and_the_one_that_replaces_sends_replace() {
        use super::super::phone::narrow;
        use crate::i18n::tests::in_language;
        #[derive(Debug, PartialEq)]
        enum Sent {
            Nothing,
            Add(PathBuf),
            Replace(PathBuf),
            Other,
        }
        for language in ["en", "nl"] {
            in_language(language, || {
                let window = narrow::Window::new();
                window.context().enable_accesskit();
                let folder = std::cell::RefCell::new(Some(PathBuf::from("/no/such/folder")));
                let sent = std::cell::RefCell::new(Sent::Nothing);
                let mut draw = |ui: &mut egui::Ui| {
                    if let Some(cmd) = super::folder_buttons(ui, &mut || folder.borrow().clone()) {
                        *sent.borrow_mut() = match cmd {
                            Cmd::Queue(p, Mode::Add, false) => Sent::Add(p),
                            Cmd::Queue(p, Mode::Replace, false) => Sent::Replace(p),
                            _ => Sent::Other,
                        };
                    }
                };
                let frame = window.frame(vec![], &mut draw);
                let spot = |name: String| frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&name)).map(|(r, _)| r.center()).unwrap_or_else(|| panic!("{language}: no {name:?}: {}", frame.text));
                let (add, replace) = (spot(msg!("window-queue-add-folder")), spot(msg!("window-queue-folder")));
                assert_ne!(add, replace);
                window.tap(add, &mut draw);
                assert_eq!(*sent.borrow(), Sent::Add("/no/such/folder".into()), "{language}: the adding button");
                *sent.borrow_mut() = Sent::Nothing;
                window.tap(replace, &mut draw);
                assert_eq!(*sent.borrow(), Sent::Replace("/no/such/folder".into()), "{language}: the replacing button");
                // a picker that is closed without a folder sends nothing, from either button
                *sent.borrow_mut() = Sent::Nothing;
                *folder.borrow_mut() = None;
                window.tap(add, &mut draw);
                window.tap(replace, &mut draw);
                assert_eq!(*sent.borrow(), Sent::Nothing, "{language}: no folder, nothing sent");
            });
        }
    }

    /// A slider, two step buttons and a profile button, as the volume and profile sections draw them: what a tap
    /// on each did.
    fn tap_parts(held: bool) -> (i64, usize, usize, String) {
        use super::super::phone::narrow;
        let (mut volume, mut steps, mut profiles) = (50i64, 0usize, 0usize);
        let window = narrow::Window::new();
        let mut draw = |ui: &mut egui::Ui| {
            while_held(ui, held, |ui| {
                ui.add(egui::Slider::new(&mut volume, 0..=100));
                if ui.button("-").clicked() {
                    steps += 1;
                }
                if ui.button("Evening").clicked() {
                    profiles += 1;
                }
            });
        };
        // where the slider, the minus and the profile button sit when nothing holds them
        let spots = {
            let (mut v, free) = (50i64, narrow::Window::new());
            free.frame(vec![], &mut |ui| while_held(ui, false, |ui| {
                ui.add(egui::Slider::new(&mut v, 0..=100));
                let _ = (ui.button("-"), ui.button("Evening"));
            }))
            .pressable
        };
        for (i, r) in spots.iter().enumerate() {
            // the slider is tapped near its left end: the middle would be the 50 it starts at
            let at = if i == 0 { egui::pos2(r.min.x + 8.0, r.center().y) } else { r.center() };
            window.tap(at, &mut draw);
        }
        let text = window.frame(vec![], &mut draw).text;
        (volume, steps, profiles, text)
    }

    #[test]
    fn while_an_announcement_plays_the_slider_the_step_buttons_and_the_profiles_do_not_react_and_say_why() {
        let (volume, steps, profiles, text) = tap_parts(true);
        assert_eq!((volume, steps, profiles), (50, 0, 0), "nothing changed");
        assert!(text.to_lowercase().contains("locked while the announcement plays"), "{text}");
        let (volume, steps, profiles, text) = tap_parts(false);
        assert!(volume != 50 && steps == 1 && profiles == 1, "free again: {volume} {steps} {profiles}");
        assert!(!text.to_lowercase().contains("announcement"), "no hint when free: {text}");
    }

    #[test]
    fn the_switch_starts_from_the_settings_folder_off_when_it_is_missing_or_unreadable_and_the_demo_keeps_nothing() {
        let dir = std::env::temp_dir().join(format!("sonostune-expert-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = FileStore::at(&dir);
        assert!(!expert_at_start(false, &store, false), "nothing kept: off");
        store.save_expert(true).unwrap();
        // the next start reads it
        assert!(expert_at_start(false, &FileStore::at(&dir), false), "kept: on");
        // the demo never reads the folder (it is the person's own), and a picture asks for it with the look
        assert!(!expert_at_start(true, &store, false), "the demo starts off");
        assert!(expert_at_start(true, &store, true), "the look `expert` turns it on");
        std::fs::write(dir.join("expert.txt"), [0xffu8, 0xfe]).unwrap();
        assert!(!expert_at_start(false, &store, false), "an unreadable file is off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_language_picked_in_the_window_is_kept_for_the_next_start_and_can_be_let_go() {
        let dir = std::env::temp_dir().join(format!("sonostune-language-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = FileStore::at(&dir);
        assert_eq!(store.saved_language(), None, "nothing picked yet");
        let said = change_language(&store, Some("nl"), "computer").unwrap();
        assert!(said.contains("Nederlands") && said.contains("open it again"), "{said}");
        assert_eq!(store.saved_language().as_deref(), Some("nl"));
        // a new store over the same folder (the next start) finds it, and the start turns it into Dutch
        assert_eq!(FileStore::at(&dir).saved_language().as_deref(), Some("nl"));
        assert_eq!(crate::i18n::pick(None, store.saved_language().as_deref(), Some("en-US"), &crate::i18n::shipped()), "nl");
        // back to following the computer: the file goes, and letting go twice is no error
        assert!(change_language(&store, None, "computer").unwrap().contains("language of this computer"));
        assert_eq!(store.saved_language(), None);
        change_language(&store, None, "computer").unwrap();
        // an empty or blank file is no choice
        std::fs::write(dir.join("language.txt"), "  \n").unwrap();
        assert_eq!(store.saved_language(), None);
        // without a settings folder the choice can't be kept, and the person is told
        let none = FileStore::at(dir.join("x"));
        assert!(change_language(&none, Some("nl"), "computer").is_ok(), "the folder is made when it is not there yet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rooms_move_by_the_same_factor_as_the_group() {
        assert_eq!(scaled(10, 20, 40), 20);
        assert_eq!(scaled(30, 20, 40), 60);
        assert_eq!(scaled(60, 20, 10), 30);
        assert_eq!(scaled(80, 20, 100), 100, "never past 100");
        assert_eq!(scaled(5, 0, 30), 30, "a silent group has no balance to keep: every room goes to the level");
        assert_eq!(scaled(0, 20, 40), 0, "a silent room stays silent");
    }

    #[test]
    fn closing_stops_a_measurement_first_then_waits_for_the_sound_and_only_then_closes() {
        // (measuring, stopping, sound_pending, closing, quit_anyway)
        assert_eq!(close_plan(true, false, true, false, false, false), Close::StopMeasuring, "measuring: stop it, the window closes when it has put things back");
        assert_eq!(close_plan(true, false, false, false, false, false), Close::StopMeasuring);
        assert_eq!(close_plan(false, false, true, false, false, false), Close::WaitForSound, "automatic profiles still have the sound changed");
        assert_eq!(close_plan(false, false, false, false, false, false), Close::Now);
    }

    /// Records what closing presses, and in which order.
    struct Recorder {
        log: std::cell::RefCell<Vec<&'static str>>,
        restoring: std::cell::Cell<bool>,
    }

    impl Recorder {
        fn new(restoring: bool) -> Recorder {
            Recorder { log: Default::default(), restoring: std::cell::Cell::new(restoring) }
        }
        fn log(&self) -> Vec<&'static str> {
            self.log.borrow().clone()
        }
    }

    impl Stops for Recorder {
        fn stop_restore(&self) {
            self.log.borrow_mut().push("stop_restore");
        }
        fn restoring(&self) -> bool {
            self.restoring.get()
        }
        fn wait_restore(&self) {
            self.log.borrow_mut().push("wait_restore");
            self.restoring.set(false);
        }
        fn stop_autopilot(&self) {
            self.log.borrow_mut().push("stop_autopilot");
        }
        fn finish_autopilot(&self) {
            self.log.borrow_mut().push("finish_autopilot");
        }
    }

    #[test]
    fn closing_during_a_restore_stops_the_restore_first_and_the_rules_only_once_it_is_done() {
        let r = Recorder::new(true);
        let mut order = CloseOrder::default();
        order.begin(Close::StopRestoring, &r);
        assert_eq!(r.log(), ["stop_restore"], "the rules are not touched while the restore rolls back");
        order.frame(&r);
        order.frame(&r);
        assert_eq!(r.log(), ["stop_restore"], "still rolling back");
        r.restoring.set(false);
        order.frame(&r);
        order.frame(&r);
        assert_eq!(r.log(), ["stop_restore", "stop_autopilot"], "once, after the restore ended");
    }

    #[test]
    fn closing_without_a_restore_stops_the_rules_at_once_and_a_measurement_touches_neither() {
        let r = Recorder::new(false);
        CloseOrder::default().begin(Close::WaitForSound, &r);
        assert_eq!(r.log(), ["stop_autopilot"]);
        let m = Recorder::new(false);
        let mut order = CloseOrder::default();
        for close in [Close::StopMeasuring, Close::AskToQuit, Close::Now] {
            order.begin(close, &m);
        }
        order.frame(&m);
        assert!(m.log().is_empty());
    }

    #[test]
    fn quitting_stops_and_waits_for_a_restore_before_the_rules_are_finished() {
        let r = Recorder::new(true);
        CloseOrder::shut_down(&r);
        assert_eq!(r.log(), ["stop_restore", "wait_restore", "finish_autopilot"]);
        let none = Recorder::new(false);
        CloseOrder::shut_down(&none);
        assert_eq!(none.log(), ["finish_autopilot"]);
    }

    #[test]
    fn a_put_back_in_the_demo_or_while_measuring_writes_nothing_and_clears_the_flag() {
        let busy = Busy::default();
        for (demo, measuring) in [(true, false), (false, true), (true, true)] {
            busy.begin_restore();
            busy.frame(measuring);
            let called = std::cell::Cell::new(false);
            let said = run_put_back(&busy, demo, None, || {
                called.set(true);
                Ok(String::new())
            });
            assert!(said.is_err() && !called.get(), "demo {demo}, measuring {measuring}: nothing is written");
            assert!(!busy.restoring(), "the flag is cleared");
        }
        busy.frame(false);
        busy.begin_restore();
        assert_eq!(run_put_back(&busy, false, None, || Ok("done".into())).unwrap(), "done");
        assert!(!busy.restoring());
    }

    #[test]
    fn the_phone_stays_awake_while_a_restore_is_put_back_and_is_let_go_after_ok_after_an_error_and_after_a_panic() {
        use crate::app::phone_voice::fake::FakePhoneVoice;
        use crate::app::phone_voice::Progress;
        let busy = Busy::default();
        let calls = |phone: &FakePhoneVoice| phone.awake_calls.lock().unwrap().clone();
        // done: held while the put back runs, let go after
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        busy.begin_restore();
        let said = run_put_back(&busy, false, Some(&phone), || {
            assert_eq!(calls(&phone), [true], "held while the put back runs");
            Ok("done".into())
        });
        assert!(said.is_ok());
        assert_eq!(calls(&phone), [true, false]);
        // failed
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        busy.begin_restore();
        let said = run_put_back(&busy, false, Some(&phone), || Err(msg!("window-restore-measuring").into()));
        assert!(said.is_err());
        assert_eq!(calls(&phone), [true, false]);
        // panicked: the flag is cleared and the phone is let go too
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        busy.begin_restore();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_put_back(&busy, false, Some(&phone), || panic!("a bug"))));
        assert!(r.is_err());
        assert_eq!(calls(&phone), [true, false]);
        assert!(!busy.restoring());
        // refused (the demo, a measurement): nothing runs, so the phone is not held
        let phone = FakePhoneVoice::new(&[Progress::Ready]);
        busy.begin_restore();
        assert!(run_put_back(&busy, true, Some(&phone), || Ok(String::new())).is_err());
        assert!(calls(&phone).is_empty());
    }

    #[test]
    fn closing_during_a_restore_waits_for_the_rules_put_back() {
        // the frame after: the restore has rolled back and ended, the rules still have the sound changed
        assert!(still_waiting(true, false), "the window stays open until the sound is back");
        assert!(still_waiting(true, true) && still_waiting(false, true));
        assert!(!still_waiting(false, false), "both done: it closes");
        assert_eq!(close_plan(false, false, true, true, false, false), Close::AskToQuit, "asked again while the sound is not back");
    }

    #[test]
    fn a_grey_put_back_shows_its_cause_and_a_live_one_shows_nothing() {
        assert_eq!(restore_disabled_reason(None, false), None);
        assert_eq!(restore_disabled_reason(Some(Refusal::Rules), false), Some(Refusal::Rules.message()));
        assert_eq!(restore_disabled_reason(Some(Refusal::Measuring), true), Some(Refusal::Measuring.message()), "a cause beats the running restore");
        assert_eq!(restore_disabled_reason(None, true), Some(msg!("window-restore-working")), "grey because a restore runs");
        for why in [Refusal::Measuring, Refusal::Closing, Refusal::Rules] {
            assert!(restore_disabled_reason(Some(why), false).is_some_and(|m| !m.is_empty()));
        }
    }

    #[test]
    fn a_refused_yes_names_its_own_cause() {
        assert_eq!(restore_refusal(false, false, false), None);
        assert_eq!(restore_refusal(true, true, true), Some(Refusal::Measuring));
        assert_eq!(restore_refusal(false, true, true), Some(Refusal::Closing));
        assert_eq!(restore_refusal(false, false, true), Some(Refusal::Rules));
        let (m, c, r) = (Refusal::Measuring.message(), Refusal::Closing.message(), Refusal::Rules.message());
        assert!(m.contains("measurement") && c.contains("closing") && r.contains("try again") && r.contains("not switching"), "{m} / {c} / {r}");
        assert!(m != c && c != r && m != r);
    }

    #[test]
    fn a_restore_that_ends_any_way_makes_the_rooms_page_read_the_scenes_again() {
        // the page reads the scenes again when this count has moved: a restore that stopped, failed or panicked after it wrote the scenes
        // has changed the list too (and put it back), so every way out counts, not only the one that worked
        let busy = Busy::default();
        let over = || busy.restores_over.load(Ordering::SeqCst);
        busy.begin_restore();
        assert_eq!(run_put_back(&busy, false, None, || Ok("done".to_string())).unwrap(), "done");
        assert_eq!(over(), 1, "finished");
        busy.begin_restore();
        assert!(run_put_back(&busy, false, None, || Err(msg!("backup-stopped").into())).is_err());
        assert_eq!(over(), 2, "stopped or failed");
        busy.begin_restore();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_put_back(&busy, false, None, || panic!("the worker died"))));
        assert!(caught.is_err());
        assert_eq!(over(), 3, "panicked");
        // a measurement that owns the rooms refuses the restore: nothing was written, but the page may read again, which is harmless
        assert!(!busy.restoring());
    }

    #[test]
    fn a_running_restore_never_blocks_itself_but_a_measurement_does() {
        let busy = Busy::default();
        let stop = busy.begin_restore();
        assert!(busy.restoring() && !stop.blocked());
        // every frame the window says whether a measurement runs: a restore is not one
        for _ in 0..3 {
            busy.frame(false);
            assert!(busy.restoring() && !busy.measuring() && !stop.blocked(), "the restore must not stop itself");
        }
        busy.frame(true);
        assert!(stop.blocked(), "a measurement that started does block it");
        busy.frame(false);
        busy.restore_ended();
        assert!(!busy.restoring());
    }

    #[test]
    fn the_restoring_flag_is_cleared_when_the_worker_panics() {
        let busy = Busy::default();
        busy.begin_restore();
        let b = busy.clone();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _done = b.restore_done();
            panic!("the worker died");
        }));
        assert!(caught.is_err() && !busy.restoring());
    }

    #[test]
    fn a_restore_that_runs_is_told_to_leave_and_stops_when_the_person_leaves_the_app() {
        let busy = Busy::default();
        let stop = busy.begin_restore();
        assert!(busy.registered.lock().unwrap().is_some(), "leaving the app finds it");
        assert!(!stop.left() && !stop.blocked());
        // what the phone's stop callback does to every registered flag
        busy.left.store(true, Ordering::SeqCst);
        assert!(stop.left(), "the restore stops and puts back");
        assert!(!stop.blocked(), "it is not a measurement");
        // the worker is done: it is no longer waited for, also after a panic
        let b = busy.clone();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _done = b.restore_done();
            panic!("the worker died");
        }));
        assert!(busy.registered.lock().unwrap().is_none() && !busy.restoring());
        // the next restore starts clean
        let next = busy.begin_restore();
        assert!(!next.left());
        busy.restore_ended();
        assert!(busy.registered.lock().unwrap().is_none());
    }

    #[test]
    fn closing_while_a_restore_is_written_stops_it_and_waits_for_the_put_back() {
        // (measuring, stopping, sound_pending, closing, quit_anyway, restoring)
        assert_eq!(close_plan(false, false, false, false, false, true), Close::StopRestoring, "stop it: it puts back what it wrote, then the window closes");
        assert_eq!(close_plan(false, false, true, false, false, true), Close::StopRestoring);
        assert_eq!(close_plan(false, false, false, true, false, true), Close::AskToQuit, "asked twice: the put-back takes long");
        assert_eq!(close_plan(false, false, false, true, true, true), Close::Now, "the person chose to close anyway");
        assert_eq!(close_plan(true, false, false, false, false, true), Close::StopMeasuring, "a measurement comes first");
        assert_eq!(close_plan(false, false, false, true, false, false), Close::Now, "the restore ended in the meantime");
    }

    #[test]
    fn asking_twice_while_the_speaker_is_not_back_asks_whether_to_close_anyway() {
        assert_eq!(close_plan(true, true, false, false, false, false), Close::AskToQuit, "stopping a measurement takes long");
        assert_eq!(close_plan(false, false, true, true, false, false), Close::AskToQuit, "waiting for the sound takes long");
        assert_eq!(close_plan(false, false, false, true, false, false), Close::Now, "it came back in the meantime");
        for (m, st, p, c) in [(true, true, true, true), (false, false, true, true), (true, false, false, false)] {
            assert_eq!(close_plan(m, st, p, c, true, false), Close::Now, "the person chose to close anyway");
        }
        assert!(check_by_hand(Waiting::Measuring).contains("the sound settings") && check_by_hand(Waiting::Sound).contains("bass") && check_by_hand(Waiting::Restoring).contains("backup"));
    }

    /// Leaving a room while a measurement or a blind test runs stops it and lets it put the speaker back; the window does not wait.
    #[cfg(feature = "measure")]
    #[test]
    fn leaving_a_room_stops_a_running_measurement_and_waits_for_the_put_back_only_at_the_end() {
        let _turn = endings_turn();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.runs_mut().0.pretend_run(rx, cancel.clone());
        let t = Instant::now();
        drop(session);
        assert!(t.elapsed() < Duration::from_secs(1), "dropping the room does not wait for the put-back");
        assert!(cancel.load(Ordering::SeqCst), "the measurement was told to stop");
        assert!(last_loop_pending(), "and the window still knows the speaker is not back");
        let t = Instant::now();
        wait_last_loop(Duration::from_millis(100));
        assert!(t.elapsed() >= Duration::from_millis(100), "the way out waits for it");
        tx.send(crate::ui::gui::room::Progress::Done(Ok(()), false)).unwrap();
        assert!(all_back_within(Duration::from_secs(5)), "the speaker is back");
    }

    /// A room the window shows as muted after a tap on the mute button.
    fn muted_by_a_tap() -> Session {
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.state = Some(State::default());
        session.read_mute = false;
        session.mark_muted();
        session.hold_mute(true);
        session
    }

    #[test]
    fn dragging_the_slider_after_a_tap_on_mute_unmutes_the_window_too() {
        let mut session = muted_by_a_tap();
        assert!(session.muted_now() && session.unmutes_with(&Aim::Own));
        session.mark_unmuted();
        assert!(!session.muted_now(), "the window no longer says muted");
        assert!(!session.unmutes_with(&Aim::Own), "and the next steps of the drag do not ask to unmute again");
        // the answer to the tap that was on its way changes nothing
        session.mute_answered(true);
        assert!(!session.muted_now());
    }

    #[test]
    fn a_tap_on_mute_that_fails_goes_back_to_what_the_speaker_said_last() {
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.state = Some(State::default());
        session.read_mute = false;
        // two quick taps, mute then unmute: both fail, and the speaker was never muted
        session.mark_muted();
        session.hold_mute(true);
        session.mark_unmuted();
        session.hold_mute(false);
        session.mute_answered(false);
        session.mute_answered(false);
        assert!(!session.muted_now(), "the last tap asked for unmuted, but it never happened: the speaker said not muted");
        // and the other way round
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.state = Some(State { mute: true, ..State::default() });
        session.read_mute = true;
        session.mark_unmuted();
        session.hold_mute(false);
        session.mark_muted();
        session.hold_mute(true);
        session.mute_answered(false);
        session.mute_answered(false);
        assert!(session.muted_now(), "the speaker said muted and nothing changed it");
    }

    /// A read as the reader thread hands it over: what the speaker said, which may have been asked before the tap.
    fn read_arrives(session: &mut Session, muted: bool) {
        session.read_mute = muted;
        session.state = Some(State { mute: muted, ..State::default() });
        session.mute_read();
    }

    #[test]
    fn a_read_that_began_before_the_answer_does_not_flip_the_mute_button_back() {
        let mut session = muted_by_a_tap();
        session.mute_answered(true);
        // two reads that began before the answer say "not muted", the old state
        read_arrives(&mut session, false);
        assert!(session.muted_now(), "the first stale read must not flip the button back");
        read_arrives(&mut session, false);
        assert!(session.muted_now(), "nor the second");
        // a read that began after the answer says the same as the tap, and the hold ends
        read_arrives(&mut session, true);
        assert!(session.mute_hold.is_none() && session.muted_now());
    }

    #[test]
    fn one_tap_on_mute_that_fails_shows_not_muted_at_once() {
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.state = Some(State::default());
        session.read_mute = false;
        session.mark_muted();
        session.hold_mute(true);
        session.mute_answered(false);
        assert!(session.mute_hold.is_none());
        assert!(!session.state.as_ref().unwrap().mute, "the window says unmuted without waiting for a read");
        assert!(!session.muted_now());
    }

    /// A second question does not replace the first one without a word.
    #[test]
    fn a_second_question_leaves_the_first_open_and_says_so() {
        let mut open = Some(1);
        assert!(keep_first(&mut open, 2), "dropped");
        assert_eq!(open, Some(1));
        let mut none = None;
        assert!(!keep_first(&mut none, 3));
        assert_eq!(none, Some(3));
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.offer_session(SessionAsk { question: "First?".into(), then: Then::Announce });
        assert!(session.status_for_test().is_none(), "the first one is asked without a word");
        session.offer_session(SessionAsk { question: "Second?".into(), then: Then::Announce });
        assert_eq!(session.session_asking.as_ref().map(|a| a.question.as_str()), Some("First?"), "the first one stays");
        let (line, problem) = session.status_for_test().expect("a line says it");
        assert!(problem && line.contains("question") && line.contains("Answer"), "{line}");
    }

    #[test]
    fn the_lost_line_says_what_leaving_does_to_a_running_measurement() {
        assert_eq!(lost_line("Lost.", false), "Lost.");
        let line = lost_line("Lost.", true);
        assert!(line.starts_with("Lost. ") && line.contains("stops") && line.contains("tries to put the sound back") && line.contains("choose this room again"), "{line}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn leaving_a_room_stops_a_running_blind_test_too() {
        let _turn = endings_turn();
        let (say_tx, rx) = channel();
        let (tx, replies) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        session.runs_mut().1.pretend_run(rx, tx, cancel.clone());
        drop(session);
        assert!(cancel.load(Ordering::SeqCst), "the test was told to stop");
        assert!(matches!(replies.try_recv(), Ok(crate::ui::gui::blind::Reply::Stop)), "and told so in its own words");
        assert!(last_loop_pending());
        say_tx.send(crate::ui::gui::blind::Say::Done(Err("stopped".into()))).unwrap();
        assert!(all_back_within(Duration::from_secs(5)));
    }

    /// A command with the number of its change, as it goes to the worker.
    type Sent = (u64, Cmd);

    /// A session whose commands go to the test instead of to its worker. The last part keeps the real worker waiting: one that ends says
    /// that no move is left.
    fn session_without_a_worker() -> (Session, Receiver<Sent>, Sender<Sent>) {
        let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        let (tx, rx) = channel();
        let idle = std::mem::replace(&mut session.cmd_tx, tx);
        (session, rx, idle)
    }

    /// Is the move of `busy` one that leaving the phone's app would stop and wait for?
    fn told_to_leave(busy: &Busy) -> bool {
        busy.move_registered.lock().unwrap().is_some()
    }

    #[test]
    fn sending_a_move_counts_as_moving_and_one_that_cannot_be_sent_does_not() {
        let _turn = endings_turn();
        let (mut session, rx, _idle) = session_without_a_worker();
        assert!(session.dispatch(Cmd::Undo).is_none() && !session.busy.moving(), "only a move counts as one");
        for cmd in [Cmd::Move("RINCON_K".into(), false), Cmd::MoveHere("RINCON_K".into(), false)] {
            assert!(session.dispatch(cmd).is_none());
            assert!(session.busy.moving() && told_to_leave(&session.busy), "from the press on, before a worker has it");
            drop(session.busy.move_done());
        }
        drop(rx);
        assert!(session.dispatch(Cmd::Move("RINCON_K".into(), false)).is_some(), "nobody takes it");
        assert!(!session.busy.moving() && !told_to_leave(&session.busy), "so nothing waits for it");
    }

    #[test]
    fn the_program_on_its_way_out_stops_a_move_and_waits_for_it() {
        let _turn = endings_turn();
        let (mut session, _rx, _idle) = session_without_a_worker();
        assert!(session.dispatch(Cmd::Move("RINCON_K".into(), false)).is_none());
        let (done, stop) = (session.busy.move_done(), session.busy.move_stop.clone());
        let worker = thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while !stop.load(Ordering::SeqCst) && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(100));
            drop(done);
            stop.load(Ordering::SeqCst)
        });
        session.shut_down();
        assert!(!session.busy.moving(), "it waited for the move to be over");
        assert!(worker.join().unwrap(), "and the move was told to stop");
    }

    /// A grouping is not a move of the music, and closing the window still waits for it.
    #[test]
    fn closing_the_window_while_a_grouping_runs_waits_for_it() {
        let _turn = endings_turn();
        let (mut session, _rx, _idle) = session_without_a_worker();
        let ctx = egui::Context::default();
        assert!(!session.close_requested(&ctx), "nothing runs: the window just closes");
        assert!(session.dispatch(Cmd::Group("RINCON_K".into())).is_none());
        assert!(session.close_requested(&ctx), "a grouping runs: the window stays open");
        assert!(session.close_requested(&ctx), "asked again while it is not over: still waiting");
        assert_eq!(session.waits_for(), Waiting::Rooms);
        drop(session.busy.move_done());
        assert!(!session.close_requested(&ctx), "the grouping is over: the window can close");
    }

    #[test]
    fn a_worker_that_ends_leaves_no_move_to_wait_for() {
        let _turn = endings_turn();
        let (session, _rx, idle) = session_without_a_worker();
        session.busy.begin_move();
        drop(idle);
        let until = Instant::now() + Duration::from_secs(10);
        while session.busy.moving() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!session.busy.moving() && !told_to_leave(&session.busy));
    }

    #[test]
    fn closing_during_a_scene_says_to_check_the_rooms() {
        let _turn = endings_turn();
        let session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        assert_eq!(session.waits_for(), Waiting::Sound);
        let running = session.scenes.pretend_work();
        assert!(session.sound_pending());
        assert_eq!(session.waits_for(), Waiting::Rooms);
        drop(running);
        assert_eq!(session.waits_for(), Waiting::Sound);
    }

    #[test]
    fn a_scene_of_a_room_we_left_is_waited_for_until_it_is_over() {
        let _turn = endings_turn();
        let session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
        let running = session.scenes.pretend_work();
        drop(session);
        assert!(last_loop_pending(), "the window still knows that a scene is changing rooms");
        assert_eq!(left_waiting(), Waiting::Rooms, "and the question about closing anyway says to check the rooms, not the sound");
        drop(running);
        assert!(all_back_within(Duration::from_secs(10)), "over: nothing to wait for");
        assert_eq!(left_waiting(), Waiting::Sound);
    }

    /// Takes a command of a room we left out of the process-wide list again, also when the test that put it there panics halfway.
    struct LeftCommand(Busy);

    impl Drop for LeftCommand {
        fn drop(&mut self) {
            drop(self.0.worker_done());
            LEFT_MOVES.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| b.moving());
        }
    }

    /// Choosing another room lets the move run on, and closing the window after that still waits for it. So does a grouping, a line-in, and a
    /// pause or play everywhere: they have no stop of their own, and are short.
    #[test]
    fn a_command_on_rooms_of_a_room_we_left_runs_on_and_the_window_still_waits_for_it() {
        let _turn = endings_turn();
        for cmd in [Cmd::Move("RINCON_K".into(), false), Cmd::Group("RINCON_K".into()), Cmd::Ungroup, Cmd::LineIn(None, false), Cmd::PauseAll, Cmd::ResumeAll] {
            let (mut session, _rx, _idle) = session_without_a_worker();
            assert!(session.dispatch(cmd).is_none());
            let busy = LeftCommand(session.busy.clone());
            let busy = &busy.0;
            drop(session);
            assert!(!busy.move_stop.load(Ordering::SeqCst), "the person asked for it: another room on the screen does not undo it");
            assert!(told_to_leave(busy) && last_loop_pending(), "the window and the phone's way out still know of it");
            assert_eq!(left_waiting(), Waiting::Rooms, "and the question about closing anyway names the rooms");
            let t = Instant::now();
            wait_last_loop(Duration::from_millis(100));
            assert!(t.elapsed() >= Duration::from_millis(100), "the last way out waits for it");
            assert!(busy.moving(), "and gives up at the limit");
            drop(busy.move_done());
            assert!(all_back_within(Duration::from_secs(5)), "over: nothing to wait for");
            assert_eq!(left_waiting(), Waiting::Sound);
        }
    }

    #[test]
    fn a_move_of_a_room_we_left_is_told_to_stop_by_the_last_way_out() {
        let _turn = endings_turn();
        let (mut session, _rx, _idle) = session_without_a_worker();
        assert!(session.dispatch(Cmd::Move("RINCON_K".into(), false)).is_none());
        let busy = LeftCommand(session.busy.clone());
        drop(session);
        wait_last_loop(Duration::from_millis(50));
        assert!(busy.0.move_stop.load(Ordering::SeqCst), "the last way out stops a move");
    }

    #[test]
    fn a_second_command_sent_while_the_first_runs_neither_lowers_the_stop_nor_ends_with_the_first() {
        let busy = Busy::default();
        busy.begin_move();
        busy.begin_move();
        busy.stop_move();
        let (first, second) = (busy.move_done(), busy.move_done());
        // the person closes while two are waiting: a third press must not take the stop back
        busy.begin_move();
        assert!(busy.move_stop.load(Ordering::SeqCst), "the stop that was asked for stays");
        drop(first);
        assert!(busy.moving(), "the end of the first is not the end of the second");
        assert!(busy.move_registered.lock().unwrap().is_some(), "the phone's way out still knows of it");
        drop(second);
        assert!(busy.moving(), "nor of the third");
        drop(busy.move_done());
        assert!(!busy.moving() && busy.move_registered.lock().unwrap().is_none(), "when all are over, nothing waits");
        // one more end than there were presses (a worker that ends) does not wrap around
        drop(busy.move_done());
        assert!(!busy.moving());
        // a worker that ends takes what is left of its queue with it
        busy.begin_move();
        busy.begin_move();
        drop(busy.worker_done());
        assert!(!busy.moving() && busy.move_registered.lock().unwrap().is_none());
    }

    #[test]
    fn a_command_on_other_rooms_counts_when_it_is_sent_and_other_commands_do_not() {
        let _turn = endings_turn();
        let (mut session, rx, _idle) = session_without_a_worker();
        for cmd in [Cmd::Undo, Cmd::Mute, Cmd::Ceiling(None)] {
            assert!(session.dispatch(cmd).is_none() && !session.busy.moving(), "not on other rooms");
        }
        for cmd in [Cmd::Group("RINCON_K".into()), Cmd::Ungroup, Cmd::LineIn(Some("RINCON_K".into()), false), Cmd::PauseAll, Cmd::ResumeAll, Cmd::MoveHere("RINCON_K".into(), true)] {
            assert!(session.dispatch(cmd).is_none());
            assert!(session.busy.moving() && told_to_leave(&session.busy), "from the press on, before a worker has it");
            drop(session.busy.move_done());
        }
        drop(rx);
        assert!(session.dispatch(Cmd::Ungroup).is_some(), "nobody takes it");
        assert!(!session.busy.moving() && !told_to_leave(&session.busy), "so nothing waits for it");
    }

    /// The real worker takes the command off the count when it is done with it, whatever the command: a grouping that answers (here with a
    /// failure, as the rooms cannot be read) does not leave the window waiting for ever.
    #[test]
    fn the_worker_is_done_with_every_command_on_other_rooms() {
        let _turn = endings_turn();
        for cmd in [Cmd::Group("RINCON_K".into()), Cmd::Ungroup, Cmd::PauseAll, Cmd::ResumeAll, Cmd::LineIn(Some("RINCON_K".into()), false)] {
            let mut session = Session::start_offline(&egui::Context::default(), crate::adapters::demo::player());
            assert!(session.dispatch(cmd).is_none());
            let until = Instant::now() + Duration::from_secs(20);
            while session.busy.moving() && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(!session.busy.moving(), "the worker answered, so nothing is left to wait for");
        }
    }

    #[test]
    fn a_failure_with_nobody_to_hear_it_waits_for_the_next_room_and_a_success_does_not() {
        let _turn = endings_turn();
        take_left_said();
        let (tx, rx) = channel();
        say_to_window(&tx, Err("Look at these rooms".into()), Some("Kitchen"));
        assert_eq!(rx.try_recv().unwrap(), Err("Look at these rooms".to_string()), "a room that is there is told, and only it");
        assert!(left_said().is_empty());
        drop(rx);
        say_to_window(&tx, Ok("Grouped".into()), Some("Kitchen"));
        say_to_window(&tx, Err("not ours".into()), None);
        assert!(left_said().is_empty(), "a success says nothing to nobody, and a failure of something else is not kept");
        say_to_window(&tx, Err("Look at these rooms".into()), Some("Kitchen"));
        assert_eq!(left_said(), ["Earlier in Kitchen: Look at these rooms"], "seen without being taken");
        assert_eq!(take_left_said().len(), 1);
        assert!(take_left_said().is_empty(), "said once");
    }

    /// A session with the real worker on a fake speaker that plays with the Kitchen. `at_leave` runs on the worker in the middle of leaving that
    /// group, and after it the speaker no longer says who it plays with, so the command ends as a failure.
    fn session_that_cannot_leave(at_leave: impl Fn() + Send + 'static) -> Session {
        let sp = Arc::new(crate::app::fakes::FakeSpeaker::new());
        sp.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        let speaker = Arc::downgrade(&sp);
        sp.after_step(move |step| {
            if step == "leave" {
                at_leave();
                speaker.upgrade().unwrap().fail_group_check(true);
            }
        });
        let player = crate::app::ports::Speaker::player(&*sp).clone();
        Session::start_with(&egui::Context::default(), player, sp, Arc::new(crate::adapters::demo::DemoEvents))
    }

    fn over_within(busy: &Busy, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while busy.moving() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        !busy.moving()
    }

    /// The whole way: a command runs, the person chooses another room, the command fails, and the next room can say so.
    #[test]
    fn a_command_that_fails_after_its_room_was_left_is_kept_by_the_real_worker() {
        let _turn = endings_turn();
        take_left_said();
        let (go, gate) = channel::<()>();
        let (started_tx, started) = channel::<()>();
        let mut session = session_that_cannot_leave(move || {
            let _ = started_tx.send(());
            let _ = gate.recv_timeout(Duration::from_secs(20));
        });
        let room = session.sp.player().room.clone();
        let busy = LeftCommand(session.busy.clone());
        assert!(session.dispatch(Cmd::Ungroup).is_none());
        started.recv_timeout(Duration::from_secs(20)).expect("the worker is in the middle of it");
        drop(session);
        assert!(busy.0.moving() && left_said().is_empty(), "still running, nothing to say yet");
        go.send(()).unwrap();
        assert!(over_within(&busy.0, Duration::from_secs(20)));
        let said = take_left_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with(&format!("Earlier in {room}: ")) && said[0].len() > 60, "{said:?}");
    }

    #[test]
    fn a_command_is_refused_before_the_worker_says_that_nothing_is_left() {
        struct Probe(std::sync::mpsc::Sender<u8>, Arc<AtomicBool>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.1.store(self.0.send(1).is_err(), Ordering::SeqCst);
            }
        }
        let (tx, rx) = channel();
        let refused = Arc::new(AtomicBool::new(false));
        let inbox = Inbox { rx, _after: Probe(tx.clone(), refused.clone()) };
        assert!(tx.send(1).is_ok(), "taken while the worker lives");
        drop(inbox);
        assert!(refused.load(Ordering::SeqCst), "a command could still be handed in after the count was cleared");
    }

    /// A worker that panics takes the commands behind it with it: the window does not wait for what will never run.
    #[test]
    fn a_worker_that_panics_with_commands_behind_it_leaves_nothing_to_wait_for() {
        let _turn = endings_turn();
        let (go, gate) = channel::<()>();
        let mut session = session_that_cannot_leave(move || {
            let _ = gate.recv_timeout(Duration::from_secs(20));
            panic!("a made-up fault in the middle of a command");
        });
        for _ in 0..3 {
            assert!(session.dispatch(Cmd::Ungroup).is_none());
        }
        assert!(session.busy.moving());
        go.send(()).unwrap();
        assert!(over_within(&session.busy, Duration::from_secs(10)), "nothing is left to wait for");
        assert!(!told_to_leave(&session.busy));
        // it really ended: the next command finds nobody, and is not counted either
        assert!(session.dispatch(Cmd::Ungroup).is_some() && !session.busy.moving());
    }

    #[test]
    fn what_to_check_by_hand_names_the_rooms_for_a_command_on_rooms() {
        assert_eq!(waiting_for(false, false, true), Waiting::Rooms);
        assert_eq!(waiting_for(false, false, false), Waiting::Sound);
        assert_eq!(waiting_for(true, false, true), Waiting::Measuring, "a measurement says more");
        assert_eq!(waiting_for(false, true, true), Waiting::Restoring, "so does a backup");
        let said = check_by_hand(Waiting::Rooms);
        assert!(said.contains("rooms play together") && said.contains("volume"), "{said}");
        assert_eq!(check_by_hand(Waiting::Rooms), msg!("window-check-rooms"));
    }

    #[test]
    fn the_last_loop_of_a_room_we_left_is_waited_for_until_it_is_back() {
        let _turn = endings_turn();
        let (tx, rx) = channel::<()>();
        *LAST_LOOP.lock().unwrap() = Some(Ending::new(rx));
        assert!(last_loop_pending(), "still putting the sound back");
        tx.send(()).unwrap();
        drop(tx);
        assert!(all_back_within(Duration::from_secs(5)), "back");
        assert!(all_back_within(Duration::from_secs(5)), "and it stays back");
        let (_keep, rx) = channel::<()>();
        *LAST_LOOP.lock().unwrap() = Some(Ending::new(rx));
        assert!(last_loop_pending());
        let t = Instant::now();
        wait_last_loop(Duration::from_millis(100));
        assert!(t.elapsed() >= Duration::from_millis(100) && last_loop_pending(), "gives up at the limit");
        *LAST_LOOP.lock().unwrap() = None;
        assert!(all_back_within(Duration::from_secs(5)));
    }

    #[test]
    fn a_loop_that_ended_without_a_word_is_not_waited_for() {
        let (tx, rx) = channel::<()>();
        let e = Ending::new(rx);
        assert!(!e.is_done(), "still running");
        tx.send(()).unwrap();
        assert!(e.is_done(), "said it is done");
        assert!(e.is_done(), "and stays done once the message was taken, even with the sender still alive");
        let (tx, rx) = channel::<()>();
        drop(tx);
        assert!(Ending::new(rx).is_done(), "crashed: nothing will ever come");
    }

    #[test]
    fn a_hold_shows_only_while_its_run_does() {
        assert!(hold_alive(true, Some(false)), "running");
        assert!(!hold_alive(true, Some(true)), "the run ended by itself or was ended");
        assert!(!hold_alive(true, None), "a measurement took the run");
        assert!(!hold_alive(false, Some(false)), "nothing was held");
    }

    #[test]
    fn the_window_keeps_the_ceilings_by_itself_whenever_one_is_set_and_no_rules_loop_runs() {
        assert!(ceiling_loop_wanted(true, false, false), "a ceiling, rules off: the window keeps it");
        assert!(!ceiling_loop_wanted(false, false, false), "no ceiling, nothing to keep");
        assert!(!ceiling_loop_wanted(true, true, false), "the rules' loop keeps the ceilings too, and holds the room");
        assert!(!ceiling_loop_wanted(true, false, true), "an old loop is still ending: it has the room");
    }

    #[test]
    fn a_pile_of_key_presses_is_held_to_three_a_turn() {
        assert_eq!(presses_per_turn(50), 3);
        assert_eq!(presses_per_turn(-50), -3);
        assert_eq!(presses_per_turn(2), 2);
        assert_eq!(presses_per_turn(-1), -1);
        assert_eq!(presses_per_turn(0), 0);
    }

    #[test]
    fn changes_wait_for_the_control_to_go_quiet() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        // a click or an arrow key: sent almost at once
        assert!(!due(t, at(50), false));
        assert!(due(t, at(120), false));
        // mid-drag: only once the hand holds still
        assert!(!due(t, at(200), true));
        assert!(due(t, at(400), true));
        // a clock that runs backwards (it happens) never panics or fires early
        assert!(!due(at(500), t, false));
    }

    #[test]
    fn one_drag_is_one_undo_step() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut last = None;
        let steps: Vec<bool> = [0, 450, 900]
            .into_iter()
            .map(|ms| {
                let s = starts_burst(last, at(ms));
                last = Some(at(ms));
                s
            })
            .collect();
        assert_eq!(steps, [true, false, false]);
        assert!(starts_burst(last, at(900 + 2500)), "coming back later is a new undo step");
    }

    #[test]
    fn eq_values_read_like_a_desk() {
        assert_eq!(signed(0), "0");
        assert_eq!(signed(4), "+4");
        assert_eq!(signed(-2), "-2");
    }

    #[test]
    fn the_windows_texts_come_out_in_the_chosen_language() {
        use crate::domain::Speech as Sp;
        in_language("xx", || {
            for text in [msg!("window-volume-down"), msg!("window-volume-up"), msg!("window-keys-limit"), msg!("window-keys-limit-tip"), msg!("window-keys-at-limit", limit = 40)] {
                assert!(text.starts_with("xx: "), "not from the language file: {text}");
            }
            assert_eq!(check_by_hand(Waiting::Measuring), "xx: Check the volume, the sound settings and what was playing in the Sonos app.");
            assert_eq!(check_by_hand(Waiting::Sound), "xx: Check the volume, bass, treble and the other sound settings in the Sonos app.");
            assert_eq!(check_by_hand(Waiting::Rooms), "xx: Check in the Sonos app which rooms play together and what each room plays. Check the volume too.");
            assert_eq!(closing(), "xx: Putting the sound back, then this window closes. It can take a few seconds.");
            assert_eq!(msg!("window-quit-question", check = check_by_hand(Waiting::Measuring)), "xx: Close anyway? xx: Check the volume, the sound settings and what was playing in the Sonos app.");
            for (s, word) in [(Setting::Sub, "sub"), (Setting::Bass, "bass"), (Setting::Treble, "treble"), (Setting::Surround, "surround"), (Setting::Height, "height")] {
                assert_eq!(setting_label(s), format!("xx: {word}"));
            }
            for (s, word) in [(Setting::MusicSurround, "music surround level"), (Setting::AudioDelay, "TV delay"), (Setting::Crossover, "crossover Hz")] {
                assert_eq!(setting_label(s), format!("xx: {word}"));
            }
            assert_eq!((setting_label(Setting::LeftRearDistance), setting_label(Setting::RightRearDistance)), ("xx: left rear distance".to_string(), "xx: right rear distance".to_string()));
            assert_eq!(Distance::ALL.map(distance_label), ["xx: more than 3 m", "xx: 0.6 to 3 m", "xx: less than 0.6 m"]);
            assert_eq!(msg!("window-setting-rear-tip"), "xx: How far the speaker is from where you sit.");
            assert_eq!(setting_tip(Setting::Crossover).unwrap(), "xx: Sounds below this pitch go to the sub.");
            assert!(setting_tip(Setting::AudioDelay).unwrap().starts_with("xx: Holds the sound back"));
            assert_eq!(setting_tip(Setting::Sub), None);
            assert_eq!(msg!("window-mode-music"), "xx: music at the back");
            assert_eq!(music_mode_label(MusicMode::Ambient), "xx: ambient");
            assert_eq!(music_mode_label(MusicMode::Full), "xx: full");
            let speech: Vec<String> = Sp::ALL.iter().map(|s| speech_label(*s)).collect();
            assert_eq!(speech, ["xx: off", "xx: low", "xx: med", "xx: high", "xx: max"]);
            let triggers: Vec<String> = [Trigger::Tv, Trigger::Music, Trigger::LineIn, Trigger::Any].iter().map(|t| trigger_label(*t)).collect();
            assert_eq!(triggers, ["xx: tv", "xx: music", "xx: line-in", "xx: any"]);
            assert_eq!(msg!("window-auto-rule", number = 2_i64, rule = "when tv, use movie"), "xx: 2. when tv, use movie");
            assert_eq!(msg!("window-plays-together", rooms = "Kitchen, Den"), "xx: plays together with Kitchen, Den");
            let mut st = State::default();
            st.caps.tv = false;
            for (transport, word) in [("PLAYING", "playing"), ("PAUSED_PLAYBACK", "paused"), ("TRANSITIONING", "loading"), ("STOPPED", "stopped")] {
                st.transport = transport.to_string();
                assert_eq!(hud_words(&st).0, format!("xx: {word}"));
            }
        });
        // English is unchanged
        assert_eq!(setting_label(Setting::Bass), "bass");
        assert_eq!(speech_label(Speech::Medium), "med");
        assert_eq!(speech_label(Speech::OffAt(4)), speech_label(Speech::Off), "the window never shows the level kept while off");
        assert_eq!(trigger_label(Trigger::LineIn), "line-in");
        assert_eq!(msg!("window-auto-rule", number = 1_i64, rule = "x"), "1. x");
    }

    #[test]
    fn the_big_word_follows_what_the_speaker_does_not_what_it_says() {
        let mut st = State::default();
        st.caps.tv = false;
        st.transport = "PLAYING".into();
        assert_eq!(hud_words(&st), ("playing".to_string(), ACCENT, String::new()));
        st.transport = "PAUSED_PLAYBACK".into();
        assert_eq!(hud_words(&st), ("paused".to_string(), MUTED, String::new()));
        // anything else is "stopped", also a made-up state
        st.transport = "playing".into();
        assert_eq!(hud_words(&st).0, "stopped");
    }

    #[test]
    fn the_tv_word_needs_the_tv_input_to_be_the_source_not_just_to_exist() {
        let mut st = State { transport: "PLAYING".into(), now: "Band - Song".into(), ..Default::default() };
        st.caps.tv = true;
        assert_eq!(hud_words(&st).0, "playing", "a soundbar playing music is not idle TV");
        st.now_is_tv = true;
        let mut none = State { now_is_tv: true, ..Default::default() };
        none.caps.tv = false;
        assert!(!on_tv_input(&none), "no TV input, no TV word");
        assert_eq!(hud_words(&st).0, "idle");
    }

    #[test]
    fn the_card_status_is_trueplay_and_mute_and_nothing_else() {
        let mut st = State { trueplay: Trueplay::On, ..Default::default() };
        assert_eq!(status_words(&st), vec![Chip { text: "trueplay on".into(), colour: ACCENT, tip: None, unmute: false, grouped: false }]);
        st.trueplay = Trueplay::NotTuned;
        st.mute = true;
        // Trueplay first, then muted, and only the muted label has a tip
        let words = status_words(&st);
        assert_eq!(words.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["room not tuned", "muted"]);
        assert_eq!((words[0].tip.clone(), words[1].tip.clone()), (None, Some(msg!("window-muted-tip"))));
        // in a group the tip says that every room comes back
        st.grouped_with = vec!["Den".into()];
        let words = status_words(&st);
        assert_eq!((words[1].tip.clone(), words[1].grouped), (Some(msg!("window-muted-tip-group")), true));
        st.grouped_with.clear();
        crate::i18n::tests::in_language("xx", || {
            assert!(status_words(&st).iter().all(|c| c.text.starts_with("xx: ")));
        });
    }

    #[test]
    fn a_battery_chip_comes_last_and_only_for_a_speaker_with_a_battery() {
        use crate::domain::battery::{Battery, Power, Reading};
        let mut st = State { trueplay: Trueplay::On, mute: true, ..Default::default() };
        assert_eq!(status_words(&st).len(), 2, "no battery, no chip");
        st.battery = Reading::Level(Battery { percent: 64, power: Power::Charging });
        let words = status_words(&st);
        assert_eq!(words.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["trueplay on", "muted", "battery: 64 percent, charging"]);
        assert_eq!(words[2].tip, None);
        st.battery = Reading::Level(Battery { percent: 9, power: Power::OnBattery });
        let low = status_words(&st);
        assert_eq!((low[2].text.as_str(), low[2].colour, low[2].tip.clone()), ("battery low: 9 percent, not charging", WARN, Some(msg!("window-battery-low-tip"))));
        assert!(battery_is_low(&st));
        st.battery = Reading::Level(Battery { percent: 9, power: Power::Charging });
        assert_eq!(status_words(&st)[2].tip, None, "low but charging is fine");
        assert!(!battery_is_low(&st));
        st.battery = Reading::Level(Battery { percent: 80, power: Power::OnBattery });
        assert!(!battery_is_low(&st), "on the battery but full is fine");
        st.battery = Reading::Level(Battery { percent: 9, power: Power::Charging });
        assert_eq!(battery_chip(&st), Some("battery: 9 percent, charging".to_string()));
        assert_eq!(battery_chip(&State::default()), None);
        st.battery = Reading::Unreadable;
        let asleep = status_words(&st);
        assert_eq!((asleep[2].text.as_str(), asleep[2].colour, asleep[2].tip.clone()), ("battery: not known right now", MUTED, None));
        crate::i18n::tests::in_language("xx", || assert!(status_words(&st).iter().all(|c| c.text.starts_with("xx: "))));
    }

    #[test]
    fn the_card_shows_the_tv_format_only_while_the_tv_is_the_source() {
        let mut st = State { transport: "PLAYING".into(), now: "Band - Song".into(), trueplay: Trueplay::On, ..Default::default() };
        st.caps.tv = true;
        // music on a soundbar: a track card, no TV format, the same status
        let music = build_card(&st, false);
        assert!(music.tv.is_none());
        assert_eq!(music.status, status_words(&st));
        // the TV as the source: the format and the same status in the same order
        st.now_is_tv = true;
        let tv = build_card(&st, true);
        assert_eq!(tv.tv.as_ref().map(|t| t.word.as_str()), Some("idle"));
        assert_eq!(tv.status, music.status);
        // a speaker with no TV input never gets a TV card
        st.caps.tv = false;
        assert!(build_card(&st, true).tv.is_none());
    }

    #[test]
    fn the_box_draws_only_when_the_card_does_not() {
        assert!(!hud_wanted(true), "the card shows what plays");
        assert!(hud_wanted(false), "a speaker that plays nothing keeps its box");
    }

    #[test]
    fn a_command_that_stopped_at_a_session_it_cant_put_back_asks_instead_of_failing() {
        use crate::app::session::CantPutBack;
        let (tx, rx) = channel::<SessionAsk>();
        let found = CantPutBack { room: "Den".into(), session: crate::domain::Session::AirPlay, moving: false };
        // no error and no text: the dialog asks, and the answer sends the command again with the yes
        assert_eq!(ask_instead(&tx, Box::new(found), Then::Move("Kitchen".into())).unwrap(), "");
        let ask = rx.try_recv().unwrap();
        assert!(ask.question.contains("AirPlay") && ask.question.ends_with("Go on?"), "{}", ask.question);
        assert!(matches!(ask.then, Then::Move(to) if to == "Kitchen"));
        // any other failure is still a failure, and asks nothing
        let e = ask_instead(&tx, "the speaker said no".into(), Then::LineIn(None)).unwrap_err();
        assert_eq!(e.to_string(), "the speaker said no");
        assert!(rx.try_recv().is_err());
    }

}
