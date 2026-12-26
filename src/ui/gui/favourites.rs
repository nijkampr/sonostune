//! The Sonos favourites, and under them the Sonos playlists: a short list with a play button each. The speaker
//! keeps both lists, so no account is needed here.
//!
//! The speaker is read once on a worker thread (when the window opens, and
//! again on "reload"), so the window never waits on the network. A playlist
//! or album goes into the queue and replaces it, so when the queue holds songs
//! it asks first. What a favourite is comes from `domain::library`; this file only draws.

use crate::app::ports::Device;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui;

use super::panel::direct;
use super::theme::{prose, prose_sized, mono, mono_sized, PAPER};
use crate::app::favourites::{self, Place, Started};
use crate::app::inside::{self, Inside};
use crate::app::playlist_edit::{self, Doomed, NotDone};
use crate::app::queue::Replacing;
use crate::domain::library::{Entry, Kind};
use crate::domain::now::clean_text;
use crate::i18n::msg;

enum Job {
    Reload,
    /// The favourite, and whether the person already agreed to replace the queue.
    Play(Box<Entry>, bool),
    /// Put it in the queue, at the end or after the track that plays now. What plays carries on, so nobody is asked.
    Add(Box<Entry>, Place),
    /// Delete a Sonos playlist the person agreed to delete.
    Delete(Doomed),
}

enum Said {
    Note(Result<String, String>),
    /// What an add said, whichever way it went: the page can add again.
    Added(Result<String, String>),
    /// Playing this replaces the songs in the queue: ask first.
    Ask(Box<Entry>, Replacing),
    /// How a delete ended, and which playlist it was about.
    Deleted(Doomed, Outcome),
}

/// How a delete of a Sonos playlist ended. Told apart by the type of the error (never by its words), so the page says each in its own
/// words and not the command line's, which name terminal commands.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Deleted and read back: what the use case said.
    Done(String),
    /// The playlists changed since they were shown: nothing was sent.
    Changed,
    /// The speaker said no.
    SaidNo,
    /// The speaker said yes and the list still has the playlist.
    StillListed,
    /// The answer got lost and the list still has the playlist.
    LostStillListed,
    /// The list could not tell: the playlist may be gone.
    CantTell { answered: bool },
    /// The demo has no playlists and sends nothing to a speaker.
    Demo,
    /// Anything else (the list could not be read before, a speaker that can't delete): nothing was changed. Why.
    Failed(String),
}

impl Outcome {
    /// The delete of this playlist: in the demo nothing is sent, as with every other write.
    fn run(sp: &dyn crate::app::ports::Speaker, doomed: &Doomed, demo: bool) -> Outcome {
        if demo {
            return Outcome::Demo;
        }
        Outcome::of(playlist_edit::delete_typed(sp, doomed))
    }

    fn of(result: Result<String, playlist_edit::Failed>) -> Outcome {
        use playlist_edit::Failed;
        match result {
            Ok(said) => Outcome::Done(said),
            Err(Failed::Changed(_)) => Outcome::Changed,
            Err(Failed::SaidNo(_)) => Outcome::SaidNo,
            Err(Failed::NotDone(NotDone::StillListed { .. })) => Outcome::StillListed,
            Err(Failed::NotDone(NotDone::LostStillListed { .. })) => Outcome::LostStillListed,
            Err(Failed::NotDone(NotDone::CantTell { answered, .. })) => Outcome::CantTell { answered },
            Err(Failed::Other(e)) => Outcome::Failed(e.to_string()),
        }
    }

    /// The playlists are read again after it: what is shown has to be the truth. Not after a list that was read and still has the playlist.
    fn reread(&self) -> bool {
        matches!(self, Outcome::Done(_) | Outcome::Changed | Outcome::CantTell { .. })
    }

    /// What the page says about `title`.
    fn words(&self, title: &str) -> String {
        match self {
            Outcome::Done(said) => said.clone(),
            Outcome::Changed => msg!("window-playlist-delete-changed", title = title),
            Outcome::SaidNo => msg!("window-playlist-delete-no", title = title),
            Outcome::StillListed => msg!("window-playlist-delete-still-there", title = title, button = msg!("window-phone-favourites-reload")),
            Outcome::LostStillListed => msg!("window-playlist-delete-lost", title = title),
            Outcome::CantTell { answered: true } => msg!("window-playlist-delete-cant-tell", title = title),
            Outcome::CantTell { answered: false } => msg!("window-playlist-delete-cant-tell-no-answer", title = title),
            Outcome::Demo => msg!("window-playlist-delete-demo"),
            Outcome::Failed(why) => msg!("window-playlist-delete-failed", title = title, why = why.as_str()),
        }
    }
}

/// The question before a delete: which playlist, and where and when the tap was that opened it. The yes of a double tap lands where the first
/// tap was, a moment later: it is not an answer.
struct Confirm {
    doomed: Doomed,
    origin: Option<(f64, egui::Pos2)>,
}

/// A yes this soon after the question opened ...
const ECHO_SECS: f64 = 0.8;
/// ... and this close to the tap that opened it is the same tap twice.
const ECHO_POINTS: f32 = 48.0;

/// Is a press at `at` (time `now`) the second half of the tap that opened the question at `origin`?
fn echo(origin: Option<(f64, egui::Pos2)>, now: f64, at: Option<egui::Pos2>) -> bool {
    match (origin, at) {
        (Some((then, from)), Some(at)) => now - then < ECHO_SECS && from.distance(at) < ECHO_POINTS,
        _ => false,
    }
}

/// What a read of the speaker found: each list comes on its own, so one that is slow or can't be read doesn't hold back the other.
enum Found {
    Favourites(Result<Vec<Entry>, String>),
    Playlists(Result<Vec<Entry>, String>),
    /// The thread that reads the playlists crashed.
    Died,
}

/// Tells the page when the thread that holds it is cut short by a crash, since the worker keeps the other end of the channel open.
struct Ended(Sender<Found>);

impl Drop for Ended {
    fn drop(&mut self) {
        if thread::panicking() {
            let _ = self.0.send(Found::Died);
        }
    }
}

