//! The Sonos favourites: a short list with a play button each. The speaker
//! keeps the list, so no account is needed here.
//!
//! The speaker is read once on a worker thread (when the window opens, and
//! again on "reload"), so the window never waits on the network. A playlist
//! or album goes into the queue and replaces it, so when the queue holds songs
//! it asks first. What a favourite is comes from `domain::library`; this file only draws.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui;

use super::panel::direct;
use super::theme::{mono, mono_sized, primary, section, toggle, ACCENT, MUTED, PAPER};
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::favourites::{self, Started};
use crate::app::queue::Replacing;
use crate::domain::library::Entry;
use crate::domain::now::clean_text;
use crate::i18n::msg;

/// How many show before "show all".
const SHORT: usize = 6;

enum Job {
    Reload,
    /// The favourite, and whether the person already agreed to replace the queue.
    Play(Box<Entry>, bool),
}

enum Said {
    Note(Result<String, String>),
    /// Playing this replaces the songs in the queue: ask first.
    Ask(Box<Entry>, Replacing),
}

pub struct Favourites {
    list: Option<Vec<Entry>>,
    /// Why the last read failed, until a read works.
    problem: Option<String>,
    list_rx: Receiver<Result<Vec<Entry>, String>>,
    job_tx: Sender<Job>,
    said_rx: Receiver<Said>,
    /// The favourite waiting for a yes, and what it would replace.
    ask: Option<(Box<Entry>, Replacing)>,
    all: bool,
    /// The worker crashed and this was said.
    ended: bool,
}

impl Favourites {
    pub fn start(ctx: &egui::Context, sp: Arc<UpnpSpeaker>) -> Favourites {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (said_tx, said_rx) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let read = |sp: &UpnpSpeaker| list_tx.send(favourites::favourites(sp).map_err(|e| e.to_string())).is_ok();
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
                    Job::Play(entry, agreed) => {
                        let entry = *entry;
                        let name = clean_text(&entry.title);
                        let said = match direct(&sp).and_then(|(lead, who)| Ok((favourites::start(&*lead, &entry, agreed)?, who))) {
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
        Favourites { list: None, problem: None, list_rx, job_tx, said_rx, ask: None, all: false, ended: false }
    }

    /// Take what the worker found. Returns what playing said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let (lists, gone) = super::take_all(&self.list_rx);
        for r in lists {
            match r {
                Ok(l) => {
                    self.list = Some(l);
                    self.problem = None;
                }
                // what is shown stays as it was
                Err(e) => self.problem = Some(e),
            }
        }
        let mut notes = Vec::new();
        if gone && !std::mem::replace(&mut self.ended, true) {
            notes.push(Err(super::worker_gone()));
        }
        for s in self.said_rx.try_iter() {
            match s {
                Said::Note(n) => notes.push(n),
                Said::Ask(e, n) => self.ask = Some((e, n)),
            }
        }
        notes
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-section-favourites"), Some(mono(msg!("window-favourites-source"))));
        if let Some(p) = &self.problem {
            ui.label(mono_sized(msg!("window-favourites-cant-read"), 10.5).color(PAPER)).on_hover_text(p);
            if toggle(ui, &msg!("window-try-again"), false).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        }
        let Some(list) = &self.list else {
            if self.problem.is_none() {
                ui.label(mono(msg!("window-favourites-reading")));
            }
            return;
        };
        if list.is_empty() {
            ui.label(mono(msg!("window-favourites-none")));
            ui.label(mono_sized(msg!("window-favourites-none-hint"), 10.0).color(MUTED));
        }
        let shown = if self.all { list.len() } else { SHORT.min(list.len()) };
        let mut play = None;
        for e in &list[..shown] {
            ui.horizontal(|ui| {
                if toggle(ui, &msg!("window-play"), false).on_hover_text(msg!("window-play-tip", title = clean_text(&e.title))).clicked() {
                    play = Some(e.clone());
                }
                ui.add(egui::Label::new(mono(clean_text(&e.title)).color(PAPER)).truncate());
                ui.label(mono_sized(e.kind.label(), 10.0).color(MUTED));
            });
        }
        let mut agreed = None;
        if let Some((e, r)) = &self.ask {
            ui.add_space(4.0);
            ui.label(mono(msg!("window-replace-and-play-question", notice = r.notice(), title = clean_text(&e.title))).color(ACCENT));
            ui.horizontal(|ui| {
                if primary(ui, &msg!("window-replace-and-play"), false).clicked() {
                    agreed = Some(true);
                }
                if toggle(ui, &msg!("window-keep-queue"), false).clicked() {
                    agreed = Some(false);
                }
            });
        }
        ui.horizontal(|ui| {
            let count = list.len() as i64;
            let more = if self.all { msg!("window-show-fewer") } else { msg!("window-show-all", count = count) };
            if list.len() > SHORT && toggle(ui, &more, false).clicked() {
                self.all = !self.all;
            }
            if toggle(ui, &msg!("window-reload"), false).on_hover_text(msg!("window-favourites-reload-tip")).clicked() {
                let _ = self.job_tx.send(Job::Reload);
            }
        });
        match agreed {
            Some(yes) => {
                if let (true, Some((e, _))) = (yes, self.ask.take()) {
                    let _ = self.job_tx.send(Job::Play(e, true));
                } else {
                    self.ask = None;
                }
            }
            None => {
                if let Some(e) = play {
                    self.ask = None;
                    let _ = self.job_tx.send(Job::Play(Box::new(e), false));
                }
            }
        }
    }
}
