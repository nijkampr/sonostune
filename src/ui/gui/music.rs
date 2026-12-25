//! Music servers on the network (a NAS or a media server app) and the music library set up in Sonos itself: look for them,
//! open one, browse its folders with a back button, and play an album or a
//! song on the speaker, or add it to the end of the queue.
//!
//! Everything that touches the network runs on a worker thread, so the window
//! never waits. Playing an album replaces the queue, so when the queue holds
//! songs it asks first. What things are called and what gets said comes from
//! `app::library`; this file only draws.

use crate::app::ports::Device;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui;

use super::panel::direct;
use super::theme::{prose, prose_sized, mono, mono_sized, primary, folded, toggle, ACCENT, MUTED, PAPER};
use crate::adapters::art;
use crate::adapters::upnp::UpnpServers;
use crate::app::library::{self as music, Children, Started, Target};
use crate::app::ports::Servers;
use crate::app::speakerlib::WithSpeaker;
use crate::domain::now::{art_url, ArtAddress};
use std::collections::HashMap;
use crate::app::queue::{Mode, Replacing};
use crate::domain::musicserver::{self, Node, Server};
use crate::domain::now::clean_text;
use crate::i18n::msg;

/// How many things of a folder show before "show more".
const SHORT: usize = 40;

/// How a browse changes where we are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nav {
    /// Into a folder.
    Push,
    /// Back up one.
    Pop,
    /// Instead of the last one: a new search from a list of search results takes its place.
    Replace,
}

enum Job {
    Search,
    /// Look for words inside a group of the speaker's own library (Albums, Artists, ...).
    Find { server: Server, id: String, words: String, nav: Nav },
    Browse { server: Server, id: String, title: String, nav: Nav },
    /// Something picked from a folder, how to play it, and whether the person already agreed to replace the queue.
    Play { server: Server, node: Box<Node>, mode: Mode, agreed: bool },
}

enum Said {
    /// The servers found, and what to say about the speaker's own library when it is still being read.
    Servers(Result<(Vec<Server>, Option<String>), String>),
    Listed(Result<Listed, String>),
    Note(Result<String, String>),
    /// Playing this replaces the songs in the queue: ask first. With a note on whose queue it is, when that isn't this room's.
    Ask(Box<(Server, Node)>, Replacing, Option<String>),
}

struct Listed {
    server: Server,
    id: String,
    title: String,
    nav: Nav,
    children: Children,
    /// The words of the search that made this list: they stay in the box.
    words: Option<String>,
}

/// The server that is open and the folders we went through to get here (the first is the top).
struct Open {
    server: Server,
    trail: Vec<(String, String)>,
    children: Option<Children>,
    shown: usize,
    /// What is typed in the search box.
    words: String,
}

pub struct Music {
    /// What the last search found. None until it was pressed.
    servers: Option<Vec<Server>>,
    /// The speaker's own library is still being read.
    note: Option<String>,
    searching: bool,
    problem: Option<String>,
    open: Option<Open>,
    /// A listing is on its way.
    loading: bool,
    /// A play or add is on its way: its buttons stay off until it answers, so a second click can't queue the album twice.
    working: bool,
    job_tx: Sender<Job>,
    said_rx: Receiver<Said>,
    /// The thing waiting for a yes, and what it would replace.
    ask: Option<(Box<(Server, Node)>, Replacing)>,
    /// The worker crashed and this was said.
    ended: bool,
    /// Album covers: what was asked, what came back (None: no picture, a plain square is shown).
    covers: HashMap<String, Option<egui::TextureHandle>>,
    cover_tx: Sender<String>,
    cover_rx: Receiver<(String, Option<art::Picture>)>,
    /// Only for a picture: the speaker, to read the made-up library at once.
    sp: Arc<dyn Device>,
}

/// The most covers kept as pictures at once.
const MOST_COVERS: usize = 200;

