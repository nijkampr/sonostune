//! The seat map in the window: the seats you measured, side by side. It reads saved files only, so it never touches the
//! speaker or the microphone and can't make a sound. The sentences are the command line's (`app::seats::said`).

use eframe::egui;

use super::plot;
use super::theme::{prose, prose_sized, folded, toggle, MUTED};
use crate::adapters::store::FileStore;
use crate::app::seats::{read, said, Seats, TooFew};
use crate::domain::compare::Which;
use crate::domain::measurement::{Band, Curve};
use crate::i18n::msg;

/// What the view says about one reading of the saved seats, made once when they are read (not on every repaint).
#[derive(Debug, PartialEq)]
pub(super) struct Shown {
    /// Fewer than two seats: what to do, in the window's words. The rest is empty then.
    pub few: Option<String>,
    /// One line per seat: when it was measured and at which volume.
    pub seats: Vec<String>,
    /// Where the seats differ most, or that they don't.
    pub verdict: String,
    /// What to keep in mind: a different microphone, an update, bands too quiet.
    pub notes: Vec<String>,
    /// How many seats were left out for being in another room, as a sentence.
    pub other_room: Option<String>,
    /// Files that could not be read, each as a sentence.
    pub skipped: Vec<String>,
    /// The bands the seats have in common, and the level of each seat in them (one line per seat, in the order of `seats`).
    pub hz: Vec<f64>,
    pub lines: Vec<(String, Vec<f64>)>,
}

/// The words and numbers for what `read` found. `tz` is the offset for the dates.
pub(super) fn shown(found: &Result<Seats, TooFew>, tz: i64) -> Shown {
    match found {
        Err(few) => Shown { few: Some(msg!("window-seats-few")), seats: Vec::new(), verdict: String::new(), notes: Vec::new(), other_room: None, skipped: few.skipped.clone(), hz: Vec::new(), lines: Vec::new() },
        Ok(s) => {
            let map = &s.map;
            let words = said(map);
            Shown {
                few: None,
                seats: map.seats.iter().map(|c| msg!("window-seats-line", name = c.seat.as_str(), vol = c.vol, when = plot::when_label(c.when, tz))).collect(),
                verdict: words.verdict,
                notes: words.notes,
                other_room: Some(s.other_room).filter(|n| *n > 0).map(|n| msg!("seats-other-room", count = (n as i64))),
                skipped: s.skipped.clone(),
                hz: map.rows.iter().map(|r| r.hz).collect(),
                lines: map.seats.iter().enumerate().map(|(k, c)| (c.seat.clone(), map.rows.iter().map(|r| r.levels[k]).collect())).collect(),
            }
        }
    }
}

pub struct SeatsView {
    which: Which,
    /// What was read and said, or none until the section is opened (and again after a measurement or a press of "look again").
    seen: Option<Shown>,
    tz: i64,
    /// Only for a picture (SONOSTUNE_LOOK `seats`): what is seen is made up.
    picture: bool,
}

impl Default for SeatsView {
    fn default() -> SeatsView {
        SeatsView { which: Which::TrueplayOn, seen: None, tz: crate::adapters::clock::local_offset(), picture: false }
    }
}

