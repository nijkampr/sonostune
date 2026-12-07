//! The alarms of the house: a list with an on/off button each, a way to remove
//! one (after a second press) and a row to add one that plays the Sonos chime.
//!
//! The speaker is read on a worker thread (when the window opens, after every
//! change, and every 15 s), so the window never waits on the network. What is
//! said about an alarm comes from `domain::alarm`; this file only draws.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui;

use super::theme::{mono, mono_sized, primary, section, toggle, MUTED, PAPER};
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::alarms::{self, Listing};
use crate::app::ports::Speaker;
use crate::domain::alarm::{Recurrence, TimeOfDay, DEFAULT_VOLUME};

const EVERY: Duration = Duration::from_secs(15);

enum Job {
    Set(String, bool),
    Remove(String),
    Add(TimeOfDay, Recurrence),
}

pub struct Alarms {
    listing: Option<Listing>,
    /// Why the last read failed, while it keeps failing.
    problem: Option<String>,
    list_rx: Receiver<Result<Listing, String>>,
    job_tx: Sender<Job>,
    msg_rx: Receiver<Result<String, String>>,
    /// What is typed in the add row.
    time: String,
    /// Which of the menu's choices is picked.
    days: usize,
    /// The alarm whose remove button was pressed once.
    confirm: Option<String>,
}

impl Alarms {
    pub fn start(ctx: &egui::Context, sp: Arc<UpnpSpeaker>) -> Alarms {
        let (list_tx, list_rx) = channel();
        let (job_tx, job_rx) = channel::<Job>();
        let (msg_tx, msg_rx) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let me = sp.player().clone();
            let mut job: Option<Job> = None;
            loop {
                if let Some(j) = job.take() {
                    let said = match j {
                        Job::Set(id, on) => alarms::set_enabled(&*sp, &id, on),
                        Job::Remove(id) => alarms::remove(&*sp, &id),
                        Job::Add(time, days) => alarms::add(&*sp, &me, time, &days, DEFAULT_VOLUME),
                    };
                    let _ = msg_tx.send(said.map_err(|e| e.to_string()));
                }
                if list_tx.send(alarms::list(&*sp, &me).map_err(|e| e.to_string())).is_err() {
                    break;
                }
                ctx.request_repaint();
                match job_rx.recv_timeout(EVERY) {
                    Ok(j) => job = Some(j),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Alarms { listing: None, problem: None, list_rx, job_tx, msg_rx, time: String::new(), days: 0, confirm: None }
    }

    /// Take what the worker found. Returns what a change said, for the status line.
    pub fn drain(&mut self) -> Vec<Result<String, String>> {
        for r in self.list_rx.try_iter() {
            match r {
                Ok(l) => {
                    self.listing = Some(l);
                    self.problem = None;
                }
                // what is shown stays as it was
                Err(e) => self.problem = Some(e),
            }
        }
        self.msg_rx.try_iter().collect()
    }

    /// Draws the section. Returns a sentence for the status line when what was typed can't be used.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Result<String, String>> {
        section(ui, "alarms", None);
        if let Some(p) = &self.problem {
            ui.label(mono_sized("can't read the alarms right now. we keep trying.", 10.5).color(PAPER)).on_hover_text(p);
        }
        let Some(listing) = self.listing.clone() else {
            if self.problem.is_none() {
                ui.label(mono("reading the alarms"));
            }
            return None;
        };
        let mut job = None;
        if listing.rows.is_empty() {
            ui.label(mono("no alarms"));
        }
        for r in &listing.rows {
            let a = &r.alarm;
            ui.horizontal(|ui| {
                let on = a.enabled;
                if toggle(ui, if on { "on" } else { "off" }, on).on_hover_text(if on { "Turn this alarm off." } else { "Turn this alarm on." }).clicked() {
                    job = Some(Job::Set(a.id.clone(), !on));
                }
                ui.label(mono(a.time_words()).color(if on { PAPER } else { MUTED }));
                ui.label(mono_sized(a.days().words(), 10.5).color(if on { PAPER } else { MUTED }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.confirm.as_deref() == Some(a.id.as_str()) {
                        if toggle(ui, "keep", false).clicked() {
                            self.confirm = None;
                        }
                        if primary(ui, "yes, remove", false).clicked() {
                            job = Some(Job::Remove(a.id.clone()));
                            self.confirm = None;
                        }
                    } else if toggle(ui, "remove", false).on_hover_text("Remove this alarm. It asks once more first.").clicked() {
                        self.confirm = Some(a.id.clone());
                    }
                });
            });
            let volume = a.volume_percent().map(|v| format!(", volume {v}")).unwrap_or_default();
            let room = r.room.as_ref().map(|n| format!(", in {n}")).unwrap_or_default();
            ui.label(mono_sized(format!("{}{volume}{room}", a.plays()), 10.0).color(MUTED));
            ui.add_space(4.0);
        }
        if listing.unreadable > 0 {
            ui.label(mono_sized(format!(
                    "{} can't be shown here, see sonostune alarm list or the Sonos app.",
                    if listing.unreadable == 1 { "1 alarm".to_string() } else { format!("{} alarms", listing.unreadable) }
                ), 10.0).color(MUTED));
        }

        let mut said = None;
        let presets = Recurrence::presets();
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.time).hint_text("07:30").desired_width(52.0));
            egui::ComboBox::from_id_salt("alarm_days").selected_text(mono_sized(presets[self.days].words(), 11.0)).show_ui(ui, |ui| {
                for (i, p) in presets.iter().enumerate() {
                    ui.selectable_value(&mut self.days, i, p.words());
                }
            });
            if primary(ui, "add alarm", false).on_hover_text("Adds an alarm in this room that plays the Sonos chime at a gentle volume.").clicked() {
                match TimeOfDay::parse_typed(&self.time) {
                    Ok(t) => {
                        job = Some(Job::Add(t, presets[self.days].clone()));
                        self.time.clear();
                    }
                    Err(e) => said = Some(Err(e)),
                }
            }
        });
        ui.label(mono_sized(
            format!("times are the speaker's own clock. new alarms play the sonos chime at volume {DEFAULT_VOLUME}."),
            10.0,
        )
        .color(MUTED));
        if let Some(j) = job {
            let _ = self.job_tx.send(j);
        }
        said
    }
}