/// The speaker's own library and the music servers of the network, as one source.
fn sources(sp: &Arc<dyn Device>) -> WithSpeaker<'static> {
    let player = sp.player();
    WithSpeaker::new(&UpnpServers, Some(crate::adapters::speakerlib::opener(player.clone())), &clean_text(&player.room))
}

impl Music {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Music {
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel::<Said>();
        let (ctx_job, sp_job) = (ctx.clone(), sp.clone());
        thread::spawn(move || {
            let (ctx, sp) = (ctx_job, sp_job);
            while let Ok(job) = job_rx.recv() {
                let said = match job {
                    Job::Search => {
                        let src = sources(&sp);
                        Said::Servers(music::servers(&src).map(|list| (list, src.note())).map_err(|e| e.to_string()))
                    }
                    Job::Find { server, id, words, nav } => Said::Listed(find(&sources(&sp), server, &id, words, nav)),
                    Job::Browse { server, id, title, nav } => {
                        let ms = sources(&sp).open(&server);
                        Said::Listed(music::children(&*ms, &id).map(|children| Listed { server, id, title, nav, children, words: None }).map_err(|e| e.to_string()))
                    }
                    Job::Play { server, node, mode, agreed } => play(&sp, &server, *node, mode, agreed),
                };
                if said_tx.send(said).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        // covers are fetched one at a time, and only for rows that are on screen
        let (cover_tx, cover_asked) = channel::<String>();
        let (cover_done, cover_rx) = channel::<(String, Option<art::Picture>)>();
        let (base, at) = (format!("http://{}", sp.player().address.trim_start_matches("http://").trim_end_matches('/')), art::literal_addr(&sp.player().address));
        let ctx2 = ctx.clone();
        thread::spawn(move || {
            while let Ok(raw) = cover_asked.recv() {
                let picture = art_url(&raw, &base).and_then(|url| art::fetch_first(&[ArtAddress::Speaker(url)], at, &art::SpotifyServer, art::TIMEOUT, art::MAX_BYTES).ok()).and_then(|b| art::decode(&b));
                if cover_done.send((raw, picture)).is_err() {
                    break;
                }
                ctx2.request_repaint();
            }
        });
        Music { sp, covers: HashMap::new(), cover_tx, cover_rx, note: None, servers: None, searching: false, problem: None, open: None, loading: false, working: false, job_tx, said_rx, ask: None, ended: false }
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT, in the demo): `musiclib` opens the Albums of the made-up library of the speaker,
    /// `musicsearch` shows what a search for "harbour" finds, and `musictop` shows the list of sources with the library in it.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        let has = |w: &str| looks.iter().any(|l| l == w);
        if !(has("musiclib") || has("musicsearch") || has("musictop")) || self.open.is_some() || self.servers.is_some() || !crate::adapters::demo::active() {
            return;
        }
        let src = sources(&self.sp);
        let Ok(list) = music::servers(&src) else { return };
        if has("musictop") {
            self.servers = Some(list);
            return;
        }
        let server = list[0].clone();
        let ms = src.open(&server);
        let (id, title, children) = if has("musicsearch") {
            match music::look_for(&*ms, None, Some("A:ALBUM"), "harbour") {
                Ok(music::View::Folder { id, title, children }) => (id, title, children),
                _ => return,
            }
        } else {
            match music::children(&*ms, "A:ALBUM") {
                Ok(c) => ("A:ALBUM".to_string(), msg!("speakerlib-albums"), c),
                Err(_) => return,
            }
        };
        self.open = Some(Open { server: server.clone(), trail: { let mut t = vec![("0".to_string(), clean_text(&server.name))]; if has("musicsearch") { t.push(("A:ALBUM".into(), msg!("speakerlib-albums"))); } t.push((id, title)); t }, children: Some(children), shown: SHORT, words: if has("musicsearch") { "harbour".into() } else { String::new() } });
    }

    /// Take what the worker found. Returns what playing said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let mut notes = Vec::new();
        let (said, gone) = super::take_all(&self.said_rx);
        if gone && !std::mem::replace(&mut self.ended, true) {
            (self.searching, self.loading, self.working) = (false, false, false);
            notes.push(Err(super::worker_gone()));
        }
        for s in said {
            match s {
                Said::Servers(r) => {
                    self.searching = false;
                    match r {
                        Ok((list, note)) => {
                            // the note is for a library that is listed but still being read; no library, nothing to say
                            self.note = note.filter(|_| list.iter().any(|s| crate::domain::speakerlib::is_speakers(&s.id)));
                            self.servers = Some(list);
                            self.problem = None;
                        }
                        Err(e) => {
                            self.servers = None;
                            self.problem = Some(e);
                        }
                    }
                }
                Said::Listed(r) => {
                    self.loading = false;
                    match r {
                        Ok(l) => self.arrive(l),
                        // where we were stays as it was
                        Err(e) => self.problem = Some(e),
                    }
                }
                Said::Note(n) => {
                    self.working = false;
                    notes.push(n);
                }
                Said::Ask(what, r, who) => {
                    self.working = false;
                    notes.extend(who.map(Ok));
                    self.ask = Some((what, r));
                }
            }
        }
        notes
    }

