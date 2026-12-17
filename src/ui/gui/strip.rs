//! The now-playing strip at the top of a room: art, title, artist, album,
//! source, the buttons the source has and a bar for how far along it is.
//!
//! The speaker is read when it says something changed (every 2 s when it
//! can't tell us) on a worker thread, and a button press goes
//! out on another, so the window never waits on the network. What is shown,
//! which buttons there are and how far along the bar is all come from
//! `domain::strip`; this file only draws.

use crate::app::ports::Device;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use crate::i18n::msg;

use super::theme::{prose, prose_sized, big, mono, mono_sized, section, toggle, ACCENT, ACCENT_DEEP, DIM, INK_2, LINE, MUTED, PAPER};
use crate::adapters::art;
use crate::adapters::fileserver::LocalServer;
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::live::Live;
use crate::app::history::Recorder;
use crate::app::playback::{self, Action};
use crate::app::ports::{MediaHost, Speaker};
use crate::app::recover::unix_now;
use crate::app::{fade, sleep};
use crate::domain::fade as fading;
use crate::domain::history::Heard;
use crate::domain::now::ArtAddress;
use crate::domain::sleep as when;
use crate::domain::strip;
use crate::domain::{NowPlaying, Player, Source};

const EVERY: Duration = Duration::from_secs(2);
/// How often the reader looks while the window is off the screen: slow, but a song that plays meanwhile is still kept.
const HIDDEN_EVERY: Duration = Duration::from_secs(30);
const ART: f32 = 64.0;

/// What the window asks of the speaker besides reading it.
enum Job {
    Press(Action),
    /// Start the sleep timer (Some) or cancel it (None).
    Sleep(Option<Duration>),
}

/// How long the fade at the end of a sleep timer lasts, when the menu asks for one. The shortest menu choice is longer.
const SLEEP_FADE: Duration = Duration::from_secs(5 * 60);

/// What a choice in the sleep menu starts.
#[derive(Debug, PartialEq, Eq)]
enum SleepStart {
    /// The speaker's own timer (None is off).
    Timer(Option<Duration>),
    /// The timer and a fade over its last part: the time, and the length of the fade.
    Fading(Duration, Duration),
    /// A fade was asked for but a fade by hand runs: the timer alone, and the person is told there is no fade.
    NoFade(Duration),
}

/// A timer with the fade choice on is a timer with a fade, unless the time is too short for it or a fade by hand runs
/// (`busy`); Off is always just Off.
fn sleep_start(after: Option<Duration>, fade: bool, busy: bool) -> SleepStart {
    match after {
        Some(after) if fade && busy => SleepStart::NoFade(after),
        Some(after) if fade && after > SLEEP_FADE => SleepStart::Fading(after, SLEEP_FADE),
        _ => SleepStart::Timer(after),
    }
}

/// How the speaker answered a sleep timer change.
enum SleepAnswer {
    /// Accepted: this is now the timer (None is off).
    Set(Option<Duration>),
    /// The speaker said no for what is playing.
    Refused,
    /// The speaker could not be reached: nothing changed.
    Failed,
}

/// What a fade says while it runs and when it ends.
enum FadeNote {
    Said(String),
    Ended(Result<String, String>),
}

/// A fade that is running: the way to stop it, where it says how it goes, when it should end and its thread.
struct RunningFade {
    stop: Arc<AtomicBool>,
    rx: Receiver<FadeNote>,
    ends: Instant,
    /// A sleep timer's fade that waits for its time, not a fade by hand.
    sleep: bool,
    /// Set when Off ends a sleep timer's fade: it says nothing more about it.
    quiet: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

/// Is the sleep timer in the last part, where the volume goes down? The timer ends at `ends`.
fn sleep_fading_now(ends: Instant, now: Instant) -> bool {
    now + SLEEP_FADE >= ends
}

/// What a sleep timer's fade says when it is over, in the window's words. A wait that was stopped has no command to
/// show; after Off it says nothing at all (an empty answer is not shown).
fn sleep_fade_note(res: crate::R<sleep::Faded>, quiet: bool) -> Result<String, String> {
    match res {
        Ok(d) if d.stopped_waiting => Ok(if quiet { String::new() } else { msg!("window-sleep-fade-stopped") }),
        Ok(d) if d.trouble => Err(d.said),
        Ok(d) => Ok(d.said),
        Err(e) => Err(e.to_string()),
    }
}

impl RunningFade {
    /// Stop it and wait until the volume is back: closing the window must not leave it half way.
    fn end(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Strip {
    /// An announcement holds the room's volume (or not any more): the fade buttons grey out while it does.
    pub fn set_announcing(&mut self, on: bool) {
        self.announcing = on;
    }

    /// Is a fade changing the volume now?
    pub fn fading(&self) -> bool {
        self.fade.is_some()
    }

    /// Stop a fade that runs and wait until the volume is back (see above).
    pub fn end_fade(&mut self) {
        if let Some(f) = self.fade.take() {
            f.end();
        }
    }
}

/// Status labels in reading order. In a right-to-left row (a group pushed to the right edge) they are added
/// backwards, so the order on the screen is the same everywhere.
pub fn chips(ui: &mut egui::Ui, chips: &[Chip], right_to_left: bool, size: f32) -> bool {
    let mut unmute = false;
    let mut one = |ui: &mut egui::Ui, c: &Chip| {
        if c.unmute {
            // the word muted is a button: a tap turns the sound back on
            let text = mono_sized(&c.text, size).color(c.colour);
            let r = ui.add(egui::Button::new(text).stroke(egui::Stroke::new(1.0, LINE)).fill(egui::Color32::TRANSPARENT));
            let spoken = if c.grouped { msg!("window-unmute-name-group") } else { msg!("window-unmute-name") };
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &spoken));
            unmute |= r.clicked();
            if let Some(tip) = &c.tip {
                r.on_hover_text(tip);
            }
            return;
        }
        let r = ui.label(mono_sized(&c.text, size).color(c.colour));
        if let Some(tip) = &c.tip {
            r.on_hover_text(tip);
        }
    };
    if right_to_left {
        chips.iter().rev().for_each(|c| one(ui, c));
    } else {
        chips.iter().for_each(|c| one(ui, c));
    }
    unmute
}

impl Drop for Strip {
    fn drop(&mut self) {
        self.end_fade();
    }
}

/// What the card shows besides the track: the speaker's own status, and for the TV input its format.
/// The panel builds it from the speaker's state, so the strip never reads that state.
#[derive(Default)]
pub struct Card {
    /// Short labels for the card, such as "trueplay on" or "muted", in the order they are read.
    pub status: Vec<Chip>,
    /// Set while the TV input plays: the card then shows the format instead of a track.
    pub tv: Option<TvCard>,
}

/// What the phone's Playing screen shows of the track.
pub struct Track {
    pub title: String,
    pub by: String,
    pub source: String,
    pub is_tv: bool,
    pub buttons: strip::Buttons,
    pub position: Option<Duration>,
    pub length: Option<Duration>,
    pub cover: Option<egui::TextureId>,
    /// The last read failed: what is shown is the last good one.
    pub stale: bool,
}

/// One short status label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub text: String,
    pub colour: egui::Color32,
    /// What to say when the pointer rests on it.
    pub tip: Option<String>,
    /// The label is a button that turns the sound back on (the word muted).
    pub unmute: bool,
    /// The room plays in a group, so the button turns the sound on in every room of it.
    pub grouped: bool,
}

/// The TV input's format, as the one card shows it.
pub struct TvCard {
    pub word: String,
    pub colour: egui::Color32,
    pub line: String,
    /// The speaker plays Atmos and the TV sends it.
    pub live: bool,
    /// Why the TV does not send Atmos: a summary and the things to check.
    pub why: Option<(String, Vec<String>)>,
}

pub struct Strip {
    /// Wakes the reader: used when the window comes back on the screen.
    wake: Sender<()>,
    seen: super::shown::Seen,
    /// The reading worker crashed and this was said.
    ended: bool,
    now: Option<NowPlaying>,
    read_at: Instant,
    /// The last read failed: what is shown is the last good one, greyed.
    stale: bool,
    problem: Option<String>,
    now_rx: Receiver<Result<NowPlaying, String>>,
    act_tx: Sender<Job>,
    /// How long is left on the sleep timer, read together with the track.
    sleep_rx: Receiver<Option<Duration>>,
    sleep: Option<Duration>,
    sleep_answer_rx: Receiver<SleepAnswer>,
    /// The source playing when a timer was last asked for.
    sleep_asked: Option<Source>,
    /// The source the speaker refused a timer for; the button is hidden while it plays.
    sleep_refused: Option<Source>,
    /// The word muted on the card was tapped, and the panel has not taken it yet.
    unmute_tapped: bool,
    msg_rx: Receiver<Result<String, String>>,
    sp: Arc<dyn Device>,
    /// A fade that is running: the way to stop it, and where it says how it ended.
    fade: Option<RunningFade>,
    /// The sleep menu's choice to fade the volume out over the end of the timer.
    sleep_fade: bool,
    /// An announcement plays and puts the volume back when it ends: no new fade starts meanwhile (#223).
    announcing: bool,
    /// Things to say that did not come from a worker (a fade the demo cannot run).
    notices: Vec<Result<String, String>>,
    /// Where the bar is while it is dragged.
    drag: Option<f32>,
    /// Which track the drag belongs to.
    track: (String, String),
    art: ArtCache,
}

