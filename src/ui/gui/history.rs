//! What played: a switch, a search box and the newest entries.
//!
//! The file is read and changed on a worker thread (when the window opens, after every change, and every 10 s, so
//! what the room is playing now shows up), so the window never waits on the disk. What is kept, and what is said
//! about it, comes from `domain::history` and `app::history`; this file only draws. Keeping it is done by the strip's
//! reader, not here.

use std::sync::Mutex;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::{prose_sized, mono, mono_sized, ACCENT, MUTED, PAPER};
use crate::app::history as hist;
use crate::domain::history::{self, Entry};
use crate::i18n::msg;

/// Why the last try to keep a song failed, until one works. The strip's reader sets it, the history part shows it.
static KEEPING: Mutex<Option<String>> = Mutex::new(None);

/// Say how the last try to keep a song went: the problem, or nothing when it worked.
pub fn keeping(problem: Option<String>) {
    if let Ok(mut p) = KEEPING.lock() {
        *p = problem;
    }
}

const EVERY: Duration = Duration::from_secs(10);
/// How many show at most. A search narrows it down.
const SHOWN: usize = 30;

enum Job {
    Reload,
    On(bool),
    Clear,
}

/// Is a reload pointless? Yes when the file is the same as at the last read (its version is known and equal) and the
/// switch is as it was when that was sent. Any other job always runs, and a store that can't tell (`None`) always reads.
fn unchanged(reload: bool, version: Option<u64>, stamp: Option<u64>, sent_enabled: Option<bool>, enabled_now: bool) -> bool {
    reload && version.is_some() && version == stamp && sent_enabled == Some(enabled_now)
}

/// What the worker read.
#[derive(PartialEq)]
struct Kept {
    enabled: bool,
    list: Result<Vec<Entry>, String>,
}

pub struct History {
    shown: super::shown::Part,
    kept: Option<Kept>,
    /// The matches for a query, until the query or the list changes: the newest ones to show, and how many match.
    matches: Option<(String, Vec<Entry>, usize)>,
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
        let (shown, gate) = super::shown::Part::new();
        thread::spawn(move || {
            // the settings folder, or in the demo a memory that is gone when the window closes
            let store = super::store();
            // what was last sent, so the same thing is not sent twice
            let mut sent: Option<Kept> = None;
            // the file's size and time at the last read: the same again means the same songs, so it is not parsed again
            let mut stamp: Option<u64> = None;
            loop {
                // no timed read while the window is off the screen or this part is not drawn
                let job = match super::shown::wait(&job_rx, &gate, EVERY) {
                    Ok(Some(job)) => job,
                    // While it is off nothing is being added, so the file is not read again, unless the switch was
                    // moved from somewhere else.
                    Ok(None) if sent.as_ref().is_some_and(|k| !k.enabled) && !store.history_enabled() => continue,
                    Ok(None) => Job::Reload,
                    Err(()) => break,
                };
                let version = store.history_version();
                if unchanged(matches!(job, Job::Reload), version, stamp, sent.as_ref().map(|k| k.enabled), store.history_enabled()) {
                    continue;
                }
                stamp = version;
                let done = match job {
                    Job::Reload => Ok(String::new()),
                    Job::On(on) => hist::switch(&*store, on),
                    Job::Clear => hist::clear(&*store),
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
                // the same as last time: nothing to tell
                if sent.as_ref() == Some(&kept) {
                    continue;
                }
                let copy = Kept { enabled: kept.enabled, list: kept.list.clone() };
                if kept_tx.send(kept).is_err() {
                    break;
                }
                sent = Some(copy);
                ctx.request_repaint();
            }
        });
        // read once at the start
        let _ = job_tx.send(Job::Reload);
        History { shown, kept: None, matches: None, query: String::new(), asking: false, kept_rx, note_rx, job_tx, ended: false }
    }

