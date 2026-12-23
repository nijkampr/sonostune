//! Save a backup and put one back with the phone's own file picker (#280), behind the `PhoneFiles` port. Java holds what Android owns
//! (the picker, the content address it gives, the reading and the writing); this file says what Rust asks of it and what each answer
//! means. The backup itself is the computer's: the same text (`domain/backup.rs`), the same plan and the same restore (`app/backup.rs`).
//! On a computer none is installed.
//!
//! The file from the picker is not trusted. Java reads at most `MAX_BYTES` and hands the text over; Rust checks it again, and the text
//! goes through the same strict parser as a file on a computer. No path or file name comes from the picker: Rust never learns one.
//! Nothing here logs the text of a backup.

use std::sync::{Arc, OnceLock};

use super::backup;
use super::ports::{AlarmClock, Speaker, Store};
use crate::domain::backup::{self as format, Backup, MAX_BYTES};
use crate::i18n::msg;
use crate::R;

/// What the phone does for a backup.
pub trait PhoneFiles: Send + Sync {
    /// Open the phone's "save as" picker for a new text file with this suggested name, and hold `text` to write into the place the person
    /// picks. False when the picker could not be opened (nothing is held then).
    fn begin_save(&self, name: &str, text: &str) -> bool;
    /// Open the phone's picker to choose a file to read. False when it could not be opened.
    fn begin_open(&self) -> bool;
    /// Where the request is. A finished answer is given once: asking again says `Idle`.
    fn state(&self) -> State;
    /// The text of the file that was read, given once after `State::Read`.
    fn take_text(&self) -> Option<String>;
}

/// The phone's answer, as the numbers Java gives (`BackupSlot.java` has the same ones).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No request, or one the phone has forgotten.
    Idle,
    /// The picker is open, or the file is being read or written.
    Waiting,
    /// The file was written, read back and found whole.
    Saved,
    /// A file was read. Its text is waiting in `take_text`.
    Read,
    /// The person left the picker without choosing.
    Cancelled,
    /// The chosen file is bigger than a backup can be.
    TooBig,
    /// The chosen file could not be read, or is not text.
    Unreadable,
    /// The backup was not saved, and what the person finds at the place they picked is told by the kind.
    Unsaved(Unsaved),
    /// An answer came from a picker that this run of the app did not open (the app was ended while it was open).
    Lost,
    /// The phone could not open its file picker. Nothing was saved or changed.
    NoPicker,
    /// The phone could not be asked where the request stands (the call failed). Never a number from Java.
    Unavailable,
}

/// Why a backup was not saved, and what is left at the place the person picked. The phone never says "saved" for any of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// The file could not be written whole, and nothing is left: a file the picker made for it is deleted again.
    Nothing,
    /// The file the person picked held something before, and it is as it was: it was not touched, or it was written back and read again.
    Kept,
    /// The file held something before and could not be put back whole: it may be damaged.
    Damaged,
    /// The file held something that could not be kept safe (too big, or it could not be read), so nothing was written to it.
    Refused,
    /// A new file the picker made may be left there, empty or half written, and could not be deleted.
    LeftOver,
    /// The place took too long to answer: a file there may be empty or damaged.
    TimedOut,
}

impl Unsaved {
    fn message(self) -> String {
        match self {
            Unsaved::Nothing => msg!("phone-backup-save-failed"),
            Unsaved::Kept => msg!("phone-backup-save-kept"),
            Unsaved::Damaged => msg!("phone-backup-save-damaged"),
            Unsaved::Refused => msg!("phone-backup-save-refused"),
            Unsaved::LeftOver => msg!("phone-backup-save-left-over"),
            Unsaved::TimedOut => msg!("phone-backup-save-timed-out"),
        }
    }
}

impl State {
    /// A number we don't know is "nothing": it is never taken for an answer.
    pub fn from_code(code: i32) -> State {
        match code {
            1 => State::Waiting,
            2 => State::Saved,
            3 => State::Read,
            4 => State::Cancelled,
            5 => State::TooBig,
            6 => State::Unreadable,
            7 => State::Unsaved(Unsaved::Nothing),
            8 => State::Lost,
            9 => State::Unsaved(Unsaved::Kept),
            10 => State::Unsaved(Unsaved::Damaged),
            11 => State::Unsaved(Unsaved::Refused),
            12 => State::Unsaved(Unsaved::LeftOver),
            13 => State::Unsaved(Unsaved::TimedOut),
            14 => State::NoPicker,
            _ => State::Idle,
        }
    }
}

static PHONE: OnceLock<Arc<dyn PhoneFiles>> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn PhoneFiles>) {
    let _ = PHONE.set(phone);
}