    fn arrive(&mut self, l: Listed) {
        self.problem = None;
        let trail = match self.open.take() {
            Some(o) if o.server.id == l.server.id => {
                let mut t = o.trail;
                match l.nav {
                    Nav::Push => t.push((l.id, l.title)),
                    Nav::Pop => {
                        t.pop();
                    }
                    Nav::Replace => {
                        t.pop();
                        t.push((l.id, l.title));
                    }
                }
                t
            }
            _ => vec![(l.id, l.title)],
        };
        self.open = Some(Open { server: l.server, trail, children: Some(l.children), shown: SHORT, words: l.words.unwrap_or_default() });
    }

    fn browse(&mut self, server: &Server, id: &str, title: &str, nav: Nav) {
        self.loading = true;
        let _ = self.job_tx.send(Job::Browse { server: server.clone(), id: id.into(), title: title.into(), nav });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !folded(ui, "music", &msg!("window-section-music"), Some(mono(msg!("window-music-on-network")))) {
            return;
        }
        if let Some(p) = &self.problem {
            ui.label(prose_sized(p, 12.0).color(PAPER));
        }
        while let Ok((raw, picture)) = self.cover_rx.try_recv() {
            if self.covers.len() >= MOST_COVERS {
                self.covers.clear();
            }
            let texture = picture.map(|p| ui.ctx().load_texture("music-cover", egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba), egui::TextureOptions::LINEAR));
            self.covers.insert(raw, texture);
        }
        if self.open.is_some() {
            self.folder_ui(ui);
        } else {
            self.servers_ui(ui);
        }
        if self.working {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(mono(msg!("window-music-working")));
            });
        }
        self.ask_ui(ui);
    }

    fn servers_ui(&mut self, ui: &mut egui::Ui) {
        if self.searching {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(mono(msg!("window-music-looking")));
            });
            return;
        }
        let mut open = None;
        match &self.servers {
            None => {
                ui.label(prose_sized(msg!("window-music-explain"), 12.0).color(MUTED));
            }
            Some(list) => {
                for s in list {
                    ui.add_enabled_ui(!self.loading, |ui| ui.horizontal(|ui| {
                        if toggle(ui, &msg!("window-open"), false).on_hover_text(msg!("window-open-tip", title = clean_text(&s.name))).clicked() {
                            open = Some(s.clone());
                        }
                        ui.add(egui::Label::new(mono(clean_text(&s.name)).color(PAPER)).truncate());
                    }));
                }
            }
        }
        if let Some(note) = &self.note {
            ui.label(prose_sized(note, 12.0).color(MUTED));
        }
        let label = if self.servers.is_some() || self.problem.is_some() { msg!("window-music-look-again") } else { msg!("window-music-look") };
        if toggle(ui, &label, false).on_hover_text(msg!("window-music-look-tip")).clicked() {
            self.searching = true;
            let _ = self.job_tx.send(Job::Search);
        }
        if let Some(s) = open {
            self.browse(&s, "0", &clean_text(&s.name), Nav::Push);
        }
    }

    fn folder_ui(&mut self, ui: &mut egui::Ui) {
        let Some(o) = &mut self.open else { return };
        let server = o.server.clone();
        let here_title = o.trail.last().map(|t| t.1.clone()).unwrap_or_default();
        let (mut back, mut go_in, mut play) = (false, None, None);
        ui.horizontal(|ui| {
            let word = if o.trail.len() > 1 { msg!("window-music-back") } else { msg!("window-music-servers") };
            if ui.add_enabled(!self.loading, egui::Button::new(mono(word))).clicked() {
                back = true;
            }
            ui.add(egui::Label::new(mono(clean_text(&here_title)).color(ACCENT)).truncate());
        });
        // a search works inside one group of the speaker's own library (Albums, Artists, ...), not at the top and not in a result list
        let here_id = o.trail.last().map(|t| t.0.clone()).unwrap_or_default();
        let speakers = crate::domain::speakerlib::is_speakers(&server.id);
        let mut find = None;
        // a list of search results has the box too, with the words in it: a new search looks in the same group again, not in the results
        let in_results = crate::domain::speakerlib::is_search(&here_id);
        let group_id = group_of(&here_id);
        if speakers && (in_results || crate::domain::speakerlib::Category::of(&here_id).is_some()) {
            ui.horizontal(|ui| {
                let hint = msg!("window-music-search-hint");
                let edit = ui.add(super::theme::line_edit(&mut o.words).hint_text(hint).desired_width(160.0).char_limit(crate::domain::speakerlib::LONGEST_SEARCH));
                let pressed = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let go = ui.add_enabled(!(self.loading || self.working), egui::Button::new(mono(msg!("window-music-search")))).on_hover_text(msg!("window-music-search-tip")).clicked();
                if (go || pressed) && !o.words.trim().is_empty() && !self.loading {
                    find = Some((o.words.trim().to_string(), if in_results { Nav::Replace } else { Nav::Push }));
                }
            });
        }
        if self.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(mono(msg!("window-music-reading-folder")));
            });
        }
        if let Some(c) = &o.children {
            if c.nodes.is_empty() {
                ui.label(mono(msg!("window-music-empty")));
            }
            let shown = o.shown.min(c.nodes.len());
            // one listing at a time: a second click before the first answer would put two folders in the trail
            ui.add_enabled_ui(!(self.loading || self.working), |ui| {
            for n in &c.nodes[..shown] {
                ui.horizontal(|ui| {
                    if speakers {
                        let raw = match n {
                            Node::Folder(f) => f.art.as_deref(),
                            Node::Track(t) => t.art.as_deref(),
                        };
                        cover_ui(ui, &mut self.covers, &self.cover_tx, raw);
                    }
                    if let Node::Folder(f) = n {
                        if toggle(ui, &msg!("window-open"), false).on_hover_text(msg!("window-open-tip", title = clean_text(&f.title))).clicked() {
                            go_in = Some((f.id.clone(), clean_text(&f.title)));
                        }
                    }
                    // a whole group of the speaker's own library is far too much to play: no button that would be refused
                    if !crate::app::speakerlib::refuses_whole(&server, n.id()) {
                        if toggle(ui, &msg!("window-play"), false).on_hover_text(msg!("window-play-tip", title = clean_text(n.title()))).clicked() {
                            play = Some((n.clone(), Mode::Replace));
                        }
                        if toggle(ui, &msg!("window-add"), false).on_hover_text(msg!("window-music-add-tip")).clicked() {
                            play = Some((n.clone(), Mode::Add));
                        }
                    }
                    ui.add(egui::Label::new(mono(clean_text(n.title())).color(PAPER)).truncate());
                    let extra = match n {
                        Node::Track(t) => t.duration.map(musicserver::length).unwrap_or_default(),
                        Node::Folder(f) => f.kind.label().to_string(),
                    };
                    ui.label(mono_sized(extra, 10.0).color(MUTED));
                });
            }
            });
            if shown < c.nodes.len() && toggle(ui, &msg!("window-music-show-more", count = ((c.nodes.len() - shown) as i64)), false).clicked() {
                o.shown += SHORT;
            }
            if c.truncated {
                ui.label(prose_sized(msg!("window-music-showing-first", shown = (c.nodes.len() as i64), total = (c.total as i64)), 12.0).color(MUTED));
            }
            if c.elsewhere > 0 {
                ui.label(prose_sized(musicserver::elsewhere_note(c.elsewhere, &server), 12.0).color(MUTED));
            }
            if c.skipped > 0 {
                ui.label(prose_sized(msg!("window-music-left-out", count = (c.skipped as i64)), 12.0).color(MUTED));
            }
        }
        if let Some((words, nav)) = find {
            self.loading = true;
            let _ = self.job_tx.send(Job::Find { server, id: group_id, words, nav });
        } else if back {
            if o.trail.len() > 1 {
                let (id, title) = o.trail[o.trail.len() - 2].clone();
                self.browse(&server, &id, &title, Nav::Pop);
            } else {
                self.open = None;
            }
        } else if let Some((id, title)) = go_in {
            self.browse(&server, &id, &title, Nav::Push);
        } else if let Some((node, mode)) = play {
            self.ask = None;
            self.working = true;
            let _ = self.job_tx.send(Job::Play { server, node: Box::new(node), mode, agreed: false });
        }
    }

    fn ask_ui(&mut self, ui: &mut egui::Ui) {
        let mut agreed = None;
        if let Some((what, r)) = self.ask.as_ref().filter(|_| !self.working) {
            ui.add_space(4.0);
            ui.label(prose(msg!("window-replace-and-play-question", notice = r.notice(), title = clean_text(what.1.title()))).color(ACCENT));
            ui.horizontal(|ui| {
                if primary(ui, &msg!("window-replace-and-play"), false).clicked() {
                    agreed = Some(true);
                }
                if toggle(ui, &msg!("window-keep-queue"), false).clicked() {
                    agreed = Some(false);
                }
            });
        }
        match (agreed, self.ask.take()) {
            (Some(true), Some((what, _))) => {
                self.working = true;
                let (server, node) = *what;
                let _ = self.job_tx.send(Job::Play { server, node: Box::new(node), mode: Mode::Replace, agreed: true });
            }
            (None, still) => self.ask = still,
            _ => {}
        }
    }
}

