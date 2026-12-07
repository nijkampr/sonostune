//! The measurement section: what Trueplay changed, as a chart, and the
//! button that measures it again. The one control in the app that makes
//! noise, so it asks first and can always be stopped.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::plot;
use super::theme::{mono, mono_sized, primary, section, toggle, ACCENT, ACCENT_DEEP, INK_2, LINE, PAPER};
use crate::adapters::fileserver::LocalServer;
use crate::adapters::mic::CpalMic;
use crate::adapters::store::FileStore;
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::measure::{measure, preflight};
use crate::app::ports::{CurveStore, Microphone, Speaker};
use crate::app::compare::compare_curves;
use crate::domain::compare::{Comparison, Which, WOBBLE_LINES};
use crate::domain::measurement::{measurement_volume, noise_seconds, Curve, Opts};
use crate::domain::now::clean_text;
use crate::domain::State;
use crate::R;

enum Progress {
    Log(String),
    Done(Result<Curve, String>),
}

#[derive(Default)]
pub struct Room {
    /// Newest first.
    curves: Vec<Curve>,
    sel: usize,
    /// An older run to hold against the newest one (index into `curves`).
    against: Option<usize>,
    room_only: bool,
    /// The comparison on screen, with what it was made from (choice, newest, older), so it is made once.
    shown: Option<((usize, bool, u64, u64), Comparison)>,
    confirm: bool,
    force: bool,
    ungroup: bool,
    running: Option<(Instant, f64)>,
    rx: Option<Receiver<Progress>>,
    cancel: Option<Arc<AtomicBool>>,
    close_after: bool,
    /// "play the noise" was pressed: the window stops its own automatic loop, then calls `start`.
    wanted: bool,
    log: String,
    tz: i64,
}

