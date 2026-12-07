//! The now-playing strip at the top of a room: art, title, artist, album,
//! source, the buttons the source has and a bar for how far along it is.
//!
//! The speaker is read every 2 s on a worker thread, and a button press goes
//! out on another, so the window never waits on the network. What is shown,
//! which buttons there are and how far along the bar is all come from
//! `domain::strip`; this file only draws.

use std::io::Cursor;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::theme::{mono, mono_sized, toggle, ACCENT, DIM, INK_2, LINE, MUTED, PAPER};
use crate::adapters::art;
use crate::adapters::fileserver::LocalServer;
use crate::adapters::upnp::{UpnpNetwork, UpnpSpeaker};
use crate::app::playback::{self, Action};
use crate::app::ports::{MediaHost, Network, Speaker};
use crate::domain::strip;
use crate::domain::NowPlaying;

const EVERY: Duration = Duration::from_secs(2);
const ART: f32 = 64.0;
/// Pictures are kept this small: a strip never needs more.
const ART_PIXELS: u32 = 256;

pub struct Strip {
    now: Option<NowPlaying>,
    read_at: Instant,
    /// The last read failed: what is shown is the last good one, greyed.
    stale: bool,
    problem: Option<String>,
    now_rx: Receiver<Result<NowPlaying, String>>,
    act_tx: Sender<Action>,
    msg_rx: Receiver<Result<String, String>>,
    /// Where the bar is while it is dragged.
    drag: Option<f32>,
    art: ArtCache,
}

/// One picture: the one for the track that plays now.
struct ArtCache {
    url: Option<String>,
    texture: Option<egui::TextureHandle>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
    tx: Sender<(String, Option<egui::ColorImage>)>,
}