impl SeatsView {
    /// Only for a picture (SONOSTUNE_LOOK `seats` with SONOSTUNE_SHOT): two made-up seats, since the demo has no measurements.
    pub fn for_a_picture(&mut self, looks: &[String]) {
        if !looks.iter().any(|l| l == "seats") {
            if std::mem::take(&mut self.picture) {
                self.seen = None;
            }
            return;
        }
        if self.seen.is_some() {
            return;
        }
        self.picture = true;
        let seat = |name: &str, when: u64, bump_db: f64| {
            let band = |hz: f64, level: f64| {
                let raw = level - 10.0 * (hz / 1000.0).log10();
                Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.4, snr_db: 20.0 }
            };
            let bands = [(63.0, 0.0), (100.0, 0.0), (200.0, bump_db), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
            Curve { bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(), offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Demo mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), software: String::new(), room: "Demo room".into(), seat: name.into(), dials: Vec::new(), file: None }
        };
        let map = crate::domain::seats::seat_map(vec![seat("Desk", 1_700_000_000, 0.0), seat("Sofa", 1_700_100_000, 6.0)], self.which);
        self.seen = Some(shown(&Ok(Seats { map, skipped: Vec::new(), other_room: 0 }), self.tz));
    }

    /// A measurement ended: read the files again the next time the section is drawn open.
    pub fn refresh(&mut self) {
        self.seen = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // the demo has no measurements of its own, and must not read the person's real ones
        if crate::adapters::demo::active() {
            return;
        }
        if !folded(ui, "seats", &msg!("window-section-seats"), Some(prose(msg!("window-seats-what")))) {
            return;
        }
        self.body(ui);
    }

    /// The phone's page under its heading: what the seats are for, then the same body as `ui`, always open. The demo says it has none.
    pub fn phone_ui(&mut self, ui: &mut egui::Ui) {
        if crate::adapters::demo::active() && self.seen.is_none() {
            ui.label(prose(msg!("window-phone-demo-no-measuring")));
            return;
        }
        ui.label(prose_sized(msg!("window-seats-what"), 12.0).color(MUTED));
        ui.add_space(6.0);
        self.body(ui);
    }

    fn body(&mut self, ui: &mut egui::Ui) {
        if self.seen.is_none() {
            self.seen = Some(shown(&read(&FileStore::open(), self.which), self.tz));
        }
        let mut again = false;
        ui.horizontal_wrapped(|ui| {
            for which in [Which::TrueplayOn, Which::RoomOnly] {
                if toggle(ui, &which.describe(), self.which == which).clicked() && self.which != which {
                    self.which = which;
                    again = true;
                }
            }
            if toggle(ui, &msg!("window-seats-again"), false).clicked() {
                again = true;
            }
        });
        if again {
            self.refresh();
            ui.ctx().request_repaint();
            return;
        }
        let Some(s) = &self.seen else { return };
        ui.add_space(4.0);
        for skip in &s.skipped {
            ui.add(egui::Label::new(prose(skip).color(MUTED)).wrap());
        }
        if let Some(few) = &s.few {
            ui.add(egui::Label::new(few.as_str()).wrap());
            return;
        }
        let lines: Vec<plot::Line> = s.lines.iter().map(|(name, db)| plot::Line { name: name.clone(), db, bold: false }).collect();
        if !s.hz.is_empty() {
            plot::lines(ui, &s.hz, &lines, 150.0);
            plot::legend_for(ui, &lines);
        }
        ui.add_space(4.0);
        for line in &s.seats {
            ui.add(egui::Label::new(prose(line).color(MUTED)).wrap());
        }
        ui.add_space(4.0);
        ui.add(egui::Label::new(s.verdict.as_str()).wrap());
        for note in s.notes.iter().chain(s.other_room.iter()) {
            ui.add(egui::Label::new(note.as_str()).wrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::app::ports::CurveStore;
    use crate::domain::measurement::{Band, Curve};

    fn seat(name: &str, when: u64, bump_db: f64) -> Curve {
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.4, snr_db: 20.0 }
        };
        let bands = [(63.0, 0.0), (100.0, 0.0), (200.0, bump_db), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        Curve { bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(), offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), software: String::new(), room: "R".into(), seat: name.into(), dials: Vec::new(), file: None }
    }

    #[test]
    fn two_seats_show_a_line_each_and_the_same_verdict_as_the_command_line() {
        let store = MemStore::default();
        store.save_curve(&seat("Desk", 1, 0.0)).unwrap();
        store.save_curve(&seat("Sofa", 2, 6.0)).unwrap();
        let found = read(&store, Which::TrueplayOn);
        let s = shown(&found, 0);
        assert!(s.few.is_none());
        assert_eq!(s.lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Desk", "Sofa"]);
        assert!(s.lines.iter().all(|l| l.1.len() == s.hz.len() && !s.hz.is_empty()), "a level for every band, for every seat");
        assert_eq!(s.verdict, said(&found.unwrap().map).verdict, "the window and the command say the same");
        assert!(s.verdict.contains("Sofa") && s.verdict.contains("Desk"), "{}", s.verdict);
        assert_eq!(s.seats.len(), 2);
        assert!(s.seats[0].contains("Desk") && s.seats[0].contains("12"), "{}", s.seats[0]);
        assert!(s.other_room.is_none() && s.skipped.is_empty());
    }

    #[test]
    fn seats_that_sound_alike_say_so_and_a_seat_in_another_room_is_counted() {
        let store = MemStore::default();
        store.save_curve(&Curve { room: "OTHER".into(), ..seat("Cabin", 1, 0.0) }).unwrap();
        store.save_curve(&seat("Desk", 2, 0.0)).unwrap();
        store.save_curve(&seat("Sofa", 3, 0.0)).unwrap();
        let s = shown(&read(&store, Which::TrueplayOn), 0);
        assert_eq!(s.verdict, msg!("seats-none-differ"));
        assert_eq!(s.other_room, Some(msg!("seats-other-room", count = 1_i64)));
        assert_eq!(s.lines.len(), 2, "the seat of the other room is left out");
    }

    #[test]
    fn fewer_than_two_seats_say_what_to_do_in_the_windows_words_and_never_name_a_command() {
        let store = MemStore::default();
        for few in [read(&store, Which::TrueplayOn), {
            store.save_curve(&seat("Desk", 1, 0.0)).unwrap();
            read(&store, Which::TrueplayOn)
        }] {
            let s = shown(&few, 0);
            let said = s.few.expect("not enough seats");
            assert!(!said.contains("sonostune") && !said.contains("--"), "{said}");
            assert!(said.contains("measure"), "{said}");
            assert!(s.lines.is_empty() && s.hz.is_empty(), "no chart for one seat");
        }
    }

    #[test]
    fn the_section_draws_closed_open_and_in_each_state_without_reading_when_closed() {
        let ctx = egui::Context::default();
        let mut view = SeatsView::default();
        let run = |view: &mut SeatsView| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| view.ui(ui));
            out.textures_delta.clear();
        };
        run(&mut view);
        assert!(view.seen.is_none(), "closed: nothing is read");
        super::super::theme::set_open(&ctx, "seats", true);
        run(&mut view);
        assert!(view.seen.is_some(), "open: the files are read once");
        view.refresh();
        assert!(view.seen.is_none(), "after a measurement it reads again");
        run(&mut view);
        assert!(view.seen.is_some());
    }

    #[test]
    fn the_windows_seat_words_come_out_in_the_chosen_language() {
        crate::i18n::tests::in_language("xx", || {
            let s = shown(&read(&MemStore::default(), Which::TrueplayOn), 0);
            assert!(s.few.unwrap().starts_with("xx"));
        });
    }
}
