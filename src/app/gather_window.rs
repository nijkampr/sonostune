//! Bringing several rooms to the room you control, and taking the group apart, for the window and the phone. It calls `gather` and
//! `dissolve` and adds three things: the answer in words that name no command or option (the window has buttons), the question before
//! "anyway" (which rooms would come along and what each loses, so nobody is joined over what it plays without being asked), and
//! the rooms named by their unit id (two rooms can have one name). Nothing here knows about egui.
//!
//! The first run never passes "anyway". When it leaves out rooms that "anyway" would bring, the answer carries an [Offer]; only a yes to
//! that offer runs again, for exactly those rooms and what each was said to lose. A room that would lose something else by now (the
//! question can stay open for a while) is left out again, with a new question. A room that is busy, was left changed by something cut short or leads
//! rooms that stay behind is never in an offer: nothing the person says brings it.

use super::control;
use super::gather::{self, Asked, Why, Yes};
use super::playback::Open;
use super::ports::{Speaker, Store};
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::i18n::msg;
use std::sync::atomic::AtomicBool;

use super::grouping::names;

/// Rooms that were left out and that "anyway" would bring, with what each loses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The unit id, the name and the reason of each room.
    rooms: Vec<(String, String, Why)>,
}

impl Offer {
    /// An offer for these rooms: the unit id, the name and why each was left out. Only a run of `gather` makes the ones a person answers;
    /// this is for a picture of the question.
    pub fn new(rooms: Vec<(String, String, Why)>) -> Offer {
        Offer { rooms }
    }

    /// The rooms to bring, by unit id.
    pub fn ids(&self) -> Vec<String> {
        self.rooms.iter().map(|(id, _, _)| id.clone()).collect()
    }

    pub fn count(&self) -> usize {
        self.rooms.len()
    }

    /// What each room loses by joining, one sentence for the rooms that lose the same.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        for why in Why::ORDER {
            let rooms: Vec<String> = self.rooms.iter().filter(|(_, _, w)| *w == why).map(|(_, name, _)| name.clone()).collect();
            if rooms.is_empty() {
                continue;
            }
            let (count, list) = (rooms.len() as i64, names(&rooms));
            lines.push(match why {
                Why::Playing => msg!("window-gather-offer-playing", count = count, rooms = list),
                Why::Tv => msg!("window-gather-offer-tv", count = count, rooms = list),
                Why::LineIn => msg!("window-gather-offer-line-in", count = count, rooms = list),
                Why::Session => msg!("window-gather-offer-session", count = count, rooms = list),
                Why::Unreadable => msg!("window-gather-offer-unreadable", count = count, rooms = list),
                Why::InGroup => msg!("window-gather-offer-in-group", count = count, rooms = list),
                // never offered: `anyway` does not bring them
                Why::Busy | Why::CutShort | Why::LeadsOthers => continue,
            });
        }
        lines.join("\n")
    }
}

/// What a run came to, for the status line.
#[derive(Debug)]
pub struct Went {
    pub text: String,
    /// It came to what was asked: every room joined (or left), nothing left out or failed.
    pub ok: bool,
    /// Rooms that were left out and that "anyway" would bring: the person is asked before they come.
    pub offer: Option<Offer>,
}

fn said(text: String) -> Went {
    Went { text, ok: false, offer: None }
}

/// Bring the rooms `picked` (unit ids) to the room `sp` controls. A room that is no longer on the network is refused before anything is
/// sent.
pub fn gather(sp: &dyn Speaker, rooms: &[Player], open: Open, store: &dyn Store, picked: &[String], stop: &AtomicBool) -> Went {
    run(sp, rooms, open, store, picked, &Yes::No, stop)
}

/// The person said yes to `offer`: bring its rooms, each only if it still loses what the question said.
pub fn gather_agreed(sp: &dyn Speaker, rooms: &[Player], open: Open, store: &dyn Store, offer: &Offer, stop: &AtomicBool) -> Went {
    let yes = Yes::To(offer.rooms.iter().map(|(id, _, why)| (id.clone(), *why)).collect());
    run(sp, rooms, open, store, &offer.ids(), &yes, stop)
}

