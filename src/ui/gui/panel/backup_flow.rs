//! What the Backup page does on the phone (#280): it opens the phone's file picker, waits for the answer, and takes a file that was read through
//! the same plan and the same question as the computer's restore (`plan_restore_from`, `answer_restore`). What is drawn is in `phone_backup.rs`;
//! what each answer of the phone means is in `app/phone_backup.rs`.
//!
//! The rules are the computer's: a restore is refused while measuring, while the window closes and while automatic profiles run, the question
//! says what would change, and only a yes writes. On top of that, a phone leaves the app without asking: the question is dropped when the person
//! leaves the page or the app (nothing was written, so nothing is to be put back), and a restore that runs stops and puts back what it wrote
//! (`Busy::begin_restore` tells `leave.rs`).

use std::sync::mpsc::{channel, Receiver, Sender};

use super::*;
use crate::app::phone_backup::{self as files, Next, Waiting};
use crate::app::screen;
use crate::ui::gui::phone_backup::{self as page, Press, View};

/// How often the phone is asked where the picker is. The answer comes from a thread of its own, so this only has to be quick enough to feel so.
const ASK_EVERY: Duration = Duration::from_millis(250);
/// How often it is asked while nothing is expected: only to hear of an answer that came after the app was ended.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What the worker tells the window about the backup it made or the file it was given.
pub(super) enum Handoff {
    /// The picker to save is open. This is said when the phone says the file is saved.
    Save(files::Note),
    /// It did not get as far as a picker or a plan: the window stops waiting. The reason goes to the status line the usual way.
    Failed,
}

/// What the window knows about a backup that is on its way.
pub(super) struct Flow {
    /// What the phone's picker is asked for, and what is said when it answers.
    waiting: Option<Waiting>,
    /// The worker reads the rooms for a backup, and then opens the picker.
    making: bool,
    /// The worker reads the rooms to make the list of what a file would change.
    reading: bool,
    /// How many times the window came back to the screen when the file was read. The question is only good for that stay in the app.
    asked_at: usize,
    /// The same, when the question was first seen (None while there is none).
    seen_at: Option<usize>,
    was_restoring: bool,
    asked: Instant,
    tx: Sender<Handoff>,
    rx: Receiver<Handoff>,
}

impl Flow {
    pub(super) fn new() -> Flow {
        let (tx, rx) = channel();
        Flow { waiting: None, making: false, reading: false, asked_at: 0, seen_at: None, was_restoring: false, asked: Instant::now(), tx, rx }
    }

    /// For the worker.
    pub(super) fn sender(&self) -> Sender<Handoff> {
        self.tx.clone()
    }
}

/// The worker: read every room, make the file's text, and open the picker for it. Nothing is written by us: the phone writes into the place
/// the person picks, and says so when it has.
pub(super) fn make_and_pick(sp: &dyn Device, tell: &Sender<Handoff>) -> crate::R<String> {
    let made = (|| -> crate::R<files::Note> {
        if crate::adapters::demo::active() {
            return Err(crate::app::ports::SaidNo(msg!("demo-no-backup")).into());
        }
        let players = rooms_on_network(&sp.player().address).map_err(|_| msg!("window-cant-see-rooms"))?;
        let made = House::new(players).make_for_phone()?;
        let phone = files::phone().ok_or_else(|| msg!("phone-backup-no-picker"))?;
        files::start_save(&**phone, &made)?;
        Ok(made.note)
    })();
    match made {
        Ok(note) => {
            let _ = tell.send(Handoff::Save(note));
            Ok(String::new())
        }
        Err(e) => {
            let _ = tell.send(Handoff::Failed);
            Err(e)
        }
    }
}

/// The worker: the text of a file the person picked. It is read as strictly as a file on a computer, then the rooms are read to make the
/// list of what would change, which goes to the window to ask about. Nothing is written.
pub(super) fn plan_picked(sp: &dyn Device, text: &str, ask: &Sender<RestoreAsk>, tell: &Sender<Handoff>) -> crate::R<String> {
    let planned = (|| -> crate::R<String> {
        if crate::adapters::demo::active() {
            return Err(crate::app::ports::SaidNo(msg!("demo-no-backup")).into());
        }
        plan_restore_from(sp, files::read_picked(text)?, ask)
    })();
    if planned.is_err() {
        let _ = tell.send(Handoff::Failed);
    }
    planned
}

/// The question about a restore is good while the person is on the Backup page and has not left the app since the file was read.
fn question_is_good(on_the_page: bool, seen_at: usize, returns_now: usize) -> bool {
    on_the_page && seen_at == returns_now
}

