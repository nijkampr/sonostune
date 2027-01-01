//! What a command that puts music on the speaker or changes its queue did, shown as text or as one line of JSON.
//! The work is done once and returns a `Placed`; the plain command prints it and `--json` says it as one line.

use super::*;

/// The result of such a command.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Placed {
    /// The room the work went to: the room that leads the group when the room asked for follows another.
    pub room: String,
    /// The sentence the plain command prints.
    pub message: String,
    /// What the plain command says after the message (where the songs are fetched from, how to stop the music).
    pub after: Vec<String>,
    /// What was played, added or saved.
    pub title: Option<String>,
    /// How many tracks went in, came out or were played.
    pub tracks: Option<usize>,
    /// The place in the queue of the track, or the first track, it is about.
    pub position: Option<usize>,
}

impl Placed {
    pub fn new(room: &str, message: String) -> Placed {
        Placed { room: room.to_string(), message, after: Vec::new(), title: None, tracks: None, position: None }
    }

    pub fn title(mut self, title: &str) -> Placed {
        self.title = Some(title.to_string());
        self
    }

    pub fn tracks(mut self, tracks: usize) -> Placed {
        self.tracks = Some(tracks);
        self
    }

    pub fn position(mut self, position: usize) -> Placed {
        self.position = Some(position);
        self
    }

    pub fn then_say(mut self, line: String) -> Placed {
        self.after.push(line);
        self
    }

    /// The plain command's output.
    pub fn show(&self, style: &dyn Fn(&str) -> String) {
        print!("{}", self.shown(style));
    }

    /// What `show` prints: the message, then the rest, each on its own line. `style` is how the lines after the message look.
    fn shown(&self, style: &dyn Fn(&str) -> String) -> String {
        let mut out = format!("{}\n", self.message);
        for line in &self.after {
            out += &format!("{}\n", style(line));
        }
        out
    }

    /// The one line of JSON. `before` is what was said before the work was done (whose queue it is): it goes in `note`
    /// with what comes after the message, so a script reads everything a person would have been told.
    pub fn json(&self, before: &[String]) -> String {
        let said: Vec<&str> = before.iter().chain(&self.after).map(String::as_str).collect();
        let note = (!said.is_empty()).then(|| said.join(" "));
        json::put(&self.message, &self.room, note.as_deref(), self.title.as_deref(), self.tracks, self.position)
    }
}

/// What a `--json` run answers: the line, or the error. A plain run prints the notes in `before` ahead of the question, so when the
/// answer is that a yes is needed they come first in what would happen: whose queue it is, and why.
pub(super) fn answer(done: R<Placed>, before: &[String]) -> R<String> {
    let e = match done {
        Ok(placed) => return Ok(placed.json(before)),
        Err(e) => e,
    };
    Err(match e.downcast::<Unasked>() {
        Ok(u) => {
            let said: Vec<&str> = before.iter().map(String::as_str).chain([u.notice.as_str()]).collect();
            Box::new(Unasked { notice: said.join(" "), advice: u.advice })
        }
        Err(other) => other,
    })
}

/// Every `--json` command that may ask goes through here, so none of them names its asker: the work is handed a `say` that collects
/// what a person would be told first (whose queue it is) and `never_ask`, and the result is the one line, or the error with those
/// notes ahead of it.
pub(super) fn json_run(work: impl FnOnce(&mut dyn FnMut(&str), Ask) -> R<Placed>) -> R<String> {
    let mut before = Vec::new();
    let placed = work(&mut |note| before.push(note.to_string()), &never_ask);
    answer(placed, &before)
}

/// How a command that may ask a question gets its answer: given what the change does and the question to put.
pub(super) type Ask<'a> = &'a dyn Fn(&str, &str) -> R<bool>;

/// At the terminal: the question is asked and the answer read (see `ask`).
pub(super) fn ask_on_terminal(_what: &str, question: &str) -> R<bool> {
    ask(question)
}

