//! Scenes in the window and on the phone: what the page shows, the question before a run, and the run, the undo, the save and the
//! remove, each as one call that a worker makes. The words never name a command, an option or a file: the window has buttons
//! (`scene::Voice::Window`). Nothing here knows about egui.
//!
//! A run is two steps. `check` plans it with nothing changed and says whether a yes is needed first (rooms that show the TV,
//! a favourite that replaces the queue). `run` then does it, with the answer the person gave. Both decide by type, never by words.

use super::control;
use super::ports::{Speaker, Store};
use super::favourites::Agreed;
use super::scene::{self, Keep, Open, Report, Voice};
use crate::i18n::{list_and, msg};

/// One line of the list on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    /// What the scene holds, in a short line.
    pub holds: String,
}

/// What the page shows of the saved scenes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Scenes(Vec<Row>),
    /// The list can't be read: what to do, in words without a file name. Nothing is shown to run, and nothing is written over it.
    Damaged(String),
}

pub fn page(store: &dyn Store) -> Page {
    match scene::list(store) {
        Ok(all) => Page::Scenes(all.iter().map(|s| Row { name: s.name.clone(), holds: scene::holds(s) }).collect()),
        Err(e) => Page::Damaged(control::window_text(&*e)),
    }
}

/// What has to be said yes to before a scene runs. Built from the plan, never from words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    tv_rooms: Vec<String>,
    tv_lead: Option<(String, String)>,
    /// The room, the favourite and how many songs in its queue would go.
    replaces: Option<(String, String, usize)>,
}

impl Question {
    /// A question with what it is about: the rooms that show the TV, the room and favourite when the favourite replaces the TV, and the
    /// room, favourite and number of songs when the favourite replaces the queue. Only `check` makes the ones a run needs.
    pub fn new(tv_rooms: Vec<String>, tv_lead: Option<(String, String)>, replaces: Option<(String, String, usize)>) -> Question {
        Question { tv_rooms, tv_lead, replaces }
    }

    /// What would happen, in whole sentences.
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        if !self.tv_rooms.is_empty() {
            parts.push(msg!("window-scene-ask-tv", count = (self.tv_rooms.len() as i64), rooms = list_and(&self.tv_rooms)));
        }
        if let Some((room, title)) = &self.tv_lead {
            parts.push(msg!("window-scene-ask-tv-lead", room = room.as_str(), title = title.as_str()));
        }
        if let Some((room, title, count)) = &self.replaces {
            parts.push(msg!("window-scene-ask-queue", title = title.as_str(), room = room.as_str(), count = (*count as i64)));
        }
        parts.join(" ")
    }

    /// The run may take a room that shows the TV.
    fn anyway(&self) -> bool {
        !self.tv_rooms.is_empty() || self.tv_lead.is_some()
    }

    /// The run may replace the queue, and this many songs were named.
    fn agreed(&self) -> bool {
        self.replaces.is_some()
    }

    /// The yes to the queue, with the number of songs it was given for.
    fn songs(&self) -> Agreed {
        self.replaces.as_ref().map_or(Agreed::No, |(_, _, n)| Agreed::Songs(*n))
    }

    /// Is everything `now` asks about in this question? A yes is for the rooms, the music and the queue that were named, and for nothing else.
    fn covers(&self, now: &Question) -> bool {
        now.tv_rooms.len() <= self.tv_rooms.len()
            && now.tv_rooms.iter().all(|r| self.tv_rooms.contains(r))
            && (now.tv_lead.is_none() || now.tv_lead == self.tv_lead)
            && (now.replaces.is_none() || now.replaces == self.replaces)
    }
}

/// What a run or an undo came to, for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub text: String,
    /// Everything that was asked was done.
    pub ok: bool,
    /// The page offers Undo.
    pub undoable: bool,
}

