//! What played: a switch, a search box and the newest entries.
//!
//! The file is read and changed on a worker thread (when the window opens, after every change, and every 10 s, so
//! what the room is playing now shows up), so the window never waits on the disk. What is kept, and what is said
//! about it, comes from `domain::history` and `app::history`; this file only draws. Keeping it is done by the strip's
//! reader, not here.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::{mono, mono_sized, section, toggle, ACCENT, MUTED, PAPER};
use crate::adapters::store::FileStore;
use crate::app::history as hist;
use crate::app::ports::Store;
use crate::domain::history::{self, Entry};
use crate::i18n::msg;

const EVERY: Duration = Duration::from_secs(10);
/// How many show at most. A search narrows it down.
const SHOWN: usize = 30;

enum Job {
    Reload,
    On(bool),
    Clear,
}

/// What the worker read.
struct Kept {
    enabled: bool,
    list: Result<Vec<Entry>, String>,
}

pub struct History {
    kept: Option<Kept>,
    query: String,
    /// The first press of "empty the history" asks; the second one does it.
    asking: bool,
    kept_rx: Receiver<Kept>,
    note_rx: Receiver<Result<String, String>>,
    job_tx: Sender<Job>,
    /// The worker crashed and this was said.
    ended: bool,
}

impl History {
    pub fn start(ctx: &egui::Context) -> History {
        let (kept_tx, kept_rx) = channel();
        let (note_tx, note_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let store = FileStore::open();
            loop {
                let job = match job_rx.recv_timeout(EVERY) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => Job::Reload,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let done = match job {
                    Job::Reload => Ok(String::new()),
                    Job::On(on) => hist::switch(&store, on),
                    Job::Clear => hist::clear(&store),
                };
                match done {
                    Ok(said) if said.is_empty() => {}
                    Ok(said) => {
                        let _ = note_tx.send(Ok(said));
                    }
                    Err(e) => {
                        let _ = note_tx.send(Err(e.to_string()));
                    }
                }
                let kept = Kept { enabled: store.history_enabled(), list: store.load_history().map_err(|e| e.to_string()) };
                if kept_tx.send(kept).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        // read once at the start
        let _ = job_tx.send(Job::Reload);
        History { kept: None, query: String::new(), asking: false, kept_rx, note_rx, job_tx, ended: false }
    }

    /// Take what the worker found. Returns what a change said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        let (reads, gone) = super::take_all(&self.kept_rx);
        // the last answer is the newest
        if let Some(k) = reads.into_iter().last() {
            self.kept = Some(k);
        }
        let mut notes: Vec<_> = self.note_rx.try_iter().collect();
        if gone && !std::mem::replace(&mut self.ended, true) {
            notes.push(Err(super::worker_gone()));
        }
        notes
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        section(ui, &msg!("window-history"), None);
        let Some(kept) = &self.kept else {
            ui.label(mono(msg!("window-favourites-reading")));
            return;
        };
        let enabled = kept.enabled;
        if toggle(ui, &msg!("window-history-on"), enabled).on_hover_text(msg!("window-history-on-tip")).clicked() {
            let _ = self.job_tx.send(Job::On(!enabled));
        }
        let list = match &kept.list {
            Ok(l) => l,
            Err(why) => {
                ui.label(mono_sized(why, 10.5).color(PAPER));
                self.clear_button(ui);
                return;
            }
        };
        if list.is_empty() {
            let text = if enabled { msg!("window-history-empty-on") } else { msg!("window-history-empty-off") };
            ui.label(mono_sized(text, 10.5).color(MUTED));
            return;
        }
        ui.add_space(4.0);
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(msg!("window-history-search")).desired_width(f32::INFINITY)).on_hover_text(msg!("window-history-search-tip"));
        ui.add_space(4.0);
        let found = history::search(list, &self.query);
        if found.is_empty() {
            ui.label(mono_sized(msg!("window-history-no-match"), 10.5).color(MUTED));
        }
        let offset = crate::adapters::clock::local_offset();
        for e in found.iter().take(SHOWN) {
            ui.add(egui::Label::new(mono_sized(e.text(offset), 10.5).color(PAPER)).truncate());
        }
        if found.len() > SHOWN {
            ui.label(mono_sized(msg!("window-history-more", shown = SHOWN, total = found.len()), 10.0).color(MUTED));
        }
        self.clear_button(ui);
    }

    /// Empty the history: the first press asks, the second one does it.
    fn clear_button(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if !self.asking {
            if toggle(ui, &msg!("window-history-clear"), false).clicked() {
                self.asking = true;
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label(mono(msg!("window-history-clear-sure")).color(ACCENT));
            if toggle(ui, &msg!("window-history-clear-yes"), false).clicked() {
                self.asking = false;
                let _ = self.job_tx.send(Job::Clear);
            }
            if toggle(ui, &msg!("window-history-clear-no"), false).clicked() {
                self.asking = false;
            }
        });
    }
}
