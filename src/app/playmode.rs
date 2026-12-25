//! Shuffle, repeat and crossfade of the speaker's own queue: see them and change them, one at a time.
//!
//! They belong to the queue of the group, so the speaker that leads the group is the one asked, the way the buttons are. They
//! exist only while the queue plays: for radio, the TV, a line-in or nothing there is a sentence that says so, and the window
//! hides the buttons. A play mode we don't know is kept as it is: shuffle and repeat are not changed on top of it.

use super::playback::{now_led, Open, Ours};
use super::ports::{SaidNo, Speaker};
use crate::domain::now::clean_text;
use crate::domain::playmode::{Change, Mode, Modes};
use crate::domain::{NowPlaying, Player, Source};
use crate::i18n::msg;
use crate::R;

/// What the speaker has, or why there is nothing to have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    Modes(Modes),
    /// Not for what plays now, in words for a person. The window hides the buttons.
    Not(String),
}

/// What a change did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// The three, read back from the speaker after the change.
    pub modes: Modes,
    pub said: String,
}

/// Why what plays has no shuffle, repeat or crossfade. None: it is the queue.
fn why_not(n: &NowPlaying) -> Option<String> {
    // the keys of the playmode-not-here message
    let key = match &n.source {
        Source::Queue => return None,
        Source::Tv => "tv",
        Source::LineIn => "line-in",
        Source::Radio => "radio",
        Source::File => "file",
        Source::Stream => "stream",
        Source::Spotify => "spotify",
        Source::Following(_) => return Some(msg!("playmode-following")),
        Source::Nothing => return Some(msg!("playmode-no-queue", command = "sonostune queue")),
    };
    Some(msg!("playmode-not-here", source = key))
}

/// A call that did not work, in words for a person: a speaker that answered has said what to do already, and any other failure
/// means it was not reached. Raw error text is never shown.
fn next_step(e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    if e.downcast_ref::<SaidNo>().is_some() {
        return e;
    }
    msg!("playback-cant-reach").into()
}

/// The speaker that answers for this room's queue: the leader when the room follows one, else the room itself.
fn lead_or<'a>(sp: &'a dyn Speaker, lead: &'a Option<Box<dyn Speaker>>) -> &'a dyn Speaker {
    lead.as_deref().unwrap_or(sp)
}

/// Shuffle, repeat and crossfade of what plays in this room, asked of the room that leads. `Look::Not` when what plays has none (or the
/// speaker says it has none: its 712). A speaker that can't be reached is an error.
pub fn look(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open) -> R<Look> {
    let (n, lead) = now_led(sp, ours, rooms, open)?;
    look_at(lead_or(sp, &lead), &n)
}

/// The same for what `now_led` found: the speaker to ask is the leader's when there is one.
pub fn look_led(sp: &dyn Speaker, n: &NowPlaying, lead: &Option<Box<dyn Speaker>>) -> R<Look> {
    look_at(lead_or(sp, lead), n)
}

/// The same for what the caller has read already (the window reads what plays on its own).
pub fn look_at(target: &dyn Speaker, n: &NowPlaying) -> R<Look> {
    if let Some(why) = why_not(n) {
        return Ok(Look::Not(why));
    }
    match target.play_modes() {
        Ok(m) => Ok(Look::Modes(m)),
        Err(e) if e.downcast_ref::<SaidNo>().is_some() => Ok(Look::Not(e.to_string())),
        Err(e) => Err(next_step(e)),
    }
}

/// Change one of the three and leave the other two as they are. Reads the speaker first (a change made in the Sonos app a moment ago
/// is kept), writes only what differs, and reads it back: a speaker that says yes and stays as it was is told to the person.
pub fn change(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open, what: Change) -> R<Done> {
    let (n, lead) = now_led(sp, ours, rooms, open)?;
    if let Some(why) = why_not(&n) {
        return Err(Box::new(SaidNo(why)));
    }
    let mut done = change_at(lead_or(sp, &lead), what)?;
    if lead.is_some() {
        done.said = msg!("playback-with-leader", said = done.said, room = clean_text(&sp.player().room));
    }
    Ok(done)
}

