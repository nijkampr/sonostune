//! A history of what each room played, kept on this computer, off until the person turns it on.
//!
//! The recorder is told what a room plays (from the window, or from `history record`) and keeps a line when the
//! song changes. It asks the store whether the history is on each time it has a song to keep, so switching it off
//! stops the writing at once, in every running copy. It is given only the words (`Heard`): never the address of
//! what plays, and never the text of a notice.

use std::collections::BTreeMap;

use super::playback;
use super::ports::{Speaker, Store};
use crate::domain::now::{clean_text, Play};
use crate::domain::history::{self, Entry, Heard};
use crate::i18n::msg;
use crate::R;

/// Keeps a line each time a room starts on a new song.
#[derive(Default)]
pub struct Recorder {
    /// The last song kept for each room, so the same song is not kept twice.
    last: BTreeMap<String, Entry>,
    /// The room played something at the last look of `observe_speaker`.
    playing: bool,
}

impl Recorder {
    /// Did the room play when `observe_speaker` looked last? The service looks less often at a room that plays nothing.
    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn new() -> Recorder {
        Recorder::default()
    }

    /// Say what `room` plays at `at`. True when a line was kept. Nothing is kept while the history is off, for a
    /// room that plays nothing with a title, or for the song that is already the last one kept for the room.
    /// A song that is the room's last one in the file and was heard less than half an hour ago is not kept again
    /// (a program started again in the middle of a song). A history that can't be read or written is an error
    /// that says what to do, and nothing is kept then.
    pub fn observe(&mut self, store: &dyn Store, room: &str, heard: &Heard, at: u64) -> R<bool> {
        if !store.history_enabled() {
            return Ok(false);
        }
        let Some(entry) = heard.entry(room, at) else { return Ok(false) };
        // the history was emptied (here or somewhere else): what we remember of it is gone, so the song that plays now counts again
        if !self.last.is_empty() && !store.has_history() {
            self.last.clear();
        }
        if self.last.get(&entry.room).is_some_and(|l| same_song(l, &entry)) {
            return Ok(false);
        }
        if !self.last.contains_key(&entry.room) {
            let kept = store.load_history()?;
            let before = kept.iter().rev().find(|k| k.room == entry.room);
            if let Some(b) = before.filter(|b| same_song(b, &entry) && at.saturating_sub(b.at) <= history::SAME_LISTENING_SECS) {
                self.last.insert(entry.room.clone(), b.clone());
                return Ok(false);
            }
        }
        store.append_history(&entry).map_err(|e| HistoryBusy::instead(e, false))?;
        self.last.insert(entry.room.clone(), entry);
        Ok(true)
    }
}

impl Recorder {
    /// Read what the room plays now, whole, and say it to `observe`. A change event tells that one thing changed; the
    /// source, the state and the track of a station change one after the other, so the words of one change must not
    /// be put together with the old others. Reading all of it together can't mix them.
    pub fn observe_speaker(&mut self, store: &dyn Store, sp: &dyn Speaker, ours: Option<&str>, at: u64) -> R<bool> {
        let now = playback::now(sp, ours)?;
        // starting up or switching track is not idle: the next look should come soon
        self.playing = matches!(now.state, Play::Playing | Play::Busy);
        self.observe(store, &clean_text(&sp.player().room), &Heard::of(&now), at)
    }
}

/// The history stayed in use by another sonostune: it was not added to or emptied. Its text is whole sentences that say what to do.
/// Told apart by type; the store's own [ListBusy] is what it starts from.
#[derive(Debug)]
pub struct HistoryBusy {
    /// It was an emptying that did not happen, not an adding.
    pub emptying: bool,
}

impl std::fmt::Display for HistoryBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&if self.emptying { msg!("history-busy-emptying") } else { msg!("history-busy-adding") })
    }
}

impl std::error::Error for HistoryBusy {}

impl HistoryBusy {
    /// A busy list becomes this, with its own text; any other failure stays as it was.
    fn instead(e: Box<dyn std::error::Error + Send + Sync>, emptying: bool) -> Box<dyn std::error::Error + Send + Sync> {
        if e.downcast_ref::<super::ports::ListBusy>().is_some() {
            Box::new(HistoryBusy { emptying })
        } else {
            e
        }
    }
}