impl Session {
    /// The Backup page of the phone.
    pub(super) fn phone_backup(&mut self, ui: &mut egui::Ui) {
        let refusal = restore_refusal(self.measuring(), self.closing, self.rules_busy());
        let restoring = self.restoring();
        let reason = refusal.map(Refusal::message);
        let (working, ask) = (self.backup_working(), self.restoring.as_ref());
        let view = if let Some(words) = &working {
            View::Working(words)
        } else if let Some(ask) = ask {
            View::Ask { text: &ask.text, can_apply: ask.plan.can_apply() && refusal.is_none(), why: reason.as_deref() }
        } else {
            // a backup only reads the rooms, so a rule that runs does not stop it: a measurement, a close and a restore do
            let reads = !matches!(refusal, Some(Refusal::Measuring | Refusal::Closing)) && !restoring;
            View::Idle { save: reads, open: refusal.is_none() && !restoring, why: reason.as_deref() }
        };
        let pressed = page::page(ui, &view);
        match pressed {
            Some(Press::Save) => self.backup_save(),
            Some(Press::Open) => self.backup_open(),
            Some(Press::Yes) => self.answer_restore(Some(true)),
            Some(Press::No) => {
                self.answer_restore(Some(false));
                self.status = Some(Status::action(Ok(msg!("phone-backup-not-changed"))));
            }
            None => {}
        }
    }

    /// What is said while something goes on, or None when nothing does.
    fn backup_working(&self) -> Option<String> {
        if self.restoring() {
            Some(msg!("window-phone-backup-working"))
        } else if self.restoring.is_some() {
            None
        } else if self.backup.reading {
            Some(msg!("window-phone-backup-reading"))
        } else if self.backup.making {
            Some(msg!("window-phone-backup-making"))
        } else {
            self.backup.waiting.as_ref().map(|w| match w {
                Waiting::Save(_) => msg!("window-phone-backup-waiting-save"),
                Waiting::Open => msg!("window-phone-backup-waiting-open"),
            })
        }
    }

    /// Save a backup: the worker reads the rooms, then the picker opens.
    fn backup_save(&mut self) {
        if crate::adapters::demo::active() {
            self.status = Some(Status::action(Err(msg!("demo-no-backup"))));
        } else if self.restoring() {
            self.status = Some(Status::action(Err(msg!("window-restore-working"))));
        } else if let Some(why) = restore_refusal(self.measuring(), self.closing, false) {
            self.status = Some(Status::action(Err(why.message())));
        } else {
            self.status = None;
            self.backup.making = true;
            self.send(Cmd::PhoneBackUp);
        }
    }

    /// Put a backup back: the picker opens. Nothing happens to a speaker until the question after it is answered yes.
    fn backup_open(&mut self) {
        if crate::adapters::demo::active() {
            self.status = Some(Status::action(Err(msg!("demo-no-backup"))));
        } else if let Some(why) = restore_refusal(self.measuring(), self.closing, self.rules_busy()) {
            self.status = Some(Status::action(Err(why.message())));
        } else {
            let opened: crate::R<()> = match files::phone() {
                Some(phone) => files::start_open(&**phone),
                None => Err(msg!("phone-backup-no-picker").into()),
            };
            self.status = None;
            match opened {
                Ok(()) => self.backup.waiting = Some(Waiting::Open),
                Err(e) => self.status = Some(Status::action(Err(e.to_string()))),
            }
        }
    }

    /// Only for a picture (SONOSTUNE_LOOK with SONOSTUNE_SHOT): `backupask` puts up the question, `backupworking` shows the page while a file is read.
    pub(super) fn for_a_picture_backup(&mut self) {
        if self.looks.iter().any(|l| l == "backupask") && self.restoring.is_none() {
            let text = ["Living room: volume from 20 to 33", "Living room: sub from 0 to 2", "Add the alarm: 07:30 on weekdays in Living room, volume 25", "Add the profile 'evening'", "Nothing else is put back."].join("\n");
            self.restoring = Some(RestoreAsk { players: Vec::new(), plan: crate::app::backup::Plan::default(), text });
        }
        self.backup.reading = self.looks.iter().any(|l| l == "backupworking");
    }

    /// A question that can be answered yes, as if a file was read just now (tests).
    #[cfg(test)]
    pub(in crate::ui::gui) fn pretend_question(&mut self) {
        let plan = crate::app::backup::plan_to_write_for_a_test();
        let text = plan.text();
        self.restoring = Some(RestoreAsk { players: Vec::new(), plan, text });
        self.backup.asked_at = screen::returns();
        self.backup.seen_at = None;
    }

    /// Is a question up, and has a restore been started (tests).
    #[cfg(test)]
    pub(in crate::ui::gui) fn question_up_for_test(&self) -> bool {
        self.restoring.is_some()
    }

    /// Which stopper the window holds: a yes that starts a restore makes a new one (tests).
    #[cfg(test)]
    pub(in crate::ui::gui) fn restore_stopper_for_test(&self) -> usize {
        Arc::as_ptr(&self.restore_stop) as usize
    }