/// The phone's file picker, when this runs on a phone.
pub fn phone() -> Option<&'static Arc<dyn PhoneFiles>> {
    PHONE.get()
}

/// The name the picker suggests. The person may change it.
pub const NAME: &str = backup::DEFAULT_FILE;

/// A backup that was made, ready to hand to the picker.
#[derive(Debug)]
pub struct Made {
    /// The text of the file: exactly what the computer would write.
    pub text: String,
    /// What to say once the file is saved: what is in it, or what could not be read for it.
    pub note: Note,
}

/// What is said when a save is done: an answer for the status line.
pub type Note = Result<String, String>;

/// Read everything there is to back up and make the text of the file. Nothing is written anywhere. A text that could not be read back
/// is never handed on.
pub fn make(rooms: &[&dyn Speaker], clock: &dyn AlarmClock, store: &dyn Store, at: u64) -> R<Made> {
    let taken = backup::take(rooms, clock, store, at)?;
    let text = format::encode(&taken.backup);
    format::decode(&text)?;
    let b = &taken.backup;
    let said = msg!("phone-backup-saved", rooms = (b.rooms.len() as i64), profiles = (b.profiles.len() as i64), alarms = (b.alarms.len() as i64));
    let note = if taken.problems.is_empty() { Ok(said) } else { Err(format!("{said}\n{}\n{}", taken.problems.join("\n"), msg!("backup-some-missing"))) };
    Ok(Made { text, note })
}

/// Open the picker to save `made`. Only the picker's answer says whether anything was saved.
pub fn start_save(files: &dyn PhoneFiles, made: &Made) -> R<()> {
    if files.begin_save(NAME, &made.text) {
        Ok(())
    } else {
        Err(msg!("phone-backup-no-picker").into())
    }
}

/// Open the picker to choose a backup.
pub fn start_open(files: &dyn PhoneFiles) -> R<()> {
    if files.begin_open() {
        Ok(())
    } else {
        Err(msg!("phone-backup-no-picker").into())
    }
}

/// Read the text of a picked file as a backup. Nothing is changed. A file of another kind, an empty one and one that is too big each
/// have their own message; the rest (a newer backup, a damaged line, a file cut short) is said by the parser the computer uses.
pub fn read_picked(text: &str) -> R<Backup> {
    if text.len() > MAX_BYTES {
        return Err(msg!("backup-too-big").into());
    }
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return Err(msg!("phone-backup-empty").into());
    }
    if !format::is_ours(text) {
        return Err(msg!("phone-backup-not-ours").into());
    }
    Ok(format::decode(text)?)
}

/// What the window waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// The picker to save is open. Its note is said when the file is saved.
    Save(Note),
    /// The picker to choose a file is open, or the file is being read.
    Open,
}

/// What the phone said, once it is asked.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// Still going.
    Waiting,
    /// The phone has no request (anymore).
    Idle,
    Saved,
    /// The text of the file that was read.
    Read(String),
    Cancelled,
    TooBig,
    Unreadable,
    Unsaved(Unsaved),
    Lost,
    NoPicker,
    /// The phone could not say where the request stands: a save may or may not have happened.
    Unavailable,
}

/// Ask the phone where the request is. A read that gave no text, or too much, is an answer of its own.
pub fn poll(files: &dyn PhoneFiles) -> Answer {
    match files.state() {
        State::Idle => Answer::Idle,
        State::Waiting => Answer::Waiting,
        State::Saved => Answer::Saved,
        State::Read => match files.take_text() {
            Some(t) if t.len() > MAX_BYTES => Answer::TooBig,
            Some(t) => Answer::Read(t),
            None => Answer::Unreadable,
        },
        State::Cancelled => Answer::Cancelled,
        State::TooBig => Answer::TooBig,
        State::Unreadable => Answer::Unreadable,
        State::Unsaved(kind) => Answer::Unsaved(kind),
        State::Lost => Answer::Lost,
        State::NoPicker => Answer::NoPicker,
        State::Unavailable => Answer::Unavailable,
    }
}

/// What the window does with an answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing yet.
    Keep,
    /// A file was read: make the plan from this text.
    Plan(String),
    /// It is over: say this.
    Said(Result<String, String>),
}

