//! Music servers on the network (a NAS or a media server app): look for them,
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
use crate::adapters::upnp::UpnpServers;
use crate::app::library::{self as music, Children, Started, Target};
use crate::app::ports::Servers;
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
}

enum Job {
    Search,
    Browse { server: Server, id: String, title: String, nav: Nav },
    /// Something picked from a folder, how to play it, and whether the person already agreed to replace the queue.
    Play { server: Server, node: Box<Node>, mode: Mode, agreed: bool },
}

enum Said {
    Servers(Result<Vec<Server>, String>),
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
}

/// The server that is open and the folders we went through to get here (the first is the top).
struct Open {
    server: Server,
    trail: Vec<(String, String)>,
    children: Option<Children>,
    shown: usize,
}

pub struct Music {
    /// What the last search found. None until it was pressed.
    servers: Option<Vec<Server>>,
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
}

impl Music {
    pub fn start(ctx: &egui::Context, sp: Arc<dyn Device>) -> Music {
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel::<Said>();
        let ctx = ctx.clone();
        thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                let said = match job {
                    Job::Search => Said::Servers(music::servers(&UpnpServers).map_err(|e| e.to_string())),
                    Job::Browse { server, id, title, nav } => {
                        let ms = UpnpServers.open(&server);
                        Said::Listed(music::children(&*ms, &id).map(|children| Listed { server, id, title, nav, children }).map_err(|e| e.to_string()))
                    }
                    Job::Play { server, node, mode, agreed } => play(&sp, &server, *node, mode, agreed),
                };
                if said_tx.send(said).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Music { servers: None, searching: false, problem: None, open: None, loading: false, working: false, job_tx, said_rx, ask: None, ended: false }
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
                        Ok(list) => {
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
                }
                t
            }
            _ => vec![(l.id, l.title)],
        };
        self.open = Some(Open { server: l.server, trail, children: Some(l.children), shown: SHORT });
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
                    if let Node::Folder(f) = n {
                        if toggle(ui, &msg!("window-open"), false).on_hover_text(msg!("window-open-tip", title = clean_text(&f.title))).clicked() {
                            go_in = Some((f.id.clone(), clean_text(&f.title)));
                        }
                    }
                    if toggle(ui, &msg!("window-play"), false).on_hover_text(msg!("window-play-tip", title = clean_text(n.title()))).clicked() {
                        play = Some((n.clone(), Mode::Replace));
                    }
                    if toggle(ui, &msg!("window-add"), false).on_hover_text(msg!("window-music-add-tip")).clicked() {
                        play = Some((n.clone(), Mode::Add));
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
        if back {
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

/// Play or add one thing from a server, through the room that leads the group.
fn play(sp: &Arc<dyn Device>, server: &Server, node: Node, mode: Mode, agreed: bool) -> Said {
    let ms = UpnpServers.open(server);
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
}