/// One picture: the one for the track that plays now. One worker fetches them,
/// one at a time; asking for a new one while it is busy replaces the waiting one.
struct ArtCache {
    url: Option<Vec<ArtAddress>>,
    retry: strip::ArtRetry,
    texture: Option<egui::TextureHandle>,
    /// The picture of the track before, kept (this one only) while the next one is fetched and while it fades in over it, so the phone's
    /// cover never goes empty in between.
    was: Option<egui::TextureHandle>,
    ask: Sender<Vec<ArtAddress>>,
    rx: Receiver<(Vec<ArtAddress>, Option<art::Picture>)>,
}

/// How our own file server's addresses start, as this speaker sees them.
fn ours_of(sp: &dyn Speaker) -> Option<String> {
    LocalServer.url_prefix(&sp.player().address)
}

/// The speaker of another room: a room that plays together with it shows and does what that room does.
fn open(p: Player) -> Box<dyn Speaker> {
    Box::new(UpnpSpeaker::new(p))
}

impl Strip {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>, live: &Live) -> Strip {
        let speaker_address = sp.player().address.clone();
        let device = sp.clone();
        let (now_tx, now_rx) = channel();
        let (act_tx, act_rx) = channel::<Job>();
        let (sleep_tx, sleep_rx) = channel();
        let (answer_tx, sleep_answer_rx) = channel();
        let (msg_tx, msg_rx) = channel();
        // wakes the reader at once after a button; its end also stops the reader
        let (poke_tx, poke_rx) = channel::<()>();
        live.wake_on(poke_tx.clone());
        let wake = poke_tx.clone();
        // both workers look for another room's speaker rarely: see `RoomsCache`
        let cache = Arc::new(playback::RoomsCache::new());
        let pace = live.pace();
        let gate = super::shown::Gate::window();
        {
            let (sp, ctx, cache) = (sp.clone(), ctx.clone(), cache.clone());
            thread::spawn(move || {
                let rooms = || cache.get(Instant::now(), || super::network().find().unwrap_or_default());
                // keeps what plays in the history while it is switched on: only the words of the track, never its address
                let (store, mut recorder, room) = (super::store(), Recorder::new(), crate::domain::now::clean_text(&sp.player().room));
                loop {
                    let read = playback::now_following(&*sp, &ours_of, &rooms, &open).map_err(|e| e.to_string());
                    let heard = read.as_ref().ok().map(Heard::of);
                    // the window comes first: keeping a line is a file write and must not hold up what is shown
                    if now_tx.send(read).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    if let Some(h) = heard {
                        // a history that can't be kept is said by the window's history part
                        super::history::keeping(recorder.observe(&*store, &room, &h, unix_now()).err().map(|e| e.to_string()));
                    }
                    // a failed read leaves what is shown as it was
                    if let Ok(left) = sleep::remaining(&*sp) {
                        let _ = sleep_tx.send(left);
                    }
                    ctx.request_repaint();
                    // While the window is off the screen the reads slow down but go on: they keep the history of what
                    // played (the phone locked, the music on). Notices still wake it at once.
                    match super::shown::wait_slow(&poke_rx, &gate, pace.every(EVERY), Some(HIDDEN_EVERY)) {
                        // a burst of notices is one read
                        Ok(Some(())) => while poke_rx.try_recv().is_ok() {},
                        Ok(None) => {}
                        Err(()) => break,
                    }
                }
            });
        }
        {
            let (ctx, cache) = (ctx.clone(), cache.clone());
            thread::spawn(move || {
                let rooms = || cache.get(Instant::now(), || super::network().find().unwrap_or_default());
                while let Ok(job) = act_rx.recv() {
                    let res = match job {
                        Job::Press(action) => playback::act_following(&*sp, &ours_of, &rooms, &open, action),
                        Job::Sleep(after) => {
                            let res = sleep::set(&*sp, after);
                            let _ = answer_tx.send(match &res {
                                Ok(_) => SleepAnswer::Set(after),
                                Err(e) if e.downcast_ref::<sleep::SleepRefused>().is_some() => SleepAnswer::Refused,
                                // not reached: nothing changed, nothing to hide
                                Err(_) => SleepAnswer::Failed,
                            });
                            res
                        }
                    }
                    .map_err(|e| e.to_string());
                    // a press that failed right after regrouping may have used old addresses: look again next time
                    if res.is_err() {
                        cache.forget();
                    }
                    let _ = msg_tx.send(res);
                    let _ = poke_tx.send(());
                    ctx.request_repaint();
                }
            });
        }
        let art = ArtCache::start(ctx, art::literal_addr(&speaker_address));
        Strip {
            wake,
            seen: super::shown::Seen::new(),
            ended: false,
            now: None,
            read_at: Instant::now(),
            stale: false,
            problem: None,
            now_rx,
            act_tx,
            sleep_rx,
            sleep: None,
            sleep_answer_rx,
            sleep_asked: None,
            sleep_refused: None,
            unmute_tapped: false,
            msg_rx,
            sp: device,
            fade: None,
            sleep_fade: false,
            announcing: false,
            notices: Vec::new(),
            drag: None,
            track: Default::default(),
            art,
        }
    }

    /// The speaker plays, or does not (tests): what the strip shows follows, until the next read.
    #[cfg(test)]
    pub(super) fn pretend_play(&mut self, play: crate::domain::Play) {
        if let Some(n) = &mut self.now {
            n.state = play;
        }
    }

    /// Take what the workers found. Returns what a button press said, for the status line.
    pub fn drain(&mut self, ctx: &egui::Context) -> Vec<Result<String, String>> {
        // back on the screen after a stop: read now, the timed reads were paused
        if self.seen.back() {
            let _ = self.wake.send(());
        }
        let (reads, gone) = super::take_all(&self.now_rx);
        let crashed = gone && !std::mem::replace(&mut self.ended, true);
        for r in reads {
            match r {
                Ok(n) => {
                    self.now = Some(n);
                    self.read_at = Instant::now();
                    self.stale = false;
                    self.problem = None;
                }
                Err(e) => {
                    self.stale = true;
                    self.problem = Some(e);
                }
            }
        }
        // the last answer is the newest
        if let Some(left) = self.sleep_rx.try_iter().last() {
            self.sleep = left;
        }
        for answer in self.sleep_answer_rx.try_iter() {
            match answer {
                SleepAnswer::Set(after) => self.sleep = after,
                SleepAnswer::Refused => self.sleep_refused = self.sleep_asked.take(),
                SleepAnswer::Failed => {}
            }
        }
        self.art.follow(ctx, self.now.as_ref().map(|n| n.art_addresses()).filter(|a| !a.is_empty()));
        self.art.fade(ctx);
        let mut said: Vec<_> = self.msg_rx.try_iter().collect();
        said.append(&mut self.notices);
        let mut ended = false;
        for note in self.fade.iter().flat_map(|f| f.rx.try_iter()) {
            match note {
                FadeNote::Said(s) => said.push(Ok(s)),
                FadeNote::Ended(r) => {
                    if !matches!(&r, Ok(s) if s.is_empty()) {
                        said.push(r);
                    }
                    ended = true;
                }
            }
        }
        if ended {
            self.fade = None;
        }
        if crashed {
            said.push(Err(super::worker_gone()));
        }
        said
    }

    /// Why the last read failed, until one works again.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Does this room play something that can move to another room? Not the TV, a line-in, nothing or what another room leads.
    pub fn can_move(&self) -> bool {
        self.now.as_ref().is_some_and(|n| !matches!(n.source, Source::Tv | Source::LineIn | Source::Nothing | Source::Following(_)))
    }

    /// Does the card show now? When it does, the panel shows nothing of its own about what plays.
    pub fn shows(&self) -> bool {
        self.now.as_ref().is_some_and(strip::visible)
    }

    /// Does the TV input play?
    pub fn on_tv(&self) -> bool {
        self.now.as_ref().is_some_and(|n| strip::visible(n) && n.source == Source::Tv)
    }

    /// Was the word muted on the card tapped since the last time this was asked?
    pub fn take_unmute(&mut self) -> bool {
        std::mem::take(&mut self.unmute_tapped)
    }

    /// The card of what plays. `phone`: the phone has no sleep or fade buttons here, they are on its sleep screen.
    pub fn ui(&mut self, ui: &mut egui::Ui, card: &Card, phone: bool) {
        let Some(n) = self.now.clone().filter(strip::visible) else {
            self.drag = None;
            return;
        };
        // a drag belongs to one track, and to a bar that can be touched
        let track = strip::track_key(&n);
        if track != self.track || !ui.is_enabled() {
            self.drag = None;
        }
        self.track = track;
        let pos = strip::position_now(&n, self.read_at.elapsed());
        let b = strip::buttons(&n);
        let mut press = None;
        let mut sleeping = None;
        let mut fade_pick = None;
        self.sleep_refused = strip::still_refused(self.sleep_refused.take(), &n.source);
        let sleep_button = self.sleep_refused.is_none();
        let live = card.tv.as_ref().is_some_and(|t| t.live);
        egui::Frame::new().fill(INK_2).stroke(egui::Stroke::new(1.0, if live { ACCENT_DEEP } else { LINE })).corner_radius(2).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.stale {
                ui.set_opacity(0.45);
            }
            match &card.tv {
                Some(tv) => {
                    ui.horizontal(|ui| {
                        ui.label(mono(msg!("window-hud-tv-input")));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.unmute_tapped |= chips(ui, &card.status, true, 10.5));
                    });
                    ui.add_space(2.0);
                    ui.label(big(&tv.word, 54.0).color(tv.colour));
                    if !tv.line.is_empty() {
                        ui.label(mono(&tv.line));
                    }
                    // only on a speaker that plays Atmos, and only while the TV sends something lesser
                    if let Some((summary, causes)) = &tv.why {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(summary).color(MUTED)).wrap());
                        egui::CollapsingHeader::new(msg!("window-hud-why")).id_salt("atmos-why").show(ui, |ui| {
                            for cause in causes {
                                ui.add(egui::Label::new(RichText::new(format!("- {cause}")).color(MUTED)).wrap());
                            }
                        });
                    }
                }
                None => {
                    ui.horizontal(|ui| {
                        self.picture(ui);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(strip::headline(&n)).strong().size(15.0).color(PAPER)).on_hover_text(&n.title);
                            let by = strip::byline(&n);
                            if !by.is_empty() {
                                ui.label(RichText::new(by).size(12.5).color(MUTED));
                            }
                            // a row is as tall as a button by default: this one holds only small text, so no blank line under it
                            ui.scope(|ui| {
                                ui.spacing_mut().interact_size.y = 0.0;
                                // wraps: a narrow card has no room for the source and the chips on one line
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(mono_sized(n.source.word(), 10.5));
                                    self.unmute_tapped |= chips(ui, &card.status, false, 10.5);
                                });
                            });
                            // only what the track's details say: nothing is guessed
                            if let Some(q) = n.quality.as_ref().and_then(|q| q.text()) {
                                ui.label(mono_sized(q, 10.5));
                            }
                        });
                    });
                }
            }
            ui.add_space(8.0);
            match n.duration.filter(|_| pos.is_some()) {
                Some(len) => press = self.bar(ui, pos, len, b.seek).or(press),
                None => self.drag = None,
            }
            ui.add_space(4.0);
            // a narrow screen wraps the buttons to a second row
            ui.horizontal_wrapped(|ui| {
                    if b.previous && toggle(ui, &msg!("window-strip-previous"), false).clicked() {
                        press = Some(Action::Previous);
                    }
                    if b.play_pause && toggle(ui, &if b.playing { msg!("window-strip-pause") } else { msg!("window-strip-play") }, false).clicked() {
                        press = Some(if b.playing { Action::Pause } else { Action::Resume });
                    }
                    if b.next && toggle(ui, &msg!("window-strip-next"), false).clicked() {
                        press = Some(Action::Next);
                    }
                    if !phone {
                        sleeping = self.sleep_menu(ui, sleep_button);
                        fade_pick = self.fade_menu(ui);
                    }
                });
        });
        ui.add_space(4.0);
        if let Some(a) = press {
            self.press(a);
        }
        if let Some(after) = sleeping {
self.sleep_chosen(ui.ctx(), after);
        }
        self.fade_picked(ui.ctx(), fade_pick);
        if n.state == crate::domain::Play::Playing && n.duration.is_some() {
            // the bar moves between reads
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }

    /// A fade length (Some) or stop (None) was picked, in the menu or on the phone's sleep screen.
    fn fade_picked(&mut self, ctx: &egui::Context, pick: Option<Option<(fading::Way, u64)>>) {
        match pick {
            Some(Some((way, minutes))) => self.start_fade(ctx, way, Duration::from_secs(minutes * 60)),
            Some(None) => {
                if let Some(f) = &self.fade {
                    f.stop.store(true, Ordering::SeqCst);
                }
            }
            None => {}
        }
    }

    /// What the small player on the phone shows, when something plays that can be shown.
    pub fn mini(&self) -> Option<super::phone_chrome::Mini> {
        let n = self.now.as_ref().filter(|n| strip::visible(n))?;
        let b = strip::buttons(n);
        Some(super::phone_chrome::Mini { title: strip::headline(n), by: strip::byline(n), cover: self.art.shown(), playing: b.playing, can_toggle: b.play_pause })
    }

    /// What the phone's Playing screen shows of the track, when something plays that can be shown.
    pub fn track(&mut self) -> Option<Track> {
        let n = self.now.clone().filter(strip::visible)?;
        // what the card used to keep each frame: a refusal is forgotten when the source changes, a drag ends with its track
        self.sleep_refused = strip::still_refused(self.sleep_refused.take(), &n.source);
        let b = strip::buttons(&n);
        Some(Track {
            title: strip::headline(&n),
            by: strip::byline(&n),
            source: n.source.word(),
            is_tv: n.source == Source::Tv,
            buttons: b,
            position: strip::position_now(&n, self.read_at.elapsed()),
            length: n.duration,
            cover: self.art.shown(),
            stale: self.stale,
        })
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `timer` shows a sleep timer that runs, `fading` a fade by hand that runs.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if looks.iter().any(|l| l == "timer") {
            self.sleep = Some(Duration::from_secs(29 * 60 + 40));
        }
        if looks.iter().any(|l| l == "fading") && self.fade.is_none() {
            let (_note, rx) = channel();
            self.fade = Some(RunningFade { stop: Arc::default(), rx, ends: Instant::now() + Duration::from_secs(4 * 60 + 12), sleep: false, quiet: Arc::default(), thread: None });
        }
    }

    /// A press of the phone's transport or progress bar.
    pub fn press_action(&mut self, a: Action) {
        self.press(a);
    }

    /// The small player's button: pause what plays, play what waits. The same press as the card's button.
    pub fn toggle_play(&mut self) {
        let Some(n) = self.now.as_ref().filter(|n| strip::visible(n)) else { return };
        let b = strip::buttons(n);
        if b.play_pause {
            self.press(if b.playing { Action::Pause } else { Action::Resume });
        }
    }

    /// A sleep length (Some) or Off (None) was picked, in the menu or on the phone's screen: with the fade when asked for.
    fn sleep_chosen(&mut self, ctx: &egui::Context, after: Option<Duration>) {
        match sleep_start(after, self.sleep_fade, self.fade.is_some()) {
                SleepStart::Fading(after, length) => self.start_sleep_fade(ctx, after, length),
                start @ (SleepStart::Timer(_) | SleepStart::NoFade(_)) => {
                    let after = match start {
                        SleepStart::NoFade(after) => {
                            self.notices.push(Ok(msg!("window-sleep-fade-skipped")));
                            Some(after)
                        }
                        SleepStart::Timer(after) => after,
                        SleepStart::Fading(..) => unreachable!("handled above"),
                    };
                    // Off ends a sleep timer's fade that still waits: the timer it fades under is gone, and it says no more
                    if after.is_none() {
                        if let Some(f) = self.fade.as_ref().filter(|f| f.sleep) {
                            f.quiet.store(true, Ordering::SeqCst);
                            f.stop.store(true, Ordering::SeqCst);
                        }
                    }
                    // shown once the speaker accepts it
                    if let Some(n) = &self.now {
                        self.sleep_asked = Some(n.source.clone());
                    }
                    let _ = self.act_tx.send(Job::Sleep(after));
                }
            }
    }

    /// The phone's sleep screen: the time left, the same lengths as the computer's menu and off, each a full-width button.
    pub fn phone_sleep(&mut self, ui: &mut egui::Ui) {
        /// The size of the time left of the sleep timer.
        const TIME_LEFT_SIZE: f32 = 26.0;
        // the speaker has not been read yet: not the same as nothing playing
        if self.now.is_none() {
            ui.label(mono(msg!("window-reading-speaker")));
            return;
        }
        let Some(n) = self.now.clone().filter(strip::visible) else {
            ui.label(prose(msg!("window-phone-sleep-nothing")));
            return;
        };
        self.sleep_refused = strip::still_refused(self.sleep_refused.take(), &n.source);
        if self.sleep_refused.is_some() {
            ui.label(prose(sleep::refused()));
            return;
        }
        match self.sleep {
            // the time left is the main fact on the page while a timer runs: large and in the bright text colour (blue means that something plays)
            Some(left) => ui.add(egui::Label::new(mono_sized(msg!("window-sleep-left", time = when::left(left)), TIME_LEFT_SIZE).color(PAPER)).wrap()),
            None => ui.label(prose(msg!("window-phone-sleep-none"))),
        };
        ui.add_space(6.0);
        // the same rules as the computer's menu: no fade next to one by hand, and while one waits only Off changes it
        let (fading_by_hand, waiting) = (self.fade.as_ref().is_some_and(|f| !f.sleep), self.fade.as_ref().is_some_and(|f| f.sleep));
        let announcing = self.announcing;
        let mut chosen = None;
        ui.add_enabled_ui(!waiting, |ui| {
            for m in when::MENU_MINUTES {
                if super::phone_widgets::button(ui, &when::menu_label(m)).clicked() {
                    chosen = Some(Some(Duration::from_secs(m * 60)));
                }
            }
        });
        // Off is for a timer that runs, with the lengths it replaces: the speaker only says how long is left, so no length is marked
        if (self.sleep.is_some() || waiting) && super::phone_widgets::button(ui, &msg!("window-phone-sleep-off")).clicked() {
            chosen = Some(None);
        }
        // a switch, like the other switches of the phone (it says On or Off)
        let can_fade = !fading_by_hand && !waiting && !announcing;
        let box_ = ui.add_enabled_ui(can_fade, |ui| super::phone_widgets::switch(ui, &msg!("window-phone-sleep-fade"), self.sleep_fade)).inner;
        if box_.clicked() {
            self.sleep_fade = !self.sleep_fade;
        }
        box_.on_hover_text(msg!("window-sleep-fade-tip")).on_disabled_hover_text(if announcing { msg!("window-announcing-hold") } else { msg!("window-sleep-fade-busy") });
        if waiting {
            ui.label(mono_sized(msg!("window-sleep-fade-waiting"), 11.5));
        }
        // greyed out for a fade that runs or waits (stopping it is what changes that); an announcement holds it for another reason, said on hover
        if fading_by_hand || waiting {
            ui.label(prose_sized(msg!("window-phone-sleep-fade-locked"), 12.0).color(MUTED));
        }
        if let Some(after) = chosen {
            self.sleep_chosen(ui.ctx(), after);
        }
    }

    /// The fade by hand, under the sleep timer: the volume goes down (or up) over a while, or the fade that runs is stopped. The same
    /// choices and the same rules as the computer's fade menu, each as a full-width row.
    pub fn phone_fade(&mut self, ui: &mut egui::Ui) {
        let pick = self.fade_rows(ui);
        self.fade_picked(ui.ctx(), pick);
    }

    fn fade_rows(&self, ui: &mut egui::Ui) -> Option<Option<(fading::Way, u64)>> {
        section(ui, &msg!("window-phone-fade"), None);
        let mut chosen = None;
        if let Some(f) = &self.fade {
            let left = f.ends.saturating_duration_since(Instant::now());
            let note = if f.sleep { if sleep_fading_now(f.ends, Instant::now()) { msg!("window-sleep-fade-now") } else { msg!("window-sleep-fade-waiting") } } else { msg!("window-fade-left", time = when::left(left)) };
            ui.label(mono(note).color(PAPER));
            if super::phone_widgets::button(ui, &msg!("window-fade-stop")).on_hover_text(if f.sleep { msg!("window-sleep-fade-stop-hover") } else { msg!("window-fade-stop-hover") }).clicked() {
                chosen = Some(None);
            }
            // the time left counts down
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return chosen;
        }
        if self.announcing {
            ui.label(prose(msg!("window-announcing-hold")));
            return chosen;
        }
        for m in fading::MENU_MINUTES {
            if super::phone_widgets::button(ui, &msg!("window-fade-out", time = when::menu_label(m))).clicked() {
                chosen = Some(Some((fading::Way::Out, m)));
            }
        }
        // a fade in on music that plays is always refused: greyed out, with the reason on hover
        let playing = self.now.as_ref().is_some_and(|n| n.state == crate::domain::Play::Playing);
        ui.add_enabled_ui(!playing, |ui| {
            for m in fading::MENU_MINUTES {
                if super::phone_widgets::button(ui, &msg!("window-fade-in", time = when::menu_label(m))).on_disabled_hover_text(msg!("window-fade-in-hover")).clicked() {
                    chosen = Some(Some((fading::Way::In, m)));
                }
            }
        });
        chosen
    }

    fn press(&mut self, a: Action) {
        if let (Action::Seek(to), Some(now)) = (a, self.now.as_mut()) {
            // show it at once; the next read confirms it
            *now = strip::after_seek(now, to);
            self.read_at = Instant::now();
        }
        let _ = self.act_tx.send(Job::Press(a));
    }

    /// The sleep button: a menu of lengths and Off, and the time left beside it.
    /// Returns what was chosen (Some(None) is Off).
    fn sleep_menu(&mut self, ui: &mut egui::Ui, button: bool) -> Option<Option<Duration>> {
        let mut chosen = None;
        // a fade by hand uses the room's volume: no second one next to it. A sleep timer with a fade waits for its
        // time: only Off changes that
        let (fading_by_hand, waiting) = (self.fade.as_ref().is_some_and(|f| !f.sleep), self.fade.as_ref().is_some_and(|f| f.sleep));
        let announcing = self.announcing;
        if button {
            let fade_on = &mut self.sleep_fade;
            ui.menu_button(mono_sized(msg!("window-sleep"), 11.5).color(if self.sleep.is_some() { ACCENT } else { PAPER }), |ui| {
                for m in when::MENU_MINUTES {
                    if ui.add_enabled(!waiting, egui::Button::new(when::menu_label(m))).clicked() {
                        chosen = Some(Some(Duration::from_secs(m * 60)));
                        ui.close();
                    }
                }
                let box_ = ui.add_enabled(!fading_by_hand && !waiting && !announcing, egui::Checkbox::new(fade_on, super::theme::checkbox_text(msg!("window-sleep-fade", time = when::left(SLEEP_FADE)))));
                box_.on_hover_text(msg!("window-sleep-fade-tip")).on_disabled_hover_text(if announcing { msg!("window-announcing-hold") } else { msg!("window-sleep-fade-busy") });
                if ui.button(msg!("window-sleep-off")).clicked() {
                    chosen = Some(None);
                    ui.close();
                }
            });
        }
        if let Some(left) = self.sleep {
            ui.label(mono_sized(msg!("window-sleep-left", time = when::left(left)), 11.5));
        }
        chosen
    }

    /// The fade button: a menu of lengths to fade the volume out or in over, or the time left and a way to stop the fade
    /// that runs. Returns what was chosen (Some(None) is stop).
    fn fade_menu(&self, ui: &mut egui::Ui) -> Option<Option<(fading::Way, u64)>> {
        let mut chosen = None;
        if let Some(f) = &self.fade {
            let left = f.ends.saturating_duration_since(Instant::now());
            let (note, hover) = if f.sleep { (if sleep_fading_now(f.ends, Instant::now()) { msg!("window-sleep-fade-now") } else { msg!("window-sleep-fade-waiting") }, msg!("window-sleep-fade-stop-hover")) } else { (msg!("window-fade-left", time = when::left(left)), msg!("window-fade-stop-hover")) };
            ui.label(mono_sized(note, 11.5)).on_hover_text(hover.as_str());
            if ui.button(mono_sized(msg!("window-fade-stop"), 11.5).color(ACCENT)).on_hover_text(hover.as_str()).clicked() {
                chosen = Some(None);
            }
            // the time left counts down
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return chosen;
        }
        if self.announcing {
            ui.add_enabled(false, egui::Button::new(mono_sized(msg!("window-fade-menu"), 11.5).color(PAPER))).on_disabled_hover_text(msg!("window-announcing-hold"));
            return chosen;
        }
        ui.menu_button(mono_sized(msg!("window-fade-menu"), 11.5).color(PAPER), |ui| {
            for m in fading::MENU_MINUTES {
                if ui.button(msg!("window-fade-out", time = when::menu_label(m))).clicked() {
                    chosen = Some(Some((fading::Way::Out, m)));
                    ui.close();
                }
            }
            ui.separator();
            // a fade in on music that plays is always refused: greyed out, with the reason on hover
            let playing = self.now.as_ref().is_some_and(|n| n.state == crate::domain::Play::Playing);
            for m in fading::MENU_MINUTES {
                let item = ui.add_enabled(!playing, egui::Button::new(msg!("window-fade-in", time = when::menu_label(m)))).on_disabled_hover_text(msg!("window-fade-in-hover"));
                if item.clicked() {
                    chosen = Some(Some((fading::Way::In, m)));
                    ui.close();
                }
            }
        });
        chosen
    }

    /// Fade the volume out and pause, or in up to the volume it has now, on a thread of its own: the window stays
    /// usable, and the fade puts the volume back on every way out (the same use case as the command line).
    fn start_fade(&mut self, ctx: &egui::Context, way: fading::Way, length: Duration) {
        if self.fade.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let ends = Instant::now() + length;
        // the demo has no speaker to fade and must not wait or keep a note
        if crate::adapters::demo::active() {
            // a plain notice: nothing runs, so the strip does not count as fading
            self.notices.push(Ok(msg!("window-fade-demo")));
            return;
        }
        let (sp, ctx, flag) = (self.sp.clone(), ctx.clone(), stop.clone());
        let thread = thread::spawn(move || {
            let store = super::store();
            let o = fade::Opts { way, length, to: None, only_if_playing: false };
            let said = tx.clone();
            let res = fade::fade(&*sp, &*store, &o, &fade::Waiting(&flag), &mut |m| {
                let _ = said.send(FadeNote::Said(m.to_string()));
                ctx.request_repaint();
            })
            .map_err(|e| match e.downcast_ref::<fade::Refused>() {
                // the window has no --to: it says its own thing, chosen by the kind of refusal
                Some(fade::Refused::InPlaying { room, .. }) => msg!("window-fade-in-playing", room = room.as_str()),
                Some(fade::Refused::BadTarget { room }) => msg!("window-fade-bad-target", room = room.as_str()),
                // the window never asks for `only_if_playing`, so its own words are the ones of the refusal
                Some(fade::Refused::NotPlaying { .. }) | None => e.to_string(),
            })
            .and_then(|d| if d.trouble { Err(d.said) } else { Ok(d.said) });
            let _ = tx.send(FadeNote::Ended(res));
            ctx.request_repaint();
        });
        self.fade = Some(RunningFade { stop, rx, ends, sleep: false, quiet: Arc::default(), thread: Some(thread) });
    }

    /// The sleep timer with a fade over its last part, on a thread of its own: it waits until the fade is due and then
    /// fades (the same use case as `sonostune sleep 30m --fade 5m`). The speaker's own timer is set first, so closing the
    /// window leaves a timer that still stops the music, without the fade.
    fn start_sleep_fade(&mut self, ctx: &egui::Context, after: Duration, length: Duration) {
        if self.fade.is_some() {
            return;
        }
        if crate::adapters::demo::active() {
            self.notices.push(Ok(msg!("window-fade-demo")));
            return;
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let quiet = Arc::new(AtomicBool::new(false));
        let (sp, ctx, flag, hush) = (self.sp.clone(), ctx.clone(), stop.clone(), quiet.clone());
        let thread = thread::spawn(move || {
            let store = super::store();
            let said = tx.clone();
            let res = sleep::set_fading(&*sp, &*store, after, length, &fade::Waiting(&flag), &mut |m| {
                let _ = said.send(FadeNote::Said(m.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(FadeNote::Ended(sleep_fade_note(res, hush.load(Ordering::SeqCst))));
            ctx.request_repaint();
        });
        self.fade = Some(RunningFade { stop, rx, ends: Instant::now() + after, sleep: true, quiet, thread: Some(thread) });
    }

    fn picture(&self, ui: &mut egui::Ui) {
        match &self.art.texture {
            Some(t) => {
                ui.add(egui::Image::new((t.id(), egui::vec2(ART, ART))).corner_radius(2));
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ART, ART), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, DIM);
            }
        }
    }

    /// The progress bar and its times. Returns a seek when it was clicked, or
    /// when a drag let go; while dragging nothing is sent.
    fn bar(&mut self, ui: &mut egui::Ui, pos: Option<Duration>, len: Duration, can_seek: bool) -> Option<Action> {
        let sense = if can_seek { egui::Sense::click_and_drag() } else { egui::Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), sense);
        let at = |resp: &egui::Response| -> Option<f32> {
            let x = resp.interact_pointer_pos()?.x;
            Some(((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0))
        };
        let mut out = None;
        if resp.dragged() {
            self.drag = at(&resp);
        }
        if resp.drag_stopped() {
            if let Some(f) = self.drag.take().or_else(|| at(&resp)) {
                out = Some(Action::Seek(strip::seek_target(f, len)));
            }
        } else if resp.clicked() {
            if let Some(f) = at(&resp) {
                out = Some(Action::Seek(strip::seek_target(f, len)));
            }
        }
        let shown = match self.drag {
            Some(f) => Some(strip::seek_target(f, len)),
            None => pos,
        };
        let f = strip::fraction(shown, Some(len)).unwrap_or(0.0);
        let track = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 4.0));
        let p = ui.painter();
        p.rect_filled(track, 2.0, LINE);
        p.rect_filled(egui::Rect::from_min_max(track.min, egui::pos2(track.left() + track.width() * f, track.max.y)), 2.0, ACCENT);
        if can_seek && (resp.hovered() || self.drag.is_some()) {
            p.circle_filled(egui::pos2(track.left() + track.width() * f, track.center().y), 5.0, PAPER);
        }
        if let Some(s) = shown {
            ui.label(mono(strip::times(s, len)));
        }
        out
    }
}