/// The same on the speaker that holds the queue, which the caller has found already (the queue list of the window has).
pub fn change_at(target: &dyn Speaker, what: Change) -> R<Done> {
    let now = target.play_modes().map_err(next_step)?;
    let want = now.after(what).ok_or_else(|| -> Box<dyn std::error::Error + Send + Sync> {
        let word = match &now.mode {
            Mode::Other(w) => clean_text(w),
            Mode::Known { .. } => String::new(),
        };
        Box::new(SaidNo(msg!("playmode-odd", word = word)))
    })?;
    if want.mode != now.mode {
        target.set_play_mode(&want.mode).map_err(next_step)?;
    }
    if want.crossfade != now.crossfade {
        target.set_crossfade(want.crossfade).map_err(next_step)?;
    }
    let got = target.play_modes().map_err(next_step)?;
    if got != want {
        return Err(Box::new(SaidNo(msg!("playmode-stuck"))));
    }
    let said = sentence(&got, what, &clean_text(&target.player().room));
    Ok(Done { modes: got, said })
}

/// What the one that was asked about is now, in a sentence: the answer to `shuffle` alone as much as to `shuffle on`.
pub fn sentence(m: &Modes, which: Change, room: &str) -> String {
    match which {
        Change::Shuffle(_) if m.mode.shuffle() == Some(true) => msg!("playmode-shuffle-on", room = room),
        Change::Shuffle(_) => msg!("playmode-shuffle-off", room = room),
        Change::Repeat(_) => msg!("playmode-repeat", repeat = m.mode.repeat().unwrap_or_default().word(), room = room),
        Change::Crossfade(_) if m.crossfade => msg!("playmode-crossfade-on", room = room),
        Change::Crossfade(_) => msg!("playmode-crossfade-off", room = room),
    }
}

/// What `shuffle`, `repeat` or `crossfade` says alone: the value now, with the room that holds it.
pub fn show(sp: &dyn Speaker, ours: Ours, rooms: &dyn Fn() -> Vec<Player>, open: Open, which: Change) -> R<Done> {
    let (n, lead) = now_led(sp, ours, rooms, open)?;
    let target = lead_or(sp, &lead);
    match look_at(target, &n)? {
        Look::Not(why) => Err(Box::new(SaidNo(why))),
        Look::Modes(modes) => {
            let said = sentence(&modes, which, &clean_text(&target.player().room));
            let said = if lead.is_some() { msg!("playback-with-leader", said = said, room = clean_text(&sp.player().room)) } else { said };
            Ok(Done { modes, said })
        }
    }
}

/// Put shuffle, repeat and crossfade back as they were, after something replaced what the speaker plays. Only what differs is written, so
/// a speaker that kept them is not touched. `Ok(true)` when something had to be put back, `Ok(false)` when nothing was needed.
pub fn put_back(sp: &dyn Speaker, was: &Modes) -> R<bool> {
    let now = sp.play_modes()?;
    let mut wrote = false;
    if now.mode != was.mode {
        sp.set_play_mode(&was.mode)?;
        wrote = true;
    }
    if now.crossfade != was.crossfade {
        sp.set_crossfade(was.crossfade)?;
        wrote = true;
    }
    Ok(wrote)
}

/// What a room had before something replaced its source, kept to put back. Only a queue has them; any other source, a speaker that
/// says no and a speaker that can't be read keep nothing (the restore then has nothing to do, and says nothing).
pub fn keep(sp: &dyn Speaker, uri: &str) -> Option<Modes> {
    if !uri.trim().to_ascii_lowercase().starts_with("x-rincon-queue:") {
        return None;
    }
    sp.play_modes().ok()
}