/// `--json` never asks, not even at a terminal (a question on the screen would break the one line of JSON). Nothing has
/// changed, and the error says what would happen and to add --yes.
pub(super) fn never_ask(what: &str, _question: &str) -> R<bool> {
    Err(Box::new(Unasked { notice: what.to_string(), advice: msg!("cli-json-needs-yes") }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeNet, FakeSpeaker};
    use crate::app::leader;
    use crate::domain::library::Kind;
    use crate::domain::musicserver::Track;
    use std::cell::RefCell;

    fn radio() -> Entry {
        Entry { id: "FV:2/1".into(), title: "Jazz FM".into(), uri: "x-sonosapi-stream:s1?sid=254".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Radio, ..Default::default() }
    }

    fn playlist() -> Entry {
        Entry { id: "FV:2/9".into(), title: "Focus".into(), uri: "x-rincon-cpcontainer:1006206cspotify%3aplaylist%3a1?sid=9".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Playlist, ..Default::default() }
    }

    fn lone() -> (FakeSpeaker, Lead) {
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::FAVOURITES, vec![radio(), playlist()]);
        let lead = leader::lead(&FakeNet::new(vec![sp.player().clone()]), &sp).unwrap();
        (sp, lead)
    }

    /// Kitchen follows Living Room, which leads. Returns (kitchen, living room, the lead of the room we picked: Kitchen).
    fn group() -> (FakeSpeaker, FakeSpeaker, Lead) {
        let player = |room: &str, uuid: &str, ip: &str| Player { address: ip.into(), uuid: uuid.into(), room: room.into() };
        let (living, kitchen) = (player("Living Room", "RINCON_LIVING", "192.0.2.10"), player("Kitchen", "RINCON_KITCHEN", "192.0.2.11"));
        let net = FakeNet::new(vec![kitchen.clone(), living.clone()]);
        let (k, l) = (FakeSpeaker::with_player(kitchen), FakeSpeaker::with_player(living));
        for sp in [&k, &l] {
            sp.set_coordinator("RINCON_KITCHEN", "RINCON_LIVING");
        }
        k.edit(|s| s.grouped_with = vec!["Living Room".into()]);
        l.edit(|s| s.grouped_with = vec!["Kitchen".into()]);
        l.put_library(favourites::FAVOURITES, vec![radio(), playlist()]);
        let lead = leader::lead(&net, &k).unwrap();
        (k, l, lead)
    }

    fn json_of(placed: &Placed, before: &[String]) -> serde_json::Value {
        let line = placed.json(before);
        assert!(!line.contains('\n'), "one line: {line}");
        serde_json::from_str(&line).unwrap()
    }

    /// What a `--json` run says: the answer, and what was said on the way.
    fn as_json(sp: &dyn QueueSpeaker, lead: &Lead, favourite: bool, query: &str, yes: bool) -> Result<serde_json::Value, (Code, String)> {
        let before = RefCell::new(Vec::new());
        let placed = play_entry(sp, lead, favourite, query, yes, &mut |n| before.borrow_mut().push(n.to_string()), &never_ask).map_err(|e| (code_of(&*e), e.to_string()))?;
        let before = before.into_inner();
        Ok(json_of(&placed, &before))
    }

    #[test]
    fn a_favourite_that_plays_at_once_answers_with_its_title_and_the_room() {
        let (sp, lead) = lone();
        let line = Placed::json(&play_entry(&sp, &lead, true, "1", false, &mut |_| {}, &never_ask).unwrap(), &[]);
        assert_eq!(line, r#"{"version":1,"ok":true,"message":"playing Jazz FM on Fake Room","room":"Fake Room","note":null,"title":"Jazz FM","tracks":null,"position":null}"#);
        assert_eq!(sp.media().unwrap().uri, radio().uri, "it plays");
    }

    #[test]
    fn a_playlist_that_would_replace_the_queue_needs_yes_and_changes_nothing() {
        let (sp, lead) = lone();
        sp.fill_queue(3);
        let (code, text) = as_json(&sp, &lead, true, "2", false).unwrap_err();
        assert_eq!(code, Code::NeedsYes);
        assert!(text.starts_with("This replaces the queue in Fake Room (3 tracks)."), "it says what would happen: {text}");
        assert!(text.contains("--yes"), "and what to add: {text}");
        assert_eq!(sp.queue().len(), 3, "the queue is as it was");
        assert!(sp.queue_log().is_empty() && sp.actions().is_empty(), "nothing was sent");
        // as the error object a script reads: the first sentence is the message, the rest says what to do
        let line = json::error_from(code, &text);
        assert!(line.contains(r#""message":"This replaces the queue in Fake Room (3 tracks)."#) && line.contains(r#""code":"needs_yes""#), "{line}");
        // with --yes it goes ahead and says so
        let v = as_json(&sp, &lead, true, "2", true).unwrap();
        assert_eq!((v["ok"].clone(), v["title"].clone(), v["room"].clone()), (true.into(), "Focus".into(), "Fake Room".into()));
        assert_eq!(sp.queue().len(), 1);
        // an empty queue loses nothing, so there is nothing to ask
        let (empty, lead) = lone();
        assert_eq!(as_json(&empty, &lead, true, "2", false).unwrap()["ok"], true);
    }

    /// Titles and room names have full stops of their own, and a list of tracks has lines: what would happen is told whole.
    #[test]
    fn a_name_with_a_full_stop_is_never_cut_in_the_needs_yes_answer() {
        let what = "This takes 2 tracks out of the queue in Dr. Who:\n  2  Mr. Blue Sky\n  3  St. Elmo\nThey can't be put back.";
        let e = never_ask(what, "").unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        let line = json::error_of(&*e, &e.to_string());
        assert!(!line.contains('\n'), "one line: {line}");
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["error"]["message"], what);
        assert_eq!(v["error"]["what_to_do"], "sonostune doesn't ask questions with --json, so nothing was changed. To go on, add --yes (or -y).");
        assert_eq!(v["error"]["code"], "needs_yes");
    }

    #[test]
    fn a_plain_run_asks_and_a_no_changes_nothing() {
        let (sp, lead) = lone();
        sp.fill_queue(3);
        let asked = RefCell::new(Vec::new());
        let said_no = |notice: &str, question: &str| -> R<bool> {
            asked.borrow_mut().push((notice.to_string(), question.to_string()));
            Ok(false)
        };
        let placed = play_entry(&sp, &lead, true, "2", false, &mut |_| {}, &said_no).unwrap();
        assert_eq!(placed.message, "Nothing changed.");
        assert_eq!(asked.into_inner(), [("This replaces the queue in Fake Room (3 tracks).".to_string(), "This replaces the queue in Fake Room (3 tracks). Go on? [y/N]".to_string())], "the question is the notice and the go-on");
        assert_eq!(sp.queue().len(), 3);
        assert!(sp.queue_log().is_empty());
        let placed = play_entry(&sp, &lead, true, "2", false, &mut |_| {}, &|_, _| Ok(true)).unwrap();
        assert!(placed.message.starts_with("playing Focus on"), "{}", placed.message);
    }

    #[test]
    fn music_that_goes_to_the_leader_says_so_in_the_room_and_the_note() {
        let (k, l, lead) = group();
        l.fill_queue(2);
        // a queue that is replaced: the leader's queue is used, and the answer names the leader's room
        let before = RefCell::new(Vec::new());
        let placed = play_entry(&l, &lead, true, "2", true, &mut |n| before.borrow_mut().push(n.to_string()), &never_ask).unwrap();
        let v = json_of(&placed, &before.borrow());
        assert_eq!(v["room"], "Living Room");
        assert_eq!(v["note"], "Using Living Room's queue, because Kitchen plays together with Living Room.");
        assert_eq!(v["message"], "Playing Focus in Living Room and Kitchen.");
        assert!(k.queue_log().is_empty() && k.actions().is_empty(), "the member was left alone");
        // the question names the leader's room too
        l.fill_queue(2);
        let (code, text) = as_json(&l, &lead, true, "2", false).unwrap_err();
        assert_eq!(code, Code::NeedsYes);
        assert!(text.contains("queue in Living Room"), "{text}");
        // a radio station is pointed at the leader and says the group plays it
        let v = as_json(&l, &lead, true, "1", false).unwrap();
        assert_eq!((v["room"].clone(), v["note"].clone(), v["message"].clone()), ("Living Room".into(), serde_json::Value::Null, "Playing Jazz FM in Living Room and Kitchen.".into()));
    }

    #[test]
    fn an_added_favourite_says_where_it_went() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(2);
        let added = favourites::add(&sp, &playlist(), favourites::Place::End).unwrap();
        let line = added_as_placed(&added).json(&["Using Living Room's queue, because Kitchen plays together with Living Room.".to_string()]);
        assert_eq!(
            line,
            r#"{"version":1,"ok":true,"message":"Added \"Focus\" to the end of the queue in Fake Room: track number 3. Nothing was started or stopped.","room":"Fake Room","note":"Using Living Room's queue, because Kitchen plays together with Living Room.","title":"Focus","tracks":1,"position":3}"#
        );
    }

    #[test]
    fn added_next_with_shuffle_on_gives_the_count_and_no_position() {
        let sp = FakeSpeaker::new();
        sp.fill_queue(2);
        sp.play_from_queue_at(1);
        sp.set_play_mode(&crate::domain::playmode::Mode::Known { shuffle: true, repeat: crate::domain::playmode::Repeat::Off }).unwrap();
        let added = favourites::add(&sp, &playlist(), favourites::Place::Next).unwrap();
        let v = json_of(&added_as_placed(&added), &[]);
        assert_eq!((v["title"].clone(), v["tracks"].clone(), v["position"].clone()), ("Focus".into(), 1.into(), serde_json::Value::Null), "{v}");
        assert!(v.as_object().unwrap().contains_key("position"), "null, not missing: {v}");
    }

    fn album(songs: usize) -> music::Playable {
        let track = |n: usize| Track { id: n.to_string(), title: format!("Song {n}"), uri: format!("http://nas.example/{n}.flac"), ..Default::default() };
        music::Playable { title: "Kind of Blue".into(), tracks: (1..=songs).map(track).collect(), one: songs == 1, left_out: 0, more: false, from: "NAS".into(), elsewhere: None, whole: None }
    }

    fn put(sp: &FakeSpeaker, lead: &Lead, what: &music::Playable, mode: Mode, yes: bool, ask: Ask) -> (R<Placed>, Vec<String>) {
        let nas = Server { name: "NAS".into(), id: "uuid:nas".into(), ..Default::default() };
        let before = RefCell::new(Vec::new());
        let put_on = |go: &mut dyn FnMut(&dyn QueueSpeaker, &Lead) -> R<Placed>| go(sp, lead);
        let placed = library_put(&nas, what, mode, yes, &put_on, &mut |n| before.borrow_mut().push(n.to_string()), ask);
        (placed, before.into_inner())
    }

    #[test]
    fn an_album_from_a_music_server_answers_with_its_count_and_where_it_is_fetched_from() {
        let (sp, lead) = lone();
        let (placed, before) = put(&sp, &lead, &album(2), Mode::Replace, false, &never_ask);
        assert_eq!(
            placed.unwrap().json(&before),
            r#"{"version":1,"ok":true,"message":"Put 2 songs from \"Kind of Blue\" in the queue in Fake Room and started it.","room":"Fake Room","note":"The speaker fetches the songs from NAS itself, so you can close sonostune now.","title":"Kind of Blue","tracks":2,"position":null}"#
        );
        let (sp, lead) = lone();
        let (placed, _) = put(&sp, &lead, &album(1), Mode::Replace, false, &never_ask);
        let v = json_of(&placed.unwrap(), &[]);
        assert_eq!((v["message"].clone(), v["tracks"].clone()), ("Playing Kind of Blue in Fake Room.".into(), 1.into()), "one song is pointed at directly");
    }

    #[test]
    fn a_library_album_that_would_replace_the_queue_needs_yes_and_adding_never_does() {
        let (sp, lead) = lone();
        sp.fill_queue(4);
        let (placed, before) = put(&sp, &lead, &album(2), Mode::Replace, false, &never_ask);
        let e = placed.unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        assert!(e.to_string().starts_with("This replaces the queue in Fake Room (4 tracks)."), "{e}");
        assert!(before.is_empty() && sp.queue_log().is_empty() && sp.queue().len() == 4, "nothing changed");
        let (placed, _) = put(&sp, &lead, &album(2), Mode::Add, false, &never_ask);
        assert_eq!(json_of(&placed.unwrap(), &[])["tracks"], 2);
        assert_eq!(sp.queue().len(), 6);
        // a plain run that is told no leaves the queue alone
        let (sp, lead) = lone();
        sp.fill_queue(4);
        let (placed, _) = put(&sp, &lead, &album(2), Mode::Replace, false, &|_, _| Ok(false));
        assert_eq!(placed.unwrap().message, "Nothing changed.");
        assert_eq!(sp.queue().len(), 4);
    }

    #[test]
    fn an_album_for_a_grouped_room_says_whose_queue_it_went_to() {
        let (k, l, lead) = group();
        let (placed, before) = put(&l, &lead, &album(2), Mode::Add, false, &never_ask);
        let v = json_of(&placed.unwrap(), &before);
        assert_eq!(v["room"], "Living Room");
        assert!(v["note"].as_str().unwrap().starts_with("Using Living Room's queue, because Kitchen plays together with Living Room. The speaker fetches"), "{v}");
        assert!(k.queue_log().is_empty());
    }

    #[test]
    fn a_whole_folder_the_speaker_opens_itself_has_no_count_of_tracks() {
        let (sp, lead) = lone();
        let media = crate::domain::Media { uri: "x-rincon-playlist:RINCON_1#A:ALBUM/Blue".into(), ..Default::default() };
        let whole = music::Playable { tracks: Vec::new(), whole: Some(crate::domain::musicserver::Whole { media, title: "Blue".into() }), ..album(2) };
        let (placed, _) = put(&sp, &lead, &whole, Mode::Add, false, &never_ask);
        let v = json_of(&placed.unwrap(), &[]);
        assert_eq!((v["title"].clone(), v["tracks"].clone()), ("Kind of Blue".into(), serde_json::Value::Null), "{v}");
    }

    #[test]
    fn needs_yes_says_first_whose_queue_it_is_and_other_errors_stay_as_they_are() {
        let (_k, l, lead) = group();
        l.fill_queue(2);
        let (placed, before) = put(&l, &lead, &album(2), Mode::Replace, false, &never_ask);
        let e = answer(placed, &before).unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        let v: serde_json::Value = serde_json::from_str(&json::error_of(&*e, &e.to_string())).unwrap();
        assert_eq!(v["error"]["message"], "Using Living Room's queue, because Kitchen plays together with Living Room. This replaces the queue in Living Room (2 tracks).");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("--yes"), "{v}");
        assert!(l.queue_log().is_empty(), "nothing changed");
        let e = answer(Err(Coded::boxed(Code::UpnpOff, "Off.")), &before).unwrap_err();
        assert_eq!((code_of(&*e), e.to_string()), (Code::UpnpOff, "Off.".to_string()));
        let line = answer(Ok(Placed::new("Den", "Done.".into())), &before).unwrap();
        assert!(line.contains(r#""note":"Using Living Room's queue"#), "{line}");
    }

    fn queue_of(songs: usize) -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.fill_queue(songs);
        sp
    }

    fn run(sp: &dyn QueueSpeaker, plan: QueuePlan, ask: Ask) -> Result<serde_json::Value, (Code, String)> {
        queue_run(sp, plan, ask).map(|p| json_of(&p, &[])).map_err(|e| (code_of(&*e), e.to_string()))
    }

    #[test]
    fn queue_changes_answer_with_the_room_and_what_they_touched() {
        let sp = queue_of(5);
        let v = run(&sp, QueuePlan::Play(2), &never_ask).unwrap();
        assert_eq!((v["ok"].clone(), v["room"].clone(), v["position"].clone(), v["tracks"].clone()), (true.into(), "Fake Room".into(), 2.into(), serde_json::Value::Null));
        let remove = |first, last, yes| QueuePlan::Remove { block: Block { first, last }, yes, expect: None };
        let v = run(&sp, remove(2, 3, true), &never_ask).unwrap();
        assert_eq!((v["tracks"].clone(), v["position"].clone(), v["room"].clone()), (2.into(), 2.into(), "Fake Room".into()));
        assert_eq!(sp.queue().len(), 3);
        let v = run(&sp, QueuePlan::Move { from: 3, to: 1, yes: true, expect: None }, &never_ask).unwrap();
        assert_eq!(v["position"], 1);
        let v = run(&sp, QueuePlan::Save { name: "Friday night".into(), yes: false }, &never_ask).unwrap();
        assert_eq!((v["title"].clone(), v["room"].clone()), ("Friday night".into(), "Fake Room".into()));
        let v = run(&sp, QueuePlan::Clear { yes: true }, &never_ask).unwrap();
        assert_eq!((v["tracks"].clone(), v["message"].clone()), (3.into(), "Emptied the queue in Fake Room.".into()));
        // already empty: said, and no yes is needed
        let v = run(&sp, QueuePlan::Clear { yes: false }, &never_ask).unwrap();
        assert_eq!((v["tracks"].clone(), v["message"].clone()), (0.into(), "The queue in Fake Room is already empty.".into()));
    }

    #[test]
    fn a_queue_change_that_asks_needs_yes_in_json_and_leaves_the_queue_alone() {
        let plans = || -> Vec<(QueuePlan, &'static str)> {
            vec![
                (QueuePlan::Remove { block: Block { first: 2, last: 4 }, yes: false, expect: None }, "This takes 3 tracks out of the queue in Fake Room:"),
                (QueuePlan::Remove { block: Block { first: 2, last: 2 }, yes: false, expect: None }, "out of the queue in Fake Room."),
                (QueuePlan::Move { from: 4, to: 1, yes: false, expect: None }, "to place 1 in the queue in Fake Room."),
                (QueuePlan::Clear { yes: false }, "This empties the queue in Fake Room (5 tracks). It can't be put back."),
            ]
        };
        for (plan, says) in plans() {
            let sp = queue_of(5);
            let before = sp.queue();
            let (code, text) = run(&sp, plan, &never_ask).unwrap_err();
            assert_eq!(code, Code::NeedsYes);
            assert!(text.contains(says) && text.contains("--yes") && !text.contains("[y/N]"), "{text}");
            assert_eq!(sp.queue(), before, "the queue is untouched");
            assert!(sp.queue_log().is_empty(), "{:?}", sp.queue_log());
        }
        // a name that is taken: a second playlist needs --yes as well
        let sp = queue_of(2);
        sp.put_library(favourites::PLAYLISTS, vec![Entry { title: "Mix".into(), ..playlist() }]);
        let (code, text) = run(&sp, QueuePlan::Save { name: "mix".into(), yes: false }, &never_ask).unwrap_err();
        assert_eq!(code, Code::NeedsYes);
        assert!(text.starts_with("There is already a Sonos playlist called \"mix\"."), "{text}");
        assert!(sp.queue_log().iter().all(|l| !l.contains("save")), "{:?}", sp.queue_log());
        assert_eq!(run(&sp, QueuePlan::Save { name: "mix".into(), yes: true }, &never_ask).unwrap()["title"], "mix");
    }

    #[test]
    fn a_wrong_expectation_or_number_is_still_the_error_it_is_in_plain_text() {
        let sp = queue_of(3);
        let plan = QueuePlan::Remove { block: Block { first: 9, last: 9 }, yes: false, expect: None };
        let e = queue_run(&sp, plan, &never_ask).unwrap_err();
        assert_ne!(code_of(&*e), Code::NeedsYes, "a track that is not there is said before anyone is asked: {e}");
        let plan = QueuePlan::Remove { block: Block { first: 1, last: 1 }, yes: true, expect: Some("Nothing like it".into()) };
        let e = queue_run(&sp, plan, &never_ask).unwrap_err().to_string();
        assert!(e.contains("so nothing was changed"), "{e}");
        assert_eq!(sp.queue().len(), 3);
    }

    #[test]
    fn a_plain_queue_run_asks_the_question_and_a_no_changes_nothing() {
        let sp = queue_of(5);
        let asked = RefCell::new(Vec::new());
        let no = |notice: &str, question: &str| -> R<bool> {
            asked.borrow_mut().push((notice.to_string(), question.to_string()));
            Ok(false)
        };
        let p = queue_run(&sp, QueuePlan::Remove { block: Block { first: 1, last: 2 }, yes: false, expect: None }, &no).unwrap();
        assert_eq!(p.message, "Nothing changed.");
        let asked = asked.into_inner();
        assert!(asked[0].1 == format!("{} Go on? [y/N]", asked[0].0) && asked[0].0.ends_with("They can't be put back."), "{asked:?}");
        assert_eq!(sp.queue().len(), 5);
        let p = queue_run(&sp, QueuePlan::Remove { block: Block { first: 1, last: 2 }, yes: false, expect: None }, &|_, _| Ok(true)).unwrap();
        assert!(p.message.starts_with("Removed tracks 1 to 2"), "{}", p.message);
        assert_eq!(sp.queue().len(), 3);
    }

    /// The error `never_ask` makes, and not the one `ask_on_terminal` makes with no terminal (that is `needs_yes` too, but with
    /// another text and not an `Unasked`). Returns the error as the JSON a script reads.
    fn needs_yes_unasked(done: R<String>) -> serde_json::Value {
        let e = done.unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        let v: serde_json::Value = serde_json::from_str(&json::error_of(&*e, &e.to_string())).unwrap();
        assert!(e.downcast::<Unasked>().is_ok(), "the question was refused by never_ask");
        assert_eq!(v["error"]["what_to_do"], "sonostune doesn't ask questions with --json, so nothing was changed. To go on, add --yes (or -y).");
        v
    }

    #[test]
    fn json_queue_never_asks_and_says_whose_queue_it_is() {
        let (k, l, lead) = group();
        l.fill_queue(3);
        let v = needs_yes_unasked(json_queue_on(&l, lead.queue(), QueuePlan::Clear { yes: false }));
        assert_eq!(v["error"]["message"], "Using Living Room's queue, because Kitchen plays together with Living Room. This empties the queue in Living Room (3 tracks). It can't be put back.");
        assert_eq!(l.queue().len(), 3);
        assert!(l.queue_log().is_empty() && l.actions().is_empty() && k.queue_log().is_empty() && k.actions().is_empty(), "nothing was sent");
        // with yes it is done, and the note is in the answer
        let line = json_queue_on(&l, lead.queue(), QueuePlan::Clear { yes: true }).unwrap();
        assert!(line.contains(r#""note":"Using Living Room's queue"#), "{line}");
    }

    #[test]
    fn json_play_of_a_favourite_never_asks_and_says_whose_queue_it_is() {
        let (k, l, lead) = group();
        l.fill_queue(2);
        let v = needs_yes_unasked(json_play_entry_on(&l, &lead, true, "2", false));
        assert_eq!(v["error"]["message"], "Using Living Room's queue, because Kitchen plays together with Living Room. This replaces the queue in Living Room (2 tracks).");
        assert_eq!(l.queue().len(), 2);
        assert!(l.queue_log().is_empty() && l.actions().is_empty() && k.queue_log().is_empty() && k.actions().is_empty(), "nothing was sent");
        assert!(json_play_entry_on(&l, &lead, true, "2", true).unwrap().contains(r#""note":"Using Living Room's queue"#));
    }

    #[test]
    fn json_library_put_never_asks_and_says_whose_queue_it_is() {
        let (k, l, lead) = group();
        l.fill_queue(4);
        let nas = Server { name: "NAS".into(), id: "uuid:nas".into(), ..Default::default() };
        let put_on = |go: &mut dyn FnMut(&dyn QueueSpeaker, &Lead) -> R<Placed>| go(&l, &lead);
        let v = needs_yes_unasked(json_library_put_on(&nas, &album(2), Mode::Replace, false, &put_on));
        assert_eq!(v["error"]["message"], "Using Living Room's queue, because Kitchen plays together with Living Room. This replaces the queue in Living Room (4 tracks).");
        assert_eq!(l.queue().len(), 4);
        assert!(l.queue_log().is_empty() && l.actions().is_empty() && k.queue_log().is_empty() && k.actions().is_empty(), "nothing was sent");
        assert!(json_library_put_on(&nas, &album(2), Mode::Add, false, &put_on).unwrap().contains(r#""note":"Using Living Room's queue"#));
    }

    #[test]
    fn a_web_link_answers_with_its_title_and_says_how_to_stop_it() {
        let (sp, lead) = lone();
        let ready = web::Ready { uri: "http://radio.example/live".into(), title: "Jazz FM".into(), live: true };
        let placed = web_start(&sp, &lead, &ready).unwrap();
        assert_eq!(
            placed.json(&[]),
            r#"{"version":1,"ok":true,"message":"playing Jazz FM on Fake Room","room":"Fake Room","note":"The speaker plays it from the internet, so you can close this window. To stop it: sonostune pause.","title":"Jazz FM","tracks":null,"position":null}"#
        );
        // the plain command prints the message first and the hint after it, and only the hint is dimmed
        assert_eq!(
            placed.shown(&|line| format!("<dim>{line}</dim>")),
            "playing Jazz FM on Fake Room\n<dim>The speaker plays it from the internet, so you can close this window. To stop it: sonostune pause.</dim>\n"
        );
        let (k, l, lead) = group();
        let v = json_of(&web_start(&l, &lead, &ready).unwrap(), &[]);
        assert_eq!((v["room"].clone(), v["message"].clone()), ("Living Room".into(), "Playing Jazz FM in Living Room and Kitchen.".into()));
        assert!(k.actions().is_empty());
    }

    #[test]
    fn a_link_takes_no_options_and_that_is_said_before_the_speaker_is_asked() {
        let e = play_web(None, "http://radio.example/live", &link_flags(true, false, false, false, true)).unwrap_err().to_string();
        assert!(e.contains("--queue") && e.contains("--yes"), "{e}");
        assert_eq!(link_flags(false, false, false, false, false), Vec::<String>::new());
    }

    fn sonos_playlist(n: usize, title: &str) -> Entry {
        Entry { id: format!("SQ:{n}"), title: title.into(), uri: format!("file:///jffs/settings/savedqueues.rsq#{n}"), kind: Kind::Playlist, ..Default::default() }
    }

    fn with_playlists() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::PLAYLISTS, vec![sonos_playlist(3, "Friday"), sonos_playlist(5, "Cooking")]);
        sp
    }

    fn names(sp: &FakeSpeaker) -> Vec<String> {
        favourites::playlists(sp).unwrap().into_iter().map(|e| e.title).collect()
    }

    #[test]
    fn a_playlist_delete_asks_names_the_playlist_and_a_no_changes_nothing() {
        let sp = with_playlists();
        let asked = RefCell::new(Vec::new());
        let no = |notice: &str, question: &str| -> R<bool> {
            asked.borrow_mut().push((notice.to_string(), question.to_string()));
            Ok(false)
        };
        let placed = delete_playlist_run(&sp, "Cooking", false, &no).unwrap();
        assert_eq!(placed.message, "Nothing changed.");
        assert_eq!(asked.into_inner(), [("This deletes the Sonos playlist \"Cooking\". It can't be put back.".to_string(), "This deletes the Sonos playlist \"Cooking\". It can't be put back. Go on? [y/N]".to_string())]);
        assert!(sp.destroyed().is_empty());
        assert_eq!(names(&sp), ["Friday", "Cooking"]);
        // a yes goes ahead
        let placed = delete_playlist_run(&sp, "2", false, &|_, _| Ok(true)).unwrap();
        assert_eq!(placed.message, "Deleted the Sonos playlist \"Cooking\".");
        assert_eq!(sp.destroyed(), ["SQ:5"]);
        assert_eq!(names(&sp), ["Friday"]);
    }

    #[test]
    fn a_playlist_delete_with_yes_never_asks() {
        let sp = with_playlists();
        let never = |_: &str, _: &str| -> R<bool> { panic!("asked although --yes was given") };
        let placed = delete_playlist_run(&sp, "friday", true, &never).unwrap();
        assert_eq!(placed.message, "Deleted the Sonos playlist \"Friday\".");
        assert_eq!(names(&sp), ["Cooking"]);
    }

    #[test]
    fn json_never_asks_for_a_playlist_delete_and_changes_nothing_without_yes() {
        let sp = with_playlists();
        let e = json_delete_playlist_on(&sp, "Cooking", false).unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        assert!(e.downcast_ref::<Unasked>().is_some(), "the question was refused by never_ask");
        let v: serde_json::Value = serde_json::from_str(&json::error_of(&*e, &e.to_string())).unwrap();
        assert_eq!(v["error"]["message"], "This deletes the Sonos playlist \"Cooking\". It can't be put back.");
        assert_eq!(v["error"]["code"], "needs_yes");
        assert!(v["error"]["what_to_do"].as_str().unwrap().contains("--yes"), "{v}");
        assert!(sp.destroyed().is_empty());
        assert_eq!(names(&sp), ["Friday", "Cooking"]);
        // with yes: one line in the usual shape
        let line = json_delete_playlist_on(&sp, "Cooking", true).unwrap();
        assert_eq!(
            line,
            r#"{"version":1,"ok":true,"message":"Deleted the Sonos playlist \"Cooking\".","room":"Fake Room","note":null,"title":"Cooking","tracks":null,"position":null}"#
        );
        assert_eq!(names(&sp), ["Friday"]);
    }

    #[test]
    fn with_no_terminal_a_playlist_delete_is_needs_yes_and_changes_nothing() {
        // what the plain command does when stdin is not a terminal (ask_from with terminal = false)
        let sp = with_playlists();
        let no_terminal = |_: &str, question: &str| -> R<bool> { ask_from(question, false, &mut std::io::empty()) };
        let e = delete_playlist_run(&sp, "Cooking", false, &no_terminal).unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes);
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn a_playlist_that_changed_while_the_question_was_asked_is_not_deleted() {
        let sp = with_playlists();
        // the person says yes, but meanwhile the Sonos app gave number 5 to another playlist
        let slow_yes = |_: &str, _: &str| -> R<bool> {
            sp.put_library(favourites::PLAYLISTS, vec![sonos_playlist(3, "Friday"), sonos_playlist(5, "Wedding")]);
            Ok(true)
        };
        let e = delete_playlist_run(&sp, "Cooking", false, &slow_yes).unwrap_err();
        assert!(crate::app::playlist_edit::is_changed(&*e), "{e}");
        assert!(sp.destroyed().is_empty());
        assert_eq!(names(&sp), ["Friday", "Wedding"]);
    }

    #[test]
    fn a_playlist_delete_is_only_ever_about_a_sonos_playlist_and_a_whole_name() {
        let sp = with_playlists();
        sp.put_library(favourites::FAVOURITES, vec![radio()]);
        for q in ["Jazz FM", "Cook", "7"] {
            assert!(delete_playlist_run(&sp, q, true, &never_ask).is_err(), "{q}");
        }
        assert!(sp.destroyed().is_empty());
        // two with one name: refused with their numbers, nothing deleted
        sp.put_library(favourites::PLAYLISTS, vec![sonos_playlist(3, "Mix"), sonos_playlist(5, "Mix")]);
        let e = delete_playlist_run(&sp, "Mix", true, &never_ask).unwrap_err().to_string();
        assert!(e.contains("1) Mix") && e.contains("2) Mix"), "{e}");
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn json_without_a_note_says_null_and_with_notes_joins_them_in_order() {
        let p = Placed::new("Den", "Done.".into()).then_say("After.".into());
        assert_eq!(json_of(&p, &[])["note"], "After.");
        assert_eq!(json_of(&p, &["First.".into(), "Second.".into()])["note"], "First. Second. After.");
        assert_eq!(json_of(&Placed::new("Den", "Done.".into()), &[])["note"], serde_json::Value::Null);
        assert_eq!(json_of(&Placed::new("Den\u{7}", "Done.".into()), &[])["room"], "Den", "text from a speaker is cleaned");
    }
}