/// The window is laid out as a phone's: only there are the covers faded.
fn phone_layout(ctx: &egui::Context) -> bool {
    super::phone::shell_for(ctx.content_rect().width()) == super::phone::Shell::Phone
}

impl ArtCache {
    /// `speaker`: the speaker's IP number and port. Pictures come from there, and for Spotify from Spotify's own picture server.
    fn start(ctx: &egui::Context, speaker: Option<std::net::SocketAddr>) -> ArtCache {
        let (ask, asked) = channel::<Vec<ArtAddress>>();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        // ends when the strip is dropped and the sender with it
        thread::spawn(move || {
            while let Ok(mut url) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    url = newer;
                }
                let picture = art::fetch_first(&url, speaker, &art::SpotifyServer, art::TIMEOUT, art::MAX_BYTES).ok().and_then(|b| art::decode(&b));
                if tx.send((url, picture)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        ArtCache { url: None, retry: strip::ArtRetry::default(), texture: None, was: None, ask, rx }
    }

    fn fade_id() -> egui::Id {
        egui::Id::NULL.with("cover-fade")
    }

    /// What the phone shows as the cover: the new picture, or the one before while the new one is still on its way.
    fn shown(&self) -> Option<egui::TextureId> {
        self.texture.as_ref().or(self.was.as_ref()).map(|t| t.id())
    }

    fn waiting_id() -> egui::Id {
        egui::Id::NULL.with("cover-waiting-since")
    }

    /// How long the cover of the track before may stay while the picture of the new one is on its way: a slow answer would otherwise show
    /// the wrong cover for seconds. After this the empty cover shows.
    const OLD_STAYS: f64 = 1.0;

    /// Once a frame: how far the new picture has faded in over the old one. When it is whole the old one is let go (never more than one is
    /// kept), and while it fades the window asks for the next frame. Only the phone layout shows a fade: the computer's window does not, and
    /// does not ask for frames for it. While the new picture is on its way the old one goes after [Self::OLD_STAYS], with one frame asked for
    /// then.
    fn fade(&mut self, ctx: &egui::Context) {
        if !phone_layout(ctx) {
            self.was = None;
            super::transitions::set_cover_under(ctx, None);
            return;
        }
        let under = match (&self.texture, &self.was) {
            (Some(_), Some(was)) => {
                let how_far = super::motion::glide(ctx, Self::fade_id(), 1.0, super::motion::QUICK);
                (how_far < 1.0).then(|| (was.id(), how_far))
            }
            _ => None,
        };
        if under.is_none() && self.texture.is_some() {
            self.was = None;
        }
        if self.texture.is_none() && self.was.is_some() {
            let now = ctx.input(|i| i.time);
            let since = ctx.data(|d| d.get_temp::<f64>(Self::waiting_id())).unwrap_or(now);
            let left = Self::OLD_STAYS - (now - since);
            if left <= 0.0 {
                self.was = None;
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
        }
        super::transitions::set_cover_under(ctx, under);
    }

    /// Keep the picture for `want`: ask for it when the address changes, take a finished one.
    fn follow(&mut self, ctx: &egui::Context, want: Option<Vec<ArtAddress>>) {
        if self.url != want {
            self.url = want.clone();
            self.retry.reset();
            // the picture before stays until the next one is there; a track with no picture at all has none to show
            self.was = if want.is_some() { self.texture.take().or(self.was.take()) } else { None };
            self.texture = None;
            if self.was.is_some() {
                let now = ctx.input(|i| i.time);
                ctx.data_mut(|d| d.insert_temp(Self::waiting_id(), now));
            }
            if let Some(url) = want {
                let _ = self.ask.send(url);
            }
        }
        while let Ok((url, picture)) = self.rx.try_recv() {
            // a late answer for a track that has moved on is dropped
            if self.url.as_ref() == Some(&url) {
                if picture.is_none() {
                    // once more after a while: the speaker or the network may have been busy
                    self.retry.failed(Instant::now());
                    ctx.request_repaint_after(strip::ART_RETRY_AFTER);
                }
                self.texture = picture.map(|p| {
                    let image = egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba);
                    ctx.load_texture("now-playing-art", image, egui::TextureOptions::LINEAR)
                });
                if self.texture.is_some() {
                    // the new one fades in over the old one (the very first picture just appears: there is no old one)
                    if phone_layout(ctx) {
                        super::motion::start(ctx, Self::fade_id(), 0.0, 1.0, super::motion::QUICK);
                    }
                } else {
                    self.was = None;
                }
            }
        }
        if self.retry.due(Instant::now()) {
            if let Some(url) = &self.url {
                let _ = self.ask.send(url.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    use crate::ui::gui::phone::narrow;

    /// Something plays and the speaker has not said no to a timer for it: the phone offers the sleep screen.
    fn can_sleep(s: &Strip) -> bool {
        s.now.as_ref().is_some_and(|n| strip::visible(n) && strip::still_refused(s.sleep_refused.clone(), &n.source).is_none())
    }

    #[test]
    fn a_late_picture_for_an_earlier_track_is_dropped() {
        let ctx = egui::Context::default();
        let (ask, asked) = channel::<Vec<ArtAddress>>();
        let (tx, rx) = channel();
        let mut cache = ArtCache { url: None, retry: strip::ArtRetry::default(), texture: None, was: None, ask, rx };
        let one = vec![ArtAddress::Speaker("http://192.0.2.1:1400/getaa?s=1&u=a".into()), ArtAddress::Web("https://i.scdn.co/image/a".into())];
        let two = vec![ArtAddress::Speaker("http://192.0.2.1:1400/getaa?s=1&u=b".into()), ArtAddress::Web("https://i.scdn.co/image/b".into())];
        let picture = || Some(art::Picture { size: [1, 1], rgba: vec![255; 4] });
        cache.follow(&ctx, Some(one.clone()));
        cache.follow(&ctx, Some(two.clone()));
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), vec![one.clone(), two.clone()]);
        tx.send((one.clone(), picture())).unwrap();
        cache.follow(&ctx, Some(two.clone()));
        assert!(cache.texture.is_none(), "the answer for the first track is not shown for the second");
        // the same speaker address with another web address is another picture, too
        let mut other = two.clone();
        other[1] = ArtAddress::Web("https://i.scdn.co/image/c".into());
        tx.send((other, picture())).unwrap();
        cache.follow(&ctx, Some(two.clone()));
        assert!(cache.texture.is_none());
        tx.send((two.clone(), picture())).unwrap();
        cache.follow(&ctx, Some(two));
        assert!(cache.texture.is_some());
    }

    /// A cache with a made-up speaker, for the frames of the cover: a window that moves, and a way to answer for a track.
    #[allow(clippy::type_complexity)]
    fn cover_bench() -> (egui::Context, ArtCache, Sender<(Vec<ArtAddress>, Option<art::Picture>)>) {
        let ctx = egui::Context::default();
        for n in 0..3 {
            crate::ui::gui::motion::clock::step(&ctx, -4.0 + n as f64, egui::vec2(100.0, 100.0), vec![], &mut |_| {});
        }
        crate::ui::gui::motion::set_on(&ctx, true);
        let (ask, _asked) = channel::<Vec<ArtAddress>>();
        let (tx, rx) = channel();
        (ctx, ArtCache { url: None, retry: strip::ArtRetry::default(), texture: None, was: None, ask, rx }, tx)
    }

    fn track(n: u8) -> Vec<ArtAddress> {
        vec![ArtAddress::Web(format!("https://i.scdn.co/image/{n}"))]
    }

    fn picture() -> Option<art::Picture> {
        Some(art::Picture { size: [1, 1], rgba: vec![255; 4] })
    }

    /// One frame at `time`: the cover follows `want`. Says whether the window asked for another frame and what is under the new cover.
    fn cover_frame(ctx: &egui::Context, cache: &mut ArtCache, time: f64, want: Option<Vec<ArtAddress>>) -> (bool, Option<f32>) {
        let asked = crate::ui::gui::motion::clock::step(ctx, time, egui::vec2(100.0, 100.0), vec![], &mut |ui| {
            cache.follow(ui.ctx(), want.clone());
            cache.fade(ui.ctx());
        });
        (asked, crate::ui::gui::transitions::cover_under(ctx).map(|(_, f)| f))
    }

    #[test]
    fn the_first_cover_just_appears_and_asks_for_no_more_frames() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        assert!(cache.shown().is_none(), "nothing yet");
        tx.send((track(1), picture())).unwrap();
        assert_eq!(cover_frame(&ctx, &mut cache, 1.0, Some(track(1))).1, None, "no old one to fade from");
        assert!(cache.shown().is_some() && cache.was.is_none());
        cover_frame(&ctx, &mut cache, 1.5, Some(track(1)));
        assert!(!cover_frame(&ctx, &mut cache, 2.0, Some(track(1))).0);
    }

    #[test]
    fn the_next_cover_fades_in_over_the_old_one_which_stays_until_the_next_is_there() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 1.0, Some(track(1)));
        let first = cache.shown();
        // the next track: the old cover is still what is shown while the new one is on its way, not an empty cover
        cover_frame(&ctx, &mut cache, 2.0, Some(track(2)));
        assert_eq!(cache.shown(), first, "no flash of an empty cover");
        assert!(cache.texture.is_none() && cache.was.is_some());
        assert_eq!(cover_frame(&ctx, &mut cache, 2.5, Some(track(2))).1, None, "nothing fades while the new one is not there");
        // it arrives: it starts faint, over the old one
        tx.send((track(2), picture())).unwrap();
        let (asked, start) = cover_frame(&ctx, &mut cache, 2.8, Some(track(2)));
        assert_eq!(start, Some(0.0));
        assert!(asked);
        let (_, half) = cover_frame(&ctx, &mut cache, 2.8 + crate::ui::gui::motion::QUICK as f64 / 2.0, Some(track(2)));
        assert!(half.is_some_and(|f| f > 0.0 && f < 1.0), "{half:?}");
        // whole: the old one is let go, and the window asks for nothing more
        let (_, end) = cover_frame(&ctx, &mut cache, 2.8 + crate::ui::gui::motion::QUICK as f64 + 0.01, Some(track(2)));
        assert_eq!(end, None);
        assert!(cache.was.is_none(), "no old cover is kept once the new one is whole");
        cover_frame(&ctx, &mut cache, 5.0, Some(track(2)));
        assert!(!cover_frame(&ctx, &mut cache, 6.0, Some(track(2))).0);
    }

    /// The delay until the window's next frame that it asked for, as the frame at `time` says it (a long one when it asked for none).
    fn cover_delay(ctx: &egui::Context, cache: &mut ArtCache, time: f64, want: Option<Vec<ArtAddress>>, width: f32) -> Duration {
        let input = egui::RawInput { time: Some(time), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 100.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            cache.follow(ui.ctx(), want.clone());
            cache.fade(ui.ctx());
        });
        out.textures_delta.clear();
        out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX)
    }

    #[test]
    fn the_old_cover_goes_after_a_second_when_the_new_picture_is_slow_and_one_frame_is_asked_for_that() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 1.0, Some(track(1)));
        cover_frame(&ctx, &mut cache, 2.0, Some(track(2)));
        assert!(cache.shown().is_some(), "it stays at first, so there is no empty cover");
        // not a loop of frames: one frame is asked for, for the moment it goes
        let delay = cover_delay(&ctx, &mut cache, 2.3, Some(track(2)), 100.0);
        assert!(delay > Duration::from_millis(600) && delay <= Duration::from_millis(700), "{delay:?}");
        assert!(cache.shown().is_some());
        cover_frame(&ctx, &mut cache, 2.99, Some(track(2)));
        assert!(cache.shown().is_some(), "not yet");
        cover_frame(&ctx, &mut cache, 3.01, Some(track(2)));
        assert!(cache.shown().is_none() && cache.was.is_none(), "after a second the wrong cover is gone: the empty cover shows");
        assert!(cover_delay(&ctx, &mut cache, 4.0, Some(track(2)), 100.0) > Duration::from_secs(1), "and nothing more is asked");
        // the picture comes at last: it just appears, there is nothing to fade from
        tx.send((track(2), picture())).unwrap();
        assert_eq!(cover_frame(&ctx, &mut cache, 5.0, Some(track(2))).1, None);
        assert!(cache.shown().is_some());
    }

    #[test]
    fn the_computers_window_does_not_ask_for_frames_for_a_fade_it_does_not_draw() {
        let (ctx, mut cache, tx) = cover_bench();
        let wide = 900.0;
        cover_delay(&ctx, &mut cache, 0.0, Some(track(1)), wide);
        tx.send((track(1), picture())).unwrap();
        cover_delay(&ctx, &mut cache, 1.0, Some(track(1)), wide);
        cover_delay(&ctx, &mut cache, 1.5, Some(track(1)), wide);
        cover_delay(&ctx, &mut cache, 2.0, Some(track(2)), wide);
        tx.send((track(2), picture())).unwrap();
        for (i, t) in [3.0, 3.05, 3.1, 3.2].into_iter().enumerate() {
            let delay = cover_delay(&ctx, &mut cache, t, Some(track(2)), wide);
            assert!(delay > Duration::from_secs(1), "frame {i}: the computer's window asked for a frame after {delay:?}");
        }
        assert!(cache.was.is_none(), "no old cover is kept where none is drawn");
        // the same on the phone does ask
        let (ctx, mut cache, tx) = cover_bench();
        cover_delay(&ctx, &mut cache, 0.0, Some(track(1)), 100.0);
        tx.send((track(1), picture())).unwrap();
        cover_delay(&ctx, &mut cache, 1.0, Some(track(1)), 100.0);
        cover_delay(&ctx, &mut cache, 1.5, Some(track(1)), 100.0);
        cover_delay(&ctx, &mut cache, 2.0, Some(track(2)), 100.0);
        tx.send((track(2), picture())).unwrap();
        assert!(cover_delay(&ctx, &mut cache, 2.2, Some(track(2)), 100.0) < Duration::from_secs(1), "the phone fades, so it asks");
    }

    #[test]
    fn a_window_that_becomes_wide_during_a_fade_lets_the_old_cover_go_at_once() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_delay(&ctx, &mut cache, 0.0, Some(track(1)), 100.0);
        tx.send((track(1), picture())).unwrap();
        cover_delay(&ctx, &mut cache, 1.0, Some(track(1)), 100.0);
        cover_delay(&ctx, &mut cache, 2.0, Some(track(2)), 100.0);
        tx.send((track(2), picture())).unwrap();
        cover_delay(&ctx, &mut cache, 2.2, Some(track(2)), 100.0);
        assert!(cache.was.is_some(), "it fades");
        cover_delay(&ctx, &mut cache, 2.21, Some(track(2)), 900.0);
        assert!(cache.was.is_none(), "nothing draws the fade in the wide window");
    }

    #[test]
    fn only_one_old_cover_is_kept_however_fast_the_tracks_change() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 1.0, Some(track(1)));
        for (i, n) in [2u8, 3, 4].into_iter().enumerate() {
            cover_frame(&ctx, &mut cache, 2.0 + i as f64, Some(track(n)));
            assert!(cache.texture.is_none() && cache.was.is_some(), "track {n}: the one before is kept, and no more");
        }
        tx.send((track(4), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 6.0, Some(track(4)));
        tx.send((track(5), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 6.05, Some(track(5)));
        assert!(cache.was.is_some() && cache.texture.is_some(), "the new one over the one before, and no third");
        tx.send((track(6), picture())).unwrap();
        let (before, after) = (cache.texture.as_ref().map(|t| t.id()), {
            cover_frame(&ctx, &mut cache, 6.1, Some(track(5)));
            cache.texture.as_ref().map(|t| t.id())
        });
        assert_eq!(before, after, "a picture for a track that moved on is dropped");
    }

    #[test]
    fn a_track_without_a_picture_or_whose_picture_fails_leaves_no_old_cover_behind() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 1.0, Some(track(1)));
        cover_frame(&ctx, &mut cache, 2.0, None);
        assert!(cache.shown().is_none() && cache.was.is_none(), "a track with no cover address shows none");
        cover_frame(&ctx, &mut cache, 3.0, Some(track(2)));
        tx.send((track(2), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 4.0, Some(track(2)));
        cover_frame(&ctx, &mut cache, 5.0, Some(track(3)));
        tx.send((track(3), None)).unwrap();
        cover_frame(&ctx, &mut cache, 6.0, Some(track(3)));
        assert!(cache.shown().is_none(), "the picture of the track before is not shown for a track whose own could not be read");
    }

    #[test]
    fn with_animations_off_the_new_cover_is_whole_at_once_also_when_they_go_off_in_the_middle() {
        let (ctx, mut cache, tx) = cover_bench();
        cover_frame(&ctx, &mut cache, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut cache, 1.0, Some(track(1)));
        crate::ui::gui::motion::set_on(&ctx, false);
        cover_frame(&ctx, &mut cache, 2.0, Some(track(2)));
        tx.send((track(2), picture())).unwrap();
        assert_eq!(cover_frame(&ctx, &mut cache, 3.0, Some(track(2))).1, None);
        assert!(cache.was.is_none());
        crate::ui::gui::motion::set_on(&ctx, true);
        cover_frame(&ctx, &mut cache, 4.0, Some(track(3)));
        tx.send((track(3), picture())).unwrap();
        assert!(cover_frame(&ctx, &mut cache, 5.0, Some(track(3))).1.is_some());
        crate::ui::gui::motion::set_on(&ctx, false);
        assert_eq!(cover_frame(&ctx, &mut cache, 5.03, Some(track(3))).1, None, "off in the middle: whole at once");
        assert!(cache.was.is_none());
    }

    #[test]
    fn a_new_room_shows_its_cover_without_a_fade_from_the_old_rooms() {
        // (a room has a cache of its own: there is no old cover to fade from, whatever the other room showed)
        let (ctx, mut old, tx) = cover_bench();
        cover_frame(&ctx, &mut old, 0.0, Some(track(1)));
        tx.send((track(1), picture())).unwrap();
        cover_frame(&ctx, &mut old, 1.0, Some(track(1)));
        let (ask, _asked) = channel::<Vec<ArtAddress>>();
        let (tx2, rx) = channel();
        let mut new = ArtCache { url: None, retry: strip::ArtRetry::default(), texture: None, was: None, ask, rx };
        cover_frame(&ctx, &mut new, 2.0, Some(track(9)));
        tx2.send((track(9), picture())).unwrap();
        assert_eq!(cover_frame(&ctx, &mut new, 2.1, Some(track(9))).1, None);
    }

    /// A strip that has read what the fake speaker plays (or that nothing does).
    fn strip_of(sp: &Arc<FakeSpeaker>) -> Strip {
        let ctx = egui::Context::default();
        let live = Live::start(Arc::new(crate::adapters::demo::DemoEvents));
        let mut s = Strip::start(&ctx, sp.clone(), &live);
        let until = Instant::now() + Duration::from_secs(5);
        while s.now.is_none() && Instant::now() < until {
            s.drain(&ctx);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(s.now.is_some(), "the strip read the speaker");
        s
    }

    fn wait_for(s: &mut Strip, what: impl Fn(&Strip) -> bool) {
        let ctx = egui::Context::default();
        let until = Instant::now() + Duration::from_secs(5);
        while !what(s) && Instant::now() < until {
            s.drain(&ctx);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(what(s), "it did not happen in time");
    }

    #[test]
    fn the_sleep_screen_has_the_computers_lengths_and_off_as_big_buttons() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        assert!(can_sleep(&s));
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert_eq!(frame.pressable.len(), when::MENU_MINUTES.len() + 1, "each length and the fade box: no timer runs, so there is no off");
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn while_an_announcement_runs_the_fade_box_is_greyed_out_and_comes_back() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        let fade_box = frame.pressable[when::MENU_MINUTES.len()];
        s.set_announcing(true);
        window.tap(fade_box.center(), &mut |ui| s.phone_sleep(ui));
        assert!(!s.sleep_fade, "a tap on the greyed out box does nothing");
        // a timer without a fade still starts: only the fade is held
        s.set_announcing(false);
        window.tap(fade_box.center(), &mut |ui| s.phone_sleep(ui));
        assert!(s.sleep_fade, "and it works again when the announcement ends");
    }

    #[test]
    fn while_an_announcement_runs_the_fade_menu_offers_nothing() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        s.set_announcing(true);
        assert!(s.announcing);
        let window = narrow::Window::new();
        let mut chosen = Some(None);
        window.frame(vec![], &mut |ui| chosen = s.fade_menu(ui));
        assert_eq!(chosen, None, "no fade can be chosen");
        s.set_announcing(false);
        assert!(!s.announcing);
    }

    #[test]
    fn the_sleep_switch_has_its_own_words_and_a_greyed_out_one_says_to_stop_the_fade_only_when_that_is_the_reason() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        let window = narrow::Window::new();
        let (switch, locked, button) = (msg!("window-phone-sleep-fade"), msg!("window-phone-sleep-fade-locked"), msg!("window-fade-out", time = when::menu_label(when::MENU_MINUTES[0])));
        let idle = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        let has = |f: &narrow::Frame, word: &str| f.words.iter().any(|(_, t)| t.eq_ignore_ascii_case(word));
        assert!(has(&idle, &switch), "{}", idle.text);
        assert!(!has(&idle, &locked), "nothing is greyed out: no reason to give");
        assert_ne!(switch, msg!("window-sleep-fade", time = when::left(SLEEP_FADE)), "not the computer's words");
        assert_ne!(switch.to_lowercase(), button.to_lowercase(), "the switch and the fade button do not read alike");
        // an announcement greys it out, and stopping a fade is not what helps
        s.set_announcing(true);
        let announcing = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(!has(&announcing, &locked), "{}", announcing.text);
        s.set_announcing(false);
        // a fade that waits for the end of the timer greys it out: stopping the fade is what changes that
        window.tap(idle.pressable[when::MENU_MINUTES.len()].center(), &mut |ui| s.phone_sleep(ui));
        window.tap(idle.pressable[1].center(), &mut |ui| s.phone_sleep(ui));
        assert!(s.fade.as_ref().is_some_and(|f| f.sleep), "a fade waits for the end of the timer");
        let waiting = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(has(&waiting, &locked), "{}", waiting.text);
        assert_eq!(narrow::problem(&waiting), None);
    }

    #[test]
    fn the_fade_box_on_the_sleep_screen_starts_a_fade_with_the_timer() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        // the fade box sits under the lengths (and under off, while a timer runs)
        let fade_box = frame.pressable[when::MENU_MINUTES.len()];
        window.tap(fade_box.center(), &mut |ui| s.phone_sleep(ui));
        assert!(s.sleep_fade, "the box is ticked");
        window.tap(frame.pressable[1].center(), &mut |ui| s.phone_sleep(ui));
        assert!(s.fade.as_ref().is_some_and(|f| f.sleep), "a fade waits for the end of the timer");
        // while it waits the lengths and the box are greyed out; the screen still fits
        let waiting = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert_eq!(narrow::problem(&waiting), None);
        // off ends the fade that waits, and the timer: it is directly under the lengths, above the fade box
        assert_eq!(waiting.pressable.len(), when::MENU_MINUTES.len() + 2, "the lengths, off, and the fade box");
        window.tap(waiting.pressable[when::MENU_MINUTES.len()].center(), &mut |ui| s.phone_sleep(ui));
        wait_for(&mut s, |s| s.sleep.is_none());
        assert!(s.fade.as_ref().is_none_or(|f| f.stop.load(Ordering::SeqCst)), "the waiting fade was told to stop");
    }

    #[test]
    fn one_tap_sets_the_timer_and_the_screen_shows_the_time_left_and_off_cancels_it() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        // the second length is 30 minutes
        window.tap(frame.pressable[1].center(), &mut |ui| s.phone_sleep(ui));
        wait_for(&mut s, |s| s.sleep.is_some());
        assert_eq!(sp.sleep_timer().unwrap().map(|d| d.as_secs() / 60), Some(30));
        let shown = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert_eq!(narrow::problem(&shown), None);
        // off comes with the timer, directly under the lengths
        assert_eq!(shown.pressable.len(), frame.pressable.len() + 1);
        window.tap(shown.pressable[when::MENU_MINUTES.len()].center(), &mut |ui| s.phone_sleep(ui));
        wait_for(&mut s, |s| s.sleep.is_none());
        assert_eq!(sp.sleep_timer().unwrap(), None);
    }

    #[test]
    fn before_the_speaker_is_read_the_sleep_screen_says_it_is_reading_not_that_nothing_plays() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        let read = s.now.take().unwrap();
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(frame.pressable.is_empty());
        // the mono face draws capitals
        let seen = frame.text.to_lowercase();
        assert!(seen.contains(&msg!("window-reading-speaker")), "{seen}");
        assert!(!seen.contains(&msg!("window-phone-sleep-nothing").to_lowercase()));
        // once it is read and quiet, it says so
        s.now = Some(NowPlaying { source: Source::Nothing, state: crate::domain::Play::Stopped, ..read });
        let quiet = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(quiet.text.to_lowercase().contains(&msg!("window-phone-sleep-nothing").to_lowercase()), "{}", quiet.text);
    }

    #[test]
    fn nothing_playing_means_no_sleep_button_and_a_screen_that_says_why() {
        let sp = Arc::new(FakeSpeaker::new());
        let mut s = strip_of(&sp);
        // the speaker went quiet since the screen was opened
        s.now = s.now.take().map(|n| NowPlaying { source: Source::Nothing, state: crate::domain::Play::Stopped, ..n });
        assert!(!can_sleep(&s));
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(frame.pressable.is_empty(), "nothing to press");
        assert_eq!(narrow::problem(&frame), None);
    }

    #[test]
    fn a_speaker_that_says_no_to_the_timer_takes_its_button_away() {
        let sp = Arc::new(FakeSpeaker::new());
        sp.refuse_sleep(true);
        let mut s = strip_of(&sp);
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        window.tap(frame.pressable[0].center(), &mut |ui| s.phone_sleep(ui));
        wait_for(&mut s, |s| s.sleep_refused.is_some());
        assert!(!can_sleep(&s));
        let after = window.frame(vec![], &mut |ui| s.phone_sleep(ui));
        assert!(after.pressable.is_empty(), "the buttons are gone and a sentence says why");
    }

    #[test]
    fn the_sleep_menu_starts_a_fade_only_when_asked_and_never_for_off() {
        let m = |n: u64| Duration::from_secs(n * 60);
        assert_eq!(sleep_start(Some(m(30)), false, false), SleepStart::Timer(Some(m(30))));
        assert_eq!(sleep_start(Some(m(30)), true, false), SleepStart::Fading(m(30), m(5)));
        assert_eq!(sleep_start(None, true, false), SleepStart::Timer(None), "off has nothing to fade");
        // a timer no longer than the fade is a plain timer: the fade would be the whole of it
        assert_eq!(sleep_start(Some(m(5)), true, false), SleepStart::Timer(Some(m(5))));
        // a fade by hand runs: the timer is still set, and the missing fade is told, not dropped
        assert_eq!(sleep_start(Some(m(30)), true, true), SleepStart::NoFade(m(30)));
        assert_eq!(sleep_start(Some(m(30)), false, true), SleepStart::Timer(Some(m(30))), "no fade asked for, nothing to tell");
        assert_eq!(sleep_start(None, true, true), SleepStart::Timer(None));
        assert!(when::MENU_MINUTES.iter().all(|&min| m(min) > SLEEP_FADE), "every menu choice has room for the fade");
    }

    #[test]
    fn the_sleep_fade_says_it_is_fading_only_in_the_last_part() {
        let now = Instant::now();
        assert!(!sleep_fading_now(now + Duration::from_secs(20 * 60), now), "still waiting");
        assert!(!sleep_fading_now(now + SLEEP_FADE + Duration::from_secs(1), now));
        assert!(sleep_fading_now(now + SLEEP_FADE, now), "the fade is due");
        assert!(sleep_fading_now(now + Duration::from_secs(10), now));
        assert!(sleep_fading_now(now, now), "at the end");
    }

    #[test]
    fn a_sleep_fade_says_its_own_words_in_the_window() {
        use crate::app::fakes::{FakeSpeaker, MemStore};
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let stop = AtomicBool::new(true);
        let res = || sleep::set_fading(&sp, &store, Duration::from_secs(1800), SLEEP_FADE, &fade::Waiting(&stop), &mut |_| {});
        let said = sleep_fade_note(res(), false).unwrap();
        assert!(said.contains("fade") && said.contains("timer") && !said.contains("sonostune sleep off") && !said.contains("run:"), "no terminal command in the window: {said}");
        assert_eq!(sleep_fade_note(res(), true), Ok(String::new()), "after Off nothing more is said");
        // a trouble and an error still come through as errors
        let trouble = sleep::Faded { said: "the volume is not back".into(), trouble: true, stopped_waiting: false };
        assert_eq!(sleep_fade_note(Ok(trouble), true), Err("the volume is not back".into()));
        assert!(sleep_fade_note(Err("no".into()), true).is_err());
    }

    #[test]
    fn a_sleep_fade_on_a_fixed_volume_says_so_and_sets_no_timer() {
        use crate::app::fakes::{FakeSpeaker, MemStore};
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        sp.edit(|s| s.caps.fixed_volume = true);
        let stop = AtomicBool::new(false);
        let said = sleep_fade_note(sleep::set_fading(&sp, &store, Duration::from_secs(1800), SLEEP_FADE, &fade::Waiting(&stop), &mut |_| {}), false).unwrap_err();
        assert!(said.contains("is fixed") && said.contains("Nothing was changed"), "{said}");
        assert!(sp.actions().is_empty(), "no timer was set: {:?}", sp.actions());
    }

    #[test]
    fn the_sleep_fade_stopped_while_it_waits_leaves_the_timer_and_the_volume() {
        use crate::app::fakes::{FakeSpeaker, MemStore};
        let (sp, store) = (FakeSpeaker::new(), MemStore::default());
        let stop = AtomicBool::new(true);
        let before = sp.room_volume(sp.player()).unwrap();
        let done = sleep::set_fading(&sp, &store, Duration::from_secs(1800), SLEEP_FADE, &fade::Waiting(&stop), &mut |_| {}).unwrap();
        assert!(!done.trouble && done.said.contains("sonostune sleep off"), "{}", done.said);
        assert_eq!(sp.sleep_timer().unwrap(), Some(Duration::from_secs(1800)), "the speaker's timer stays");
        assert_eq!(sp.room_volume(sp.player()).unwrap(), before);
    }

    #[test]
    fn ending_a_fade_stops_it_and_waits_until_it_is_done() {
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (flag, finished) = (stop.clone(), done.clone());
        // a stand-in for the fade: it runs until it is told to stop, then takes a moment to put the volume back
        let thread = thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            thread::sleep(Duration::from_millis(100));
            finished.store(true, Ordering::SeqCst);
        });
        let (_tx, rx) = channel();
        RunningFade { stop, rx, ends: Instant::now(), sleep: false, quiet: Arc::default(), thread: Some(thread) }.end();
        assert!(done.load(Ordering::SeqCst), "end() returned before the volume was back");
    }
}