/// The folder a search made in: for a list of search results (`A:ALBUM:words`) the group it looked in (`A:ALBUM`), else the folder itself.
fn group_of(id: &str) -> String {
    match id.get(2..).and_then(|r| r.find(':')) {
        Some(at) => id[..at + 2].to_string(),
        None => id.to_string(),
    }
}

/// Look for words in a group of the speaker's library. The heading of the answer names the group, never its id.
fn find(src: &WithSpeaker, server: Server, id: &str, words: String, nav: Nav) -> Result<Listed, String> {
    let ms = src.open(&server);
    match music::look_for(&*ms, None, Some(id), &words) {
        Ok(music::View::Folder { id, title, children }) => Ok(Listed { server, id, title, nav, children, words: Some(words) }),
        Ok(_) => Err(msg!("speakerlib-search-here", command = "sonostune library").to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// A small cover for a row: the picture when it is there, a plain square while it is on its way or when there is none.
/// The address is asked for once; it is turned into a safe address (the speaker's own port only) by the worker.
fn cover_ui(ui: &mut egui::Ui, covers: &mut HashMap<String, Option<egui::TextureHandle>>, ask: &Sender<String>, raw: Option<&str>) {
    let side = egui::vec2(24.0, 24.0);
    match raw.and_then(|r| covers.get(r)) {
        Some(Some(t)) => {
            ui.add(egui::Image::new((t.id(), side)));
        }
        other => {
            ui.allocate_exact_size(side, egui::Sense::hover());
            if let (None, Some(r)) = (other, raw) {
                // not asked yet: mark it, so a row is asked for once
                covers.insert(r.to_string(), None);
                let _ = ask.send(r.to_string());
            }
        }
    }
}

/// Play or add one thing from a server, through the room that leads the group.
fn play(sp: &Arc<dyn Device>, server: &Server, node: Node, mode: Mode, agreed: bool) -> Said {
    let ms = sources(sp).open(server);
    let target = match &node {
        Node::Folder(f) => Target::Folder { id: f.id.clone(), title: clean_text(&f.title) },
        Node::Track(t) => Target::Track(t.clone()),
    };
    let result = music::prepare(&*ms, target).and_then(|what| {
        let (lead, who) = direct(sp)?;
        Ok((music::start(&*lead, &what, mode, agreed)?, who, what))
    });
    match result {
        // the question names the leader's room; say whose queue that is
        Ok((Started::Replaces(r), who, _)) => Said::Ask(Box::new((server.clone(), node)), r, who.queue()),
        Ok((Started::Done(d), who, _)) => Said::Note(Ok(match (d.direct, who.playing(&d.title)) {
            (true, Some(group)) => group,
            _ => d.words(),
        })),
        Err(e) => Said::Note(Err(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::speakerlib::DemoLibrary;
    use crate::app::fakes::{FakeServers, FakeSpeaker};
    use crate::app::ports::Speaker;
    use crate::i18n::msg;
    use crate::i18n::tests::in_language;

    #[test]
    fn the_items_left_out_are_counted_with_a_plural() {
        assert_eq!(msg!("window-music-left-out", count = 1_i64), "1 item is left out: video or pictures.");
        assert_eq!(msg!("window-music-left-out", count = 2_i64), "2 items are left out: video or pictures.");
        in_language("xx", || {
            assert_eq!(msg!("window-music-left-out", count = 1_i64), "xx: 1 item is left out: video or pictures.");
            assert_eq!(msg!("window-music-left-out", count = 5_i64), "xx: 5 items are left out: video or pictures.");
            assert_eq!(msg!("window-music-show-more", count = 12_i64), "xx: show more (12 left)");
            assert_eq!(msg!("window-music-showing-first", shown = 40_i64, total = 130_i64), "xx: showing the first 40 of 130.");
            assert_eq!(msg!("window-show-all", count = 9_i64), "xx: show all 9");
            assert_eq!(msg!("window-playing-name", name = "radio"), "xx: playing radio");
            assert_eq!(msg!("window-sleep-left", time = "20 min"), "xx: 20 min left");
            assert_eq!(msg!("window-replace-and-play-question", notice = "This replaces the queue.", title = "Mix"), "xx: This replaces the queue. playing Mix.");
        });
    }

    fn demo_sources<'a>(net: &'a FakeServers) -> WithSpeaker<'a> {
        let player = FakeSpeaker::new().player().clone();
        WithSpeaker::new(net, Some(Arc::new(move || Box::new(DemoLibrary::new(player.clone())) as Box<dyn crate::app::ports::MediaServer>)), "Den")
    }

    #[test]
    fn a_search_is_made_in_the_group_again_and_never_in_the_results() {
        assert_eq!(group_of("A:ALBUM"), "A:ALBUM");
        assert_eq!(group_of("A:ALBUM:harbour"), "A:ALBUM");
        assert_eq!(group_of("A:ALBUMARTIST:nina%20alder"), "A:ALBUMARTIST");
    }

    #[test]
    fn no_title_in_the_window_starts_with_a_code() {
        let net = FakeServers::default();
        let src = demo_sources(&net);
        let server = music::servers(&src).unwrap().remove(0);
        let ms = src.open(&server);
        let mut titles = Vec::new();
        // a search made in a group opened by its id, and a second one made from the results
        for id in ["A:ALBUM", "A:ARTIST", "A:GENRE", "A:COMPOSER", "A:TRACKS", "A:PLAYLISTS", "A:ALBUMARTIST"] {
            let first = find(&src, server.clone(), id, "a".into(), Nav::Push).unwrap();
            titles.push(first.title.clone());
            let again = find(&src, server.clone(), &group_of(&first.id), "o".into(), Nav::Replace).unwrap();
            titles.push(again.title);
        }
        // the folders of the top, and what is in a group, an album opened from search results, and the same folders asked for by id
        for n in music::children(&*ms, "0").unwrap().nodes.iter().chain(music::children(&*ms, "A:ALBUM").unwrap().nodes.iter()) {
            titles.push(n.title().to_string());
        }
        let results = find(&src, server.clone(), "A:ALBUM", "harbour".into(), Nav::Push).unwrap();
        let Node::Folder(album) = results.children.nodes[0].clone() else { panic!("an album") };
        titles.push(album.title.clone());
        titles.extend(music::children(&*ms, &album.id).unwrap().nodes.iter().map(|n| n.title().to_string()));
        for id in ["A:ALBUM", "A:ALBUM:harbour", &album.id] {
            let music::View::Folder { title, .. } = music::look(&*ms, None, Some(id)).unwrap() else { panic!("a folder") };
            titles.push(title);
        }
        assert!(titles.len() > 20);
        for t in &titles {
            assert!(!t.starts_with("A:") && !t.trim().is_empty(), "a code is shown to a person: {t:?} in {titles:?}");
        }
        assert_eq!(results.title, "Albums: results for \"harbour\"");
    }

    #[test]
    fn a_new_search_takes_the_place_of_the_results_and_keeps_its_words_in_the_box() {
        let ctx = egui::Context::default();
        let sp: Arc<dyn Device> = Arc::new(FakeSpeaker::new());
        let mut m = Music::start(&ctx, sp);
        let net = FakeServers::default();
        let src = demo_sources(&net);
        let server = music::servers(&src).unwrap().remove(0);
        let top = Listed { server: server.clone(), id: "0".into(), title: "Library".into(), nav: Nav::Push, children: Children::default(), words: None };
        m.arrive(top);
        let group = Listed { server: server.clone(), id: "A:ALBUM".into(), title: "Albums".into(), nav: Nav::Push, children: Children::default(), words: None };
        m.arrive(group);
        m.arrive(find(&src, server.clone(), "A:ALBUM", "harbour".into(), Nav::Push).unwrap());
        let o = m.open.as_ref().unwrap();
        assert_eq!((o.trail.len(), o.words.as_str()), (3, "harbour"), "the words stay in the box");
        m.arrive(find(&src, server.clone(), &group_of(&o.trail[2].0), "night".into(), Nav::Replace).unwrap());
        let o = m.open.as_ref().unwrap();
        let names: Vec<&str> = o.trail.iter().map(|t| t.1.as_str()).collect();
        assert_eq!(names, ["Library", "Albums", "Albums: results for \"night\""], "the new results replace the old ones");
        assert_eq!(o.words, "night");
        // going back to the group empties the box
        let back = Listed { server, id: "A:ALBUM".into(), title: "Albums".into(), nav: Nav::Pop, children: Children::default(), words: None };
        m.arrive(back);
        assert_eq!(m.open.as_ref().unwrap().words, "");
    }
}