    /// Take what the worker found. Returns what a change said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        if self.shown.frame() {
            let _ = self.job_tx.send(Job::Reload);
        }
        let (reads, gone) = super::take_all(&self.kept_rx);
        // the last answer is the newest
        if let Some(k) = reads.into_iter().last() {
            self.kept = Some(k);
            self.matches = None;
        }
        let mut notes: Vec<_> = self.note_rx.try_iter().collect();
        if gone && !std::mem::replace(&mut self.ended, true) {
            notes.push(Err(super::worker_gone()));
        }
        notes
    }

    /// The part of the Queue tab, drawn at the size of the computer's tabs (`Size::draw_with`): a heading, the switch, the search box, what
    /// played and a text action to empty it, as the queue above it.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        super::phone_widgets::group_label(ui, &msg!("window-history"));
        // only a part that is on the screen has the worker read for it
        self.shown.drawn();
        let Some(kept) = &self.kept else {
            ui.label(mono(msg!("window-history-reading")));
            return;
        };
        let enabled = kept.enabled;
        // a song that could not be kept: say so, with what to do (the message comes with it)
        if let Some(why) = KEEPING.lock().ok().and_then(|p| p.clone()).filter(|_| enabled) {
            ui.label(prose_sized(why, 12.0).color(ACCENT));
        }
        if super::phone_widgets::switch(ui, &msg!("window-history-on"), enabled).on_hover_text(msg!("window-history-on-tip")).clicked() {
            let _ = self.job_tx.send(Job::On(!enabled));
        }
        let list = match &kept.list {
            Ok(l) => l,
            Err(why) => {
                ui.label(prose_sized(why, 12.0).color(PAPER));
                self.clear_button(ui);
                return;
            }
        };
        if list.is_empty() {
            let text = if enabled { msg!("window-history-empty-on") } else { msg!("window-history-empty-off") };
            ui.label(prose_sized(text, 12.0).color(MUTED));
            return;
        }
        ui.add_space(4.0);
        ui.add(super::theme::line_edit(&mut self.query).hint_text(msg!("window-history-search")).desired_width(f32::INFINITY)).on_hover_text(msg!("window-history-search-tip"));
        ui.add_space(4.0);
        // searched again only when the words or the list changed, not on every repaint
        if self.matches.as_ref().is_none_or(|(q, _, _)| *q != self.query) {
            let found = history::search(list, &self.query);
            self.matches = Some((self.query.clone(), found.iter().take(SHOWN).map(|e| (*e).clone()).collect(), found.len()));
        }
        let (_, shown, total) = self.matches.as_ref().expect("just made");
        if *total == 0 {
            ui.label(prose_sized(msg!("window-history-no-match"), 12.0).color(MUTED));
        }
        let offset = crate::adapters::clock::local_offset();
        for e in shown {
            ui.add(egui::Label::new(mono_sized(e.text(offset), 10.5).color(PAPER)).truncate());
        }
        if *total > SHOWN {
            ui.label(prose_sized(msg!("window-history-more", shown = SHOWN, total = (*total)), 12.0).color(MUTED));
        }
        self.clear_button(ui);
    }

    /// Empty the history: the first press asks, the second one does it.
    fn clear_button(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if !self.asking {
            if super::phone_widgets::text_action(ui, &msg!("window-history-clear")).clicked() {
                self.asking = true;
            }
            return;
        }
        ui.label(prose_sized(msg!("window-history-clear-sure"), 12.0).color(PAPER));
        ui.horizontal_wrapped(|ui| {
            if super::phone_widgets::text_action(ui, &msg!("window-history-clear-yes")).clicked() {
                self.asking = false;
                let _ = self.job_tx.send(Job::Clear);
            }
            if super::phone_widgets::text_action(ui, &msg!("window-history-clear-no")).clicked() {
                self.asking = false;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A history that is drawn with the question about emptying it up, and the colours of what was painted.
    fn colours_of_the_question() -> Vec<egui::Color32> {
        let (_kept_tx, kept_rx) = channel();
        let (_note_tx, note_rx) = channel();
        let (job_tx, _job_rx) = channel();
        let mut h = History { shown: super::super::shown::Part::new().0, kept: None, matches: None, query: String::new(), asking: true, kept_rx, note_rx, job_tx, ended: false };
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| h.clear_button(ui));
        out.textures_delta.clear();
        fn texts(shape: &egui::epaint::Shape, into: &mut Vec<egui::Color32>) {
            match shape {
                egui::epaint::Shape::Text(t) => into.extend(t.galley.job.sections.iter().map(|s| s.format.color)),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut found));
        found
    }

    /// The accent means "it is playing": the question before the history is emptied is in the colour of the other questions, PAPER.
    #[test]
    fn the_question_about_emptying_the_history_is_not_in_the_accent_colour() {
        let colours = colours_of_the_question();
        assert!(colours.contains(&PAPER), "the question is in PAPER: {colours:?}");
        assert!(!colours.contains(&ACCENT), "the accent is for what plays: {colours:?}");
    }

    #[test]
    fn a_reload_is_skipped_only_when_nothing_changed() {
        // same file, same switch: skip
        assert!(unchanged(true, Some(5), Some(5), Some(true), true));
        // the file changed
        assert!(!unchanged(true, Some(6), Some(5), Some(true), true));
        // the switch was moved from somewhere else
        assert!(!unchanged(true, Some(5), Some(5), Some(true), false));
        // nothing sent yet (the first read)
        assert!(!unchanged(true, Some(5), Some(5), None, true));
        // a store that can't tell reads every time
        assert!(!unchanged(true, None, None, Some(true), true));
        // a change the person asked for always runs
        assert!(!unchanged(false, Some(5), Some(5), Some(true), true));
    }

    /// The window's history part with a song that could not be kept (the strip's reader says so through `keeping`) and with an emptying that
    /// did not happen (what the worker sends for the status line): both are the use case's whole sentences, in English and in the made-up language.
    #[test]
    fn a_history_in_use_by_another_copy_is_said_in_the_windows_own_words() {
        use crate::app::ports::{LockOutcome, Store};
        let dir = std::env::temp_dir().join(format!("sonostune-window-history-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = crate::adapters::store::FileStore::at(&dir);
        store.set_history_enabled(true).unwrap();
        store.append_history(&Entry { at: 1, room: "Den".into(), source: "queue".into(), title: "One".into(), artist: String::new(), album: String::new() }).unwrap();
        let held = match store.lock_raw("history").unwrap() {
            LockOutcome::Got(g) => g,
            _ => panic!("the lock is free"),
        };
        let heard = crate::domain::history::Heard { source: crate::domain::Source::Queue, playing: true, title: "Two".into(), artist: String::new(), album: String::new() };
        let adding = crate::app::history::Recorder::new().observe(&store, "Den", &heard, 2).unwrap_err();
        let emptying = hist::clear(&store).unwrap_err();
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
        let drawn_once = |why: &str| {
            keeping(Some(why.to_string()));
            let (_kept_tx, kept_rx) = channel();
            let (_note_tx, note_rx) = channel();
            let (job_tx, _job_rx) = channel();
            let kept = Kept { enabled: true, list: Ok(Vec::new()) };
            let mut h = History { shown: super::super::shown::Part::new().0, kept: Some(kept), matches: None, query: String::new(), asking: false, kept_rx, note_rx, job_tx, ended: false };
            let ctx = egui::Context::default();
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| h.ui(ui));
            out.textures_delta.clear();
            // `KEEPING` is one for the whole process: a window in another test may have written to it while this was drawn
            let ours = KEEPING.lock().unwrap().as_deref() == Some(why);
            keeping(None);
            fn texts(shape: &egui::epaint::Shape, into: &mut String) {
                match shape {
                    egui::epaint::Shape::Text(t) => into.push_str(&format!("{} ", t.galley.job.text)),
                    egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                    _ => {}
                }
            }
            let mut found = String::new();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut found));
            ours.then_some(found)
        };
        let drawn = |why: &str| (0..50).find_map(|_| drawn_once(why)).expect("a drawing no other test came between");
        // (the shown text is one label: a line break may fall inside it, so compare on its words)
        let flat = |t: String| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let fragment = crate::app::ports::ListBusy.to_string();
        let on_the_page = flat(drawn(&adding.to_string()));
        assert!(on_the_page.contains("A song was not added to the history, because another copy of sonostune was using it just then."), "{on_the_page}");
        assert!(!on_the_page.contains(&fragment), "{on_the_page}");
        assert_eq!(emptying.to_string(), msg!("history-busy-emptying"));
        assert!(emptying.to_string().contains("Wait a moment and try again."), "{emptying}");
        crate::i18n::tests::in_language("xx", || {
            assert!(adding.to_string().starts_with("xx: ") && emptying.to_string().starts_with("xx: "));
            // (the page may draw the made-up language in capitals)
            assert!(flat(drawn(&adding.to_string())).to_lowercase().contains("xx: a song was not added"), "in the made-up language");
        });
    }
}