/// The same room, source and words, whenever it was.
fn same_song(a: &Entry, b: &Entry) -> bool {
    (&a.room, &a.source, &a.title, &a.artist, &a.album) == (&b.room, &b.source, &b.title, &b.artist, &b.album)
}

/// Switch the history on or off, and say what that means.
pub fn switch(store: &dyn Store, on: bool) -> R<String> {
    store.set_history_enabled(on)?;
    Ok(if on { msg!("history-now-on", command = "sonostune history record", service = super::service::INSTALL) } else { msg!("history-now-off", command = "sonostune history clear") })
}

/// Empty the history. It stays on or off as it was.
pub fn clear(store: &dyn Store) -> R<String> {
    let count = store.clear_history().map_err(|e| HistoryBusy::instead(e, true))?;
    Ok(msg!("history-cleared", count = count))
}

/// What a look at the history found.
pub struct Found {
    /// The newest matches, newest first, at most the limit.
    pub entries: Vec<Entry>,
    /// How many entries match.
    pub matching: usize,
    /// How many entries are kept.
    pub kept: usize,
    pub enabled: bool,
}

/// Look: the entries with every word of `query` in them, newest first, `limit` at most (0 means all).
pub fn find(store: &dyn Store, query: &str, limit: usize) -> R<Found> {
    let all = store.load_history()?;
    let found = history::search(&all, query);
    let matching = found.len();
    let entries = found.into_iter().take(if limit == 0 { usize::MAX } else { limit }).cloned().collect();
    Ok(Found { entries, matching, kept: all.len(), enabled: store.history_enabled() })
}

impl Found {
    /// The sentence for when nothing is there to show, and what to do about it.
    pub fn nothing(&self, query: &str) -> String {
        if self.kept > 0 {
            msg!("history-no-match", query = query)
        } else if self.enabled {
            msg!("history-empty-on", command = "sonostune history record", service = super::service::INSTALL)
        } else {
            msg!("history-empty-off", command = "sonostune history on")
        }
    }

    /// The line that says not everything is shown, or nothing when everything is.
    pub fn more(&self) -> Option<String> {
        (self.matching > self.entries.len()).then(|| msg!("history-more", shown = self.entries.len(), total = self.matching, flag = "--limit"))
    }
}

/// Everything kept, as the text of a spreadsheet file, and how many entries it holds.
pub fn export_text(store: &dyn Store) -> R<(String, usize)> {
    let all = store.load_history()?;
    if all.is_empty() {
        return Err(msg!("history-export-nothing", command = "sonostune history on").into());
    }
    Ok((history::to_csv(&all), all.len()))
}