    /// Every frame, on any page: what the worker handed over, the picker's answer, and the question that has to go away.
    pub(super) fn backup_frame(&mut self, ctx: &egui::Context) {
        while let Ok(handoff) = self.backup.rx.try_recv() {
            match handoff {
                Handoff::Save(note) => {
                    self.backup.making = false;
                    self.backup.waiting = Some(Waiting::Save(note));
                }
                Handoff::Failed => {
                    self.backup.making = false;
                    self.backup.reading = false;
                }
            }
        }
        // a restore that ended (done, failed or stopped) may have changed the clock rules: the phone's next alarm moves
        let restoring = self.restoring();
        if self.backup.was_restoring && !restoring {
            clock::rules_changed();
        }
        self.backup.was_restoring = restoring;
        // the file was made into a question
        if self.restoring.is_some() {
            self.backup.reading = false;
        }
        self.drop_the_question_when_left(ctx);
        self.ask_the_phone(ctx);
    }

    /// Is the question about a restore drawn on the Backup page (the phone's, with its file picker), and not in a window of its own over the
    /// computer's? It is on a phone, and on a tablet, which has the computer's window but the phone's picker. The page is `nav`'s: on the
    /// computer's window the tab keeps `nav` on the page that is open under More (see `desk_pick`), so one check does for both.
    pub(super) fn question_is_on_the_page(&self, ctx: &egui::Context) -> bool {
        phone::shell_for(ctx.content_rect().width()) == phone::Shell::Phone || files::phone().is_some()
    }

    /// The question is for this page and this stay in the app. On the phone a question that is left behind has no way back (the page is the only
    /// place it is drawn), and what it was made from may be old by the time the person returns. Nothing was written, so nothing is put back.
    fn drop_the_question_when_left(&mut self, ctx: &egui::Context) {
        if !self.question_is_on_the_page(ctx) {
            return;
        }
        let Some(_) = &self.restoring else {
            self.backup.seen_at = None;
            return;
        };
        let since = *self.backup.seen_at.get_or_insert(self.backup.asked_at);
        if !question_is_good(self.nav.screen() == phone::Screen::Backup, since, screen::returns()) {
            self.restoring = None;
            self.backup.seen_at = None;
            self.status = Some(Status::action(Err(msg!("window-phone-backup-left"))));
        }
    }

    /// Ask the phone where its picker is, while one is waited for, and now and then otherwise on the page (an answer may come after the app was
    /// ended and started again).
    fn ask_the_phone(&mut self, ctx: &egui::Context) {
        let waiting = self.backup.waiting.is_some();
        let looking = !waiting && self.nav.screen() == phone::Screen::Backup && !self.backup.making && !self.backup.reading && self.restoring.is_none();
        if !(waiting || looking) {
            return;
        }
        let every = if waiting { ASK_EVERY } else { LOOK_EVERY };
        // no frame is drawn while the app is off the screen, and an answer read in the meantime is looked at once the app is back
        if !screen::on_screen() || self.backup.asked.elapsed() < every {
            ctx.request_repaint_after(every);
            return;
        }
        self.backup.asked = Instant::now();
        let Some(phone) = files::phone() else {
            self.backup.waiting = None;
            return;
        };
        match files::next(self.backup.waiting.as_ref(), files::poll(&**phone)) {
            Next::Keep => {}
            Next::Plan(text) => {
                self.backup.waiting = None;
                self.backup.reading = true;
                self.backup.asked_at = screen::returns();
                self.send(Cmd::PlanRestoreText(text));
            }
            Next::Said(said) => {
                self.backup.waiting = None;
                self.status = Some(Status::action(said));
            }
        }
        ctx.request_repaint_after(every);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_goes_when_the_person_leaves_the_page_or_the_app() {
        assert!(question_is_good(true, 3, 3));
        assert!(!question_is_good(false, 3, 3), "another page: it has no way back, so it goes");
        assert!(!question_is_good(true, 3, 4), "the app was left and came back: what the file said may be old");
        assert!(!question_is_good(false, 3, 4));
    }

    #[test]
    fn saving_while_a_restore_runs_says_the_restore_is_running_and_reads_nothing() {
        let ctx = egui::Context::default();
        let mut s = Session::start_offline(&ctx, crate::adapters::demo::player());
        let _stopper = s.busy.begin_restore();
        s.backup_save();
        assert_eq!(s.status_for_test(), Some((msg!("window-restore-working"), true)), "not the words for a measurement");
        assert!(!s.backup.making, "no rooms are read for a backup while a restore writes");
    }

    #[test]
    fn a_picture_look_shows_the_question_or_the_reading_and_nothing_else() {
        let ctx = egui::Context::default();
        let mut s = Session::start_offline(&ctx, crate::adapters::demo::player());
        s.pretend_looks(&["plain"]);
        s.for_a_picture_backup();
        assert!(s.restoring.is_none() && !s.backup.reading);
        s.pretend_looks(&["plain", "backupask"]);
        s.for_a_picture_backup();
        assert!(s.restoring.is_some() && !s.backup.reading);
        s.restoring = None;
        s.pretend_looks(&["backupworking"]);
        s.for_a_picture_backup();
        assert!(s.restoring.is_none() && s.backup.reading);
    }
}