impl Strip {
    pub fn start(ctx: &egui::Context, sp: Arc<UpnpSpeaker>) -> Strip {
        let (now_tx, now_rx) = channel();
        let (act_tx, act_rx) = channel::<Action>();
        let (msg_tx, msg_rx) = channel();
        // wakes the reader at once after a button; its end also stops the reader
        let (poke_tx, poke_rx) = channel::<()>();
        {
            let (sp, ctx) = (sp.clone(), ctx.clone());
            thread::spawn(move || {
                let ours = LocalServer.url_prefix(&sp.player().address);
                loop {
                    if now_tx.send(playback::now(&*sp, ours.as_deref()).map_err(|e| e.to_string())).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    match poke_rx.recv_timeout(EVERY) {
                        Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        }
        {
            let ctx = ctx.clone();
            thread::spawn(move || {
                let ours = LocalServer.url_prefix(&sp.player().address);
                let rooms = || UpnpNetwork.find().unwrap_or_default();
                while let Ok(action) = act_rx.recv() {
                    let res = playback::act_with(&*sp, ours.as_deref(), &rooms, action).map_err(|e| e.to_string());
                    let _ = msg_tx.send(res);
                    let _ = poke_tx.send(());
                    ctx.request_repaint();
                }
            });
        }
        let (tx, rx) = channel();
        Strip {
            now: None,
            read_at: Instant::now(),
            stale: false,
            problem: None,
            now_rx,
            act_tx,
            msg_rx,
            drag: None,
            art: ArtCache { url: None, texture: None, rx, tx },
        }
    }

    /// Take what the workers found. Returns what a button press said, for the status line.
    pub fn drain(&mut self, ctx: &egui::Context) -> Vec<Result<String, String>> {
        while let Ok(r) = self.now_rx.try_recv() {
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
        self.art.follow(ctx, self.now.as_ref().and_then(|n| n.art.clone()));
        self.msg_rx.try_iter().collect()
    }

    /// Why the last read failed, until one works again.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let Some(n) = self.now.clone().filter(strip::visible) else { return };
        let pos = strip::position_now(&n, self.read_at.elapsed());
        let b = strip::buttons(&n);
        let mut press = None;
        egui::Frame::new().fill(INK_2).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(2).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.stale {
                ui.set_opacity(0.45);
            }
            ui.horizontal(|ui| {
                self.picture(ui);
                ui.vertical(|ui| {
                    ui.label(RichText::new(strip::headline(&n)).strong().size(15.0).color(PAPER)).on_hover_text(&n.title);
                    let by = strip::byline(&n);
                    if !by.is_empty() {
                        ui.label(RichText::new(by).size(12.5).color(MUTED));
                    }
                    ui.label(mono_sized(n.source.word(), 10.5));
                });
            });
            ui.add_space(8.0);
            if let Some(len) = n.duration.filter(|_| pos.is_some()) {
                if let Some(a) = self.bar(ui, pos, len, b.seek) {
                    press = Some(a);
                }
            }
            if b.play_pause || b.previous || b.next {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if b.previous && toggle(ui, "previous", false).clicked() {
                        press = Some(Action::Previous);
                    }
                    if b.play_pause && toggle(ui, if b.playing { "pause" } else { "play" }, false).clicked() {
                        press = Some(if b.playing { Action::Pause } else { Action::Resume });
                    }
                    if b.next && toggle(ui, "next", false).clicked() {
                        press = Some(Action::Next);
                    }
                });
            }
        });
        ui.add_space(4.0);
        if let Some(a) = press {
            self.press(a);
        }
        if n.state == crate::domain::Play::Playing && n.duration.is_some() {
            // the bar moves between reads
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }

    fn press(&mut self, a: Action) {
        if let (Action::Seek(to), Some(now)) = (a, self.now.as_mut()) {
            // show it at once; the next read confirms it
            now.position = Some(to);
            self.read_at = Instant::now();
        }
        let _ = self.act_tx.send(a);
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

impl ArtCache {
    /// Keep the picture for `want`: fetch it when the address changes, take a finished one.
    fn follow(&mut self, ctx: &egui::Context, want: Option<String>) {
        if self.url != want {
            self.url = want.clone();
            self.texture = None;
            if let Some(url) = want {
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                thread::spawn(move || {
                    let img = art::fetch(&url, art::TIMEOUT, art::MAX_BYTES).ok().and_then(|b| decode(&b));
                    let _ = tx.send((url, img));
                    ctx.request_repaint();
                });
            }
        }
        while let Ok((url, img)) = self.rx.try_recv() {
            // a late answer for a track that has moved on is dropped
            if self.url.as_deref() == Some(url.as_str()) {
                self.texture = img.map(|i| ctx.load_texture("now-playing-art", i, egui::TextureOptions::LINEAR));
            }
        }
    }
}

/// A JPEG or PNG as a texture-sized picture. Anything else, or anything
/// absurdly large, is None.
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width() > ART_PIXELS || img.height() > ART_PIXELS {
        img = img.thumbnail(ART_PIXELS, ART_PIXELS);
    }
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30])));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn png_and_jpeg_decode() {
        assert_eq!(decode(&encoded(40, 20, image::ImageFormat::Png)).unwrap().resolution(), [40, 20]);
        assert_eq!(decode(&encoded(40, 20, image::ImageFormat::Jpeg)).unwrap().resolution(), [40, 20]);
    }

    #[test]
    fn big_pictures_are_shrunk_and_keep_their_shape() {
        let big = decode(&encoded(1024, 512, image::ImageFormat::Png)).unwrap();
        assert_eq!(big.resolution(), [256, 128]);
    }

    #[test]
    fn something_that_is_not_a_picture_is_nothing() {
        assert!(decode(b"").is_none());
        assert!(decode(b"<html>not found</html>").is_none());
        let mut cut = encoded(40, 20, image::ImageFormat::Png);
        cut.truncate(30);
        assert!(decode(&cut).is_none(), "a picture cut short is not shown half-drawn");
    }

    #[test]
    fn a_picture_wider_than_the_limit_is_refused() {
        let wide = encoded(9000, 1, image::ImageFormat::Png);
        assert!(decode(&wide).is_none());
    }
}