/// What a run says to the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Went {
    /// A yes is needed first. Nothing was changed.
    Ask(Question),
    Done(Done),
    /// Nothing was changed: what to do next.
    Stopped(String),
}

fn question_of(plan: &scene::Plan) -> Option<Question> {
    let replaces = plan.replaces_queue().zip(plan.favourite_title()).map(|(r, title)| (r.room, title, r.tracks));
    let q = Question { tv_rooms: plan.tv_rooms().to_vec(), tv_lead: plan.tv_lead().cloned(), replaces };
    (q.anyway() || q.agreed()).then_some(q)
}

/// Plan the scene with nothing changed: is a yes needed first?
pub fn check(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str) -> Result<Option<Question>, String> {
    let plan = scene::plan_as(sp, open, store, name, true, Voice::Window).map_err(|e| control::window_text(&*e))?;
    Ok(question_of(&plan))
}

fn done_of(r: Report) -> Done {
    Done { text: r.window_text(), ok: r.ok(), undoable: r.undoable() }
}

/// Run the scene. With `answer` (the question the person said yes to) the rooms that show the TV may be taken and the queue may
/// be replaced; without it neither is. The answer is for that question only: when the house changed since, and a yes is needed for
/// something else, nothing is done and the new question comes back. Without `answer` the scene is looked at first: when a yes is needed, nothing is done and the question comes back.
pub fn run(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, answer: Option<&Question>) -> Went {
    // without a yes to go on: look first, so that nothing is done before a question that is needed
    if answer.is_none() {
        match check(sp, open, store, name) {
            Ok(Some(q)) => return Went::Ask(q),
            Ok(None) => {}
            Err(text) => return Went::Stopped(text),
        }
    }
    let (anyway, agreed) = answer.map_or((false, Agreed::No), |q| (q.anyway(), q.songs()));
    let still_yes = |plan: &scene::Plan| match (question_of(plan), answer) {
        (Some(now), Some(said)) => said.covers(&now),
        // without an answer the run itself stops at the TV and leaves the queue alone
        _ => true,
    };
    match scene::run_if(sp, open, store, name, (anyway, agreed), Voice::Window, &still_yes) {
        Ok(Ok(report)) => Went::Done(done_of(report)),
        Ok(Err(plan)) => question_of(&plan).map_or_else(|| Went::Stopped(msg!("window-scene-changed")), Went::Ask),
        Err(e) => match e.downcast_ref::<scene::Stopped>() {
            Some(s) if s.needs_yes() => match check(sp, open, store, name) {
                Ok(Some(q)) => Went::Ask(q),
                Ok(None) => Went::Stopped(s.window_text()),
                Err(text) => Went::Stopped(text),
            },
            _ => Went::Stopped(control::window_text(&*e)),
        },
    }
}

/// Take the last scene back. `Done.undoable` says whether Undo is still worth offering (something stayed that could not go back).
pub fn undo(sp: &dyn Speaker, open: Open, store: &dyn Store) -> Done {
    match scene::undo_as(sp, open, store, Voice::Window) {
        Ok(text) => Done { text, ok: true, undoable: false },
        Err(e) => Done { text: control::window_text(&*e), ok: false, undoable: scene::undo_player(sp, store).is_some() },
    }
}

/// What a save came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// A scene has this name, and nothing was changed: ask before replacing it.
    Exists(String),
    Said(String),
    Stopped(String),
}

/// Save the group of the room `sp` talks to. `replace` is the yes to replacing a scene with the same name.
pub fn save(sp: &dyn Speaker, open: Open, store: &dyn Store, name: &str, keep: &Keep, replace: bool) -> Saved {
    if !replace {
        match store.load_scenes() {
            Ok(all) => {
                if let Some(old) = crate::domain::scene::find(&all, name) {
                    return Saved::Exists(old.name.clone());
                }
            }
            Err(e) => return Saved::Stopped(control::window_text(&*e)),
        }
    }
    match scene::save_in(sp, open, store, name, keep, Voice::Window) {
        Ok(said) => Saved::Said(said),
        Err(e) => Saved::Stopped(control::window_text(&*e)),
    }
}