/// What to do with an answer, given what the window waits for. The window stops waiting on anything but `Keep`.
///
/// An answer that nothing here asked for does nothing, except one from a picker the app lost (it was ended while the picker was open):
/// that says nothing was done and to start again.
pub fn next(waiting: Option<&Waiting>, answer: Answer) -> Next {
    let lost = || Next::Said(Err(msg!("phone-backup-lost")));
    match (waiting, answer) {
        (_, Answer::Waiting) => Next::Keep,
        (Some(_), Answer::NoPicker) => Next::Said(Err(msg!("phone-backup-no-picker"))),
        // the phone could not be asked: that is not "the app was closed"
        (Some(_), Answer::Unavailable) => Next::Said(Err(msg!("phone-backup-no-answer"))),
        (None, Answer::Lost) => lost(),
        (None, _) => Next::Keep,
        // the phone has forgotten the request: nothing was done
        (Some(_), Answer::Idle | Answer::Lost) => lost(),
        (Some(Waiting::Save(note)), Answer::Saved) => Next::Said(note.clone()),
        (Some(Waiting::Save(_)), Answer::Cancelled) => Next::Said(Ok(msg!("phone-backup-not-saved"))),
        (Some(Waiting::Save(_)), Answer::Unsaved(kind)) => Next::Said(Err(kind.message())),
        (Some(Waiting::Open), Answer::Read(text)) => Next::Plan(text),
        (Some(Waiting::Open), Answer::Cancelled) => Next::Said(Ok(msg!("phone-backup-not-changed"))),
        (Some(Waiting::Open), Answer::TooBig) => Next::Said(Err(msg!("backup-too-big"))),
        (Some(Waiting::Open), Answer::Unreadable) => Next::Said(Err(msg!("phone-backup-unreadable"))),
        // an answer for the other kind of request cannot be ours
        (Some(_), _) => lost(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakePhoneFiles, FakeSpeaker, MemFiles, MemStore};
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    use crate::domain::auto::AutoFile;
    use crate::domain::{Player, Setting, Value};

    fn player(name: &str, id: &str) -> Player {
        Player { address: format!("192.0.2.{}", id.len() + name.len()), uuid: id.into(), room: name.into() }
    }

    fn house() -> (FakeSpeaker, FakeSpeaker, MemStore) {
        let l = FakeSpeaker::with_player(player("Living room", "RINCON_L")).with_model("Sonos Arc").stopped();
        let k = FakeSpeaker::with_player(player("Kitchen", "RINCON_K")).with_model("Sonos Five").without_surrounds_or_sub();
        let store = MemStore::default();
        l.edit(|s| (s.volume, s.sub, s.night) = (33, 2, true));
        k.edit(|s| s.treble = 3);
        store.save_profile("evening", &vec![(Setting::Bass, Value::Level(2))]).unwrap();
        store.save_pins(&["Kitchen".to_string()]).unwrap();
        store.save_auto(&AutoFile::from_text("switch on\ntv 22:00-07:00 late")).unwrap();
        l.put_alarm(Alarm { id: "5".into(), ..Alarm::new(TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Weekdays, "RINCON_L", 25) });
        (l, k, store)
    }

    #[test]
    fn the_phone_makes_the_same_file_the_computer_does_and_each_reads_the_others() {
        let (l, k, store) = house();
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let made = make(&rooms, &l, &store, 1_000).unwrap();
        // the computer's way: take, then save to a file
        let taken = backup::take(&rooms, &l, &store, 1_000).unwrap();
        let files = MemFiles::default();
        backup::save(&files, std::path::Path::new("computer.txt"), &taken.backup).unwrap();
        assert_eq!(made.text, files.get("computer.txt").unwrap(), "one format, byte for byte");
        // a file the phone saved is read on the computer
        files.put("from-phone.txt", &made.text);
        assert_eq!(backup::load(&files, std::path::Path::new("from-phone.txt")).unwrap(), taken.backup);
        // a file from the computer is read on the phone
        assert_eq!(read_picked(&files.get("computer.txt").unwrap()).unwrap(), taken.backup);
        assert!(made.note.as_ref().is_ok_and(|n| n.contains("2 rooms") && n.contains("1 profile") && n.contains("1 alarm")), "{:?}", made.note);
    }

    #[test]
    fn a_backup_where_a_room_could_not_be_read_is_made_and_the_note_says_so() {
        let (l, k, store) = house();
        k.fail_reads(true);
        let rooms: [&dyn Speaker; 2] = [&l, &k];
        let made = make(&rooms, &l, &store, 1).unwrap();
        let note = made.note.unwrap_err();
        assert!(note.contains("Kitchen") && note.contains("not everything could be read"), "{note}");
        assert!(read_picked(&made.text).unwrap().rooms.len() == 1);
    }

    #[test]
    fn no_room_to_read_makes_no_file() {
        let (l, _, store) = house();
        l.fail_reads(true);
        let rooms: [&dyn Speaker; 1] = [&l];
        assert!(make(&rooms, &l, &store, 1).is_err());
    }

    #[test]
    fn a_wrong_empty_or_too_big_file_is_refused_with_its_own_words() {
        let (l, k, store) = house();
        let good = make(&[&l as &dyn Speaker, &k], &l, &store, 1).unwrap().text;
        assert!(read_picked(&good).is_ok());
        let said = |text: &str| read_picked(text).unwrap_err().to_string();
        assert!(said("").contains("empty") && said("\u{feff}  \n\n").contains("empty"));
        assert!(said("hello there").contains("isn't a sonostune backup") && said("\u{89}PNG\r\n\u{1a}").contains("isn't a sonostune backup"));
        assert!(said(&"x".repeat(MAX_BYTES + 1)).contains("too big"));
        // a backup cut short, one with a damaged line and one from the future say what is wrong
        assert!(said(good.trim_end().trim_end_matches("end")).contains("cut short"), "{}", said(good.trim_end().trim_end_matches("end")));
        assert!(said(&good.replacen("created", "created is", 1).replacen("[room]", "[room]\nnonsense", 1)).contains("damaged"));
        assert!(said(&good.replacen("sonostune-backup 1", "sonostune-backup 99", 1)).contains("newer"));
        // not one of these is a panic or a half-read backup: just the same refusal each time
        for junk in ["\0\0\0", "sonostune-backup", "sonostune-backup x\nend", "[room]\nend"] {
            assert!(read_picked(junk).is_err(), "{junk:?}");
        }
    }

    #[test]
    fn the_picker_is_asked_with_the_text_and_a_name_and_a_phone_that_cannot_open_it_says_so() {
        let (l, k, store) = house();
        let made = make(&[&l as &dyn Speaker, &k], &l, &store, 1).unwrap();
        let files = FakePhoneFiles::default();
        start_save(&files, &made).unwrap();
        assert_eq!(files.saves(), [(NAME.to_string(), made.text.clone())]);
        start_open(&files).unwrap();
        assert_eq!(files.opens(), 1);
        let refusing = FakePhoneFiles::default();
        refusing.refuse(true);
        let e = start_save(&refusing, &made).unwrap_err().to_string();
        assert!(e.contains("file picker") && e.contains("nothing was saved"), "{e}");
        assert!(start_open(&refusing).is_err());
        assert!(refusing.saves().is_empty());
    }

    #[test]
    fn what_the_phone_says_is_asked_once_and_read_with_its_text() {
        let files = FakePhoneFiles::default();
        assert_eq!(poll(&files), Answer::Idle);
        files.answer(State::Waiting);
        assert_eq!(poll(&files), Answer::Waiting);
        files.answer_read("sonostune-backup 1\nend\n");
        assert_eq!(poll(&files), Answer::Read("sonostune-backup 1\nend\n".into()));
        assert_eq!(poll(&files), Answer::Idle, "a finished answer is given once");
        // a read with no text, and one with too much
        files.answer(State::Read);
        assert_eq!(poll(&files), Answer::Unreadable);
        files.answer_read(&"x".repeat(MAX_BYTES + 1));
        assert_eq!(poll(&files), Answer::TooBig);
        for (code, state) in [(0, State::Idle), (1, State::Waiting), (2, State::Saved), (3, State::Read), (4, State::Cancelled), (5, State::TooBig), (6, State::Unreadable), (7, State::Unsaved(Unsaved::Nothing)), (8, State::Lost), (9, State::Unsaved(Unsaved::Kept)), (10, State::Unsaved(Unsaved::Damaged)), (11, State::Unsaved(Unsaved::Refused)), (12, State::Unsaved(Unsaved::LeftOver)), (13, State::Unsaved(Unsaved::TimedOut)), (14, State::NoPicker), (15, State::Idle), (-1, State::Idle), (i32::MAX, State::Idle)] {
            assert_eq!(State::from_code(code), state, "{code}");
        }
    }

    #[test]
    fn every_answer_to_a_save_says_what_happened_and_never_saved_without_the_phone_saying_so() {
        let saving = Waiting::Save(Ok("Saved it.".into()));
        assert_eq!(next(Some(&saving), Answer::Waiting), Next::Keep);
        assert_eq!(next(Some(&saving), Answer::Saved), Next::Said(Ok("Saved it.".into())));
        let said = |a| match next(Some(&saving), a) {
            Next::Said(r) => r,
            other => panic!("{other:?}"),
        };
        assert!(said(Answer::Cancelled).unwrap().contains("Nothing was saved"));
        assert!(said(Answer::NoPicker).unwrap_err().contains("no file picker"), "a picker that did not open says so for a save");
        for a in [Answer::Unsaved(Unsaved::Nothing), Answer::Idle, Answer::Lost, Answer::TooBig, Answer::Unreadable, Answer::Read("x".into())] {
            let e = said(a).unwrap_err();
            assert!(!e.contains("Saved it"), "{e}");
        }
        // each way a save can fail has its own words, and each says it was not saved
        let kinds = [Unsaved::Nothing, Unsaved::Kept, Unsaved::Damaged, Unsaved::Refused, Unsaved::LeftOver, Unsaved::TimedOut];
        let texts: Vec<String> = kinds.iter().map(|k| said(Answer::Unsaved(*k)).unwrap_err()).collect();
        for (i, t) in texts.iter().enumerate() {
            assert!(t.contains("not saved") || t.contains("Nothing was saved"), "{t}");
            assert!(texts.iter().enumerate().all(|(j, o)| i == j || o != t), "each kind has its own message: {t}");
        }
        assert!(texts[0].contains("nothing was left behind"), "{}", texts[0]);
        assert!(texts[1].contains("as it was"), "{}", texts[1]);
        assert!(texts[2].contains("may be damaged"), "{}", texts[2]);
        assert!(texts[3].contains("another name"), "{}", texts[3]);
        assert!(texts[3].contains("empty file may have been made"), "an empty file the picker made may be there: {}", texts[3]);
        assert!(texts[4].contains("may be left"), "{}", texts[4]);
        assert!(texts[5].contains("took too long"), "{}", texts[5]);
        // a save whose parts could not all be read says that, as an error
        let partly = Waiting::Save(Err("Saved it, but not all.".into()));
        assert_eq!(next(Some(&partly), Answer::Saved), Next::Said(Err("Saved it, but not all.".into())));
    }

    #[test]
    fn every_answer_to_choosing_a_file_changes_nothing_and_only_a_read_goes_on() {
        let open = Waiting::Open;
        assert_eq!(next(Some(&open), Answer::Read("text".into())), Next::Plan("text".into()));
        assert_eq!(next(Some(&open), Answer::Waiting), Next::Keep);
        let said = |a| match next(Some(&open), a) {
            Next::Said(r) => r,
            other => panic!("{other:?}"),
        };
        assert!(said(Answer::Cancelled).unwrap().contains("Nothing was changed"));
        assert!(said(Answer::TooBig).unwrap_err().contains("too big"));
        assert!(said(Answer::NoPicker).unwrap_err().contains("no file picker"), "a picker that did not open says so for an open");
        assert!(said(Answer::Unreadable).unwrap_err().contains("could not read"));
        for a in [Answer::Idle, Answer::Lost, Answer::Saved, Answer::Unsaved(Unsaved::Nothing)] {
            assert!(said(a).unwrap_err().contains("nothing was changed"), "an answer that is not ours changes nothing");
        }
        // a phone that could not be asked is not a closed app: it says so, and tells the person to look at the place they picked
        for waiting in [Waiting::Open, Waiting::Save(Ok("x".into()))] {
            let e = match next(Some(&waiting), Answer::Unavailable) {
                Next::Said(Err(e)) => e,
                other => panic!("{other:?}"),
            };
            assert!(e.contains("did not say how it went") && !e.contains("closed"), "{e}");
        }
        assert_eq!(next(None, Answer::Unavailable), Next::Keep);
    }

    #[test]
    fn a_file_that_is_not_a_backup_gets_the_not_ours_message_and_nothing_else() {
        let ours = msg!("phone-backup-not-ours");
        let png = "\u{89}PNG\r\n\u{1a}\n\0\0\0\rIHDR";
        for text in ["just some words in a text file\n", "shopping list\nmilk\neggs\n", png] {
            match read_picked(text) {
                Err(e) => assert_eq!(e.to_string(), ours, "{text:?}"),
                Ok(_) => panic!("{text:?} is not a backup"),
            }
        }
    }

    #[test]
    fn an_answer_nobody_asked_for_does_nothing_except_one_from_a_picker_that_was_lost() {
        for a in [Answer::Idle, Answer::Saved, Answer::Cancelled, Answer::Unsaved(Unsaved::Nothing), Answer::TooBig, Answer::Unreadable, Answer::Read("sonostune-backup 1\nend\n".into())] {
            assert_eq!(next(None, a), Next::Keep, "nothing is planned from a file nobody asked for");
        }
        assert_eq!(next(None, Answer::Waiting), Next::Keep);
        match next(None, Answer::Lost) {
            Next::Said(Err(e)) => assert!(e.contains("closed") && e.contains("nothing was changed"), "{e}"),
            other => panic!("{other:?}"),
        }
    }
}