/// The playlists, read on a thread of their own so a slow answer holds back no tap. A request is a message; requests that pile up behind a
/// slow read are one, and a read that is asked for again while it runs is not shown (its answer is old), so a reload never ends with the older
/// answer. The thread ends when the requests stop coming or when the page is gone.
fn read_playlists_apart(requests: Receiver<()>, found: Sender<Found>, ctx: egui::Context, read: impl Fn() -> Result<Vec<Entry>, String>) {
    let _ended = Ended(found.clone());
    while requests.recv().is_ok() {
        let answer = loop {
            while requests.try_recv().is_ok() {}
            let answer = read();
            if requests.try_recv().is_err() {
                break answer;
            }
        };
        if found.send(Found::Playlists(answer)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Tell the page how a delete ended, and have the playlists read again when what is shown may be wrong. The ending goes first and always: the
/// delete may have gone through, also when the thread that reads the playlists is gone.
fn tell_deleted(said: &Sender<Said>, read: &Sender<()>, doomed: Doomed, outcome: Outcome) {
    let reread = outcome.reread();
    let _ = said.send(Said::Deleted(doomed, outcome));
    if reread {
        let _ = read.send(());
    }
}

/// What a draw of the rows picked: a play, an add, the Queue word of a row, or a look inside a playlist (or closing one).
#[derive(Default)]
struct Picked {
    play: Option<Entry>,
    add: Option<(Entry, Place)>,
    toggled: Option<(String, String)>,
    look: Option<Entry>,
    close_look: bool,
    /// "Show more songs" was pressed.
    more_songs: bool,
    /// Delete was pressed under a Sonos playlist, with the time and place of the press.
    delete: Option<(Entry, Option<(f64, egui::Pos2)>)>,
}

/// The answer of one look inside a playlist, with which look it is the answer to.
struct Looked {
    serial: u64,
    answer: Result<Inside, String>,
}

/// Tells the page when the thread that reads a playlist is cut short by a crash.
struct LookEnded(Sender<Looked>, u64);

impl Drop for LookEnded {
    fn drop(&mut self) {
        if thread::panicking() {
            let _ = self.0.send(Looked { serial: self.1, answer: Err(super::worker_gone()) });
        }
    }
}

/// How far a look inside a playlist has come.
enum Seen {
    Reading,
    Songs(Inside),
    Failed(String),
}

/// The playlist whose songs are open under its row. Only one at a time. The read has its own thread; `serial` says which look an answer
/// belongs to, so an answer that comes late (after another playlist, another room or another page) is never shown.
struct Looking {
    /// The row it belongs to: the favourite's id and address, as `open` has them.
    key: (String, String),
    title: String,
    serial: u64,
    /// Set when the read is no longer wanted: it stops before its next page.
    stop: Arc<AtomicBool>,
    seen: Seen,
    /// How many of the songs read are on the page: `inside::SHOW` at first, then more each time Show more songs is pressed.
    shown: usize,
}

type LeadOf = Arc<dyn Fn(&Arc<dyn Device>) -> crate::R<(Arc<dyn Device>, crate::app::leader::Lead)> + Send + Sync>;

pub struct Favourites {
    list: Option<Vec<Entry>>,
    /// Why the last read failed, until a read works.
    problem: Option<String>,
    /// The Sonos playlists (`sonostune playlists`), read with the favourites; shown under their own heading when there are any.
    playlists: Option<Vec<Entry>>,
    /// Why the last read of the playlists failed, until a read works.
    playlists_problem: Option<String>,
    list_rx: Receiver<Found>,
    job_tx: Sender<Job>,
    said_rx: Receiver<Said>,
    /// The favourite waiting for a yes, and what it would replace.
    ask: Option<(Box<Entry>, Replacing)>,
    /// The question about it on the phone.
    asking: super::profile_remove::Remove,
    /// The worker crashed and this was said.
    ended: bool,
    /// The favourite whose Queue actions are open (its id and address), one at a time. Kept by id, so it stays on the same favourite when the list is read again.
    open: Option<(String, String)>,
    /// A row that was just closed (its songs, or its Queue actions): it is scrolled into view once, so the person is not left far below it.
    bring: Option<(String, String)>,
    /// The name of what is being added now. While it is, the two actions are dimmed and a tap on them does nothing, so a double tap adds once.
    adding: Option<String>,
    /// What the filter box holds: only the favourites and playlists with it in their name are shown (the same numbers they have in the lists).
    query: String,
    /// The songs of a Sonos playlist, open under its row.
    looking: Option<Looking>,
    /// The question before a Sonos playlist is deleted, and which playlist it is about.
    delete_ask: super::profile_remove::Remove,
    confirm: Option<Confirm>,
    /// The playlist that is being deleted now. While it is, every action is dimmed and a tap on one does nothing: one delete at a time, and a
    /// double tap sends it once.
    deleting: Option<Doomed>,
    /// What the last delete came to, in words, until the next one starts or the list is read again by hand.
    report: Option<String>,
    /// That line is new: the page scrolls to it once, because the row that was tapped can be far below it.
    report_new: bool,
    looks: u64,
    look_tx: Sender<Looked>,
    look_rx: Receiver<Looked>,
    sp: Arc<dyn Device>,
    ctx: egui::Context,
    /// The page was drawn since the last `drain`. A page that is not drawn any more (another page, another room) stops its look.
    drawn: bool,
}

impl Drop for Favourites {
    fn drop(&mut self) {
        self.stop_look();
    }
}

impl Favourites {
    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `favs` gives the page three favourites (the demo has none), with `queue` the Queue word of the second one open, with `reading` the playlists still on their way and with `unread` the playlists that can't be read, and with `replace`
    /// the question about replacing the queue before the second one plays, with `actions` the Queue actions of the second Sonos playlist open (Delete among them), with `delete` the question before it is deleted and with `deleted` the line that says the first one was.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if !looks.iter().any(|l| l == "favs") {
            return;
        }
        let entry = |n: usize, title: &str, kind: Kind| Entry { id: format!("FV:2/{n}"), title: title.into(), uri: if kind == Kind::Radio { format!("x-sonosapi-stream:s{n}") } else { format!("x-rincon-cpcontainer:{n}") }, kind, ..Default::default() };
        self.list = Some(vec![entry(1, "Radio 2", Kind::Radio), entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist), entry(3, "Night Shift", Kind::Album)]);
        // `lists`: one favourite only, so the playlists are near the top even at the largest text
        if looks.iter().any(|l| l == "lists") {
            self.list = Some(vec![entry(1, "Radio 2", Kind::Radio)]);
        }
        // `many`: twenty, most with long names (for the computer's tab)
        if looks.iter().any(|l| l == "many") {
            let kinds = [Kind::Radio, Kind::Playlist, Kind::Album];
            let list = (1..=20).map(|n| entry(n, &if n % 3 == 0 { format!("Favourite number {n}, a long mix of slow songs for a rainy Sunday morning in the autumn with the window open") } else { format!("Favourite {n}") }, kinds[n % 3])).collect();
            self.list = Some(list);
        }
        self.problem = None;
        self.playlists = Some(vec![Entry { id: "SQ:1".into(), title: "Friday night".into(), uri: "x-rincon-playlist:RINCON_1#SQ:1".into(), kind: Kind::Playlist, ..Default::default() }, Entry { id: "SQ:2".into(), title: "Cooking".into(), uri: "x-rincon-playlist:RINCON_1#SQ:2".into(), kind: Kind::Playlist, ..Default::default() }]);
        self.playlists_problem = None;
        // `reading`: the playlists are still being read; `unread`: they can't be read
        if looks.iter().any(|l| l == "reading") {
            self.playlists = None;
        }
        if looks.iter().any(|l| l == "unread") {
            self.playlists = None;
            self.playlists_problem = Some("picture".into());
        }
        // `queue`: the Queue word of the second favourite is open
        if looks.iter().any(|l| l == "queue") {
            self.open = Some(("FV:2/2".into(), "x-rincon-cpcontainer:2".into()));
        }
        // `inside`: the songs of the first Sonos playlist are open (with `part` 120 songs of a long one, `three` with only three of them on the page so the count and Show more are in the picture, `empty`, `failed` or `reading`);
        // `filter`: the filter box holds "night" (with `none` words nothing has)
        if looks.iter().any(|l| l == "inside") {
            let song = |n: usize, title: &str, artist: &str| inside::Song { number: n, title: title.into(), artist: artist.into(), album: String::new() };
            let mut songs = vec![song(1, "Blue Monday", "New Order"), song(2, "Heroes", "David Bowie"), song(3, "A song with a very long title that goes on and on across the whole screen", "An artist with a long name too")];
            let mut found = Inside { id: "SQ:1".into(), title: "Friday night".into(), songs: Vec::new(), total: Some(3), left_out: 0, more: false, cut: inside::Cut::Limit };
            if looks.iter().any(|l| l == "part") {
                songs = (1..=120).map(|n| song(n, &format!("Song number {n}"), "Some artist")).collect();
                (found.total, found.more) = (Some(640), true);
            }
            if !looks.iter().any(|l| l == "empty") {
                found.songs = songs;
            }
            let seen = if looks.iter().any(|l| l == "failed") {
                Seen::Failed(msg!("inside-cant-read", title = "Friday night", why = "picture"))
            } else if looks.iter().any(|l| l == "reading") {
                Seen::Reading
            } else {
                Seen::Songs(found)
            };
            self.open = Some(("SQ:1".into(), "x-rincon-playlist:RINCON_1#SQ:1".into()));
            // `scroll`: the page is scrolled to the playlist's row, as closing the songs does
            if looks.iter().any(|l| l == "scroll") {
                self.bring = self.open.clone();
            }
            self.looking = Some(Looking { key: ("SQ:1".into(), "x-rincon-playlist:RINCON_1#SQ:1".into()), title: "Friday night".into(), serial: self.looks, stop: Arc::new(AtomicBool::new(false)), seen, shown: if looks.iter().any(|l| l == "three") { 3 } else { inside::SHOW } });
        }
        if looks.iter().any(|l| l == "filter") {
            self.query = if looks.iter().any(|l| l == "none") { "zzz".into() } else { "Favourite 1".into() };
        }
        // `actions`: the Queue actions of the second Sonos playlist ("Cooking") are open, with Delete among them; `delete`: and the question before it is deleted;
        // `deleted`: and the page says the first one was deleted
        let cooking = self.playlists.as_ref().and_then(|l| l.get(1)).cloned();
        if let Some(cooking) = cooking.filter(|_| looks.iter().any(|l| l == "actions" || l == "delete")) {
            self.open = Some((cooking.id.clone(), cooking.uri.clone()));
            if looks.iter().any(|l| l == "delete") && !self.delete_ask.is_open() && !self.asking.is_open() {
                if let Ok(doomed) = Doomed::of(&cooking, 2) {
                    self.open_delete_question(Confirm { doomed, origin: None });
                }
            }
        }
        if looks.iter().any(|l| l == "deleted") {
            self.report = Some(Outcome::Done(msg!("playlist-deleted", name = "Friday night")).words("Friday night"));
        }
        if looks.iter().any(|l| l == "replace") && self.ask.is_none() && !self.asking.is_open() {
            let entry = entry(2, "Sunday morning, the long mix of slow songs for a rainy day", Kind::Playlist);
            self.ask = Some((Box::new(entry), Replacing { room: "Demo room".into(), tracks: 12 }));
        }
    }

    /// The list is there (the demo has none, except in a picture).
    pub fn has_list(&self) -> bool {
        self.list.is_some()
    }

    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Favourites {
        Self::start_with(ctx, sp, Arc::new(direct))
    }

    /// `lead_of` finds the room that holds the queue: the room itself, or the room that leads its group.
    fn start_with(ctx: &egui::Context, sp: Arc<dyn Device>, lead_of: LeadOf) -> Favourites {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        let (read_tx, read_rx) = channel::<()>();
        let ctx = ctx.clone();
        let (sp_for_looks, ctx_for_looks) = (sp.clone(), ctx.clone());
        {
            let (sp, found, ctx) = (sp.clone(), list_tx.clone(), ctx.clone());
            thread::spawn(move || read_playlists_apart(read_rx, found, ctx, || favourites::playlists(&*sp).map_err(|e| e.to_string())));
        }
        thread::spawn(move || {
            // the playlists are asked for first and read on their own thread: the favourites show, and a tap is taken, while they are still coming
            let read = |sp: &Arc<dyn Device>| read_tx.send(()).is_ok() && list_tx.send(Found::Favourites(favourites::favourites(&**sp).map_err(|e| e.to_string()))).is_ok();
            if !read(&sp) {
                return;
            }
            ctx.request_repaint();
            while let Ok(job) = job_rx.recv() {
                match job {
                    Job::Reload => {
                        if !read(&sp) {
                            break;
                        }
                    }
                    Job::Add(entry, place) => {
                        let said = match lead_of(&sp).and_then(|(lead, _)| favourites::add(&*lead, &entry, place)) {
                            Ok(added) => Ok(added.words()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = said_tx.send(Said::Added(said));
                    }
                    Job::Delete(doomed) => {
                        let outcome = Outcome::run(&*sp, &doomed, crate::adapters::demo::active());
                        tell_deleted(&said_tx, &read_tx, doomed, outcome);
                    }
                    Job::Play(entry, agreed) => {
                        let entry = *entry;
                        let name = clean_text(&entry.title);
                        let said = match lead_of(&sp).and_then(|(lead, who)| Ok((favourites::start(&*lead, &entry, agreed)?, who))) {
                            // the question names the leader's room; say whose queue that is
                            Ok((Started::Replaces(r), who)) => {
                                if let Some(note) = who.queue() {
                                    let _ = said_tx.send(Said::Note(Ok(note)));
                                }
                                Said::Ask(Box::new(entry), r)
                            }
                            Ok((Started::Playing, who)) => Said::Note(Ok(who.playing(&name).unwrap_or_else(|| msg!("window-playing-name", name = name.as_str())))),
                            Err(e) => Said::Note(Err(e.to_string())),
                        };
                        let _ = said_tx.send(said);
                    }
                }
                ctx.request_repaint();
            }
        });
        Self::from_parts(list_rx, job_tx, said_rx, sp_for_looks, ctx_for_looks)
    }

    fn from_parts(list_rx: Receiver<Found>, job_tx: Sender<Job>, said_rx: Receiver<Said>, sp: Arc<dyn Device>, ctx: egui::Context) -> Favourites {
        let (look_tx, look_rx) = channel();
        Favourites { list: None, problem: None, playlists: None, playlists_problem: None, list_rx, job_tx, said_rx, ask: None, asking: Default::default(), ended: false, open: None, bring: None, adding: None, query: String::new(), looking: None, delete_ask: Default::default(), confirm: None, deleting: None, report: None, report_new: false, looks: 0, look_tx, look_rx, sp, ctx, drawn: true }
    }

    /// The read of the songs in a playlist is no longer wanted.
    fn stop_look(&mut self) {
        if let Some(l) = self.looking.take() {
            l.stop.store(true, Ordering::SeqCst);
        }
    }

    /// The songs stay open only under the row that is open: when that row closes, or another one opens, the look ends and its read stops.
    fn sync_look(&mut self) {
        if self.looking.as_ref().is_some_and(|l| self.open.as_ref() != Some(&l.key)) {
            self.stop_look();
        }
    }

    /// A row that is open stays open only while its favourite or playlist is in the lists: when a read of the lists no longer has it, the row
    /// closes, and the look under it ends and its read stops.
    fn close_if_gone(&mut self) {
        let Some(key) = self.open.clone() else { return };
        let listed = |l: &Option<Vec<Entry>>| l.as_ref().is_some_and(|l| l.iter().any(|e| (e.id.clone(), e.uri.clone()) == key));
        if !listed(&self.list) && !listed(&self.playlists) {
            self.open = None;
            self.sync_look();
        }
    }

    /// Read the songs of a Sonos playlist on a thread of its own, so the page never waits on the speaker. A look that was open is stopped.
    fn start_look(&mut self, entry: Entry) {
        self.stop_look();
        self.looks += 1;
        let (serial, stop) = (self.looks, Arc::new(AtomicBool::new(false)));
        self.looking = Some(Looking { key: (entry.id.clone(), entry.uri.clone()), title: clean_text(&entry.title), serial, stop: stop.clone(), seen: Seen::Reading, shown: inside::SHOW });
        let (sp, tx, ctx) = (self.sp.clone(), self.look_tx.clone(), self.ctx.clone());
        thread::spawn(move || {
            let _ended = LookEnded(tx.clone(), serial);
            let answer = inside::look(&*sp, &entry, inside::WITHIN, &|| stop.load(Ordering::SeqCst)).map_err(|e| e.downcast_ref::<inside::Gone>().map_or_else(|| e.to_string(), |g| g.in_window()));
            if !stop.load(Ordering::SeqCst) {
                let _ = tx.send(Looked { serial, answer });
                ctx.request_repaint();
            }
        });
    }

    /// Take what the worker found. Returns what playing said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        // the page was not drawn since the last time: the person went to another page, so no more of the playlist is read
        if !std::mem::take(&mut self.drawn) {
            self.stop_look();
            self.close_delete_question();
            // a line that was shown has been read: it does not wait for the person's return. One that came while the page was away has not.
            if !self.report_new {
                self.report = None;
            }
        }
        for looked in self.look_rx.try_iter().collect::<Vec<_>>() {
            // an answer to an older look (another playlist, or one that was closed) is dropped
            if let Some(l) = self.looking.as_mut().filter(|l| l.serial == looked.serial) {
                l.seen = match looked.answer {
                    Ok(i) => Seen::Songs(i),
                    Err(e) => Seen::Failed(e),
                };
            }
        }
        let (lists, mut gone) = super::take_all(&self.list_rx);
        for found in lists {
            // what is shown stays as it was when a list can't be read
            match found {
                Found::Favourites(Ok(l)) => {
                    self.list = Some(l);
                    self.problem = None;
                }
                Found::Favourites(Err(e)) => self.problem = Some(e),
                Found::Playlists(Ok(l)) => {
                    self.playlists = Some(l);
                    self.playlists_problem = None;
                }
                Found::Playlists(Err(e)) => self.playlists_problem = Some(e),
                Found::Died => gone = true,
            }
        }
        if self.list.is_some() || self.playlists.is_some() {
            self.close_if_gone();
        }
        // a question about a playlist that the list no longer has is about nothing
        if let (Some(c), Some(list)) = (&self.confirm, &self.playlists) {
            if !list.iter().any(|e| e.id == c.doomed.id) {
                self.close_delete_question();
            }
        }
        let mut notes = Vec::new();
        if gone && !std::mem::replace(&mut self.ended, true) {
            self.adding = None;
            self.deleting = None;
            notes.push(Err(super::worker_gone()));
        }
        let said: Vec<Said> = self.said_rx.try_iter().collect();
        for s in said {
            match s {
                Said::Note(n) => notes.push(n),
                Said::Added(n) => {
                    // the actions work again whichever way it went; the row closes only when it worked, so a retry is one tap
                    self.adding = None;
                    if n.is_ok() {
                        self.open = None;
                        self.sync_look();
                    }
                    notes.push(n);
                }
                Said::Ask(e, n) => self.take_ask(e, n),
                Said::Deleted(doomed, outcome) => self.deleted(&doomed, &outcome),
            }
        }
        notes
    }

    /// A delete ended: the actions work again, the page says how it went, and a playlist that is gone has no row to keep open.
    fn deleted(&mut self, doomed: &Doomed, outcome: &Outcome) {
        self.deleting = None;
        self.report = Some(outcome.words(&doomed.title));
        self.report_new = true;
        if matches!(outcome, Outcome::Done(_)) && self.open.as_ref().is_some_and(|k| k.0 == doomed.id) {
            self.open = None;
            self.sync_look();
        }
    }

    /// A question from the worker. One is asked at a time: while one waits, another is dropped, so the answer is always about the favourite
    /// that was asked about and never about a later tap.
    fn take_ask(&mut self, e: Box<Entry>, n: Replacing) {
        if self.ask.is_none() {
            self.ask = Some((e, n));
        }
    }

    /// The phone's page under its heading: each favourite is a name with its kind under it and Play at the right, so a stray thumb on the name
    /// plays nothing. The reading, the replace question and the job are the same as in `ui`.
    pub fn phone_ui(&mut self, ui: &mut egui::Ui, room: &str) {
        use super::phone_widgets as w;
        self.drawn = true;
        ui.add(egui::Label::new(prose_sized(msg!("window-phone-favourites-intro", room = room), 12.0).color(super::theme::MUTED)).wrap());
        ui.add_space(8.0);
        // what the last delete came to: the playlist's row is gone, so the page says it here
        if let Some(said) = &self.report {
            let line = ui.add(egui::Label::new(prose_sized(said.as_str(), 12.0).color(PAPER)).wrap());
            if std::mem::take(&mut self.report_new) {
                line.scroll_to_me(None);
            }
            ui.add_space(8.0);
        }
        if let Some(p) = &self.problem {
            ui.label(prose_sized(msg!("window-favourites-cant-read"), 12.0).color(PAPER)).on_hover_text(p);
            if w::page_action(ui, &msg!("window-try-again")).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        }
        // a list that can't be read leaves the other one on the page
        let list: &[Entry] = match &self.list {
            Some(list) => list,
            None if self.problem.is_none() => {
                // a worker that crashed before its first answer reads nothing any more: the page says that, not that it is still reading
                if self.ended {
                    ui.add(egui::Label::new(prose_sized(super::worker_gone(), 12.0).color(PAPER)).wrap());
                } else {
                    ui.label(mono(msg!("window-favourites-reading")));
                }
                return;
            }
            // nothing at all to show but the problem and its try again
            None if self.playlists.as_ref().is_none_or(|p| p.is_empty()) => return,
            None => &[],
        };
        if self.list.as_ref().is_some_and(|l| l.is_empty()) {
            ui.label(prose(msg!("window-phone-favourites-none")));
            ui.add_space(8.0);
        }
        let mut picked = Picked::default();
        // a long list has a box to narrow it by name; the entries keep their place in their own list, which is the number `play --favourite` takes
        let total = list.len() + self.playlists.as_ref().map_or(0, |p| p.len());
        if total >= inside::FILTER_FROM || !self.query.is_empty() {
            filter_box(ui, &mut self.query);
        }
        let shown: Vec<&Entry> = inside::narrowed(list, &self.query).into_iter().map(|(_, e)| e).collect();
        let shown_playlists: Vec<&Entry> = self.playlists.as_deref().map_or_else(Vec::new, |p| inside::narrowed(p, &self.query).into_iter().map(|(_, e)| e).collect());
        if !self.query.is_empty() && shown.is_empty() && shown_playlists.is_empty() && self.playlists.is_some() && self.list.is_some() {
            // the box above has Clear the filter
            ui.add(egui::Label::new(prose_sized(msg!("window-filter-none", query = clean_text(&self.query)), 12.0).color(PAPER)).wrap());
        }
        rows(ui, &shown, &self.open, (&self.adding, self.deleting.as_ref()), self.looking.as_ref(), self.bring.as_ref(), &mut picked);
        // the playlists come after the favourites: a quiet line says so the first time (a reload keeps what is shown, and says nothing)
        if self.playlists.is_none() && self.playlists_problem.is_none() && !self.ended {
            ui.add_space(6.0);
            ui.label(prose_sized(msg!("window-playlists-reading"), 12.0).color(super::theme::MUTED));
        }
        // the Sonos playlists, under their own heading: nothing when there are none, and a line when only they can't be read
        if !shown_playlists.is_empty() {
            // the row above ends in a line of its own, so the heading brings none
            ui.add_space(16.0);
            super::theme::first_section(ui);
            super::theme::section_with_gap(ui, &msg!("window-section-playlists"), None, 0.0);
            rows(ui, &shown_playlists, &self.open, (&self.adding, self.deleting.as_ref()), self.looking.as_ref(), self.bring.as_ref(), &mut picked);
        }
        if let (Some(p), None) = (&self.playlists_problem, &self.problem) {
            ui.add_space(6.0);
            // the page's own button below reads both lists again, and the line names it
            ui.label(prose_sized(msg!("window-playlists-cant-read", button = msg!("window-phone-favourites-reload")), 12.0).color(PAPER)).on_hover_text(p);
        }
        self.bring = None;
        let Picked { play, add, toggled, look, close_look, more_songs, delete } = picked;
        if close_look {
            // the row stays where it is: what was under it goes, and the page is scrolled to the row if it would leave it out of sight
            self.bring = self.looking.as_ref().map(|l| l.key.clone());
            self.stop_look();
        }
        if more_songs {
            if let Some(l) = self.looking.as_mut() {
                l.shown += inside::SHOW;
            }
        }
        if let Some(e) = look {
            self.start_look(e);
        }
        if let Some(key) = toggled {
            // a second tap on Queue closes the row with everything under it, the songs too
            self.open = if self.open.as_ref() == Some(&key) { None } else { Some(key.clone()) };
            if self.open.is_none() {
                self.bring = Some(key);
            }
            self.sync_look();
        }
        // the question over the page, opened once when the speaker says a favourite would replace the queue
        let mut agreed = None;
        if let Some((e, r)) = &self.ask {
            if !self.asking.is_open() && !self.delete_ask.is_open() {
                let notice = r.notice();
                let title = clean_text(&e.title);
                self.asking.ask_about_with("replace", msg!("window-replace-title"), &title, move |t| msg!("window-phone-replace-question", notice = notice.as_str(), title = t), egui::Id::NULL.with("favourites-replace"), (msg!("window-replace-and-play"), msg!("window-keep-queue")));
            }
        }
        let was_open = self.asking.is_open();
        match self.asking.dialog(ui.ctx()) {
            Some(_) => agreed = Some(true),
            None if was_open && !self.asking.is_open() => agreed = Some(false),
            None => {}
        }
        // the question before a Sonos playlist is deleted: Keep comes first, and Delete is not where the tap on Delete was
        if let Some((e, origin)) = delete {
            self.ask_delete(&e, origin);
        }
        self.answer_delete(ui.ctx());
        ui.add_space(6.0);
        if w::page_action(ui, &msg!("window-phone-favourites-reload")).on_hover_text(msg!("window-favourites-reload-tip")).clicked() {
            self.report = None;
            let _ = self.job_tx.send(Job::Reload);
        }
        self.answer(agreed, play);
        if let (Some((e, place)), true) = (add, self.adding.is_none()) {
            // adding replaces nothing, so it neither asks nor clears a question that is waiting. One at a time: until it answers, a second tap does nothing
            self.adding = Some(clean_text(&e.title));
            self.report = None;
            if self.job_tx.send(Job::Add(Box::new(e), place)).is_err() {
                self.adding = None;
                self.report = Some(super::worker_gone());
                self.report_new = true;
            }
        }
    }

    /// Open the question before this Sonos playlist is deleted. It starts from the entry that was tapped, by its id, and nothing is asked while a
    /// delete is on its way or another question is up.
    fn ask_delete(&mut self, e: &Entry, origin: Option<(f64, egui::Pos2)>) {
        if self.deleting.is_some() || self.delete_ask.is_open() || self.asking.is_open() {
            return;
        }
        let number = self.playlists.as_ref().and_then(|l| l.iter().position(|p| p.id == e.id)).map_or(0, |n| n + 1);
        let Ok(doomed) = Doomed::of(e, number) else { return };
        self.report = None;
        self.open_delete_question(Confirm { doomed, origin });
    }

    fn open_delete_question(&mut self, confirm: Confirm) {
        let title = confirm.doomed.title.clone();
        self.delete_ask.ask_about_with(&confirm.doomed.id, msg!("window-playlist-delete-title"), &title, |t| msg!("playlist-delete-ask", name = t), egui::Id::NULL.with("playlist-delete"), (msg!("window-playlist-delete-yes"), msg!("window-playlist-delete-keep")));
        self.confirm = Some(confirm);
    }

    /// Show the question and take its answer: Delete sends the job, Keep, Escape and Back close it and change nothing.
    fn answer_delete(&mut self, ctx: &egui::Context) {
        if !self.delete_ask.is_open() {
            return;
        }
        let yes = self.delete_ask.dialog(ctx).is_some();
        if !yes {
            if !self.delete_ask.is_open() {
                self.confirm = None;
            }
            return;
        }
        let Some(confirm) = self.confirm.take() else { return };
        // the second tap of a double tap is not an answer: the question stays
        let (now, at) = ctx.input(|i| (i.time, i.pointer.interact_pos()));
        if echo(confirm.origin, now, at) {
            self.open_delete_question(confirm);
            return;
        }
        // the songs of a playlist that is going are put away
        if self.looking.as_ref().is_some_and(|l| l.key.0 == confirm.doomed.id) {
            self.stop_look();
        }
        self.deleting = Some(confirm.doomed.clone());
        if self.job_tx.send(Job::Delete(confirm.doomed)).is_err() {
            // the worker is gone and nothing was sent: no answer will come to free the page
            self.deleting = None;
            self.report = Some(super::worker_gone());
            self.report_new = true;
        }
    }

    /// The question about deleting a playlist goes away without an answer: Back, another room's page, a list that no longer has the playlist.
    fn close_delete_question(&mut self) {
        self.delete_ask.close();
        self.confirm = None;
    }

    /// Is a question up (replace the queue, or delete a playlist)? Back closes it (the answer is no).
    pub fn question_open(&self) -> bool {
        self.asking.is_open() || self.delete_ask.is_open()
    }

    pub fn close_question(&mut self) {
        // the question about a delete is the one on top
        if self.delete_ask.is_open() {
            self.close_delete_question();
            return;
        }
        self.asking.close();
        self.ask = None;
    }

    /// What a press of the replace question, or of a favourite, starts.
    fn answer(&mut self, agreed: Option<bool>, play: Option<Entry>) {
        match agreed {
            Some(yes) => {
                if let (true, Some((e, _))) = (yes, self.ask.take()) {
                    self.report = None;
                    let _ = self.job_tx.send(Job::Play(e, true));
                } else {
                    self.ask = None;
                }
            }
            None => {
                if let Some(e) = play {
                    self.ask = None;
                    self.report = None;
                    let _ = self.job_tx.send(Job::Play(Box::new(e), false));
                }
            }
        }
    }
}

/// The box that narrows the lists by name, with a way to clear it.
fn filter_box(ui: &mut egui::Ui, query: &mut String) {
    use super::phone_widgets as w;
    let wide = ui.available_width();
    ui.add(super::theme::line_edit(query).id_salt("favourites-filter").hint_text(msg!("window-filter-hint")).desired_width(wide).min_size(egui::vec2(wide, w::Size::here(ui).touch))).on_hover_text(msg!("window-filter-tip"));
    if !query.is_empty() && w::text_action(ui, &msg!("window-filter-clear")).clicked() {
        query.clear();
    }
    ui.add_space(4.0);
}

/// The rows of one list: a name with its kind under it, Play at the right, and for what can wait in the queue the quiet Queue word with its two actions.
fn rows(ui: &mut egui::Ui, list: &[&Entry], open: &Option<(String, String)>, work: (&Option<String>, Option<&Doomed>), looking: Option<&Looking>, bring: Option<&(String, String)>, out: &mut Picked) {
    use super::phone_widgets as w;
    // what is being added and what is being deleted: while either is, the actions are dimmed
    let (adding, deleting) = work;
    let idle = adding.is_none() && deleting.is_none();
    for e in list {
        let e: &Entry = e;
        let title = clean_text(&e.title);
        let about = msg!("window-phone-favourite-play-about", title = title.as_str());
        // a tap on Play does what it always did. What can wait in the queue has a quiet Queue word beside it that opens two actions under the
        // name; a radio station or a line-in has none, because it can't wait
        if !e.can_queue() {
            if w::name_detail_action(ui, &title, e.kind.label(), &msg!("window-play"), &about).on_hover_text(msg!("window-play-tip", title = title.as_str())).clicked() {
                out.play = Some(e.clone());
            }
            continue;
        }
        let key = (e.id.clone(), e.uri.clone());
        let open = open.as_ref() == Some(&key);
        let here = looking.filter(|l| l.key == key);
        let queue_about = msg!("window-phone-favourite-queue-about", title = title.as_str());
        let (r1, r2, _) = w::name_detail_two_actions(ui, &title, e.kind.label(), (&msg!("window-play"), &about), (&msg!("window-favourite-queue"), &queue_about), open, idle, !deleting.is_some_and(|d| d.id == e.id));
        if bring == Some(&key) {
            ui.scroll_to_rect(r1.rect.union(r2.rect), None);
        }
        // a Play behind the delete of its own playlist would wait for it and then fail
        if r1.on_hover_text(msg!("window-play-tip", title = title.as_str())).clicked() && !deleting.is_some_and(|d| d.id == e.id) {
            out.play = Some(e.clone());
        }
        if r2.on_hover_text(msg!("window-favourite-queue-tip", title = title.as_str())).clicked() && idle {
            out.toggled = Some(key.clone());
        }
        if open {
            ui.add_space(4.0);
            ui.add_enabled_ui(idle, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let about = msg!("window-phone-favourite-next-about", title = title.as_str());
                    if w::text_action_about(ui, &msg!("window-play-next"), &about).on_hover_text(msg!("window-play-next-tip", title = title.as_str())).clicked() {
                        out.add = Some((e.clone(), Place::Next));
                    }
                    let about = msg!("window-phone-favourite-add-about", title = title.as_str());
                    if w::text_action_about(ui, &msg!("window-add-to-queue"), &about).on_hover_text(msg!("window-add-to-queue-tip", title = title.as_str())).clicked() {
                        out.add = Some((e.clone(), Place::End));
                    }
                    // only a playlist the speaker keeps itself can be read; one from a music service is not offered
                    if inside::playlist_id(e).is_some() && here.is_none() {
                        let about = msg!("window-inside-look-about", title = title.as_str());
                        if w::text_action_about(ui, &msg!("window-inside-look"), &about).on_hover_text(msg!("window-inside-look-tip", title = title.as_str())).clicked() {
                            out.look = Some(e.clone());
                        }
                    }
                    // only a real Sonos playlist can be deleted: never a favourite, even one that points at a playlist, and never a service's
                    if playlist_edit::is_sonos_playlist_id(&e.id) {
                        let about = msg!("window-playlist-delete-about", title = title.as_str());
                        let delete = w::text_action_about(ui, &msg!("window-playlist-delete"), &about).on_hover_text(msg!("window-playlist-delete-tip", title = title.as_str()));
                        if delete.clicked() {
                            out.delete = Some((e.clone(), ui.input(|i| i.pointer.interact_pos().map(|at| (i.time, at)))));
                        }
                    }
                });
            });
            // work in progress shows in the open row itself, so nothing above it moves
            if let Some(title) = &adding {
                ui.add(egui::Label::new(prose_sized(msg!("window-favourite-adding", title = title.as_str()), 12.0).color(super::theme::MUTED)).wrap());
                ui.add_space(4.0);
            }
            if let Some(d) = deleting.filter(|d| d.id == e.id) {
                ui.add(egui::Label::new(prose_sized(msg!("window-playlist-deleting", title = d.title.as_str()), 12.0).color(super::theme::MUTED)).wrap());
                ui.add_space(4.0);
            }
        }
        if let Some(l) = here {
            songs_under(ui, e, l, out);
        }
        if open || here.is_some() {
            w::end_row(ui);
        }
    }
}