/// What the form that saves a scene can offer: the profiles there are, and the speaker's favourites by title (their place in the
/// list is the number `Keep.favourite` takes). A list that can't be read is a sentence, and the form offers no favourite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub profiles: Vec<String>,
    pub favourites: Result<Vec<String>, String>,
}

pub fn options(sp: &dyn Speaker, store: &dyn Store) -> Options {
    Options {
        profiles: super::complete::profile_names(store),
        favourites: super::favourites::favourites(sp).map(|all| all.iter().map(|e| crate::domain::now::clean_text(&e.title)).collect()).map_err(|_| msg!("window-scene-favourites-unread")),
    }
}

/// Remove a scene. Nothing on a speaker changes.
pub fn remove(store: &dyn Store, name: &str) -> Result<String, String> {
    scene::remove(store, name).map_err(|e| control::window_text(&*e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::app::ports::QueueSpeaker;
    use crate::domain::library::{Entry, Kind};
    use crate::domain::scene::{Scene, SceneRoom};
    use crate::domain::Player;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    fn player(room: &str, uuid: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: uuid.into(), room: room.into() }
    }

    /// Kitchen (the room the page talks to), Living Room and Office, each alone, at 10, 15 and 30.
    struct House {
        sp: Arc<FakeSpeaker>,
        k: Player,
        l: Player,
        o: Player,
        living: Arc<FakeSpeaker>,
        office: Arc<FakeSpeaker>,
        store: MemStore,
    }

    impl House {
        fn new() -> House {
            let (k, l, o) = (player("Kitchen", "RINCON_K", 1), player("Living Room", "RINCON_L", 2), player("Office", "RINCON_O", 3));
            let sp = Arc::new(FakeSpeaker::with_player(k.clone()));
            let (living, office) = (Arc::new(FakeSpeaker::with_player(l.clone())), Arc::new(FakeSpeaker::with_player(o.clone())));
            sp.plays_session("x-rincon-queue:RINCON_K#0");
            living.plays_session("x-rincon-queue:RINCON_L#0");
            office.plays_session("x-rincon-queue:RINCON_O#0");
            sp.set_layout_rooms(vec![k.clone(), l.clone(), o.clone()]);
            for (p, v) in [(&k, 10), (&l, 15), (&o, 30)] {
                sp.set_room_volume(p, v).unwrap();
            }
            House { sp, k, l, o, living, office, store: MemStore::default() }
        }
        fn open(&self) -> impl Fn(Player) -> Box<dyn QueueSpeaker> + '_ {
            |p| match p.uuid.as_str() {
                "RINCON_L" => Box::new(self.living.clone()),
                "RINCON_O" => Box::new(self.office.clone()),
                _ => Box::new(self.sp.clone()),
            }
        }
        /// Kitchen and Living Room together at 20 and 25, Kitchen leading.
        fn dinner(&self, favourite: Option<&str>) {
            let rooms = vec![
                SceneRoom { uuid: self.k.uuid.clone(), room: "Kitchen".into(), volume: Some(20) },
                SceneRoom { uuid: self.l.uuid.clone(), room: "Living Room".into(), volume: Some(25) },
            ];
            self.store.save_scenes(&[Scene { name: "Dinner".into(), rooms, profile: None, favourite: favourite.map(str::to_string) }]).unwrap();
        }
        fn run(&self, answer: Option<&Question>) -> Went {
            run(&self.sp, &self.open(), &self.store, "Dinner", answer)
        }
        fn check(&self) -> Result<Option<Question>, String> {
            check(&self.sp, &self.open(), &self.store, "Dinner")
        }
        fn save(&self, name: &str, replace: bool) -> Saved {
            save(&self.sp, &self.open(), &self.store, name, &Keep::default(), replace)
        }
        fn undo(&self) -> Done {
            undo(&self.sp, &self.open(), &self.store)
        }
        fn volumes(&self) -> (i64, i64) {
            (self.sp.volume_of("RINCON_K"), self.sp.volume_of("RINCON_L"))
        }
    }

    fn playlist() -> Entry {
        Entry { id: "SQ:1".into(), title: "Playlist".into(), uri: "file:///jukebox/1.m3u".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Playlist, ..Default::default() }
    }

    fn jazz() -> Entry {
        Entry { id: "FV:2/1".into(), title: "Jazz".into(), uri: "x-sonosapi-stream:s1?sid=254&flags=8224&sn=0".into(), meta: "<DIDL-Lite/>".into(), kind: Kind::Radio, ..Default::default() }
    }

    fn done(w: Went) -> Done {
        match w {
            Went::Done(d) => d,
            other => panic!("expected a run, got {other:?}"),
        }
    }

    // the page

    #[test]
    fn the_page_lists_each_scene_with_what_it_holds() {
        let h = House::new();
        h.dinner(None);
        let Page::Scenes(rows) = page(&h.store) else { panic!("scenes expected") };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Dinner");
        assert!(rows[0].holds.contains("Kitchen") && rows[0].holds.contains("Living Room"), "{}", rows[0].holds);
        assert!(!rows[0].holds.contains("sonostune"));
    }

    #[test]
    fn no_scenes_is_an_empty_list_and_not_an_error() {
        assert_eq!(page(&MemStore::default()), Page::Scenes(vec![]));
    }

    #[test]
    fn a_damaged_list_says_what_to_do_without_a_file_name() {
        let store = MemStore::default();
        store.fail_scene_loads.store(true, Ordering::SeqCst);
        let Page::Damaged(text) = page(&store) else { panic!("damaged expected") };
        assert!(!text.contains(".txt") && !text.contains("sonostune "), "{text}");
        assert!(!text.is_empty());
    }

    // running

    #[test]
    fn a_plain_scene_runs_with_no_question() {
        let h = House::new();
        h.dinner(None);
        assert_eq!(h.check(), Ok(None));
        let d = done(h.run(None));
        assert!(d.ok, "{}", d.text);
        assert_eq!(h.volumes(), (20, 25));
        assert_eq!(h.sp.coordinator_of("RINCON_L").unwrap(), "RINCON_K");
        assert!(d.undoable, "something changed, so Undo is offered");
        assert!(!d.text.contains("sonostune "), "{}", d.text);
    }

    #[test]
    fn a_scene_that_changes_nothing_offers_no_undo() {
        let h = House::new();
        h.dinner(None);
        assert!(done(h.run(None)).undoable);
        // the same again: the house already is the scene
        let d = done(h.run(None));
        assert!(!d.undoable, "{}", d.text);
    }

    #[test]
    fn a_room_that_shows_the_tv_asks_first_and_changes_nothing() {
        let h = House::new();
        h.dinner(None);
        h.living.plays_session(&h.l.tv_uri());
        let q = h.check().unwrap().expect("a question");
        assert!(q.text().contains("Living Room") && q.text().to_lowercase().contains("tv"), "{}", q.text());
        assert!(!q.text().contains("sonostune "));
        // a run without the answer asks again and changes nothing
        let went = h.run(None);
        assert!(matches!(went, Went::Ask(_)), "{went:?}");
        assert_eq!(h.volumes(), (10, 15));
        assert!(h.sp.changes().is_empty());
        // with the answer it goes ahead
        let d = done(h.run(Some(&q)));
        assert!(d.ok, "{}", d.text);
        assert_eq!(h.volumes(), (20, 25));
    }

    #[test]
    fn a_lead_that_shows_the_tv_and_a_favourite_that_replaces_it_asks_first() {
        let h = House::new();
        h.dinner(Some("Jazz"));
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![jazz()]);
        h.sp.plays_session(&h.k.tv_uri());
        let q = h.check().unwrap().expect("a question");
        assert!(q.text().contains("Kitchen") && q.text().contains("Jazz"), "{}", q.text());
        assert!(matches!(h.run(None), Went::Ask(_)));
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn a_favourite_that_replaces_the_queue_says_how_many_songs_and_waits() {
        let h = House::new();
        h.dinner(Some("Playlist"));
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        for _ in 0..3 {
            h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        }
        let q = h.check().unwrap().expect("a question");
        assert!(q.text().contains('3') && q.text().contains("Playlist") && q.text().contains("Kitchen"), "{}", q.text());
        assert_eq!(h.volumes(), (10, 15), "asking changes nothing");
        assert_eq!(h.sp.queue_size().unwrap(), 3);
        let d = done(h.run(Some(&q)));
        assert!(d.ok, "{}", d.text);
        assert_ne!(h.sp.queue_size().unwrap(), 3, "the queue was replaced after the yes");
    }

    /// Songs come into the queue after the yes, while the rooms are set: the queue is counted again before it is emptied, and left alone. The
    /// rooms stay as the scene made them, the answer says what was and was not done, and Undo takes the rooms back.
    #[test]
    fn songs_added_after_the_yes_leave_the_queue_alone_and_say_what_was_done() {
        let h = House::new();
        h.dinner(Some("Playlist"));
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        let q = h.check().unwrap().expect("a question");
        let (sp, added) = (Arc::downgrade(&h.sp), std::sync::atomic::AtomicBool::new(false));
        h.sp.after_step(move |step| {
            if step == "volume" && !added.swap(true, Ordering::SeqCst) {
                for _ in 0..2 {
                    sp.upgrade().unwrap().add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://b".into(), meta: String::new() }).unwrap();
                }
            }
        });
        let d = done(h.run(Some(&q)));
        assert!(!d.ok, "{}", d.text);
        assert_eq!(h.sp.queue_size().unwrap(), 3, "the queue was not emptied");
        assert_eq!(h.volumes(), (20, 25), "the rest of the scene was done");
        assert!(d.text.contains("Playlist") && d.text.contains("3 songs") && d.text.contains("Kitchen"), "{}", d.text);
        assert!(!d.text.contains("sonostune "), "no command to type: {}", d.text);
        assert!(d.undoable, "Undo still works");
        assert!(h.undo().ok);
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn a_run_without_the_yes_asks_about_the_queue_and_does_nothing_else_first() {
        let h = House::new();
        h.dinner(Some("Playlist"));
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        assert!(matches!(h.run(None), Went::Ask(_)));
        assert_eq!(h.volumes(), (10, 15), "the rooms are not set before the person said yes");
        assert!(h.sp.changes().is_empty());
        assert_eq!(h.sp.queue_size().unwrap(), 1);
    }

    /// A yes is for what the question named: anything else that shows the TV or would lose its queue by now is asked about again.
    #[test]
    fn a_yes_covers_only_what_was_asked() {
        let h = House::new();
        let room = |p: &Player| SceneRoom { uuid: p.uuid.clone(), room: p.room.clone(), volume: Some(20) };
        h.store.save_scenes(&[Scene { name: "Dinner".into(), rooms: vec![room(&h.k), room(&h.l), room(&h.o)], profile: None, favourite: Some("Playlist".into()) }]).unwrap();
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        h.living.plays_session(&h.l.tv_uri());
        let first = h.check().unwrap().expect("the Living Room shows the TV");
        let again = |answer: &Question| {
            let Went::Ask(q) = h.run(Some(answer)) else { panic!("a new question expected") };
            assert!(h.sp.changes().is_empty() && h.volumes() == (10, 15), "nothing was changed before the new yes");
            q
        };
        // the Office is put on the TV after the question
        h.office.plays_session(&h.o.tv_uri());
        let second = again(&first);
        assert!(second.text().contains("Office") && second.text().contains("Living Room"), "{}", second.text());
        // songs come into the queue
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://a".into(), meta: String::new() }).unwrap();
        let third = again(&second);
        assert!(third.agreed() && !second.agreed());
        // and more of them
        h.sp.add_item_to_queue(&crate::domain::Media { uri: "x-file-cifs://b".into(), meta: String::new() }).unwrap();
        let fourth = again(&third);
        // the first room shows the TV, which the favourite would replace
        h.sp.plays_session(&h.k.tv_uri());
        let fifth = again(&fourth);
        assert!(fifth.tv_lead.is_some() && fourth.tv_lead.is_none());
        // less than was asked is covered: the Office is off the TV again
        h.office.plays_session("x-rincon-queue:RINCON_O#0");
        let d = done(h.run(Some(&fifth)));
        assert!(d.ok, "{}", d.text);
        assert_eq!(h.volumes(), (20, 20));
    }

    #[test]
    fn an_empty_queue_is_not_asked_about() {
        let h = House::new();
        h.dinner(Some("Playlist"));
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![playlist()]);
        assert_eq!(h.check(), Ok(None));
    }

    #[test]
    fn a_scene_that_is_gone_says_so_in_window_words() {
        let h = House::new();
        let Went::Stopped(text) = run(&h.sp, &h.open(), &h.store, "Nope", None) else { panic!("stopped expected") };
        assert!(text.contains("Nope") && !text.contains("sonostune "), "{text}");
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn a_room_that_leads_other_rooms_stops_the_run_and_says_how_to_go_on() {
        let h = House::new();
        h.dinner(None);
        h.sp.group_at(&h.l, &[(&h.l, 15), (&h.o, 30)]);
        h.sp.set_layout_rooms(vec![h.k.clone(), h.l.clone(), h.o.clone()]);
        let Went::Stopped(text) = h.run(None) else { panic!("stopped expected") };
        assert!(text.contains("Office") && !text.contains("sonostune ") && !text.contains("--"), "{text}");
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn a_run_that_partly_works_says_room_by_room_and_offers_undo() {
        let h = House::new();
        h.dinner(None);
        h.sp.fail_join(true);
        let d = done(h.run(None));
        assert!(!d.ok);
        assert!(d.text.contains("Living Room"), "{}", d.text);
        assert!(!d.text.contains("sonostune "), "{}", d.text);
        assert!(d.undoable, "the kitchen's volume changed");
    }

    // undo

    #[test]
    fn undo_puts_back_what_the_run_changed_and_is_not_offered_again() {
        let h = House::new();
        h.dinner(None);
        assert!(done(h.run(None)).undoable);
        let d = h.undo();
        assert!(d.ok, "{}", d.text);
        assert!(!d.undoable);
        assert_eq!(h.volumes(), (10, 15));
        assert!(!d.text.contains("sonostune "), "{}", d.text);
        // nothing more to undo
        let d = h.undo();
        assert!(!d.ok && !d.undoable);
        assert!(!d.text.contains("sonostune "), "{}", d.text);
    }

    #[test]
    fn an_undo_that_cant_finish_keeps_offering_undo() {
        let h = House::new();
        h.dinner(None);
        assert!(done(h.run(None)).undoable);
        h.sp.fail_volume_of("RINCON_K");
        let d = h.undo();
        assert!(!d.ok && d.undoable, "{}", d.text);
        assert!(!d.text.contains("sonostune "), "{}", d.text);
        h.sp.heal_volume_of("RINCON_K");
        assert!(h.undo().ok);
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn a_list_from_a_newer_version_says_so_and_names_no_file() {
        let e = crate::app::ports::ScenesDamaged { trouble: crate::app::ports::ScenesTrouble::Newer, text: "scenes.txt is from a newer sonostune".into() };
        let text = control::window_text(&e);
        assert!(text.contains("newer") && !text.contains(".txt") && !text.contains("sonostune "), "{text}");
    }

    // saving and removing

    #[test]
    fn save_keeps_the_group_and_says_it_without_a_command() {
        let h = House::new();
        let Saved::Said(text) = h.save("Dinner", false) else { panic!("saved expected") };
        assert!(text.contains("Dinner") && !text.contains("sonostune "), "{text}");
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
    }

    #[test]
    fn a_name_that_is_taken_asks_before_replacing_and_changes_nothing() {
        let h = House::new();
        h.dinner(None);
        let before = h.store.load_scenes().unwrap();
        assert_eq!(h.save("dinner", false), Saved::Exists("Dinner".into()));
        assert_eq!(h.store.load_scenes().unwrap(), before);
        assert!(matches!(h.save("dinner", true), Saved::Said(_)));
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
        assert_ne!(h.store.load_scenes().unwrap(), before, "replaced after the yes");
    }

    #[test]
    fn a_bad_name_is_refused_with_a_sentence() {
        let h = House::new();
        let Saved::Stopped(text) = h.save("   ", false) else { panic!("stopped expected") };
        assert!(!text.is_empty() && !text.contains("sonostune "), "{text}");
        assert!(h.store.load_scenes().unwrap().is_empty());
    }

    #[test]
    fn a_sound_that_cant_be_saved_under_the_name_says_it_in_window_words() {
        let h = House::new();
        let keep = Keep { sound: true, ..Keep::default() };
        // a built-in profile name can't be a new profile
        let Saved::Stopped(text) = save(&h.sp, &h.open(), &h.store, "Music", &keep, false) else { panic!("stopped expected") };
        assert!(!text.contains("--") && !text.contains("sonostune "), "{text}");
    }

    #[test]
    fn a_damaged_list_stops_a_save_and_is_never_written_over() {
        let h = House::new();
        h.store.fail_scene_loads.store(true, Ordering::SeqCst);
        for replace in [false, true] {
            let Saved::Stopped(text) = h.save("Dinner", replace) else { panic!("stopped expected") };
            assert!(!text.contains(".txt") && !text.contains("sonostune "), "{text}");
        }
        h.store.fail_scene_loads.store(false, Ordering::SeqCst);
        assert!(h.store.load_scenes().unwrap().is_empty(), "nothing was written");
    }

    #[test]
    fn a_damaged_list_stops_a_run_and_a_remove() {
        let h = House::new();
        h.dinner(None);
        h.store.fail_scene_loads.store(true, Ordering::SeqCst);
        assert!(matches!(h.run(None), Went::Stopped(_)));
        assert!(remove(&h.store, "Dinner").is_err());
        h.store.fail_scene_loads.store(false, Ordering::SeqCst);
        assert_eq!(h.store.load_scenes().unwrap().len(), 1);
        assert_eq!(h.volumes(), (10, 15));
    }

    #[test]
    fn remove_takes_the_scene_away_and_touches_no_speaker() {
        let h = House::new();
        h.dinner(None);
        let said = remove(&h.store, "Dinner").unwrap();
        assert!(said.contains("Dinner"));
        assert!(h.store.load_scenes().unwrap().is_empty());
        assert!(h.sp.changes().is_empty());
        let text = remove(&h.store, "Dinner").unwrap_err();
        assert!(text.contains("Dinner") && !text.contains("sonostune "), "{text}");
    }

    #[test]
    fn the_form_offers_the_profiles_and_the_favourites_by_title() {
        let h = House::new();
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![jazz(), playlist()]);
        let o = options(&h.sp, &h.store);
        assert!(o.profiles.iter().any(|p| p == "music"), "{:?}", o.profiles);
        assert_eq!(o.favourites, Ok(vec!["Jazz".to_string(), "Playlist".to_string()]));
    }

    #[test]
    fn favourites_that_cant_be_read_are_a_sentence_and_no_choice() {
        let h = House::new();
        h.sp.refuse_library(true);
        let o = options(&h.sp, &h.store);
        let Err(text) = o.favourites else { panic!("a sentence expected") };
        assert!(!text.is_empty() && !text.contains("sonostune "), "{text}");
    }

    #[test]
    fn a_favourite_chosen_by_its_number_is_saved_by_its_title() {
        let h = House::new();
        h.sp.put_library(crate::app::favourites::FAVOURITES, vec![jazz(), playlist()]);
        let keep = Keep { favourite: Some("2".into()), ..Keep::default() };
        assert!(matches!(save(&h.sp, &h.open(), &h.store, "Evening", &keep, false), Saved::Said(_)));
        assert_eq!(h.store.load_scenes().unwrap()[0].favourite.as_deref(), Some("Playlist"));
    }

    // the words

    /// The text of one message in a Fluent file: its first line and the indented lines under it.
    fn message_text(ftl: &str, id: &str) -> Option<String> {
        let mut lines = ftl.lines().skip_while(|l| !l.starts_with(&format!("{id} =")));
        let mut out = lines.next()?.to_string();
        for l in lines.take_while(|l| l.starts_with(' ')) {
            out += "\n";
            out += l;
        }
        Some(out)
    }

    /// Every message in scene.rs a window user can meet is free of commands, options and files, or has a window version.
    #[test]
    fn every_message_of_scene_rs_is_safe_for_the_window_or_has_a_window_version() {
        let production = include_str!("scene.rs").split("#[cfg(test)]").next().unwrap();
        let en = include_str!("../../i18n/en/sonostune.ftl");
        let mut ids: Vec<&str> = Vec::new();
        for part in production.split("msg!(\"").skip(1) {
            let id = part.split('"').next().unwrap();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        assert!(ids.len() > 40, "{}", ids.len());
        // the command line's messages that name a command, and the window message that says the same without
        let with_window_version = [
            ("scene-too-many", "window-scene-too-many"),
            ("scene-none-saved", "window-scene-gone"),
            ("scene-sound-name", "window-scene-sound-name"),
            ("scene-sound-exists", "window-scene-sound-exists"),
            ("scene-saved", "window-scene-saved"),
            ("scene-room-leads", "window-scene-stop-room-leads"),
            ("scene-tv", "window-scene-stop-tv"),
            ("scene-tv-lead", "window-scene-stop-tv-lead"),
            ("scene-lead-has-others", "window-scene-stop-lead-has-others"),
            ("scene-undo-hint", "window-scene-undo-hint"),
            ("scene-undo-elsewhere", "window-scene-undo-hint"),
            ("scene-why-undo", "window-scene-why-undo"),
            ("scene-queue-asks", "window-scene-queue-asks"),
            ("scene-undo-failed-volume", "window-scene-undo-failed-volume"),
            ("scene-undo-failed-sound", "window-scene-undo-failed-sound"),
            ("scene-undo-failed-group", "window-scene-undo-failed-group"),
            ("scene-changed", "window-scene-changed"),
            ("scene-no-undo-busy", "window-scene-no-undo-busy"),
        ];
        let names_a_command = |text: &str| ["sonostune", "$command", "$flag", "$sound"].iter().any(|bad| text.contains(bad));
        for id in ids {
            let text = &message_text(en, id).unwrap_or_else(|| panic!("{id} is not in the English messages"));
            if id.starts_with("window-") {
                assert!(!names_a_command(text), "{id} is for the window and names a command: {text}");
            } else if names_a_command(text) {
                let (_, window) = with_window_version.iter().find(|(from, _)| *from == id).unwrap_or_else(|| panic!("{id} names a command and has no window version: {text}"));
                let window_text = &message_text(en, window).unwrap_or_else(|| panic!("{window} is missing"));
                assert!(!names_a_command(window_text), "{window}: {window_text}");
            }
        }
    }
}