/// `put_back` for a caller that has a sentence to add to: the problem to say when the speaker would not take them back, none otherwise
/// (also none when nothing was kept, because what played was not a queue).
pub fn restore(sp: &dyn Speaker, was: Option<&Modes>, room: &str) -> Option<String> {
    let was = was?;
    put_back(sp, was).err().map(|_| msg!("playmode-not-back", room = clean_text(room)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::{Play, Player};
    use std::sync::Arc;
    use crate::domain::playmode::Repeat;

    fn queue_playing() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying { title: "Song".into(), state: Play::Playing, ..Default::default() }.with_source(Source::Queue));
        sp
    }

    fn ours(_: &dyn Speaker) -> Option<String> {
        None
    }
    fn nobody() -> Vec<Player> {
        Vec::new()
    }
    fn open_none(_: Player) -> Box<dyn Speaker> {
        unreachable!("no leader")
    }

    fn set(sp: &dyn Speaker, what: Change) -> R<Done> {
        change(sp, &ours, &nobody, &open_none, what)
    }

    #[test]
    fn each_of_the_three_changes_alone_and_the_other_two_stay() {
        let sp = queue_playing();
        sp.have_modes("SHUFFLE_REPEAT_ONE", true);
        let done = set(&sp, Change::Shuffle(false)).unwrap();
        assert_eq!(sp.modes_now(), Modes { mode: Mode::from_speaker("REPEAT_ONE"), crossfade: true });
        assert_eq!(done.modes, sp.modes_now());
        assert_eq!(done.said, msg!("playmode-shuffle-off", room = "Fake Room"));
        set(&sp, Change::Repeat(Repeat::All)).unwrap();
        assert_eq!(sp.modes_now(), Modes { mode: Mode::from_speaker("REPEAT_ALL"), crossfade: true });
        set(&sp, Change::Crossfade(false)).unwrap();
        assert_eq!(sp.modes_now(), Modes { mode: Mode::from_speaker("REPEAT_ALL"), crossfade: false });
        // exactly one write for each, and none that rewrote the others
        assert_eq!(sp.mode_log(), ["mode REPEAT_ONE", "mode REPEAT_ALL", "crossfade false"]);
    }

    #[test]
    fn what_is_already_so_is_not_written_again() {
        let sp = queue_playing();
        sp.have_modes("SHUFFLE", true);
        let done = set(&sp, Change::Shuffle(true)).unwrap();
        set(&sp, Change::Crossfade(true)).unwrap();
        set(&sp, Change::Repeat(Repeat::All)).unwrap();
        assert!(sp.mode_log().is_empty());
        assert_eq!(done.said, msg!("playmode-shuffle-on", room = "Fake Room"));
    }

    #[test]
    fn a_play_mode_we_do_not_know_is_kept_and_only_crossfade_may_change() {
        let sp = queue_playing();
        sp.have_modes("SHUFFLE_BACKWARDS", false);
        for what in [Change::Shuffle(true), Change::Repeat(Repeat::One)] {
            let e = set(&sp, what).unwrap_err();
            assert_eq!(e.to_string(), msg!("playmode-odd", word = "SHUFFLE_BACKWARDS"));
            assert!(e.downcast_ref::<SaidNo>().is_some());
        }
        assert!(sp.mode_log().is_empty(), "nothing was written over it");
        set(&sp, Change::Crossfade(true)).unwrap();
        assert_eq!(sp.modes_now().mode, Mode::Other("SHUFFLE_BACKWARDS".into()));
        assert_eq!(sp.mode_log(), ["crossfade true"]);
    }

    #[test]
    fn radio_the_tv_a_line_in_a_file_and_nothing_have_none_and_say_so_before_the_speaker_is_asked() {
        for (source, key) in [(Source::Radio, "radio"), (Source::Tv, "tv"), (Source::LineIn, "line-in"), (Source::File, "file"), (Source::Stream, "stream"), (Source::Spotify, "spotify")] {
            let sp = FakeSpeaker::new();
            sp.set_now(NowPlaying::default().with_source(source));
            let e = set(&sp, Change::Shuffle(true)).unwrap_err();
            assert_eq!(e.to_string(), msg!("playmode-not-here", source = key));
            assert!(e.downcast_ref::<SaidNo>().is_some());
            assert!(sp.mode_log().is_empty());
            assert!(matches!(look(&sp, &ours, &nobody, &open_none).unwrap(), Look::Not(_)), "{key}");
        }
        let sp = FakeSpeaker::new();
        sp.set_now(NowPlaying::default());
        let e = set(&sp, Change::Crossfade(true)).unwrap_err().to_string();
        assert_eq!(e, msg!("playmode-no-queue", command = "sonostune queue"));
        assert!(e.contains("sonostune queue"));
    }

    #[test]
    fn the_speakers_712_is_the_same_clear_message_and_hides_the_buttons() {
        let sp = queue_playing();
        sp.refuse_modes(true);
        let e = set(&sp, Change::Shuffle(true)).unwrap_err();
        assert_eq!(e.to_string(), msg!("playmode-refused"));
        assert_eq!(look(&sp, &ours, &nobody, &open_none).unwrap(), Look::Not(msg!("playmode-refused")));
        assert!(sp.mode_log().is_empty());
    }

    #[test]
    fn a_speaker_that_cannot_be_reached_is_an_error_with_a_next_step_not_a_hidden_button() {
        let sp = queue_playing();
        sp.fail_mode_writes(1);
        let e = set(&sp, Change::Shuffle(true)).unwrap_err();
        assert_eq!(e.to_string(), msg!("playback-cant-reach"));
    }

    #[test]
    fn a_speaker_that_says_yes_and_stays_as_it_was_is_told_to_the_person() {
        let sp = queue_playing();
        sp.keep_mode("NORMAL");
        let e = set(&sp, Change::Shuffle(true)).unwrap_err();
        assert_eq!(e.to_string(), msg!("playmode-stuck"));
    }

    #[test]
    fn a_room_that_follows_another_is_changed_through_the_leader_and_says_so() {
        let lead_room = Player { address: "192.0.2.50".into(), uuid: "RINCON_LEAD".into(), room: "Living".into() };
        let lead = Arc::new(FakeSpeaker::with_player(lead_room.clone()));
        lead.set_now(NowPlaying { state: Play::Playing, ..Default::default() }.with_source(Source::Queue));
        let member = FakeSpeaker::with_room("Kitchen");
        member.set_now(NowPlaying::default().with_source(Source::Following("RINCON_LEAD".into())));
        member.set_layout_rooms(vec![member.player().clone(), lead_room]);
        let l2 = lead.clone();
        let open = move |_: Player| -> Box<dyn Speaker> { Box::new(l2.clone()) };
        let done = change(&member, &ours, &nobody, &open, Change::Shuffle(true)).unwrap();
        assert_eq!(lead.mode_log(), ["mode SHUFFLE_NOREPEAT"]);
        assert!(member.mode_log().is_empty(), "a member has no queue of its own");
        assert_eq!(done.said, msg!("playback-with-leader", said = msg!("playmode-shuffle-on", room = "Living"), room = "Kitchen"));
        // a leader that can't be found: the room says it follows, and nothing is written
        let nobody_home = |_: Player| -> Box<dyn Speaker> { unreachable!() };
        member.set_layout_rooms(vec![member.player().clone()]);
        let e = change(&member, &ours, &nobody, &nobody_home, Change::Shuffle(false)).unwrap_err();
        assert_eq!(e.to_string(), msg!("playmode-following"));
    }

    #[test]
    fn show_says_the_value_and_changes_nothing() {
        let sp = queue_playing();
        sp.have_modes("REPEAT_ONE", true);
        let one = |w| show(&sp, &ours, &nobody, &open_none, w).unwrap().said;
        assert_eq!(one(Change::Repeat(Repeat::Off)), msg!("playmode-repeat", repeat = "one", room = "Fake Room"));
        assert_eq!(one(Change::Shuffle(true)), msg!("playmode-shuffle-off", room = "Fake Room"));
        assert_eq!(one(Change::Crossfade(false)), msg!("playmode-crossfade-on", room = "Fake Room"));
        assert!(sp.mode_log().is_empty());
        let radio = FakeSpeaker::new();
        radio.set_now(NowPlaying::default().with_source(Source::Radio));
        assert!(show(&radio, &ours, &nobody, &open_none, Change::Shuffle(true)).is_err());
    }

    #[test]
    fn put_back_writes_only_what_is_different_and_keep_only_remembers_a_queue() {
        let sp = queue_playing();
        sp.have_modes("SHUFFLE", true);
        let was = keep(&sp, "x-rincon-queue:RINCON_FAKE01400#0").unwrap();
        assert_eq!(was, sp.modes_now());
        assert!(keep(&sp, "x-sonosapi-stream:s1").is_none());
        assert!(keep(&sp, "").is_none());
        assert!(!put_back(&sp, &was).unwrap(), "nothing changed: nothing written");
        sp.have_modes("NORMAL", true);
        assert!(put_back(&sp, &was).unwrap());
        assert_eq!(sp.modes_now(), was);
        assert_eq!(sp.mode_log(), ["mode SHUFFLE"]);
        sp.refuse_modes(true);
        assert!(keep(&sp, "x-rincon-queue:X#0").is_none(), "a speaker that says no keeps nothing");
    }
}