/// What to say once the file is saved.
pub fn exported(count: usize, file: &str) -> String {
    msg!("history-exported", count = count, file = file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::MemStore;
    use crate::domain::{NowPlaying, Play, Source};
    use std::sync::atomic::Ordering;

    fn song(title: &str) -> Heard {
        Heard { source: Source::Queue, playing: true, title: title.into(), artist: "Band".into(), album: String::new() }
    }

    fn on() -> MemStore {
        let s = MemStore::default();
        s.set_history_enabled(true).unwrap();
        s
    }

    fn titles(s: &MemStore) -> Vec<String> {
        s.load_history().unwrap().into_iter().map(|e| e.title).collect()
    }

    #[test]
    fn the_recorder_says_whether_the_room_played_at_its_last_look() {
        let (sp, s, mut rec) = (crate::app::fakes::FakeSpeaker::new(), on(), Recorder::new());
        assert!(!rec.playing(), "before the first look");
        sp.set_now(NowPlaying { state: Play::Playing, title: "Song".into(), ..Default::default() });
        rec.observe_speaker(&s, &sp, None, 100).unwrap();
        assert!(rec.playing());
        sp.set_now(NowPlaying { state: Play::Paused, title: "Song".into(), ..Default::default() });
        rec.observe_speaker(&s, &sp, None, 200).unwrap();
        assert!(!rec.playing(), "paused");
        sp.set_now(NowPlaying { state: Play::Stopped, ..Default::default() });
        rec.observe_speaker(&s, &sp, None, 300).unwrap();
        assert!(!rec.playing(), "stopped");
        sp.set_now(NowPlaying { state: Play::Busy, title: "Song".into(), ..Default::default() });
        rec.observe_speaker(&s, &sp, None, 400).unwrap();
        assert!(rec.playing(), "switching track is not idle");
    }

    #[test]
    fn nothing_is_kept_until_it_is_turned_on() {
        let s = MemStore::default();
        let mut r = Recorder::new();
        assert!(!r.observe(&s, "Den", &song("One"), 1).unwrap());
        assert!(titles(&s).is_empty());
        s.set_history_enabled(true).unwrap();
        assert!(r.observe(&s, "Den", &song("One"), 2).unwrap());
        assert_eq!(titles(&s), ["One"]);
    }

    #[test]
    fn turning_it_off_stops_the_writing_at_once_and_on_again_starts_it() {
        let s = on();
        let mut r = Recorder::new();
        r.observe(&s, "Den", &song("One"), 1).unwrap();
        switch(&s, false).unwrap();
        assert!(!r.observe(&s, "Den", &song("Two"), 2).unwrap(), "the next song after it was switched off");
        assert_eq!(titles(&s), ["One"], "what was kept stays");
        switch(&s, true).unwrap();
        r.observe(&s, "Den", &song("Three"), 3).unwrap();
        assert_eq!(titles(&s), ["One", "Three"], "Two was never heard of");
    }

    #[test]
    fn a_queue_and_a_radio_station_both_show_up_with_room_and_time() {
        let s = on();
        let mut r = Recorder::new();
        r.observe(&s, "Den", &song("One"), 10).unwrap();
        let radio = NowPlaying { title: "Radio 2".into(), artist: "Miles - So What".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Radio);
        r.observe(&s, "Kitchen", &Heard::of(&radio), 20).unwrap();
        let radio2 = NowPlaying { title: "Radio 2".into(), artist: "Coltrane - Naima".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Radio);
        r.observe(&s, "Kitchen", &Heard::of(&radio2), 30).unwrap();
        let kept = s.load_history().unwrap();
        let shown: Vec<(u64, &str, &str, &str)> = kept.iter().map(|e| (e.at, e.room.as_str(), e.source.as_str(), e.title.as_str())).collect();
        assert_eq!(shown, [(10, "Den", "queue", "One"), (20, "Kitchen", "radio", "So What"), (30, "Kitchen", "radio", "Naima")]);
        assert_eq!(kept[2].album, "Radio 2");
    }

    #[test]
    fn the_same_song_is_one_line_through_a_pause_and_a_second_reading() {
        let s = on();
        let mut r = Recorder::new();
        assert!(r.observe(&s, "Den", &song("One"), 1).unwrap());
        assert!(!r.observe(&s, "Den", &song("One"), 2).unwrap());
        let mut paused = song("One");
        paused.playing = false;
        assert!(!r.observe(&s, "Den", &paused, 3).unwrap());
        assert!(!r.observe(&s, "Den", &song("One"), 4).unwrap(), "resumed");
        assert!(r.observe(&s, "Den", &song("Two"), 5).unwrap());
        assert!(r.observe(&s, "Den", &song("One"), 6).unwrap(), "back to it after another song is a new listening");
        assert_eq!(titles(&s), ["One", "Two", "One"]);
    }

    #[test]
    fn after_clearing_the_song_that_plays_now_is_kept_again() {
        let s = on();
        let mut r = Recorder::new();
        assert!(r.observe(&s, "Den", &song("One"), 1).unwrap());
        assert!(!r.observe(&s, "Den", &song("One"), 2).unwrap());
        clear(&s).unwrap();
        assert!(r.observe(&s, "Den", &song("One"), 3).unwrap(), "emptied: it is the first line again");
        assert_eq!(titles(&s), ["One"]);
        assert!(!r.observe(&s, "Den", &song("One"), 4).unwrap());
    }

    #[test]
    fn a_station_that_changes_one_thing_at_a_time_is_one_line_with_the_whole_reading() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::events::Change;
        let sp = FakeSpeaker::new();
        let queue = NowPlaying { title: "Queue Song".into(), artist: "Band".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Queue);
        sp.set_now(queue);
        let s = on();
        let mut r = Recorder::new();
        assert!(r.observe_speaker(&s, &sp, None, 1).unwrap());
        // the speaker is on the station now; the changes are told one at a time, in the order of events.rs
        let radio = NowPlaying { title: "Radio 2".into(), artist: "Miles - So What".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Radio);
        sp.set_now(radio);
        for _change in [Change::Source(Source::Radio), Change::State(Play::Playing), Change::Track { title: "Radio 2".into(), artist: "Miles - So What".into(), album: String::new() }] {
            r.observe_speaker(&s, &sp, None, 2).unwrap();
        }
        let kept = s.load_history().unwrap();
        let rows: Vec<(&str, &str, &str)> = kept.iter().map(|e| (e.source.as_str(), e.title.as_str(), e.artist.as_str())).collect();
        assert_eq!(rows, [("queue", "Queue Song", "Band"), ("radio", "So What", "Miles")], "no line with the queue's words on the radio");
    }

    #[test]
    fn two_rooms_playing_the_same_song_are_two_lines() {
        let s = on();
        let mut r = Recorder::new();
        r.observe(&s, "Den", &song("One"), 1).unwrap();
        r.observe(&s, "Kitchen", &song("One"), 1).unwrap();
        assert_eq!(s.load_history().unwrap().len(), 2);
    }

    #[test]
    fn a_new_program_does_not_repeat_the_song_that_was_already_kept_a_moment_ago() {
        let s = on();
        Recorder::new().observe(&s, "Den", &song("One"), 100).unwrap();
        let mut again = Recorder::new();
        assert!(!again.observe(&s, "Den", &song("One"), 100 + 60).unwrap(), "started again in the middle of the song");
        let mut later = Recorder::new();
        assert!(later.observe(&s, "Den", &song("One"), 100 + history::SAME_LISTENING_SECS + 1).unwrap(), "hours later it is a new listening");
    }

    #[test]
    fn the_tv_a_line_in_and_a_follower_are_not_kept() {
        let s = on();
        let mut r = Recorder::new();
        for source in [Source::Tv, Source::LineIn, Source::Nothing, Source::Following("RINCON_1".into())] {
            let mut h = song("Film");
            h.source = source;
            assert!(!r.observe(&s, "Den", &h, 1).unwrap());
        }
        assert!(titles(&s).is_empty());
    }

    #[test]
    fn nothing_from_a_notice_or_an_address_reaches_the_file() {
        let s = on();
        let mut r = Recorder::new();
        let n = NowPlaying {
            title: "So What".into(),
            artist: "x-sonos-http:SECRET-TOKEN.mp4?sid=9".into(),
            uri: "x-sonosapi-stream:s1?sid=254&flags=8224&sn=SECRET-ACCOUNT".into(),
            state: Play::Playing,
            ..Default::default()
        }
        .with_source(Source::Queue);
        r.observe(&s, "Den", &Heard::of(&n), 1).unwrap();
        let kept = format!("{:?}", s.load_history().unwrap());
        assert!(!kept.contains("SECRET") && !kept.contains("x-sonos"), "{kept}");
        assert!(kept.contains("So What"));
    }

    #[test]
    fn a_history_that_can_t_be_read_or_written_is_an_error_and_keeps_nothing() {
        let s = on();
        let mut r = Recorder::new();
        s.fail_history_loads.store(true, Ordering::SeqCst);
        assert!(r.observe(&s, "Den", &song("One"), 1).is_err());
        s.fail_history_loads.store(false, Ordering::SeqCst);
        s.fail_history_appends.store(true, Ordering::SeqCst);
        assert!(r.observe(&s, "Den", &song("One"), 2).is_err());
        s.fail_history_appends.store(false, Ordering::SeqCst);
        assert!(titles(&s).is_empty());
        assert!(r.observe(&s, "Den", &song("One"), 3).unwrap(), "a failed try is tried again");
    }

    #[test]
    fn looking_finds_the_newest_first_within_the_limit_and_says_what_to_do_when_empty() {
        let s = MemStore::default();
        let none = find(&s, "", 10).unwrap();
        assert!(none.entries.is_empty() && none.nothing("").contains("sonostune history on"), "{}", none.nothing(""));
        s.set_history_enabled(true).unwrap();
        assert!(find(&s, "", 10).unwrap().nothing("").contains("sonostune history record"));
        let mut r = Recorder::new();
        for (i, t) in ["One", "Two", "Three"].iter().enumerate() {
            r.observe(&s, "Den", &song(t), i as u64).unwrap();
        }
        let two = find(&s, "", 2).unwrap();
        assert_eq!(two.entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Three", "Two"]);
        assert_eq!((two.matching, two.kept), (3, 3));
        assert!(two.more().unwrap().contains("2") && two.more().unwrap().contains("3") && two.more().unwrap().contains("--limit"));
        assert!(find(&s, "", 0).unwrap().more().is_none(), "no limit shows all");
        let miss = find(&s, "zzz", 10).unwrap();
        assert!(miss.entries.is_empty() && miss.nothing("zzz").contains("zzz"));
        assert_eq!(find(&s, "tw", 10).unwrap().entries.len(), 1);
    }

    #[test]
    fn clearing_empties_it_and_counts() {
        let s = on();
        let mut r = Recorder::new();
        r.observe(&s, "Den", &song("One"), 1).unwrap();
        r.observe(&s, "Den", &song("Two"), 2).unwrap();
        assert!(clear(&s).unwrap().contains('2'));
        assert!(titles(&s).is_empty());
        assert!(s.history_enabled(), "it stays on");
        assert!(clear(&s).unwrap().contains('0'));
    }

    #[test]
    fn exporting_an_empty_history_says_what_to_do() {
        let s = MemStore::default();
        let e = export_text(&s).unwrap_err().to_string();
        assert!(e.contains("sonostune history on"), "{e}");
        let on = on();
        Recorder::new().observe(&on, "Den", &song("One"), 1).unwrap();
        let (csv, n) = export_text(&on).unwrap();
        assert_eq!(n, 1);
        assert!(csv.starts_with("\u{feff}time,room,source,title,artist,album\r\n") && csv.contains("Den,queue,One,Band"));
    }

    /// Both ways of changing the history with another copy holding it: whole sentences of their own, told apart by type, and the
    /// store's raw "list busy" fragment never reaches a person. The errors are made once (each waits for the lock) and read in two languages.
    #[test]
    fn a_history_in_use_by_another_copy_says_whole_sentences_that_tell_what_to_do() {
        use crate::adapters::store::FileStore;
        use crate::app::ports::{ListBusy, LockOutcome};
        let dir = std::env::temp_dir().join(format!("sonostune-history-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = FileStore::at(&dir);
        store.set_history_enabled(true).unwrap();
        let mut rec = Recorder::new();
        assert!(rec.observe(&store, "Den", &song("One"), 1).unwrap());
        let held = match store.lock_raw("history").unwrap() {
            LockOutcome::Got(g) => g,
            _ => panic!("the lock is free"),
        };
        let adding = rec.observe(&store, "Den", &song("Two"), 2).unwrap_err();
        let emptying = clear(&store).unwrap_err();
        drop(held);
        assert!(adding.downcast_ref::<HistoryBusy>().is_some_and(|b| !b.emptying), "told apart by type: {adding}");
        assert!(emptying.downcast_ref::<HistoryBusy>().is_some_and(|b| b.emptying), "told apart by type: {emptying}");
        assert!(adding.downcast_ref::<ListBusy>().is_none() && emptying.downcast_ref::<ListBusy>().is_none());
        let fragment = ListBusy.to_string();
        for (adding, emptying) in [(adding.to_string(), emptying.to_string()), crate::i18n::tests::in_language("xx", || (adding.to_string(), emptying.to_string()))] {
            for said in [&adding, &emptying] {
                assert!(!said.contains(&fragment) && said.trim_end().ends_with('.'), "{said}");
            }
            assert!(adding.contains("A song was not added to the history") && adding.contains("next song"), "{adding}");
            assert!(emptying.contains("not emptied") && emptying.contains("Nothing was removed") && emptying.contains("Wait a moment and try again."), "{emptying}");
        }
        assert!(crate::i18n::tests::in_language("xx", || adding.to_string()).starts_with("xx: "));
        assert!(crate::i18n::tests::in_language("xx", || emptying.to_string()).starts_with("xx: "));
        // "tries again by itself" is true: the song that failed is not remembered as kept, so the next look keeps it
        assert!(rec.observe(&store, "Den", &song("Two"), 3).unwrap());
        assert_eq!(store.load_history().unwrap().len(), 2);
        // and nothing was emptied while it was in use
        assert!(clear(&store).unwrap().contains('2'));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failure_that_is_not_a_busy_list_keeps_its_own_words() {
        let s = on();
        s.fail_history_appends.store(true, Ordering::SeqCst);
        let e = Recorder::new().observe(&s, "Den", &song("One"), 1).unwrap_err();
        assert!(e.downcast_ref::<HistoryBusy>().is_none() && e.to_string().contains("can't save history.txt"), "{e}");
    }
}