/// The songs of a playlist under its row: what is being read, or the songs with their numbers, or what went wrong and what to do. Close sits
/// right under the first line, so a long list never leaves it far away. The songs come in parts of `inside::SHOW` in the page itself (no box
/// of its own to scroll in), with a count and Show more songs under them, and a note when only part of the playlist was read.
fn songs_under(ui: &mut egui::Ui, e: &Entry, l: &Looking, out: &mut Picked) {
    use super::phone_widgets as w;
    ui.add_space(4.0);
    let muted = |t: String| egui::Label::new(prose_sized(t, 12.0).color(super::theme::MUTED)).wrap();
    let close = |ui: &mut egui::Ui, out: &mut Picked| {
        if w::text_action_about(ui, &msg!("window-inside-close"), &msg!("window-inside-close-about", title = l.title.as_str())).clicked() {
            out.close_look = true;
        }
    };
    match &l.seen {
        Seen::Reading => {
            ui.add(muted(msg!("window-inside-reading", title = l.title.as_str())));
            close(ui, out);
        }
        Seen::Failed(why) => {
            ui.add(egui::Label::new(prose_sized(why.as_str(), 12.0).color(PAPER)).wrap());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                if w::text_action_about(ui, &msg!("window-try-again"), &msg!("window-inside-look-about", title = l.title.as_str())).clicked() {
                    out.look = Some(e.clone());
                }
                close(ui, out);
            });
        }
        Seen::Songs(i) => {
            if i.is_empty() {
                ui.add(egui::Label::new(prose_sized(i.empty_note(), 12.0).color(PAPER)).wrap());
                close(ui, out);
            } else {
                if !i.songs.is_empty() {
                    ui.add(muted(i.heading()));
                }
                close(ui, out);
                ui.add_space(2.0);
                let shown = l.shown.min(i.songs.len());
                for s in &i.songs[..shown] {
                    ui.add(egui::Label::new(prose_sized(msg!("window-inside-song", number = (s.number as i64), title = s.title.as_str()), 14.0).color(PAPER)).wrap());
                    if !s.artist.is_empty() {
                        ui.add(egui::Label::new(mono_sized(s.artist.as_str(), 11.0).color(super::theme::MUTED)).wrap());
                    }
                    ui.add_space(3.0);
                }
                if i.songs.len() > inside::SHOW {
                    ui.add(muted(msg!("window-inside-shown", shown = (shown as i64), total = (i.songs.len() as i64))));
                }
                if shown < i.songs.len() && w::text_action_about(ui, &msg!("window-inside-more"), &msg!("window-inside-more-about", title = l.title.as_str())).clicked() {
                    out.more_songs = true;
                }
            }
            for note in i.notes() {
                ui.add(muted(note));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::favourites::FAVOURITES;
    use crate::app::ports::{QueueSpeaker, Speaker};
    use crate::domain::library::Kind;
    use crate::ui::gui::phone::narrow;
    use std::time::{Duration, Instant};

    fn radio(n: usize) -> Entry {
        Entry { id: format!("FV:2/{n}"), title: format!("Station {n}"), uri: format!("x-sonosapi-stream:s{n}?sid=254&flags=8224&sn=0"), meta: format!("<DIDL-Lite><item id=\"R:{n}\"/></DIDL-Lite>"), kind: Kind::Radio, ..Default::default() }
    }

    /// A panel that has read these favourites from a fake speaker.
    fn read(entries: Vec<Entry>) -> (Arc<FakeSpeaker>, Favourites) {
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, entries);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.list.is_some(), "the favourites were read");
        (sp, f)
    }

    #[test]
    fn favourites_with_long_titles_stay_inside_the_window_and_start_at_the_left() {
        let long = "A favourite with a title that goes on and on, much longer than any phone screen is wide";
        let (_sp, mut f) = read(vec![Entry { title: long.into(), ..radio(1) }, radio(2), Entry { title: "Mid length title".into(), ..radio(3) }]);
        let problems = narrow::everywhere("favourites", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        // the text of every button starts at the same place, whatever its length
        let frame = narrow::Window::new().frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        let starts: Vec<f32> = frame.words.iter().filter(|(_, t)| t.starts_with("Station") || t.starts_with("Mid") || t.starts_with("A fav")).map(|(r, _)| r.left()).collect();
        assert_eq!(starts.len(), 3, "{:?}", frame.words);
        assert!(starts.iter().all(|x| (x - starts[0]).abs() < 1.5), "{starts:?}");
    }

    #[test]
    fn the_phone_screen_is_one_button_for_each_favourite_in_a_narrow_window() {
        let (_sp, mut f) = read((0..8).map(radio).collect());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // all of them, not the first six, and the reload button
        assert_eq!(frame.pressable.len(), 8 + 1);
        assert_eq!(narrow::problem(&frame), None);
    }

    /// Reading the list again is a text action on the computer (as Reload and Remove are) and the phone's wide button on the phone.
    #[test]
    fn reading_the_list_again_is_a_text_action_on_the_computer_and_a_button_on_the_phone() {
        let (_sp, mut f) = read(vec![radio(0)]);
        let window = narrow::Window::new();
        let word = msg!("window-phone-favourites-reload");
        let desk = window.frame(vec![], &mut |ui| crate::ui::gui::phone_widgets::Size::DESK.draw_with(ui, |ui| f.phone_ui(ui, "Den")));
        assert!(desk.words.iter().any(|(_, t)| *t == word), "{:?}", desk.words);
        let phone = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert!(phone.words.iter().any(|(_, t)| *t == word.to_uppercase()), "{:?}", phone.words);
    }

    #[test]
    fn one_tap_on_a_favourite_plays_it() {
        let (sp, mut f) = read(vec![radio(0), radio(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the second favourite is the second button
        window.tap(frame.pressable[1].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        let mut said = Vec::new();
        while said.is_empty() && Instant::now() < until {
            said = f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Station 1")), "{said:?}");
        assert!(sp.transport().unwrap().contains("PLAYING"));
    }

    #[test]
    fn a_speaker_with_no_favourites_says_so_and_how_to_add_one() {
        let (_sp, mut f) = read(Vec::new());
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "only reload");
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn a_favourite_that_would_replace_the_queue_asks_first_with_two_big_buttons() {
        let (sp, mut f) = read(vec![Entry { kind: Kind::Playlist, uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), ..radio(0) }]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.ask.is_some(), "it asks before it replaces three songs");
        assert_eq!(sp.queue().len(), 3, "nothing changed yet");
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        // the question is over the page: its title, both answers, Keep first and the safe one
        assert!(asked.text.to_lowercase().contains("replace the queue?"), "{}", asked.text);
        let keep = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("keep the queue")).expect("keep the queue");
        let yes = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play");
        assert!(keep < yes, "the safe answer comes first");
        assert_eq!(narrow::problem(&asked), None);
        assert_eq!(sp.queue().len(), 3, "nothing changed while it is asked");
        // keeping closes it, changes nothing and does not ask again by itself
        window.tap(asked.words[keep].0.center(), &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!f.question_open() && f.ask.is_none(), "keeping closes the question");
        let after = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!after.text.to_lowercase().contains("replace the queue?"), "it is not asked again");
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn back_closes_the_question_about_the_queue_and_replacing_it_plays_the_favourite() {
        let (sp, mut f) = read(vec![Entry { kind: Kind::Playlist, uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), ..radio(0) }]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.question_open());
        f.close_question();
        assert!(!f.question_open() && f.ask.is_none());
        assert_eq!(sp.queue().len(), 3);
        // asked again, and answered with the replace button
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let yes = asked.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play").0.center();
        window.tap(yes, &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while sp.queue().len() == 3 && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_ne!(sp.queue().len(), 3, "the queue was replaced");
    }

    #[test]
    fn a_second_question_while_one_is_open_is_dropped_so_the_answer_plays_the_first() {
        let (_sp, mut f) = read(vec![radio(0)]);
        let named = |n: usize, title: &str| Box::new(Entry { title: title.into(), ..radio(n) });
        let r = || Replacing { room: "Den".into(), tracks: 3 };
        f.take_ask(named(1, "Aaa"), r());
        f.take_ask(named(2, "Bbb"), r());
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("Aaa"), "the question stays about the first");
        // keeping plays nothing and clears it; a later question is taken again
        f.answer(Some(false), None);
        assert!(f.ask.is_none());
        f.take_ask(named(2, "Bbb"), r());
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("Bbb"));
    }

    #[test]
    fn two_playlists_tapped_before_the_answer_play_the_first_and_clear_and_fill_once() {
        let playlist = |n: usize| Entry { kind: Kind::Playlist, uri: format!("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a{n}?sid=9"), title: format!("List {n}"), ..radio(n) };
        let (sp, mut f) = read(vec![playlist(1), playlist(2)]);
        sp.fill_queue(3);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // both are tapped before anyone answers
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        // each playlist is two words: play and queue
        window.tap(frame.pressable[2].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        // let the second question reach the panel too
        for _ in 0..20 {
            f.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(f.ask.as_ref().map(|(e, _)| e.title.as_str()), Some("List 1"), "the question is about the first");
        assert!(sp.queue_log().is_empty(), "nothing changed yet: {:?}", sp.queue_log());
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let yes = asked.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("replace and play")).expect("replace and play").0.center();
        window.tap(yes, &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while !sp.queue_log().iter().any(|l| l.starts_with("play")) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let log = sp.queue_log();
        assert_eq!(log.iter().map(|l| l.split_whitespace().next().unwrap_or("")).collect::<Vec<_>>(), ["clear", "add", "play"], "{log:?}");
        assert!(log.iter().all(|l| !l.contains("playlist%3a2")), "the second playlist was never played: {log:?}");
        assert!(f.ask.is_none() && !f.question_open(), "no second question is left");
    }

    #[test]
    fn a_list_that_cannot_be_read_offers_to_try_again() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.refuse_library(true);
        let mut f = Favourites::start(&egui::Context::default(), sp);
        let until = Instant::now() + Duration::from_secs(5);
        while f.problem.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "try again");
        assert_eq!(narrow::problem(&frame), None);
    }

    fn playlist(n: usize) -> Entry {
        Entry { kind: Kind::Playlist, uri: format!("x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a{n}?sid=9"), title: format!("List {n}"), ..radio(n) }
    }

    fn wait_for_note(f: &mut Favourites) -> Vec<Result<String, String>> {
        let until = Instant::now() + Duration::from_secs(5);
        let mut said = Vec::new();
        while said.is_empty() && Instant::now() < until {
            said = f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        said
    }

    /// The centre of the word with these letters on a settled phone page.
    fn word_at(window: &narrow::Window, f: &mut Favourites, text: &str) -> egui::Pos2 {
        let frame = narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).unwrap_or_else(|| panic!("{text}: {:?}", frame.words)).0.center()
    }

    fn tap(window: &narrow::Window, f: &mut Favourites, at: egui::Pos2) {
        window.tap(at, &mut |ui| f.phone_ui(ui, "Den"));
        // a second frame, as a real screen draws
        window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
    }

    fn tap_word(window: &narrow::Window, f: &mut Favourites, text: &str) {
        let at = word_at(window, f, text);
        tap(window, f, at);
    }

    #[test]
    fn a_row_stays_as_short_as_it_was_and_a_playlist_has_a_quiet_queue_word_that_a_radio_station_lacks() {
        let (_sp, mut f) = read(vec![radio(0), playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the station: play. the playlist: play and queue. and reload
        assert_eq!(frame.pressable.len(), 1 + 2 + 1, "{:?}", frame.words);
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert_eq!(words.iter().filter(|t| *t == "queue").count(), 1, "{words:?}");
        assert!(!words.iter().any(|t| t == "play next" || t == "add to the queue"), "closed until Queue is tapped: {words:?}");
        assert_eq!(narrow::problem(&frame), None);
        // the playlist's row is no taller than the station's
        let heights: Vec<f32> = frame.pressable.iter().map(|r| r.height()).collect();
        assert!((heights[0] - heights[1]).abs() < 8.0, "{heights:?}");
    }

    #[test]
    fn queue_opens_the_two_actions_a_second_tap_closes_them_and_only_one_row_is_open() {
        let (_sp, mut f) = read(vec![playlist(1), playlist(2)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the first row's Queue is the second pressable thing
        tap(&window, &mut f, frame.pressable[1].center());
        let open = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = open.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert_eq!((words.iter().filter(|t| *t == "play next").count(), words.iter().filter(|t| *t == "add to the queue").count()), (1, 1), "{words:?}");
        assert_eq!(narrow::problem(&open), None);
        // the two actions line up with the name's left edge
        let name = open.words.iter().find(|(_, t)| t == "List 1").unwrap().0.left();
        let next = open.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("play next")).unwrap().0.left();
        assert!((name - next).abs() < 1.5, "name at {name}, action at {next}");
        // another row's Queue closes the first and opens the second
        let second = open.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("queue")).nth(1).unwrap().0.center();
        tap(&window, &mut f, second);
        let now = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(now.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("play next")).count(), 1, "one row is open at a time");
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/2"));
        // and its own Queue closes it
        let again = now.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("queue")).nth(1).unwrap().0.center();
        tap(&window, &mut f, again);
        assert!(f.open.is_none());
    }

    #[test]
    fn the_open_row_stays_on_the_same_favourite_when_the_list_is_read_again() {
        let (sp, mut f) = read(vec![playlist(1), playlist(2)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[3].center());
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/2"));
        // the list comes back with a new one in front
        sp.put_library(FAVOURITES, vec![playlist(9), playlist(1), playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.as_ref().map(|l| l.len()) != Some(3) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let open_at = frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("play next")).expect("still open").0;
        let list2 = frame.words.iter().find(|(_, t)| t == "List 2").unwrap().0;
        assert!(open_at.top() > list2.bottom(), "the actions are under List 2");
    }

    #[test]
    fn the_queue_word_and_the_two_actions_fit_at_every_width_and_the_largest_text() {
        let long = "A playlist with a title that goes on and on, much longer than any phone screen is wide";
        let (_sp, mut f) = read(vec![Entry { title: long.into(), ..playlist(1) }, playlist(2)]);
        f.open = Some((playlist(1).id, playlist(1).uri));
        let problems = narrow::everywhere("favourites with an open row", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn play_next_and_add_put_it_in_the_queue_without_asking_clearing_or_playing() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.fill_queue(5);
        sp.queue_to_track(2).unwrap();
        sp.play().unwrap();
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "play next");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("List 1") && note.contains("right after the track that plays now")), "{said:?}");
        assert!(f.open.is_none(), "the row closes once it was chosen and answered");
        assert!(f.ask.is_none() && !f.question_open(), "nothing is replaced, so nothing is asked");
        assert_eq!(sp.queue_log().last().unwrap(), &format!("insert {} at 3", playlist(1).uri));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("end of the queue")), "{said:?}");
        assert!(sp.queue_log().last().unwrap().ends_with(" at 0"));
        assert!(!sp.queue_log().iter().any(|l| l == "clear" || l == "play queue"));
        assert_eq!(sp.current_track().unwrap(), Some(2));
        assert_eq!(sp.queue().len(), 7);
    }

    #[test]
    fn a_plain_tap_on_a_playlist_still_plays_it() {
        let (sp, mut f) = read(vec![playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("List 1")), "{said:?}");
        assert_eq!(sp.queue_log(), ["clear".to_string(), format!("add item {}", playlist(1).uri), "play queue".to_string()]);
    }

    #[test]
    fn a_room_that_follows_another_says_so_when_a_playlist_is_added() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.set_coordinator("RINCON_FAKE01400", "RINCON_OTHER");
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Err(e)] if !e.is_empty()), "{said:?}");
        assert!(sp.queue().is_empty());
    }

    #[test]
    fn two_quick_taps_add_once_and_a_failed_or_finished_add_frees_the_actions() {
        let (sp, mut f) = read(vec![playlist(1)]);
        sp.fill_queue(2);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        let add = word_at(&window, &mut f, "add to the queue");
        // two taps before the speaker has answered (nothing is drained in between)
        window.tap(add, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.adding.is_some(), "busy from the first tap");
        window.tap(add, &mut |ui| f.phone_ui(ui, "Den"));
        let busy = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(busy.text.contains("Adding List 1"), "the row says it is busy: {}", busy.text);
        window.tap(word_at(&window, &mut f, "queue"), &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.open.is_some(), "the Queue word does nothing while it works");
        let said = wait_for_note(&mut f);
        assert_eq!(said.len(), 1, "{said:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 1, "{:?}", sp.queue_log());
        assert!(f.adding.is_none() && f.open.is_none(), "answered: free and closed");
        // free again: a new add goes through
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "play next");
        wait_for_note(&mut f);
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 2);
        // a failed add frees it too
        sp.refuse_queue(true);
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Err(_)]), "{said:?}");
        assert!(f.adding.is_none(), "free again");
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("FV:2/1"), "a failed add keeps the row open, so a retry is one tap");
        sp.refuse_queue(false);
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(_)]), "{said:?}");
        assert_eq!(sp.queue_log().iter().filter(|l| l.starts_with("insert")).count(), 3);
        assert!(f.open.is_none(), "an add that worked closes the row");
    }

    #[test]
    fn play_and_queue_are_at_least_16_points_apart_where_they_share_a_line() {
        let (_sp, mut f) = read(vec![playlist(1)]);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        let (play, queue) = (frame.pressable[0], frame.pressable[1]);
        assert!((play.center().y - queue.center().y).abs() < 4.0, "on one line at 360 wide: {play:?} {queue:?}");
        assert!(queue.left() - play.right() >= 16.0 - 0.5, "{play:?} {queue:?}");
    }

    /// A window for a room that follows another: the queue is the leader's. Returns the follower, the leader and the page.
    fn follower_and_leader() -> (Arc<FakeSpeaker>, Arc<FakeSpeaker>, Favourites) {
        use crate::app::ports::Speaker;
        let follower = Arc::new(FakeSpeaker::new());
        follower.put_library(FAVOURITES, vec![playlist(1)]);
        let leader = Arc::new(FakeSpeaker::new());
        let leader_player = crate::domain::player::Player { address: "192.0.2.77".into(), uuid: "RINCON_LEADER".into(), room: "Kitchen".into() };
        follower.set_coordinator("RINCON_FAKE01400", "RINCON_LEADER");
        follower.set_layout_rooms(vec![leader_player]);
        follower.fill_queue(2);
        leader.fill_queue(5);
        let (leader_dev, follower_dev): (Arc<dyn Device>, Arc<dyn Device>) = (leader.clone(), follower.clone());
        struct Nothing;
        impl crate::app::ports::Network for Nothing {
            fn find(&self) -> crate::R<Vec<crate::domain::player::Player>> {
                Err("not searched".into())
            }
            fn resolve(&self, _: &str) -> crate::R<crate::domain::player::Player> {
                Err("not used".into())
            }
        }
        let lead_of: LeadOf = Arc::new(move |sp| Ok((leader_dev.clone(), crate::app::leader::lead(&Nothing, &**sp)?)));
        let mut f = Favourites::start_with(&egui::Context::default(), follower_dev, lead_of);
        let until = Instant::now() + Duration::from_secs(5);
        while f.list.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.list.is_some());
        let _ = follower.player();
        (follower, leader, f)
    }

    #[test]
    fn an_add_from_a_room_that_follows_another_goes_to_the_leaders_queue_and_leaves_its_own_alone() {
        let (follower, leader, mut f) = follower_and_leader();
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        tap(&window, &mut f, frame.pressable[1].center());
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(_)]), "{said:?}");
        assert!(leader.queue_log().iter().any(|l| l.starts_with("insert")), "{:?}", leader.queue_log());
        assert!(follower.queue_log().iter().all(|l| !l.starts_with("insert")), "{:?}", follower.queue_log());
        assert_eq!(follower.queue().len(), 2, "the follower's own queue is untouched");
    }

    /// A panel that has read these two lists from a fake speaker; a list that is `None` is refused.
    fn read_both(favs: Option<Vec<Entry>>, lists: Option<Vec<Entry>>) -> (Arc<FakeSpeaker>, Favourites) {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        match favs {
            Some(l) => sp.put_library(FAVOURITES, l),
            None => sp.refuse_list(FAVOURITES),
        }
        match lists {
            Some(l) => sp.put_library(PLAYLISTS, l),
            None => sp.refuse_list(PLAYLISTS),
        }
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let until = Instant::now() + Duration::from_secs(5);
        while ((f.list.is_none() && f.problem.is_none()) || (f.playlists.is_none() && f.playlists_problem.is_none())) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        (sp, f)
    }

    fn sonos_playlist(n: usize) -> Entry {
        Entry { id: format!("SQ:{n}"), uri: format!("x-rincon-playlist:RINCON_FAKE01400#SQ:{n}"), title: format!("Mix {n}"), ..playlist(n) }
    }

    #[test]
    fn the_sonos_playlists_are_under_their_own_heading_with_play_and_queue() {
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        let at = |w: &str| words.iter().position(|t| t == w).unwrap_or_else(|| panic!("{w}: {words:?}"));
        assert!(at("station 0") < at("sonos playlists") && at("sonos playlists") < at("mix 1") && at("mix 1") < at("mix 2"), "{words:?}");
        // station: play. two playlists: play and queue each. reload
        assert_eq!(frame.pressable.len(), 1 + 4 + 1, "{words:?}");
        assert_eq!(narrow::problem(&frame), None);
        let problems = narrow::everywhere("favourites", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_favourites_show_while_the_playlists_are_still_being_read() {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, vec![radio(0)]);
        sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        let answer = sp.hold_list(PLAYLISTS);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        let wait = |f: &mut Favourites, done: &dyn Fn(&Favourites) -> bool| {
            let until = Instant::now() + Duration::from_secs(5);
            while !done(f) && Instant::now() < until {
                f.drain();
                std::thread::sleep(Duration::from_millis(5));
            }
            done(f)
        };
        assert!(wait(&mut f, &|f| f.list.is_some()), "the favourites wait for nothing");
        assert!(f.playlists.is_none() && f.playlists_problem.is_none());
        drop(answer);
        assert!(wait(&mut f, &|f| f.playlists.is_some()), "and the playlists come after them");
    }

    #[test]
    fn no_sonos_playlists_show_no_heading() {
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), Some(Vec::new()));
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!frame.words.iter().any(|(_, t)| t.eq_ignore_ascii_case("sonos playlists")), "{:?}", frame.words);
    }

    #[test]
    fn a_tap_on_a_sonos_playlist_asks_before_it_replaces_the_queue_and_queue_adds_it_at_the_end() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.fill_queue(3);
        sp.containers_hold(2);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        // the playlist's Play is the first button: with songs in the queue it asks and changes nothing
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let until = Instant::now() + Duration::from_secs(5);
        while f.ask.is_none() && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.ask.is_some());
        assert_eq!(sp.queue().len(), 3);
        // Queue, then add to the queue
        f.close_question();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "add to the queue");
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Mix 1") && note.contains("end of the queue")), "{said:?}");
        assert_eq!(sp.queue().len(), 5);
    }

    #[test]
    fn a_favourites_list_that_cannot_be_read_leaves_the_playlists_and_the_other_way_round() {
        let (_sp, mut f) = read_both(None, Some(vec![sonos_playlist(1)]));
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert!(words.iter().any(|t| t == "mix 1") && words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let words: Vec<String> = frame.words.iter().map(|(_, t)| t.to_lowercase()).collect();
        assert!(words.iter().any(|t| t == "station 0") && words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert_eq!(narrow::problem(&frame), None);
        // both refused: one problem line and one try again, as before
        let (_sp, mut f) = read_both(None, None);
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(frame.pressable.len(), 1, "{:?}", frame.words);
    }
    /// Drain until `done`, for at most five seconds.
    fn wait_until(f: &mut Favourites, done: &dyn Fn(&Favourites) -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while !done(f) && Instant::now() < until {
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        done(f)
    }

    /// The words on the page, lower case.
    fn words_of(f: &mut Favourites) -> Vec<String> {
        let frame = narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        frame.words.iter().map(|(_, t)| t.to_lowercase()).collect()
    }

    /// A speaker that holds the playlists back, with these favourites.
    fn slow_playlists(favs: Vec<Entry>) -> (Arc<FakeSpeaker>, std::sync::mpsc::Sender<()>, Favourites) {
        use crate::app::favourites::PLAYLISTS;
        let sp = Arc::new(FakeSpeaker::new());
        sp.put_library(FAVOURITES, favs);
        sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        let answer = sp.hold_list(PLAYLISTS);
        let mut f = Favourites::start(&egui::Context::default(), sp.clone());
        assert!(wait_until(&mut f, &|f| f.list.is_some()), "the favourites wait for nothing");
        (sp, answer, f)
    }

    #[test]
    fn a_tap_on_play_is_taken_while_the_playlists_are_still_being_read() {
        let (sp, answer, mut f) = slow_playlists(vec![radio(0)]);
        assert!(f.playlists.is_none(), "the playlists are still held back");
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"));
        window.tap(frame.pressable[0].center(), &mut |ui| f.phone_ui(ui, "Den"));
        let said = wait_for_note(&mut f);
        assert!(matches!(said.as_slice(), [Ok(note)] if note.contains("Station 0")), "{said:?}");
        assert!(sp.transport().unwrap().contains("PLAYING"));
        assert!(f.playlists.is_none(), "and they were still not there when it played");
        drop(answer);
        assert!(wait_until(&mut f, &|f| f.playlists.is_some()));
    }

    #[test]
    fn a_reload_while_an_older_read_of_the_playlists_runs_never_ends_with_the_older_answer() {
        use crate::app::favourites::PLAYLISTS;
        let (sp, answer, f) = slow_playlists(vec![radio(0)]);
        // the list changes on the speaker and the page is asked to read it again, while the first read of the playlists is still out
        sp.put_library(PLAYLISTS, vec![sonos_playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let favourite_reads = |sp: &FakeSpeaker| sp.browses().iter().filter(|(id, _, _)| id == FAVOURITES).count();
        let until = Instant::now() + Duration::from_secs(5);
        while favourite_reads(&sp) < 2 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(favourite_reads(&sp), 2, "the reload read the favourites again");
        drop(answer);
        // every answer the page is sent, one by one: a look at the page alone would miss an older one that comes just before the newer
        let mut sent = Vec::new();
        while let Ok(found) = f.list_rx.recv_timeout(if sent.is_empty() { Duration::from_secs(5) } else { Duration::from_millis(200) }) {
            if let Found::Playlists(Ok(l)) = found {
                sent.push(l.into_iter().map(|e| e.title).collect::<Vec<_>>());
            }
        }
        assert_eq!(sent, vec![vec!["Mix 2".to_string()]], "only the newer answer is sent");
    }

    #[test]
    fn a_quiet_line_says_the_playlists_are_coming_the_first_time_and_nothing_after() {
        let (_sp, answer, mut f) = slow_playlists(Vec::new());
        let line = "reading the sonos playlists";
        let words = words_of(&mut f);
        assert!(words.iter().any(|t| t == line), "{words:?}");
        // with no favourites the page still says so, and the line is under it
        assert!(words.iter().any(|t| t.starts_with("no favourites yet")), "{words:?}");
        drop(answer);
        assert!(wait_until(&mut f, &|f| f.playlists.is_some()));
        assert!(!words_of(&mut f).iter().any(|t| t == line), "gone once they are in");
        // a reload keeps what is shown and says nothing
        f.job_tx.send(Job::Reload).unwrap();
        f.drain();
        assert!(!words_of(&mut f).iter().any(|t| t == line));
        // playlists that could not be read are not "being read" either
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        assert!(!words_of(&mut f).iter().any(|t| t == line));
    }

    #[test]
    fn the_quiet_line_has_a_message_in_the_made_up_language() {
        use crate::i18n::tests::in_language;
        let (_sp, answer, mut f) = slow_playlists(vec![radio(0)]);
        in_language("xx", || {
            let words = words_of(&mut f);
            assert!(words.iter().any(|t| t == "xx: reading the sonos playlists"), "{words:?}");
        });
        drop(answer);
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        in_language("xx", || {
            let words = words_of(&mut f);
            assert!(words.iter().any(|t| t.starts_with("xx: can't read the sonos playlists") && t.contains("xx: read the list again")), "{words:?}");
        });
    }

    #[test]
    fn the_line_about_unread_playlists_says_what_to_do_in_the_words_of_the_button() {
        use crate::i18n::tests::in_language;
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), None);
        for language in ["en", "nl"] {
            in_language(language, || {
                let words = words_of(&mut f);
                let button = msg!("window-phone-favourites-reload").to_lowercase();
                let line = words.iter().find(|t| t.starts_with("can't read the sonos") || t.starts_with("kan de sonos")).unwrap_or_else(|| panic!("{words:?}"));
                assert!(line.contains(&button), "{language}: the line names the button {button:?}: {line}");
                assert!(words.contains(&button), "{language}: and the button is there: {words:?}");
            });
        }
    }

    #[test]
    fn stale_favourites_after_a_failed_reload_with_the_playlists_failing_too_show_only_the_favourites_line() {
        use crate::app::favourites::PLAYLISTS;
        let (sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(1)]));
        sp.refuse_list(FAVOURITES);
        sp.refuse_list(PLAYLISTS);
        f.job_tx.send(Job::Reload).unwrap();
        assert!(wait_until(&mut f, &|f| f.problem.is_some() && f.playlists_problem.is_some()));
        let words = words_of(&mut f);
        // what was read stays on the page, with one line about the favourites and none about the playlists
        assert!(words.iter().any(|t| t == "station 0") && words.iter().any(|t| t == "mix 1"), "{words:?}");
        assert!(words.iter().any(|t| t.contains("can't read the favourites")), "{words:?}");
        assert!(!words.iter().any(|t| t.contains("can't read the sonos playlists")), "{words:?}");
    }

    #[test]
    fn a_crash_of_the_thread_that_reads_the_playlists_is_noticed_and_the_window_closing_ends_it() {
        let (list_tx, list_rx) = channel();
        let (job_tx, _job_rx) = channel::<Job>();
        let (_said_tx, said_rx) = channel();
        let mut f = Favourites::from_parts(list_rx, job_tx, said_rx, Arc::new(FakeSpeaker::new()), egui::Context::default());
        let (read_tx, read_rx) = channel();
        // the worker keeps its end of the channel open, so the crash is only known by what the guard sends
        let _worker = list_tx.clone();
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || panic!("a bug")));
        read_tx.send(()).unwrap();
        assert!(handle.join().is_err());
        let mut notes = Vec::new();
        let until = Instant::now() + Duration::from_secs(5);
        while notes.is_empty() && Instant::now() < until {
            notes = f.drain();
        }
        assert!(matches!(notes.as_slice(), [Err(e)] if *e == msg!("window-worker-gone")), "{notes:?}");
        // said once
        assert!(f.drain().is_empty());
        // before there is a list the page says what happened, not that it is still reading
        let words = words_of(&mut f);
        assert!(!words.iter().any(|t| t == &msg!("window-favourites-reading").to_lowercase()), "{words:?}");
        assert!(words.iter().any(|t| t == &msg!("window-worker-gone").to_lowercase()), "{words:?}");
        // and the page doesn't go on saying the playlists are being read
        f.list = Some(vec![radio(0)]);
        assert!(!words_of(&mut f).iter().any(|t| t == "reading the sonos playlists"));
        // and the thread ends when the requests stop coming (the page is gone), without a crash
        let (list_tx, list_rx) = channel();
        let (read_tx, read_rx) = channel();
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || Ok(Vec::new())));
        drop(read_tx);
        assert!(handle.join().is_ok() && list_rx.try_recv().is_err());
        // and when the page stops listening while a read was out
        let (list_tx, list_rx) = channel();
        let (read_tx, read_rx) = channel();
        drop(list_rx);
        let handle = thread::spawn(move || read_playlists_apart(read_rx, list_tx, egui::Context::default(), || Ok(Vec::new())));
        read_tx.send(()).unwrap();
        assert!(handle.join().is_ok());
    }

    #[test]
    fn a_read_of_the_playlists_that_is_asked_for_again_while_it_runs_is_never_sent() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (found_tx, found_rx) = channel();
        let (read_tx, read_rx) = channel();
        let (reads, again) = (AtomicUsize::new(0), std::sync::Mutex::new(Some(read_tx.clone())));
        let handle = thread::spawn(move || {
            read_playlists_apart(read_rx, found_tx, egui::Context::default(), || {
                // the first read is out when the page asks again, and so is a third request behind it
                let n = reads.fetch_add(1, Ordering::SeqCst);
                if let Some(again) = again.lock().unwrap().take() {
                    again.send(()).unwrap();
                    again.send(()).unwrap();
                }
                Ok(vec![Entry { title: format!("read {n}"), ..Default::default() }])
            })
        });
        read_tx.send(()).unwrap();
        drop(read_tx);
        handle.join().unwrap();
        let sent: Vec<String> = found_rx.try_iter().filter_map(|f| match f { Found::Playlists(Ok(l)) => Some(l[0].title.clone()), _ => None }).collect();
        assert_eq!(sent, ["read 1"], "one answer, the newest (two requests behind a slow read are one)");
    }

    // ---- look inside a Sonos playlist, and the filter

    fn song(n: usize) -> Entry {
        Entry { id: format!("S:{n}"), title: format!("Song {n}"), artist: format!("Artist {n}"), uri: format!("x-file-cifs://nas/{n}.mp3"), kind: Kind::Song, ..Default::default() }
    }

    fn draw(window: &narrow::Window, f: &mut Favourites) -> narrow::Frame {
        window.frame(vec![], &mut |ui| f.phone_ui(ui, "Den"))
    }

    /// Draw and drain until `done`, as the window does every frame.
    fn until_seen(window: &narrow::Window, f: &mut Favourites, done: &dyn Fn(&Favourites) -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while !done(f) && Instant::now() < until {
            draw(window, f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        done(f)
    }

    fn songs_are_in(f: &Favourites) -> bool {
        matches!(f.looking.as_ref().map(|l| &l.seen), Some(Seen::Songs(_)))
    }

    fn not_reading(f: &Favourites) -> bool {
        f.looking.as_ref().is_some_and(|l| !matches!(l.seen, Seen::Reading))
    }

    fn words(frame: &narrow::Frame) -> Vec<String> {
        frame.words.iter().map(|(_, t)| t.clone()).collect()
    }

    #[test]
    fn a_tap_on_look_inside_shows_number_title_and_artist_and_changes_nothing() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", (1..=3).map(song).collect());
        sp.fill_queue(2);
        let window = narrow::Window::new();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "look inside");
        assert!(until_seen(&window, &mut f, &songs_are_in));
        let frame = draw(&window, &mut f);
        let w = words(&frame);
        for want in ["1. Song 1", "2. Song 2", "3. Song 3", "artist 2"] {
            assert!(w.iter().any(|t| t.to_lowercase() == want.to_lowercase()), "{want}: {w:?}");
        }
        assert!(w.iter().any(|t| t.contains("3 songs in")), "{w:?}");
        assert_eq!(narrow::problem(&frame), None);
        // read only: the queue is as it was and nothing was played or added
        assert_eq!(sp.queue().len(), 2);
        assert!(sp.queue_log().iter().all(|l| !l.starts_with("insert") && !l.starts_with("play") && !l.starts_with("clear")), "{:?}", sp.queue_log());
        // Close puts the songs away
        tap_word(&window, &mut f, "close the list");
        assert!(f.looking.is_none());
    }

    #[test]
    fn a_favourite_from_a_music_service_has_no_look_inside() {
        let (_sp, mut f) = read_both(Some(vec![playlist(1)]), Some(vec![sonos_playlist(2)]));
        let window = narrow::Window::new();
        // the favourite's Queue word is the first, the Sonos playlist's the second
        let frame = draw(&window, &mut f);
        let queue: Vec<egui::Rect> = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("queue")).map(|(r, _)| *r).collect();
        assert_eq!(queue.len(), 2, "{:?}", words(&frame));
        tap(&window, &mut f, queue[0].center());
        let w = words(&draw(&window, &mut f));
        assert!(w.iter().any(|t| t.eq_ignore_ascii_case("play next")), "{w:?}");
        assert!(!w.iter().any(|t| t.eq_ignore_ascii_case("look inside")), "{w:?}");
    }

    #[test]
    fn a_favourite_that_points_at_a_sonos_playlist_can_be_looked_into() {
        let fav = Entry { id: "FV:2/7".into(), title: "Kitchen mix".into(), uri: "file:///jffs/settings/savedqueues.rsq#1".into(), kind: Kind::Playlist, ..Default::default() };
        let (sp, mut f) = read_both(Some(vec![fav.clone()]), Some(Vec::new()));
        sp.put_library("SQ:1", vec![song(1)]);
        f.start_look(fav);
        let window = narrow::Window::new();
        assert!(until_seen(&window, &mut f, &songs_are_in));
    }

    #[test]
    fn a_slow_speaker_shows_a_reading_line_and_the_page_still_takes_a_tap() {
        let (sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", vec![song(1)]);
        let answer = sp.hold_list("SQ:1");
        let window = narrow::Window::new();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "look inside");
        let frame = draw(&window, &mut f);
        assert!(words(&frame).iter().any(|t| t.to_lowercase().contains("reading the songs in mix 1")), "{:?}", words(&frame));
        // the radio station plays while the songs are still on their way (the page keeps being drawn, so the look is not given up)
        tap_word(&window, &mut f, "play");
        let said = loop {
            draw(&window, &mut f);
            let said = f.drain();
            if !said.is_empty() {
                break said;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(matches!(said.as_slice(), [Ok(_)]), "{said:?}");
        drop(answer);
        assert!(until_seen(&window, &mut f, &songs_are_in));
    }

    #[test]
    fn an_answer_that_comes_late_never_shows_under_another_playlist() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        sp.put_library("SQ:1", vec![song(1)]);
        sp.put_library("SQ:2", vec![Entry { title: "Only in two".into(), ..song(2) }]);
        let slow = sp.hold_list("SQ:1");
        f.start_look(sonos_playlist(1));
        // the person moves on to the second playlist before the first answers
        f.start_look(sonos_playlist(2));
        let window = narrow::Window::new();
        assert!(until_seen(&window, &mut f, &songs_are_in));
        drop(slow);
        std::thread::sleep(Duration::from_millis(100));
        draw(&window, &mut f);
        f.drain();
        let Some(Looking { seen: Seen::Songs(i), .. }) = &f.looking else { panic!("songs") };
        assert_eq!(i.id, "SQ:2");
        assert_eq!(i.songs[0].title, "Only in two");
    }

    #[test]
    fn an_answer_to_an_older_look_that_slips_through_is_dropped_by_its_number() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        sp.put_library("SQ:2", vec![song(2)]);
        f.start_look(sonos_playlist(1));
        f.start_look(sonos_playlist(2));
        let old = Inside { id: "SQ:1".into(), title: "Mix 1".into(), songs: vec![], total: Some(0), left_out: 0, more: false, cut: inside::Cut::Limit };
        let window = narrow::Window::new();
        assert!(until_seen(&window, &mut f, &songs_are_in));
        // the older look answers after the newer one did
        f.look_tx.send(Looked { serial: 1, answer: Ok(old) }).unwrap();
        draw(&window, &mut f);
        f.drain();
        let Some(Looking { seen: Seen::Songs(i), .. }) = &f.looking else { panic!("songs") };
        assert_eq!(i.id, "SQ:2");
    }

    #[test]
    fn leaving_the_page_or_the_room_stops_the_read() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", vec![song(1)]);
        let _slow = sp.hold_list("SQ:1");
        f.start_look(sonos_playlist(1));
        let stop = f.looking.as_ref().unwrap().stop.clone();
        // the page is drawn: it stays
        draw(&narrow::Window::new(), &mut f);
        f.drain();
        assert!(f.looking.is_some() && !stop.load(Ordering::SeqCst));
        // no frame of the page for two turns: the person is on another page
        f.drain();
        f.drain();
        assert!(f.looking.is_none() && stop.load(Ordering::SeqCst));
        // a new room is a new page: the old one stops what it reads when it goes
        let (sp2, mut g) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp2.put_library("SQ:1", vec![song(1)]);
        let _slow2 = sp2.hold_list("SQ:1");
        g.start_look(sonos_playlist(1));
        let stop = g.looking.as_ref().unwrap().stop.clone();
        drop(g);
        assert!(stop.load(Ordering::SeqCst));
    }

    #[test]
    fn an_empty_playlist_a_gone_one_and_a_failed_read_each_say_what_to_do() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        sp.put_library("SQ:1", Vec::new());
        let window = narrow::Window::new();
        f.start_look(sonos_playlist(1));
        assert!(until_seen(&window, &mut f, &not_reading));
        assert!(words(&draw(&window, &mut f)).iter().any(|t| t.contains("has no songs in it") && t.contains("Sonos app")));
        // a playlist that was deleted after the list was read
        f.start_look(sonos_playlist(9));
        assert!(until_seen(&window, &mut f, &not_reading));
        // (its row is gone from the list, so it shows nothing: what it found is what a row would say)
        let Some(Looking { seen: Seen::Failed(why), .. }) = &f.looking else { panic!("failed") };
        assert!(why.contains("not on the speaker any more") && why.contains("Press 'Read the list again'") && !why.contains("sonostune"), "{why}");
        // a speaker that says no
        sp.refuse_list("SQ:2");
        f.start_look(sonos_playlist(2));
        assert!(until_seen(&window, &mut f, &not_reading));
        let frame = draw(&window, &mut f);
        let w = words(&frame);
        assert!(w.iter().any(|t| t.contains("Try again in a moment")), "{w:?}");
        assert!(w.iter().any(|t| t.eq_ignore_ascii_case("try again")), "{w:?}");
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn a_part_of_a_long_playlist_says_it_is_only_the_first_part() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", (1..=3).map(song).collect());
        let window = narrow::Window::new();
        f.start_look(sonos_playlist(1));
        assert!(until_seen(&window, &mut f, &songs_are_in));
        // (what the read does with a long one is tested with the use case: here, what the page says about a part)
        let Some(Looking { seen: Seen::Songs(i), .. }) = f.looking.as_mut() else { panic!("songs") };
        (i.total, i.more) = (Some(520), true);
        let w = words(&draw(&window, &mut f));
        assert!(w.iter().any(|t| t.contains("Showing the first 3 of 520 songs")), "{w:?}");
    }

    fn many(n: usize) -> Vec<Entry> {
        (1..=n).map(|i| Entry { title: if i == 3 { "Café Del Mar".into() } else { format!("Station {i}") }, ..radio(i) }).collect()
    }

    #[test]
    fn the_filter_is_there_only_when_the_lists_are_long() {
        let (_sp, mut f) = read_both(Some(many(inside::FILTER_FROM - 3)), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        let w = words(&narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
        assert!(!w.iter().any(|t| t.contains("filter by name")), "{w:?}");
        let (_sp, mut g) = read_both(Some(many(inside::FILTER_FROM - 2)), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        let w = words(&narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| g.phone_ui(ui, "Den")));
        assert!(w.iter().any(|t| t.contains("filter by name")), "{w:?}");
    }

    #[test]
    fn typing_narrows_both_lists_by_name_and_clearing_brings_them_back() {
        let (_sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1), Entry { title: "Night shift".into(), ..sonos_playlist(2) }]));
        let window = narrow::Window::new();
        let at = word_at(&window, &mut f, "filter by name");
        tap(&window, &mut f, at);
        window.frame(vec![egui::Event::Text("NIGHT".into())], &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(f.query, "NIGHT");
        let w = words(&narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
        assert!(w.iter().any(|t| t == "Night shift") && !w.iter().any(|t| t.starts_with("Station") || t == "Mix 1"), "{w:?}");
        // the heading stays for the list that still has a match, and the playlist keeps its Queue word
        assert!(w.iter().any(|t| t.eq_ignore_ascii_case("sonos playlists")), "{w:?}");
        // an accent-free capital letter finds the lowercase name
        f.query = "cAFé".into();
        let w = words(&narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
        assert!(w.iter().any(|t| t == "Café Del Mar") && !w.iter().any(|t| t == "Station 1"), "{w:?}");
        assert!(!w.iter().any(|t| t.eq_ignore_ascii_case("sonos playlists")), "no playlist matches, so no heading: {w:?}");
        tap_word(&window, &mut f, "clear the filter");
        assert!(f.query.is_empty());
        let w = words(&narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
        assert!(w.iter().any(|t| t == "Station 1") && w.iter().any(|t| t == "Mix 1"), "{w:?}");
    }

    #[test]
    fn nothing_matching_says_so_and_offers_to_clear() {
        let (_sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1)]));
        f.query = "zzz".into();
        let window = narrow::Window::new();
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let w = words(&frame);
        assert!(w.iter().any(|t| t == "Nothing has \"zzz\" in its name."), "{w:?}");
        assert_eq!(w.iter().filter(|t| t.eq_ignore_ascii_case("clear the filter")).count(), 1, "{w:?}");
        assert!(!w.iter().any(|t| t.starts_with("Station")), "{w:?}");
        assert_eq!(narrow::problem(&frame), None);
        // while a list is still being read, a typed word says nothing is missing
    }

    #[test]
    fn a_narrowed_list_keeps_the_numbers_of_the_whole_one() {
        let list = many(10);
        let found = inside::narrowed(&list, "station 1");
        // Station 1 and Station 10: their places in the whole list
        assert_eq!(found.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 10]);
        // and `play --favourite` picks by that number from the same list
        assert_eq!(crate::domain::library::pick(&list, "favourite", "10").unwrap().title, found[1].1.title);
    }

    #[test]
    fn the_songs_and_the_filter_fit_at_every_size_in_english_and_dutch() {
        let (sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        sp.put_library("SQ:1", vec![Entry { title: "A song with a very long title that goes on and on across the whole screen and then some more".into(), artist: "An artist with a long name as well, to be sure".into(), ..song(1) }, song(2)]);
        let window = narrow::Window::new();
        f.start_look(sonos_playlist(1));
        assert!(until_seen(&window, &mut f, &songs_are_in));
        let problems = narrow::everywhere("favourites with songs", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        f.query = "mix".into();
        let problems = narrow::everywhere("favourites narrowed", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        f.query = "zzz".into();
        let problems = narrow::everywhere("favourites with no match", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        // the open row with all three actions, a failed read and an empty one
        f.query.clear();
        f.open = Some(("SQ:2".into(), "x-rincon-playlist:RINCON_FAKE01400#SQ:2".into()));
        let problems = narrow::everywhere("the actions with Look inside", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        sp.put_library("SQ:2", Vec::new());
        f.start_look(sonos_playlist(2));
        assert!(until_seen(&window, &mut f, &not_reading));
        let problems = narrow::everywhere("an empty playlist", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        sp.refuse_list("SQ:2");
        f.start_look(sonos_playlist(2));
        assert!(until_seen(&window, &mut f, &not_reading));
        let problems = narrow::everywhere("a failed read", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_new_texts_have_a_made_up_language_version() {
        crate::i18n::tests::in_language("xx", || {
            let (sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1)]));
            sp.put_library("SQ:1", vec![song(1)]);
            f.start_look(sonos_playlist(1));
            assert!(until_seen(&narrow::Window::new(), &mut f, &songs_are_in));
            f.query = "zzz".into();
            let w = words(&narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
            assert!(w.iter().any(|t| t.to_lowercase().starts_with("xx: nothing has")), "{w:?}");
            f.query.clear();
            let w = words(&narrow::settled(&narrow::Window::new(), narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")));
            assert!(w.iter().any(|t| t.to_lowercase().starts_with("xx: 1. song 1")), "{w:?}");
        });
    }

    /// A page with a playlist whose songs are open, `n` songs long.
    fn open_playlist(n: usize) -> (Arc<FakeSpeaker>, Favourites, narrow::Window) {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1), sonos_playlist(2)]));
        sp.put_library("SQ:1", (1..=n).map(song).collect());
        let window = narrow::Window::new();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "look inside");
        assert!(until_seen(&window, &mut f, &songs_are_in));
        (sp, f, window)
    }

    fn settled_words(window: &narrow::Window, f: &mut Favourites) -> Vec<String> {
        words(&narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")))
    }

    /// How many songs are on the page (a line like "7. Song 7").
    fn song_lines(w: &[String]) -> usize {
        w.iter().filter(|t| t.split_once(". Song ").is_some_and(|(a, b)| a.parse::<usize>().is_ok() && b.parse::<usize>().is_ok())).count()
    }

    fn y_of(frame: &narrow::Frame, text: &str) -> f32 {
        frame.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(text)).unwrap_or_else(|| panic!("{text}: {:?}", frame.words)).0.top()
    }

    #[test]
    fn close_sits_right_under_the_heading_above_the_songs() {
        let (_sp, mut f, window) = open_playlist(120);
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let (heading, close, first) = (y_of(&frame, "120 songs in \"Mix 1\":"), y_of(&frame, "close the list"), y_of(&frame, "1. Song 1"));
        assert!(heading < close && close < first, "{heading} {close} {first}");
        assert!(first - heading < 120.0, "Close is within a screen of the top of the list: {heading} {first}");
        // the same while it is read, when it failed and when it is empty
        let reading = Looking { seen: Seen::Reading, ..f.looking.take().unwrap() };
        f.looking = Some(reading);
        assert!(settled_words(&window, &mut f).iter().any(|t| t.eq_ignore_ascii_case("close the list")));
    }

    #[test]
    fn the_songs_come_in_parts_of_fifty_with_a_count_and_show_more_adds_the_next_part() {
        let (_sp, mut f, window) = open_playlist(120);
        let w = settled_words(&window, &mut f);
        assert_eq!(song_lines(&w), 50, "{w:?}");
        assert!(w.iter().any(|t| t == "50. Song 50") && !w.iter().any(|t| t == "51. Song 51"));
        assert!(w.iter().any(|t| t == "50 of 120 songs shown"), "{w:?}");
        tap_word(&window, &mut f, "show more songs");
        let w = settled_words(&window, &mut f);
        assert_eq!(song_lines(&w), 100, "{w:?}");
        assert!(w.iter().any(|t| t == "100 of 120 songs shown"), "{w:?}");
        tap_word(&window, &mut f, "show more songs");
        let w = settled_words(&window, &mut f);
        assert_eq!(song_lines(&w), 120);
        assert!(w.iter().any(|t| t == "120 of 120 songs shown"), "{w:?}");
        assert!(!w.iter().any(|t| t.eq_ignore_ascii_case("show more songs")), "nothing left to show: {w:?}");
        // a playlist of fifty or fewer has no count and no button
        let (_sp, mut g, window) = open_playlist(50);
        let w = settled_words(&window, &mut g);
        assert_eq!(song_lines(&w), 50);
        assert!(!w.iter().any(|t| t.contains("songs shown") || t.eq_ignore_ascii_case("show more songs")), "{w:?}");
    }

    #[test]
    fn a_new_look_starts_again_at_fifty() {
        let (_sp, mut f, window) = open_playlist(120);
        tap_word(&window, &mut f, "show more songs");
        assert_eq!(song_lines(&settled_words(&window, &mut f)), 100);
        tap_word(&window, &mut f, "close the list");
        tap_word(&window, &mut f, "look inside");
        assert!(until_seen(&window, &mut f, &songs_are_in));
        assert_eq!(song_lines(&settled_words(&window, &mut f)), 50);
    }

    #[test]
    fn a_second_tap_on_queue_closes_the_songs_with_the_actions_and_stops_the_read() {
        let (_sp, mut f, window) = open_playlist(120);
        let stop = f.looking.as_ref().unwrap().stop.clone();
        tap_word(&window, &mut f, "queue");
        assert!(f.open.is_none() && f.looking.is_none(), "the songs go with the actions");
        assert!(stop.load(Ordering::SeqCst), "and its read is no longer wanted");
        let w = settled_words(&window, &mut f);
        assert!(!w.iter().any(|t| t.eq_ignore_ascii_case("close the list") || t.starts_with("1. Song")), "{w:?}");
        // Queue again opens the actions, and the songs are not back: Look inside is offered again
        tap_word(&window, &mut f, "queue");
        assert!(f.open.is_some() && f.looking.is_none());
        assert!(settled_words(&window, &mut f).iter().any(|t| t.eq_ignore_ascii_case("look inside")));
    }

    #[test]
    fn opening_another_row_closes_the_songs_of_the_first() {
        let (_sp, mut f, window) = open_playlist(5);
        let stop = f.looking.as_ref().unwrap().stop.clone();
        let second = {
            let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
            frame.words.iter().rfind(|(_, t)| t.eq_ignore_ascii_case("queue")).unwrap().0.center()
        };
        tap(&window, &mut f, second);
        assert_eq!(f.open.as_ref().map(|k| k.0.as_str()), Some("SQ:2"));
        assert!(f.looking.is_none() && stop.load(Ordering::SeqCst));
    }

    #[test]
    fn adding_to_the_queue_closes_the_row_and_the_songs() {
        let (_sp, mut f, window) = open_playlist(5);
        tap_word(&window, &mut f, "add to the queue");
        let until = Instant::now() + Duration::from_secs(5);
        while f.open.is_some() && Instant::now() < until {
            draw(&window, &mut f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.open.is_none() && f.looking.is_none(), "{:?}", f.open);
    }

    #[test]
    fn closing_the_songs_scrolls_the_row_back_into_view_once() {
        // more rows under the open one, so the page is still long when the songs are gone (a short page would be pulled back by itself)
        let (sp, mut f) = read_both(Some(Vec::new()), Some((1..=30).map(sonos_playlist).collect()));
        sp.put_library("SQ:1", (1..=120).map(song).collect());
        let window = narrow::Window::new();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "look inside");
        assert!(until_seen(&window, &mut f, &songs_are_in));
        window.context().global_style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        let page = |f: &mut Favourites, offset: Option<f32>, events: Vec<egui::Event>| {
            window.frame_in(360.0, 640.0, events, &mut |ui| {
                let mut area = egui::ScrollArea::vertical().id_salt("page");
                if let Some(o) = offset {
                    area = area.vertical_scroll_offset(o);
                }
                area.show(ui, |ui| f.phone_ui(ui, "Den"));
            })
        };
        let top = page(&mut f, Some(0.0), vec![]);
        let row = top.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("queue")).unwrap().0;
        // scrolled so that the row's name is just out of sight and Close is still in view
        let offset = row.bottom() + 6.0;
        let seen = page(&mut f, Some(offset), vec![]);
        let close = seen.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("close the list")).unwrap().0;
        assert!(close.top() > 0.0 && close.bottom() < 640.0, "Close is in view: {close:?}");
        assert!(seen.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("queue")).unwrap().0.bottom() < 0.0, "the row is out of sight");
        let at = close.center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        page(&mut f, None, vec![egui::Event::PointerMoved(at)]);
        page(&mut f, None, vec![button(true)]);
        page(&mut f, None, vec![button(false)]);
        assert!(f.looking.is_none() && f.bring.is_some(), "closed, and the row is to be brought into view");
        let mut last = page(&mut f, None, vec![]);
        for _ in 0..2 {
            last = page(&mut f, None, vec![]);
        }
        let queue = last.words.iter().find(|(_, t)| t.eq_ignore_ascii_case("queue")).unwrap().0;
        assert!(queue.top() >= 0.0 && queue.bottom() <= 640.0, "the row is in view again: {queue:?}");
        assert!(f.bring.is_none(), "once");
    }

    #[test]
    fn a_typed_filter_keeps_its_box_and_its_clear_action_when_the_list_gets_short() {
        let (_sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1)]));
        let window = narrow::Window::new();
        f.query = "Station".into();
        assert!(settled_words(&window, &mut f).iter().any(|t| t.eq_ignore_ascii_case("clear the filter")));
        // a new reading brings fewer than ten in all: the box stays while something is typed in it
        f.list = Some(many(3));
        f.playlists = Some(vec![sonos_playlist(1)]);
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let w = words(&frame);
        assert!(w.iter().any(|t| t == "Station"), "the typed text is still in the box: {w:?}");
        assert!(w.iter().any(|t| t.eq_ignore_ascii_case("clear the filter")), "{w:?}");
        tap_word(&window, &mut f, "clear the filter");
        // cleared, and short: the box goes
        let w = settled_words(&window, &mut f);
        assert!(!w.iter().any(|t| t.contains("filter by name") || t.eq_ignore_ascii_case("clear the filter")), "{w:?}");
    }

    #[test]
    fn a_name_without_accents_finds_the_one_with_them_in_the_window() {
        let (_sp, mut f) = read_both(Some(many(10)), Some(vec![sonos_playlist(1)]));
        f.query = "CAFE".into();
        let w = settled_words(&narrow::Window::new(), &mut f);
        assert!(w.iter().any(|t| t == "Café Del Mar") && !w.iter().any(|t| t == "Station 1"), "{w:?}");
    }

    #[test]
    fn a_later_part_that_could_not_be_read_shows_the_songs_read_with_a_note() {
        let (sp, mut f) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", (1..=250).map(song).collect());
        sp.list_at_most(100);
        sp.cut_list("SQ:1", 100, true);
        let window = narrow::Window::new();
        tap_word(&window, &mut f, "queue");
        tap_word(&window, &mut f, "look inside");
        assert!(until_seen(&window, &mut f, &songs_are_in));
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let w = words(&frame);
        assert_eq!(song_lines(&w), 50, "{w:?}");
        assert!(w.iter().any(|t| t.contains("Showing 100 of 250 songs") && t.contains("couldn't be read") && t.contains("Try again")), "{w:?}");
        assert_eq!(narrow::problem(&frame), None);
        // a first part that fails is an error with a try again, no songs
        let (sp, mut g) = read_both(Some(Vec::new()), Some(vec![sonos_playlist(1)]));
        sp.put_library("SQ:1", (1..=250).map(song).collect());
        sp.cut_list("SQ:1", 0, true);
        tap_word(&window, &mut g, "queue");
        tap_word(&window, &mut g, "look inside");
        assert!(until_seen(&window, &mut g, &not_reading));
        let w = settled_words(&window, &mut g);
        assert!(w.iter().any(|t| t.eq_ignore_ascii_case("try again")) && song_lines(&w) == 0, "{w:?}");
    }

    /// What a frame costs with everything shown: not asserted, run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn what_a_frame_costs_with_five_hundred_songs() {
        let (_sp, mut f, window) = open_playlist(500);
        // a window tall enough for all of it, so every song is laid out and drawn
        let tall = |f: &mut Favourites| window.frame_in(360.0, 60000.0, vec![], &mut |ui| f.phone_ui(ui, "Den"));
        let time = |f: &mut Favourites| {
            tall(f);
            let t = Instant::now();
            for _ in 0..20 {
                tall(f);
            }
            t.elapsed() / 20
        };
        let first = time(&mut f);
        f.looking.as_mut().unwrap().shown = 500;
        assert_eq!(song_lines(&words(&tall(&mut f))), 500);
        let all = time(&mut f);
        eprintln!("FRAME 50 songs: {first:?}, 500 songs: {all:?}");
    }

    #[test]
    fn a_filter_that_hides_the_open_row_and_is_then_cleared_shows_the_songs_again_under_the_same_row() {
        let (_sp, mut f, window) = open_playlist(3);
        let rows_with_songs = |w: &[String]| (w.iter().filter(|t| *t == "1. Song 1").count(), w.iter().filter(|t| t.eq_ignore_ascii_case("close the list")).count());
        assert_eq!(rows_with_songs(&settled_words(&window, &mut f)), (1, 1));
        // nothing matches: the open row is gone from the page, and its songs with it
        f.query = "zzz".into();
        let w = settled_words(&window, &mut f);
        assert_eq!(rows_with_songs(&w), (0, 0), "{w:?}");
        assert!(f.open.is_some() && f.looking.is_some(), "the row is hidden, not closed");
        // another playlist matches: the songs do not land under it
        f.query = "mix 2".into();
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let w = words(&frame);
        assert!(w.iter().any(|t| t == "Mix 2") && !w.iter().any(|t| t == "Mix 1"), "{w:?}");
        assert_eq!(rows_with_songs(&w), (0, 0), "{w:?}");
        assert!(!w.iter().any(|t| t.eq_ignore_ascii_case("play next")), "the other row is not open: {w:?}");
        // cleared: the songs are back under Mix 1 and under nothing else
        f.query.clear();
        let frame = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let w = words(&frame);
        assert_eq!(rows_with_songs(&w), (1, 1), "{w:?}");
        assert_eq!(w.iter().filter(|t| t.eq_ignore_ascii_case("play next")).count(), 1, "only the open row has its actions: {w:?}");
        let (mix1, mix2, songs) = (y_of(&frame, "Mix 1"), y_of(&frame, "Mix 2"), y_of(&frame, "1. Song 1"));
        assert!(mix1 < songs && songs < mix2, "the songs sit between Mix 1 and Mix 2: {mix1} {songs} {mix2}");
    }

    #[test]
    fn a_reload_that_no_longer_has_the_open_playlist_closes_the_look_and_stops_its_read() {
        let (sp, mut f, window) = open_playlist(3);
        let stop = f.looking.as_ref().unwrap().stop.clone();
        // a reload that still has it changes nothing
        f.job_tx.send(Job::Reload).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        let playlist_reads = |sp: &FakeSpeaker| sp.browses().iter().filter(|(id, _, _)| id == crate::app::favourites::PLAYLISTS).count();
        while playlist_reads(&sp) < 2 && Instant::now() < until {
            draw(&window, &mut f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        draw(&window, &mut f);
        f.drain();
        assert!(f.open.is_some(), "open");
        assert!(f.looking.is_some(), "looking");
        assert!(!stop.load(Ordering::SeqCst), "stop");
        // the playlist is deleted on the speaker, and the list is read again
        sp.put_library(crate::app::favourites::PLAYLISTS, vec![sonos_playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while f.open.is_some() && Instant::now() < until {
            draw(&window, &mut f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.open.is_none() && f.looking.is_none(), "the row is gone, so is the look");
        assert!(stop.load(Ordering::SeqCst), "the read was told to stop");
        let w = settled_words(&window, &mut f);
        assert!(w.iter().any(|t| t == "Mix 2") && song_lines(&w) == 0 && !w.iter().any(|t| t.eq_ignore_ascii_case("close the list")), "{w:?}");
    }

    // ---- deleting a Sonos playlist ----

    use crate::app::favourites::PLAYLISTS;

    /// A page with the favourites and these Sonos playlists read, and the row of the first playlist open.
    /// A page with one playlist whose worker is gone: nobody takes its jobs. `list_tx` still speaks for the worker's guard.
    fn page_without_a_worker() -> (Sender<Found>, Sender<Said>, Favourites) {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        drop(job_rx);
        let mut f = Favourites::from_parts(list_rx, job_tx, said_rx, Arc::new(FakeSpeaker::new()), egui::Context::default());
        f.list = Some(Vec::new());
        f.playlists = Some(vec![sonos_playlist(1)]);
        open_row(&mut f, 1);
        (list_tx, said_tx, f)
    }

    #[test]
    fn how_a_delete_ended_is_said_also_when_the_thread_that_reads_the_playlists_is_gone() {
        let doomed = || Doomed::of(&sonos_playlist(1), 1).unwrap();
        let (_list_tx, said_tx, mut f) = page_without_a_worker();
        let (read_tx, read_rx) = channel();
        drop(read_rx);
        f.deleting = Some(doomed());
        tell_deleted(&said_tx, &read_tx, doomed(), Outcome::Done("gone".into()));
        f.drain();
        assert_eq!((f.report.as_deref(), f.deleting.is_none()), (Some("gone"), true));
        // with that thread there, it is asked to read again only when the list may have changed
        let (read_tx, read_rx) = channel();
        tell_deleted(&said_tx, &read_tx, doomed(), Outcome::SaidNo);
        assert!(read_rx.try_recv().is_err());
        tell_deleted(&said_tx, &read_tx, doomed(), Outcome::Changed);
        assert!(read_rx.try_recv().is_ok());
    }

    #[test]
    fn a_worker_that_stops_in_the_middle_of_a_delete_frees_the_page_and_says_so() {
        let (list_tx, _said_tx, mut f) = page_without_a_worker();
        f.deleting = Some(Doomed::of(&sonos_playlist(1), 1).unwrap());
        assert!(f.drain().is_empty() && f.deleting.is_some(), "still on its way");
        list_tx.send(Found::Died).unwrap();
        let notes = f.drain();
        assert!(matches!(notes.as_slice(), [Err(e)] if *e == msg!("window-worker-gone")), "{notes:?}");
        assert!(f.deleting.is_none(), "the actions are not dimmed for good");
    }

    #[test]
    fn a_job_that_nobody_takes_does_not_dim_the_page_for_good() {
        let (_list_tx, _said_tx, mut f) = page_without_a_worker();
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        answer(&window, &mut f, "delete");
        assert!(f.deleting.is_none());
        assert_eq!(f.report, Some(msg!("window-worker-gone")), "and the page says why nothing happened");
        tap_word(&window, &mut f, "add to the queue");
        assert!(f.adding.is_none());
    }

    #[test]
    fn how_a_delete_ended_is_scrolled_into_view_once() {
        let (_sp, mut f) = deletable(30);
        let window = narrow::Window::new();
        window.context().global_style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        let page = |f: &mut Favourites, offset: Option<f32>| {
            window.frame_in(360.0, 640.0, vec![], &mut |ui| {
                let mut area = egui::ScrollArea::vertical().id_salt("page");
                if let Some(o) = offset {
                    area = area.vertical_scroll_offset(o);
                }
                area.show(ui, |ui| f.phone_ui(ui, "Den"));
            })
        };
        page(&mut f, Some(900.0));
        f.deleted(&Doomed::of(&sonos_playlist(20), 20).unwrap(), &Outcome::SaidNo);
        let line = |seen: &narrow::Frame| seen.words.iter().find(|(_, t)| t.contains("said no")).map(|(r, _)| *r);
        page(&mut f, None);
        page(&mut f, None);
        let at = line(&page(&mut f, None)).expect("the page says it");
        assert!(at.top() >= 0.0 && at.bottom() <= 640.0, "in view: {at:?}");
        // once: scrolling down again is left alone
        page(&mut f, Some(900.0));
        page(&mut f, None);
        assert!(line(&page(&mut f, None)).is_none_or(|r| r.bottom() < 0.0), "the page does not jump back");
    }

    fn deletable(n: usize) -> (Arc<FakeSpeaker>, Favourites) {
        let (sp, mut f) = read_both(Some(vec![radio(0)]), Some((1..=n).map(sonos_playlist).collect()));
        f.open = Some((sonos_playlist(1).id, sonos_playlist(1).uri));
        (sp, f)
    }

    fn open_row(f: &mut Favourites, n: usize) {
        f.open = Some((sonos_playlist(n).id, sonos_playlist(n).uri));
    }

    /// Press Delete under the open playlist and say if the question is up.
    fn press_delete_action(window: &narrow::Window, f: &mut Favourites) -> bool {
        tap_word(window, f, "delete playlist");
        narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        f.question_open()
    }

    /// Answer the question with the word on the answer (Delete or Keep).
    fn answer(window: &narrow::Window, f: &mut Favourites, word: &str) {
        let at = word_at(window, f, word);
        tap(window, f, at);
    }

    fn wait_for_report(f: &mut Favourites) -> String {
        assert!(wait_until(f, &|f| f.report.is_some()), "the page said nothing");
        f.report.clone().unwrap()
    }

    #[test]
    fn delete_is_offered_under_a_real_sonos_playlist_and_nowhere_else() {
        let pointer = Entry { id: "FV:2/7".into(), title: "Pointer".into(), uri: "x-rincon-playlist:RINCON_1#SQ:3".into(), kind: Kind::Playlist, ..Default::default() };
        let (_sp, mut f) = read_both(Some(vec![playlist(1), pointer.clone(), radio(0)]), Some(vec![sonos_playlist(1)]));
        let window = narrow::Window::new();
        // a service's playlist and a favourite that points at a Sonos playlist (it can be looked into) have no Delete; the playlist itself has
        for (e, delete, look) in [(playlist(1), false, false), (pointer, false, true), (sonos_playlist(1), true, true)] {
            f.open = Some((e.id.clone(), e.uri.clone()));
            let words = settled_words(&window, &mut f);
            assert!(words.iter().any(|t| t.eq_ignore_ascii_case("add to the queue")), "its actions are open: {words:?}");
            assert_eq!(words.iter().any(|t| t.eq_ignore_ascii_case("delete playlist")), delete, "{}: {words:?}", e.title);
            assert_eq!(words.iter().any(|t| t.eq_ignore_ascii_case("look inside")), look, "{}: {words:?}", e.title);
        }
        // a favourite is never made into a playlist to delete, not even with the id of one in its address
        assert!(Doomed::of(&radio(0), 1).is_err());
    }

    #[test]
    fn delete_asks_first_with_keep_first_and_nothing_is_sent_until_delete() {
        let (sp, mut f) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f), "it asks");
        let asked = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(asked.text.contains("Delete the playlist?") && asked.text.contains("Mix 1") && asked.text.contains("can't be put back"), "{}", asked.text);
        let keep = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("keep")).expect("Keep");
        let yes = asked.words.iter().position(|(_, t)| t.eq_ignore_ascii_case("delete")).expect("Delete");
        assert!(keep < yes, "the safe answer comes first");
        assert_eq!(narrow::problem(&asked), None);
        assert!(sp.destroyed().is_empty(), "nothing is sent while it is asked");
        // Keep closes it and changes nothing
        answer(&window, &mut f, "keep");
        assert!(!f.question_open() && f.deleting.is_none() && f.confirm.is_none());
        std::thread::sleep(Duration::from_millis(50));
        assert!(sp.destroyed().is_empty());
        // asked again, and Delete sends it
        assert!(press_delete_action(&window, &mut f));
        answer(&window, &mut f, "delete");
        let said = wait_for_report(&mut f);
        assert_eq!(said, "Deleted the Sonos playlist \"Mix 1\".");
        assert_eq!(sp.destroyed(), ["SQ:1"]);
        assert!(f.deleting.is_none() && !f.question_open());
        assert!(f.open.is_none(), "the row of a playlist that is gone is closed");
        // the list is read again: the page shows the truth
        assert!(wait_until(&mut f, &|f| f.playlists.as_ref().is_some_and(|l| l.len() == 1)));
        let words = words_of(&mut f);
        assert!(words.iter().any(|t| t == "mix 2") && !words.iter().any(|t| t == "mix 1") && words.iter().any(|t| t.contains("deleted the sonos playlist")), "{words:?}");
    }

    #[test]
    fn the_question_starts_from_the_entry_that_was_tapped_by_its_id() {
        // two playlists with one name: the one under the open row is the one that goes
        let twin = |n: usize| Entry { title: "Mix".into(), ..sonos_playlist(n) };
        let (sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![twin(1), twin(2)]));
        open_row(&mut f, 2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        assert_eq!(f.confirm.as_ref().map(|c| (c.doomed.id.as_str(), c.doomed.number)), Some(("SQ:2", 2)));
        answer(&window, &mut f, "delete");
        wait_for_report(&mut f);
        assert_eq!(sp.destroyed(), ["SQ:2"]);
    }

    /// The tap on Delete under the playlist is not where Delete is in the question, so a double tap cannot confirm.
    #[test]
    fn the_answer_delete_is_not_where_the_first_tap_was() {
        use crate::i18n::tests::in_language;
        for language in ["en", "nl"] {
            in_language(language, || {
                let delete_action = msg!("window-playlist-delete");
                let yes = msg!("window-playlist-delete-yes");
                for (width, zoom, points) in narrow::sizes() {
                    if points >= crate::ui::gui::phone::PHONE_MAX_WIDTH {
                        continue;
                    }
                    let (_sp, mut f) = deletable(2);
                    let window = narrow::Window::sized(zoom);
                    let page = narrow::settled(&window, points, &mut |ui| f.phone_ui(ui, "Den"));
                    let tapped = page.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&delete_action)).unwrap_or_else(|| panic!("{language} {width}: {:?}", page.words)).0.center();
                    // a tap in a window of this width (`Window::tap` draws at 360)
                    let button = |pressed| egui::Event::PointerButton { pos: tapped, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                    for events in [vec![egui::Event::PointerMoved(tapped)], vec![button(true)], vec![button(false)], vec![]] {
                        window.frame_at(points, events, &mut |ui| f.phone_ui(ui, "Den"));
                    }
                    let asked = narrow::settled(&window, points, &mut |ui| f.phone_ui(ui, "Den"));
                    assert!(f.question_open(), "{language} {width}: tapped {tapped:?}: {:?}", page.words);
                    let at = asked.words.iter().find(|(_, t)| t.eq_ignore_ascii_case(&yes)).unwrap_or_else(|| panic!("{language} {width}: {:?}", asked.words)).0.center();
                    assert!(at.distance(tapped) > ECHO_POINTS, "{language} {width} (text size {zoom}): Delete at {at:?}, the tap was at {tapped:?}");
                }
            });
        }
    }

    #[test]
    fn a_yes_that_is_the_second_half_of_the_tap_that_opened_the_question_is_no_answer() {
        let at = egui::pos2(100.0, 200.0);
        assert!(echo(Some((5.0, at)), 5.1, Some(egui::pos2(110.0, 205.0))), "the same place, a moment later");
        assert!(!echo(Some((5.0, at)), 6.0, Some(at)), "a person who read the question and pressed Delete");
        assert!(!echo(Some((5.0, at)), 5.1, Some(egui::pos2(100.0, 300.0))), "somewhere else");
        assert!(!echo(None, 5.1, Some(at)) && !echo(Some((5.0, at)), 5.1, None), "no place known: a key");
        // through the page: a press on Delete in the question right where the first tap was changes nothing and the question stays
        let (sp, mut f) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        let at = word_at(&window, &mut f, "delete");
        let now = window.context().input(|i| i.time);
        f.confirm.as_mut().unwrap().origin = Some((now, at));
        tap(&window, &mut f, at);
        narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.question_open() && f.deleting.is_none(), "the question is still up");
        std::thread::sleep(Duration::from_millis(50));
        assert!(sp.destroyed().is_empty(), "nothing was sent");
        // pressed again later, it deletes
        f.confirm.as_mut().unwrap().origin = Some((now - 10.0, at));
        tap(&window, &mut f, at);
        wait_for_report(&mut f);
        assert_eq!(sp.destroyed(), ["SQ:1"]);
    }

    #[test]
    fn one_delete_at_a_time_and_a_double_tap_sends_it_once() {
        let (sp, mut f) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        // the speaker takes its time
        let wait = sp.hold_list(PLAYLISTS);
        answer(&window, &mut f, "delete");
        assert!(f.deleting.is_some() && !f.question_open(), "it is on its way");
        let busy = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(busy.text.contains("Deleting Mix 1."), "the open row says so: {}", busy.text);
        // the Queue words take no press while it works (the same switch dims the actions under the open row)
        let ready = { let (_sp, mut idle) = deletable(2); narrow::settled(&window, narrow::WIDTH, &mut |ui| idle.phone_ui(ui, "Den")) };
        assert!(busy.pressable.len() + 2 <= ready.pressable.len(), "dimmed (the Queue words): {} presses against {}", busy.pressable.len(), ready.pressable.len());
        // another tap on Delete, and a delete asked for another playlist, do nothing
        tap_word(&window, &mut f, "delete playlist");
        f.ask_delete(&sonos_playlist(2), None);
        f.job_tx.send(Job::Reload).unwrap();
        assert!(!f.question_open() && f.confirm.is_none(), "no second question");
        drop(wait);
        let said = wait_for_report(&mut f);
        assert!(said.starts_with("Deleted"), "{said}");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(sp.destroyed(), ["SQ:1"], "sent once");
        // free again
        f.drain();
        open_row(&mut f, 2);
        assert!(press_delete_action(&window, &mut f), "the next one can be asked");
    }

    #[test]
    fn the_songs_of_the_playlist_are_closed_when_it_is_deleted_and_stay_for_keep() {
        let song = |n: usize| inside::Song { number: n, title: format!("Song {n}"), artist: String::new(), album: String::new() };
        let looking = |stop: &Arc<AtomicBool>| Looking { key: (sonos_playlist(1).id, sonos_playlist(1).uri), title: "Mix 1".into(), serial: 1, stop: stop.clone(), seen: Seen::Songs(Inside { id: "SQ:1".into(), title: "Mix 1".into(), songs: vec![song(1)], total: Some(1), left_out: 0, more: false, cut: inside::Cut::Limit }), shown: inside::SHOW };
        let (_sp, mut f) = deletable(2);
        let stop = Arc::new(AtomicBool::new(false));
        f.looking = Some(looking(&stop));
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f), "Delete is there with the songs open");
        answer(&window, &mut f, "keep");
        assert!(f.looking.is_some() && !stop.load(Ordering::SeqCst), "Keep leaves the songs");
        assert!(press_delete_action(&window, &mut f));
        answer(&window, &mut f, "delete");
        assert!(f.looking.is_none() && stop.load(Ordering::SeqCst), "Delete puts them away and stops the read");
        wait_for_report(&mut f);
    }

    #[test]
    fn back_closes_a_question_left_open() {
        let window = narrow::Window::new();
        let (_sp, mut f) = deletable(2);
        assert!(press_delete_action(&window, &mut f));
        f.close_question();
        assert!(!f.question_open() && f.confirm.is_none() && f.deleting.is_none());
    }

    #[test]
    fn leaving_the_page_closes_a_question_left_open() {
        let window = narrow::Window::new();
        let (sp, mut f) = deletable(2);
        assert!(press_delete_action(&window, &mut f));
        // the page is not drawn any more (another page): the next drain closes it
        f.drain();
        assert!(f.question_open(), "drawn since the last drain: still up");
        f.drain();
        assert!(!f.question_open() && f.confirm.is_none(), "not drawn: closed");
        std::thread::sleep(Duration::from_millis(50));
        assert!(sp.destroyed().is_empty(), "nothing was sent");
    }

    #[test]
    fn a_list_that_loses_the_playlist_closes_a_question_left_open_and_one_that_keeps_it_does_not() {
        let window = narrow::Window::new();
        let (sp, mut f) = deletable(2);
        assert!(press_delete_action(&window, &mut f));
        sp.put_library(PLAYLISTS, vec![sonos_playlist(2)]);
        f.job_tx.send(Job::Reload).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while f.question_open() && Instant::now() < until {
            draw(&window, &mut f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!f.question_open() && f.confirm.is_none(), "the playlist is gone from the list");
        std::thread::sleep(Duration::from_millis(50));
        assert!(sp.destroyed().is_empty(), "none of this sent anything");
        // a list that still has it keeps the question
        let (_sp, mut f) = deletable(2);
        assert!(press_delete_action(&window, &mut f));
        f.job_tx.send(Job::Reload).unwrap();
        for _ in 0..30 {
            draw(&window, &mut f);
            f.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(f.question_open(), "it still has the playlist");
    }

    #[test]
    fn escape_keeps_the_playlist() {
        let window = narrow::Window::new();
        let (_sp, mut f) = deletable(2);
        assert!(press_delete_action(&window, &mut f));
        let escape = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        for events in [vec![escape(true)], vec![escape(false)], vec![]] {
            window.frame(events, &mut |ui| f.phone_ui(ui, "Den"));
        }
        assert!(!f.question_open() && f.deleting.is_none(), "Escape keeps the playlist");
    }

    /// A page with a radio station and two Sonos playlists whose jobs stay in the channel, so a test sees what a tap sent.
    fn page_with_jobs() -> (Receiver<Job>, Sender<Said>, Favourites) {
        let (_list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        let mut f = Favourites::from_parts(list_rx, job_tx, said_rx, Arc::new(FakeSpeaker::new()), egui::Context::default());
        f.list = Some(vec![radio(0)]);
        f.playlists = Some(vec![sonos_playlist(1), sonos_playlist(2)]);
        (job_rx, said_tx, f)
    }

    /// Tap the n-th Play word of the page (0 is the radio station, 1 and 2 the playlists).
    fn tap_play(window: &narrow::Window, f: &mut Favourites, n: usize) {
        let frame = narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        let at = frame.words.iter().filter(|(_, t)| t.eq_ignore_ascii_case("play")).nth(n).unwrap_or_else(|| panic!("no Play {n}: {:?}", frame.words)).0.center();
        tap(window, f, at);
    }

    #[test]
    fn play_on_the_playlist_that_is_being_deleted_does_nothing_and_play_on_the_rest_still_works() {
        let (jobs, _said, mut f) = page_with_jobs();
        let window = narrow::Window::new();
        f.deleting = Some(Doomed::of(&sonos_playlist(1), 1).unwrap());
        tap_play(&window, &mut f, 1);
        assert!(jobs.try_recv().is_err(), "Play on the playlist that goes is dimmed");
        tap_play(&window, &mut f, 2);
        assert!(matches!(jobs.try_recv(), Ok(Job::Play(e, false)) if e.id == "SQ:2"), "the other playlist plays");
        tap_play(&window, &mut f, 0);
        assert!(matches!(jobs.try_recv(), Ok(Job::Play(e, false)) if e.title == radio(0).title), "so does the station");
        // dimmed in the picture too: that Play takes no press
        let busy = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        f.deleting = None;
        let idle = narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert_eq!(idle.pressable.len() - busy.pressable.len(), 3, "the Play of that playlist and the two Queue words are dimmed: {} presses against {}", busy.pressable.len(), idle.pressable.len());
        // and when nothing is deleted it plays
        tap_play(&window, &mut f, 1);
        assert!(matches!(jobs.try_recv(), Ok(Job::Play(e, false)) if e.id == "SQ:1"));
    }

    fn shown_report(f: &mut Favourites, window: &narrow::Window) -> bool {
        narrow::settled(window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den")).text.contains("said no")
    }

    #[test]
    fn the_line_about_a_delete_goes_when_the_page_is_left_after_it_was_seen() {
        let (_jobs, said, mut f) = page_with_jobs();
        let window = narrow::Window::new();
        said.send(Said::Deleted(Doomed::of(&sonos_playlist(1), 1).unwrap(), Outcome::SaidNo)).unwrap();
        // it arrived while the page was not drawn: it waits for the person
        f.drain();
        f.drain();
        assert!(f.report.is_some(), "not seen yet: it stays through drains of a page that is not drawn");
        assert!(shown_report(&mut f, &window), "and it is shown on return");
        f.drain();
        assert!(f.report.is_some(), "drawn since: still there");
        f.drain();
        assert!(f.report.is_none(), "seen, and the page was left: gone");
        assert!(!shown_report(&mut f, &window));
    }

    #[test]
    fn the_line_about_a_delete_goes_when_a_play_or_an_add_starts_and_not_before() {
        let (jobs, _said, mut f) = page_with_jobs();
        let window = narrow::Window::new();
        f.report = Some("it said no".into());
        // a tap on a playlist's Play that goes nowhere (it is being deleted) keeps it
        f.deleting = Some(Doomed::of(&sonos_playlist(1), 1).unwrap());
        tap_play(&window, &mut f, 1);
        assert!(f.report.is_some(), "no play started");
        f.deleting = None;
        tap_play(&window, &mut f, 2);
        assert!(matches!(jobs.try_recv(), Ok(Job::Play(..))));
        assert!(f.report.is_none(), "a play started");
        f.report = Some("it said no".into());
        open_row(&mut f, 1);
        tap_word(&window, &mut f, "add to the queue");
        assert!(matches!(jobs.try_recv(), Ok(Job::Add(..))));
        assert!(f.report.is_none(), "an add started");
    }

    #[test]
    fn a_question_about_a_delete_goes_first_and_a_question_about_the_queue_waits_for_it() {
        let (_sp, mut f) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        f.take_ask(Box::new(radio(5)), Replacing { room: "Den".into(), tracks: 3 });
        narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(!f.asking.is_open() && f.delete_ask.is_open(), "one question at a time");
        // Back closes the one on top and leaves the other waiting
        f.close_question();
        assert!(!f.delete_ask.is_open() && f.ask.is_some());
        narrow::settled(&window, narrow::WIDTH, &mut |ui| f.phone_ui(ui, "Den"));
        assert!(f.asking.is_open(), "now it is asked");
    }

    /// Delete under Mix 1, the answer, and what the page says.
    fn deleted_with(set: impl FnOnce(&FakeSpeaker)) -> (Arc<FakeSpeaker>, Favourites, String) {
        let (sp, mut f) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut f));
        set(&sp);
        answer(&window, &mut f, "delete");
        let said = wait_for_report(&mut f);
        (sp, f, said)
    }

    #[test]
    fn each_way_a_delete_can_end_is_said_in_the_pages_own_words_and_none_names_a_terminal_command() {
        let case = |said: &str, wants: &[&str]| {
            for w in wants {
                assert!(said.contains(w), "{said:?} lacks {w:?}");
            }
            assert!(!said.contains("sonostune ") && !said.contains("Run "), "no command in a window: {said}");
        };
        // the list changed since it was shown (it was deleted in the Sonos app): the page reads it again
        let (_sp, mut f, said) = deleted_with(|sp| sp.put_library(PLAYLISTS, vec![sonos_playlist(2)]));
        case(&said, &["changed since you looked", "\"Mix 1\"", "Nothing was deleted"]);
        assert!(wait_until(&mut f, &|f| f.playlists.as_ref().is_some_and(|l| l.len() == 1)), "list changed: read again");
        // the speaker says no
        let (sp, f, said) = deleted_with(|sp| sp.refuse_delete(true));
        case(&said, &["said no to deleting \"Mix 1\"", "nothing was changed"]);
        assert_eq!(sp.destroyed(), ["SQ:1"]);
        // said yes but still listed: no new read, the list that was read is the truth
        let (_sp, f2, said) = deleted_with(|sp| {
            sp.keep_on_delete(true);
            sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        });
        case(&said, &["said yes", "still in its list", "Read the list again"]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(f2.playlists.as_ref().map(|l| l.len()), Some(2), "not read again after a list that still has it");
        drop(f);
        // the answer was lost and it is still listed
        let (_sp, _f, said) = deleted_with(|sp| {
            sp.keep_on_delete(true);
            sp.lose_delete_answer(true);
        });
        case(&said, &["did not answer", "still in its list", "was not deleted"]);
        // said yes, and the list can't be read afterwards: can't tell, and the page reads it again
        let (_sp, mut f, said) = deleted_with(|sp| sp.unreadable_after_delete(true));
        case(&said, &["said yes", "could not be read afterwards", "can't be said that \"Mix 1\" is gone"]);
        assert!(wait_until(&mut f, &|f| f.playlists_problem.is_some()), "can't tell: read again");
        // no answer and no list
        let (_sp, mut f, said) = deleted_with(|sp| {
            sp.unreadable_after_delete(true);
            sp.lose_delete_answer(true);
        });
        case(&said, &["did not answer and its list could not be read", "can't be said if \"Mix 1\" is gone"]);
        assert!(wait_until(&mut f, &|f| f.playlists_problem.is_some()), "no answer and no list: read again");
        // the list could not be read before: nothing was sent
        let (sp, _f, said) = deleted_with(|sp| sp.refuse_list(PLAYLISTS));
        case(&said, &["Couldn't delete \"Mix 1\"", "Nothing was changed"]);
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn a_playlist_that_was_deleted_closes_its_open_row_at_once_and_a_failed_delete_leaves_it() {
        let (_sp, mut f) = deletable(2);
        let doomed = Doomed::of(&sonos_playlist(1), 1).unwrap();
        f.deleting = Some(doomed.clone());
        f.deleted(&doomed, &Outcome::SaidNo);
        assert!(f.open.is_some() && f.deleting.is_none(), "a failed delete keeps the row, so a retry is one tap");
        f.deleting = Some(doomed.clone());
        f.deleted(&doomed, &Outcome::Done("x".into()));
        assert!(f.open.is_none(), "gone: no row");
        // another playlist's row stays
        open_row(&mut f, 2);
        f.deleted(&doomed, &Outcome::Done("x".into()));
        assert!(f.open.is_some());
    }

    #[test]
    fn which_ends_of_a_delete_read_the_playlists_again() {
        let again = |o: Outcome| o.reread();
        assert!(again(Outcome::Done("x".into())) && again(Outcome::Changed) && again(Outcome::CantTell { answered: true }) && again(Outcome::CantTell { answered: false }));
        assert!(!again(Outcome::SaidNo) && !again(Outcome::StillListed) && !again(Outcome::LostStillListed) && !again(Outcome::Demo) && !again(Outcome::Failed("x".into())));
    }

    #[test]
    fn the_demo_sends_nothing_and_says_why() {
        let sp = FakeSpeaker::new();
        sp.put_library(PLAYLISTS, vec![sonos_playlist(1)]);
        let doomed = Doomed::of(&sonos_playlist(1), 1).unwrap();
        let outcome = Outcome::run(&sp, &doomed, true);
        assert_eq!(outcome, Outcome::Demo);
        assert!(sp.destroyed().is_empty() && sp.browses().is_empty(), "nothing was asked of the speaker");
        assert!(outcome.words("Mix 1").contains("The demo has no real playlists"));
        // outside the demo the same call goes through
        assert!(matches!(Outcome::run(&sp, &doomed, false), Outcome::Done(_)));
    }

    #[test]
    fn an_answer_that_comes_after_the_room_changed_touches_nothing_of_the_new_room() {
        // room A is slow to answer; the person moves to room B (a new page) before it does
        let (sp_a, mut a) = deletable(2);
        let window = narrow::Window::new();
        assert!(press_delete_action(&window, &mut a));
        let wait = sp_a.hold_list(PLAYLISTS);
        answer(&window, &mut a, "delete");
        assert!(a.deleting.is_some());
        drop(a);
        let (sp_b, mut b) = read_both(Some(vec![radio(0)]), Some(vec![sonos_playlist(7)]));
        drop(wait);
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..5 {
            b.drain();
        }
        assert_eq!(sp_a.destroyed(), ["SQ:1"], "room A still did what was asked");
        assert!(sp_b.destroyed().is_empty() && b.report.is_none() && b.deleting.is_none(), "room B heard nothing");
        assert_eq!(b.playlists.as_ref().map(|l| l.iter().map(|e| e.title.clone()).collect::<Vec<_>>()), Some(vec!["Mix 7".to_string()]));
    }

    #[test]
    fn the_delete_question_and_its_row_fit_at_every_width_and_text_size_in_both_languages() {
        let long = "A playlist with a title that goes on and on, much longer than any phone screen is wide";
        let (_sp, mut f) = read_both(Some(vec![radio(0)]), Some(vec![Entry { title: long.into(), ..sonos_playlist(1) }, sonos_playlist(2)]));
        open_row(&mut f, 1);
        let problems = narrow::everywhere("a Sonos playlist with its actions open", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        f.open_delete_question(Confirm { doomed: Doomed::of(&Entry { title: long.into(), ..sonos_playlist(1) }, 1).unwrap(), origin: None });
        let problems = narrow::everywhere("the question before a delete", &mut |ui| f.phone_ui(ui, "Den"));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        // the page's own line after a delete, in each ending
        for outcome in [Outcome::Changed, Outcome::SaidNo, Outcome::StillListed, Outcome::LostStillListed, Outcome::CantTell { answered: true }, Outcome::CantTell { answered: false }, Outcome::Demo, Outcome::Failed("a reason from the speaker".into())] {
            f.close_delete_question();
            f.report = Some(outcome.words(long));
            let problems = narrow::everywhere("what a delete came to", &mut |ui| f.phone_ui(ui, "Den"));
            assert!(problems.is_empty(), "{outcome:?}: {}", problems.join("\n"));
        }
    }

    #[test]
    fn the_new_messages_exist_in_the_made_up_language() {
        use crate::i18n::tests::in_language;
        in_language("xx", || {
            for text in [msg!("window-playlist-delete"), msg!("window-playlist-delete-title"), msg!("window-playlist-delete-yes"), msg!("window-playlist-delete-keep"), Outcome::Changed.words("Mix 1"), Outcome::CantTell { answered: true }.words("Mix 1"), Outcome::Failed("why".into()).words("Mix 1"), Outcome::Demo.words("Mix 1")] {
                assert!(text.starts_with("xx: "), "{text}");
            }
        });
    }
}