fn run(sp: &dyn Speaker, rooms: &[Player], open: Open, store: &dyn Store, picked: &[String], yes: &Yes, stop: &AtomicBool) -> Went {
    let mut asked: Vec<&Player> = Vec::new();
    for id in picked {
        match rooms.iter().find(|p| p.uuid == *id) {
            Some(p) => asked.push(p),
            None => return said(msg!("window-gather-room-gone")),
        }
    }
    let report = match gather::gather_as(sp, rooms, open, store, Asked::Named(picked), yes, stop) {
        Ok(r) => r,
        Err(e) => return said(control::window_text(&*e)),
    };
    // a name that two of the picked rooms share does not say which room it was: such a room is not offered, and stays out
    let offer: Vec<(String, String, Why)> = report
        .left_out
        .iter()
        .filter(|(_, why)| why.anyway_joins())
        .filter_map(|(name, why)| {
            let mut same = asked.iter().filter(|p| clean_text(&p.room) == *name);
            match (same.next(), same.next()) {
                (Some(p), None) => Some((p.uuid.clone(), name.clone(), *why)),
                _ => None,
            }
        })
        .collect();
    Went { text: report.window_text(), ok: report.ok(), offer: (!offer.is_empty()).then_some(Offer { rooms: offer }) }
}

/// Every room of the group of the room `sp` controls plays on its own again, except the room that leads.
pub fn dissolve(sp: &dyn Speaker, rooms: &[Player], store: &dyn Store, stop: &AtomicBool) -> Went {
    match gather::dissolve(sp, rooms, store, stop) {
        Ok(r) => Went { text: r.window_text(), ok: r.ok(), offer: None },
        Err(e) => said(control::window_text(&*e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::{FakeSpeaker, MemStore};
    use crate::domain::{NowPlaying, Play, Source};
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    static NEVER: AtomicBool = AtomicBool::new(false);

    fn p(room: &str, uuid: &str, n: u8) -> Player {
        Player { address: format!("192.0.2.{n}"), uuid: uuid.into(), room: room.into() }
    }

    fn quiet() -> NowPlaying {
        NowPlaying { state: Play::Stopped, source: Source::Nothing, ..NowPlaying::default() }
    }

    /// Living Room is the room we control. Kitchen, Bath and Den are quiet rooms on their own.
    struct House {
        sp: Arc<FakeSpeaker>,
        rooms: Vec<Player>,
        others: HashMap<String, Arc<FakeSpeaker>>,
        store: Arc<MemStore>,
    }

    impl House {
        fn new() -> House {
            let rooms = vec![p("Living Room", "RINCON_L", 1), p("Kitchen", "RINCON_K", 2), p("Bath", "RINCON_B", 3), p("Den", "RINCON_D", 4)];
            let sp = Arc::new(FakeSpeaker::with_player(rooms[0].clone()));
            sp.set_now(quiet());
            let mut others = HashMap::new();
            for r in &rooms[1..] {
                let o = Arc::new(FakeSpeaker::with_player(r.clone()));
                o.set_now(quiet());
                others.insert(r.uuid.clone(), o);
            }
            House { sp, rooms, others, store: Arc::new(MemStore::default()) }
        }
        fn at(&self, uuid: &str) -> &FakeSpeaker {
            &self.others[uuid]
        }
        fn open(&self) -> impl Fn(Player) -> Box<dyn Speaker> + '_ {
            |p| match self.others.get(&p.uuid) {
                Some(o) => Box::new(o.clone()),
                None => Box::new(self.sp.clone()),
            }
        }
        fn go(&self, picked: &[&str]) -> Went {
            let picked: Vec<String> = picked.iter().map(|s| s.to_string()).collect();
            gather(&*self.sp, &self.rooms, &self.open(), &*self.store, &picked, &NEVER)
        }
        fn yes(&self, offer: &Offer) -> Went {
            gather_agreed(&*self.sp, &self.rooms, &self.open(), &*self.store, offer, &NEVER)
        }
        fn plays(&self, uuid: &str) {
            self.at(uuid).set_now(NowPlaying { state: Play::Playing, source: Source::Queue, ..NowPlaying::default() });
        }
    }

    /// Words that tell a person to type something: a window has buttons.
    fn names_a_command(text: &str) -> bool {
        text.contains("--") || text.contains('$') || ["recover", "ungroup", "group", "tv", "use", "scene"].iter().any(|c| text.contains(&format!("sonostune {c}")))
    }

    #[test]
    fn rooms_that_are_picked_join_and_the_answer_names_no_command() {
        let h = House::new();
        let w = h.go(&["RINCON_K", "RINCON_B"]);
        assert!(w.ok && w.offer.is_none(), "{w:?}");
        assert_eq!(w.text, "Kitchen and Bath joined Living Room.\nLiving Room now plays together with Kitchen and Bath.");
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L", "RINCON_B joins RINCON_L"]);
    }

    #[test]
    fn a_room_that_plays_is_left_out_and_offered_and_only_a_yes_brings_it() {
        let h = House::new();
        h.plays("RINCON_K");
        let w = h.go(&["RINCON_K", "RINCON_B"]);
        assert!(!w.ok);
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L"], "the first run never brings a room that plays");
        let offer = w.offer.expect("an offer");
        assert_eq!(offer.ids(), ["RINCON_K"]);
        assert_eq!(offer.text(), "Kitchen plays something of its own. If it joins, that stops.");
        assert!(w.text.contains("Kitchen is playing something, and joining would stop it, so it was left out."), "{}", w.text);
        assert!(!names_a_command(&w.text) && !w.text.contains("anyway"), "{}", w.text);
        // the yes: exactly the rooms of the offer, and nothing more to ask
        let again = h.yes(&offer);
        assert!(again.ok && again.offer.is_none(), "{again:?}");
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L", "RINCON_K joins RINCON_L"]);
    }

    #[test]
    fn the_offer_says_what_each_kind_of_room_loses() {
        let h = House::new();
        h.plays("RINCON_K");
        h.at("RINCON_B").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        h.at("RINCON_D").set_now(NowPlaying { state: Play::Stopped, source: Source::LineIn, ..NowPlaying::default() });
        let offer = h.go(&["RINCON_K", "RINCON_B", "RINCON_D"]).offer.unwrap();
        assert_eq!(offer.count(), 3);
        assert_eq!(offer.text(), "Kitchen plays something of its own. If it joins, that stops.\nBath is set to the TV. If it joins, the TV sound goes off there.\nDen plays from its line-in. If it joins, that sound stops.");
        // a room in another group, a session and a room that can't be read each have their own sentence
        let h = House::new();
        h.sp.set_coordinator("RINCON_K", "RINCON_D");
        h.at("RINCON_B").plays_session("x-sonos-vli:RINCON_B:2,spotify:abc");
        h.at("RINCON_B").set_now(NowPlaying { state: Play::Paused, source: Source::Spotify, ..NowPlaying::default() });
        let offer = h.go(&["RINCON_K", "RINCON_B"]).offer.unwrap();
        assert_eq!(offer.text(), "Bath holds a session from another app (the Spotify app or AirPlay). If it joins, the session ends, any music from it stops, and sonostune can't put it back.\nKitchen plays together with other rooms already. If it joins, it leaves that group.");
        let h = House::new();
        h.at("RINCON_K").fail_read_answer(true);
        assert_eq!(h.go(&["RINCON_K"]).offer.unwrap().text(), "Couldn't see what Kitchen is playing. If it joins, whatever it plays stops. If it holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.");
        // rooms with the same loss share one sentence, in the plural
        let h = House::new();
        h.plays("RINCON_K");
        h.plays("RINCON_B");
        assert_eq!(h.go(&["RINCON_K", "RINCON_B"]).offer.unwrap().text(), "Kitchen and Bath play something of their own. If they join, that stops.");
    }

    #[test]
    fn a_room_whose_loaded_music_cannot_be_read_is_asked_about_as_unreadable_with_the_session_named_and_the_yes_brings_it() {
        let h = House::new();
        h.plays("RINCON_K");
        h.at("RINCON_K").fail_media(true);
        let w = h.go(&["RINCON_K"]);
        assert!(h.sp.changes().is_empty());
        let offer = w.offer.expect("an offer");
        assert_eq!(offer.text(), "Couldn't see what Kitchen is playing. If it joins, whatever it plays stops. If it holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.");
        assert!(!names_a_command(&w.text), "{}", w.text);
        assert!(h.yes(&offer).ok);
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"]);
        // a yes to a playing room does not cover a room that can't be read: it is asked about again
        let h = House::new();
        h.plays("RINCON_K");
        let offer = h.go(&["RINCON_K"]).offer.unwrap();
        h.at("RINCON_K").fail_media(true);
        let again = h.yes(&offer);
        assert!(h.sp.changes().is_empty());
        assert_eq!(again.offer.unwrap().text(), "Couldn't see what Kitchen is playing. If it joins, whatever it plays stops. If it holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.");
    }

    #[test]
    fn a_room_that_plays_a_session_from_another_app_is_asked_about_with_the_loss_of_the_session_named() {
        let h = House::new();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Playing, source: Source::Spotify, ..NowPlaying::default() });
        let w = h.go(&["RINCON_K"]);
        assert!(h.sp.changes().is_empty());
        let offer = w.offer.expect("an offer");
        assert_eq!(offer.text(), "Kitchen holds a session from another app (the Spotify app or AirPlay). If it joins, the session ends, any music from it stops, and sonostune can't put it back.");
        assert!(w.text.contains("can't put it back"), "{}", w.text);
        assert!(h.yes(&offer).ok);
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"]);
        // the TV and the line-in keep their own reason, and a room whose address can't be read is asked about as one that can't be read
        let h = House::new();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Playing, source: Source::Tv, ..NowPlaying::default() });
        assert!(h.go(&["RINCON_K"]).offer.unwrap().text().contains("set to the TV"));
        let h = House::new();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Playing, source: Source::LineIn, ..NowPlaying::default() });
        assert!(h.go(&["RINCON_K"]).offer.unwrap().text().contains("line-in"));
        let h = House::new();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Playing, source: Source::Spotify, ..NowPlaying::default() });
        h.at("RINCON_K").fail_media(true);
        assert_eq!(h.go(&["RINCON_K"]).offer.unwrap().text(), "Couldn't see what Kitchen is playing. If it joins, whatever it plays stops. If it holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.");
    }

    #[test]
    fn a_room_that_played_from_its_queue_and_plays_a_session_at_the_yes_is_not_joined_and_is_asked_about_again() {
        let h = House::new();
        h.plays("RINCON_K");
        let offer = h.go(&["RINCON_K"]).offer.unwrap();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Playing, source: Source::Spotify, ..NowPlaying::default() });
        let w = h.yes(&offer);
        assert!(h.sp.changes().is_empty(), "the yes was for the queue, not for a session");
        let next = w.offer.expect("a new question");
        assert_eq!(next.ids(), ["RINCON_K"]);
        assert!(next.text().contains("the session ends, any music from it stops"), "{}", next.text());
        assert!(h.yes(&next).ok);
        assert_eq!(h.sp.changes(), ["RINCON_K joins RINCON_L"]);
    }

    #[test]
    fn a_room_that_no_yes_can_bring_is_never_offered() {
        // it leads other rooms
        let h = House::new();
        h.sp.set_coordinator("RINCON_B", "RINCON_K");
        let w = h.go(&["RINCON_K"]);
        assert!(w.offer.is_none() && !w.ok, "{w:?}");
        assert!(w.text.contains("Kitchen leads other rooms") && w.text.contains("tap Leave the group"), "{}", w.text);
        assert!(!names_a_command(&w.text), "{}", w.text);
        // busy
        let h = House::new();
        h.store.hold_by_clock("RINCON_B");
        let w = h.go(&["RINCON_B"]);
        assert!(w.offer.is_none() && !w.ok, "{w:?}");
        // something cut short left it changed
        let h = House::new();
        let note = crate::domain::note::Note { room: "RINCON_D".into(), name: "Den".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let w = h.go(&["RINCON_D"]);
        assert!(w.offer.is_none() && !w.ok, "{w:?}");
        assert!(w.text.contains("Choose Den on the Rooms page") && !names_a_command(&w.text), "{}", w.text);
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn the_second_run_does_not_ask_again() {
        let h = House::new();
        h.plays("RINCON_K");
        h.sp.set_coordinator("RINCON_B", "RINCON_D");
        let offer = h.go(&["RINCON_K", "RINCON_B"]).offer.unwrap();
        let again = h.yes(&offer);
        assert!(again.offer.is_none());
        assert!(again.ok, "{again:?}");
    }

    #[test]
    fn a_yes_is_only_for_what_the_question_said_a_room_that_loses_something_else_by_now_is_asked_about_again() {
        // the question stayed open: Kitchen played from its queue, and now holds a session that can't be put back
        let h = House::new();
        h.plays("RINCON_K");
        h.plays("RINCON_B");
        let offer = h.go(&["RINCON_K", "RINCON_B"]).offer.unwrap();
        h.at("RINCON_K").plays_session("x-sonos-vli:RINCON_K:2,spotify:abc");
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Paused, source: Source::Spotify, ..NowPlaying::default() });
        let w = h.yes(&offer);
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L"], "Bath still plays what it played, Kitchen does not");
        assert!(!w.ok, "{w:?}");
        let next = w.offer.expect("a new question");
        assert_eq!(next.ids(), ["RINCON_K"]);
        assert!(next.text().contains("the session ends, any music from it stops"), "{}", next.text());
        assert!(h.yes(&next).ok);
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L", "RINCON_K joins RINCON_L"]);
        // now on the TV, in another group, or not to be read: each is a loss of its own
        type Change = fn(&House);
        let changes: [(Change, &str); 3] = [
            (|h| h.at("RINCON_K").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() }), "the TV sound goes off"),
            (|h| h.sp.set_coordinator("RINCON_K", "RINCON_D"), "it leaves that group"),
            (|h| h.at("RINCON_K").fail_read_answer(true), "Couldn't see what Kitchen is playing"),
        ];
        for (change, said) in changes {
            let h = House::new();
            h.plays("RINCON_K");
            let offer = h.go(&["RINCON_K"]).offer.unwrap();
            change(&h);
            let w = h.yes(&offer);
            assert!(h.sp.changes().is_empty(), "{said}");
            assert!(w.offer.expect("a new question").text().contains(said), "{said}");
        }
        // the yes to the TV sound of one room is not a yes to the TV sound of another
        let h = House::new();
        h.plays("RINCON_K");
        h.at("RINCON_B").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        let offer = h.go(&["RINCON_K", "RINCON_B"]).offer.unwrap();
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        let w = h.yes(&offer);
        assert_eq!(h.sp.changes(), ["RINCON_B joins RINCON_L"]);
        assert_eq!(w.offer.expect("a new question").ids(), ["RINCON_K"]);
        // a room that stopped by itself has nothing to lose: it joins
        let h = House::new();
        h.plays("RINCON_K");
        let offer = h.go(&["RINCON_K"]).offer.unwrap();
        h.at("RINCON_K").set_now(quiet());
        assert!(h.yes(&offer).ok);
    }

    #[test]
    fn two_picked_rooms_with_one_name_are_not_offered_because_the_name_does_not_say_which() {
        let mut h = House::new();
        h.rooms.push(p("Kitchen", "RINCON_K2", 9));
        let o = Arc::new(FakeSpeaker::with_player(h.rooms[4].clone()));
        o.set_now(quiet());
        h.others.insert("RINCON_K2".into(), o);
        h.plays("RINCON_K");
        h.plays("RINCON_K2");
        h.plays("RINCON_D");
        let w = h.go(&["RINCON_K", "RINCON_K2", "RINCON_D"]);
        let offer = w.offer.unwrap();
        assert_eq!(offer.ids(), ["RINCON_D"], "only the room whose name is its own");
        assert!(w.text.contains("Kitchen, Kitchen and Den are playing something"), "{}", w.text);
    }

    #[test]
    fn a_room_that_is_gone_refuses_the_whole_run_before_anything_is_sent() {
        let h = House::new();
        let w = h.go(&["RINCON_K", "RINCON_GONE"]);
        assert!(!w.ok && w.offer.is_none());
        assert_eq!(w.text, "One of the rooms you picked can't be found now, so nothing was changed. Wait a moment for the list to update, then pick the rooms again.");
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn a_stop_names_the_rooms_not_tried_and_says_what_to_do_in_the_window() {
        let h = House::new();
        let stop = AtomicBool::new(true);
        let picked = vec!["RINCON_K".to_string(), "RINCON_B".to_string()];
        let w = gather(&*h.sp, &h.rooms, &h.open(), &*h.store, &picked, &stop);
        assert!(!w.ok && h.sp.changes().is_empty());
        assert!(w.text.contains("Stopped before Kitchen and Bath could join. Bring them again to go on."), "{}", w.text);
        assert!(!names_a_command(&w.text));
        // dissolving says it its own way
        for n in ["RINCON_K", "RINCON_B", "RINCON_D"] {
            h.sp.set_coordinator(n, "RINCON_L");
        }
        let w = dissolve(&*h.sp, &h.rooms, &*h.store, &stop);
        assert!(!w.ok && w.text.contains("Stopped before Kitchen, Bath and Den could leave. Do it again to go on."), "{}", w.text);
        assert!(!h.sp.changes().iter().any(|c| c.contains("leaves")), "{:?}", h.sp.changes());
        assert!(stop.load(Ordering::SeqCst));
    }

    #[test]
    fn a_room_that_failed_to_join_is_said_without_a_command() {
        let h = House::new();
        h.sp.fail_join(true);
        let w = h.go(&["RINCON_K"]);
        assert!(!w.ok && w.text.contains("Couldn't join Kitchen to Living Room") && w.text.contains("Bring it again"), "{}", w.text);
        assert!(!names_a_command(&w.text));
    }

    #[test]
    fn a_room_that_lost_the_tv_sound_says_what_to_press() {
        let h = House::new();
        h.at("RINCON_K").set_now(NowPlaying { state: Play::Stopped, source: Source::Tv, ..NowPlaying::default() });
        let offer = h.go(&["RINCON_K"]).offer.unwrap();
        let w = h.yes(&offer);
        assert!(w.text.contains("Kitchen's TV sound is off while it is grouped. To get it back, choose Kitchen on the Rooms page and tap Leave the group. Then choose TV in the Sonos app."), "{}", w.text);
        assert!(!names_a_command(&w.text));
    }

    #[test]
    fn a_lead_that_something_cut_short_left_changed_stops_the_run_in_the_words_of_the_window() {
        let h = House::new();
        let note = crate::domain::note::Note { room: "RINCON_L".into(), name: "Living Room".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let w = h.go(&["RINCON_K"]);
        assert!(!w.ok);
        assert!(w.text.starts_with("Something that was cut short has left Living Room changed, so nothing was changed.") && !names_a_command(&w.text), "{}", w.text);
        assert!(h.sp.changes().is_empty());
    }

    #[test]
    fn taking_a_group_apart_says_who_left_and_names_no_command() {
        let h = House::new();
        for n in ["RINCON_K", "RINCON_B"] {
            h.sp.set_coordinator(n, "RINCON_L");
        }
        let w = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER);
        assert!(w.ok && w.offer.is_none(), "{w:?}");
        assert_eq!(w.text, "Kitchen and Bath now play on their own. Living Room keeps the music.");
        // a room that something cut short left changed stays, and the window says what to do
        let h = House::new();
        for n in ["RINCON_K", "RINCON_B"] {
            h.sp.set_coordinator(n, "RINCON_L");
        }
        let note = crate::domain::note::Note { room: "RINCON_K".into(), name: "Kitchen".into(), since: crate::app::recover::unix_now(), job: crate::domain::note::Job::Auto { before: Default::default(), wrote: Default::default(), group: None, played: None } };
        h.store.save_note(&note).unwrap();
        let w = dissolve(&*h.sp, &h.rooms, &*h.store, &NEVER);
        assert!(!w.ok && w.text.contains("so it stays in the group. Choose Kitchen on the Rooms page"), "{}", w.text);
        assert!(!names_a_command(&w.text), "{}", w.text);
    }

    /// Every sentence the window can say about a run, in every language, names no command, option or file.
    #[test]
    fn nothing_the_window_says_about_a_run_names_a_command_in_any_language() {
        use crate::i18n::tests::in_language;
        let every = || {
            let mut said = Vec::new();
            let g = gather::Gathered {
                lead: "Living Room".into(),
                all: false,
                joined: vec!["Kitchen".into()],
                already: vec!["Bath".into()],
                left_out: gather::Why::ORDER.iter().map(|w| ("Den".to_string(), *w)).collect(),
                failed: vec![("Attic".into(), "no".into())],
                unsure: vec![("Loft".into(), "no".into())],
                not_tried: vec!["Cellar".into()],
                tv_off: vec!["Kitchen".into()],
                group: None,
                wanted: 3,
            };
            said.push(g.window_text());
            let d = gather::Dissolved { lead: "Living Room".into(), alone: false, left: vec!["Kitchen".into()], busy: vec!["Bath".into()], cut_short: vec!["Den".into()], failed: vec![("Attic".into(), "no".into())], unsure: vec![("Loft".into(), "no".into())], not_tried: vec!["Cellar".into()], group: Some(vec!["Living Room".into(), "Den".into()]) };
            said.push(d.window_text());
            let offer = Offer { rooms: gather::Why::ORDER.iter().map(|w| (format!("RINCON_{}", w.word()), "Den".to_string(), *w)).collect() };
            said.push(offer.text());
            said.push(msg!("window-gather-note-pending", room = "Den"));
            said
        };
        for language in ["en", "nl", "xx"] {
            for text in in_language(language, every) {
                assert!(!names_a_command(&text), "{language}: {text}");
            }
        }
        // and the command line's own voice still names them: the window's words are not the command line's
        let g = gather::Gathered { left_out: vec![("Den".into(), gather::Why::CutShort)], ..Default::default() };
        assert!(g.text().contains("sonostune recover") && !g.window_text().contains("sonostune recover"));
    }
}