impl Room {
    pub fn load() -> Room {
        Room { curves: FileStore::open().curves(6), tz: crate::adapters::clock::local_offset(), ..Default::default() }
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Stop early; everything is still put back. With `close`, the window
    /// closes once that's done.
    pub fn stop(&mut self, close: bool) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::SeqCst);
        }
        self.close_after |= close;
        self.log = "stopping and putting your settings back".into();
    }

    /// Pick up progress; returns a status line when a run ends.
    pub fn drain(&mut self, ctx: &egui::Context) -> Option<Result<String, String>> {
        let rx = self.rx.as_ref()?;
        let mut done = None;
        while let Ok(m) = rx.try_recv() {
            match m {
                Progress::Log(l) => self.log = l,
                Progress::Done(r) => done = Some(r),
            }
        }
        let r = done?;
        let close = self.close_after;
        *self = Room { tz: self.tz, ..Room::load() };
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Some(match r {
            Ok(_) => Ok("measured; the speaker is back the way it was".into()),
            Err(e) => Err(e),
        })
    }

    /// True once, after "play the noise" was pressed.
    pub fn take_wanted(&mut self) -> bool {
        std::mem::take(&mut self.wanted)
    }

    /// Start the measurement. `loop_end`: the window's own automatic loop, already told to stop; the
    /// thread waits for it to put the sound back, then takes the room's lock for the whole run.
    pub fn start(&mut self, ctx: &egui::Context, sp: &Arc<UpnpSpeaker>, loop_end: Option<Receiver<()>>) {
        let o = Opts { force: self.force, ungroup: self.ungroup, ..Opts::default() };
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.rx = Some(rx);
        self.cancel = Some(cancel.clone());
        self.running = Some((Instant::now(), o.secs + noise_seconds(&o) + 4.0));
        self.confirm = false;
        self.log = if loop_end.is_some() { "Putting the sound back before measuring...".into() } else { "starting".into() };
        let (sp, ctx) = (sp.clone(), ctx.clone());
        thread::spawn(move || {
            let uuid = sp.player().uuid.clone();
            let guard = match crate::app::auto::measure_exclusive(&FileStore::open(), &uuid, &clean_text(&sp.player().room), loop_end) {
                Ok(g) => g,
                Err(e) => {
                    let _ = tx.send(Progress::Done(Err(e.to_string())));
                    ctx.request_repaint();
                    return;
                }
            };
            let (tx2, c2) = (tx.clone(), ctx.clone());
            let mut log = move |m: &str| {
                let _ = tx2.send(Progress::Log(m.to_string()));
                c2.request_repaint();
            };
            let mut open = || -> R<Box<dyn Microphone>> { Ok(Box::new(CpalMic::open()?)) };
            let r = measure(&*sp, &LocalServer, &FileStore::open(), &mut open, &o, &cancel, &mut log);
            // the room is free again before the window hears we are done, so its loop can start
            drop(guard);
            let room = clean_text(&sp.player().room);
            let said = r.map_err(|e| match e.downcast_ref::<crate::app::measure::StillGrouped>() {
                // it joined a group after the question was asked: the box is the answer
                Some(_) => format!("{room} is in a group now. Tick the box to take it out of the group for the measurement, then try again."),
                None => e.to_string(),
            });
            let _ = tx.send(Progress::Done(said));
            ctx.request_repaint();
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, sp: &Arc<UpnpSpeaker>, st: &State) {
        let ctx = ui.ctx().clone();
        section(ui, "room", Some(mono("what trueplay changed")));
        self.chart(ui);
        ui.add_space(6.0);

        if let Some((t0, total)) = self.running {
            let el = t0.elapsed().as_secs_f64();
            let frac = (el / total).clamp(0.0, 1.0) as f32;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0, LINE);
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * frac, 2.0)), 0, ACCENT);
            ui.add(
                egui::Label::new(mono(format!("measuring, {:.0} of about {:.0} s: {}", el.min(total), total, self.log)).color(ACCENT))
                    .wrap(),
            );
            let stopping = self.cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst));
            if !stopping && toggle(ui, "stop", false).on_hover_text("Stops the noise and puts everything back.").clicked() {
                self.stop(false);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }

        if !self.confirm {
            if primary(ui, "measure the room", false).clicked() {
                self.confirm = true;
                self.force = false;
                self.ungroup = false;
            }
            return;
        }

        let o = Opts::default();
        let blocked = preflight(st, &sp.player().room, self.force, self.ungroup).err();
        let vol = measurement_volume(None, st.volume);
        egui::Frame::new()
            .fill(INK_2)
            .stroke(egui::Stroke::new(1.0, ACCENT_DEEP))
            .corner_radius(2)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(mono("this makes noise").color(ACCENT));
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "First {:.0} seconds of listening to the quiet room, then about {:.0} seconds of pink noise \
                             (a steady hiss) at volume {vol}. Put the computer where you sit. Trueplay switches on and \
                             off underneath; volume, Trueplay and what was playing go back afterwards.",
                            o.secs,
                            noise_seconds(&o)
                        ))
                        .color(PAPER),
                    )
                    .wrap(),
                );
                if !st.grouped_with.is_empty() {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} is grouped with {}, and the noise would play in all of them. Take it out of the group for the \
                                 measurement? It joins back when the measurement ends, also if you stop it. If it led the group, the other rooms \
                                 join it again, but the music they played may not come back.",
                                clean_text(&sp.player().room),
                                crate::app::grouping::names(&st.grouped_with)
                            ))
                            .color(PAPER),
                        )
                        .wrap(),
                    );
                    ui.checkbox(&mut self.ungroup, "yes, take it out of the group and put it back after");
                }
                if let Some(b) = blocked.as_ref().filter(|b| !b.can_ungroup) {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&b.why).color(PAPER)).wrap());
                    if b.can_force {
                        ui.checkbox(&mut self.force, "measure anyway");
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(blocked.is_none(), |ui| primary(ui, "play the noise", true)).inner.clicked() {
                        self.wanted = true;
                    }
                    if toggle(ui, "cancel", false).clicked() {
                        self.confirm = false;
                    }
                });
            });
    }

    /// Pick an older run to draw next to the newest one. Reads what is already loaded: nothing plays.
    fn compare(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(mono("compare newest with"));
            ui.add_space(4.0);
            if toggle(ui, "none", self.against.is_none()).clicked() {
                self.against = None;
            }
            for i in 1..self.curves.len() {
                let label = plot::when_label(self.curves[i].when, self.tz);
                if toggle(ui, &label, self.against == Some(i)).clicked() {
                    self.against = Some(i);
                }
            }
        });
        // the list is rebuilt after every measurement (which also resets this), but never trust an index
        if self.against.is_some_and(|i| i == 0 || i >= self.curves.len()) {
            self.against = None;
        }
        let Some(old) = self.against.and_then(|i| self.curves.get(i)) else { return };
        ui.checkbox(&mut self.room_only, "the room itself (Trueplay off)");
        let which = if self.room_only { Which::RoomOnly } else { Which::TrueplayOn };
        let key = (self.against.unwrap_or(0), self.room_only, self.curves[0].when, old.when);
        if self.shown.as_ref().is_none_or(|(k, _)| *k != key) {
            self.shown = Some((key, compare_curves(old.clone(), self.curves[0].clone(), which).result));
        }
        let Some((_, cmp)) = &self.shown else { return };
        plot::compare(ui, cmp, 170.0);
        ui.add(egui::Label::new(RichText::new(cmp.summary()).color(PAPER)).wrap());
        if let Some(note) = cmp.overall_note() {
            ui.add(egui::Label::new(mono_sized(note, 10.0)).wrap());
        }
        for line in WOBBLE_LINES {
            ui.add(egui::Label::new(mono_sized(line, 10.0)).wrap());
        }
    }

    fn chart(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.curves.get(self.sel) else {
            ui.label(
                RichText::new(
                    "The Sonos app never shows what Trueplay changed. This measures it: pink noise from the speaker, \
                     Trueplay switched on and off underneath, this computer's microphone listening from your seat.",
                )
                .color(PAPER),
            );
            return;
        };
        let ghosts: Vec<&Curve> = self.curves.iter().enumerate().filter(|(i, _)| *i != self.sel).map(|(_, c)| c).take(3).collect();
        plot::curve(ui, c, &ghosts, 210.0);
        let real = c.bands.iter().filter(|b| b.significant(c.offset_db)).count();
        ui.label(mono_sized(
            format!(
                "{real} of {} bands changed for real, measurement noise ±{:.1} db, {} pairs of {:.0} s at volume {}",
                c.bands.len(),
                c.typical_null_db(),
                c.pairs,
                c.secs,
                c.vol
            ),
            10.0,
        ));
        let (cut, lift) = plot::extremes(c);
        let hz = |hz: f64| plot::hz_label(hz).to_lowercase().replace("khz", "kHz").replace("hz", "Hz");
        let mut words = Vec::new();
        if let Some((f, db)) = cut {
            words.push(format!("Deepest cut {db:+.1} dB at {}", hz(f)));
        }
        if let Some((f, db)) = lift {
            words.push(format!("biggest lift {db:+.1} dB at {}", hz(f)));
        }
        if !words.is_empty() {
            ui.label(RichText::new(format!("{}.", words.join(", "))).color(PAPER));
        }
        if self.curves.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label(mono("runs"));
                ui.add_space(4.0);
                for i in 0..self.curves.len() {
                    let label = plot::when_label(self.curves[i].when, self.tz);
                    if toggle(ui, &label, i == self.sel).clicked() {
                        self.sel = i;
                    }
                }
            });
            self.compare(ui);
        }
    }
}
