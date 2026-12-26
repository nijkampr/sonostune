//! Deleting a Sonos playlist.
//!
//! The speaker keeps the playlists, and the list changes under us: the Sonos app can delete or rename one between the moment
//! a person looks and the moment we send. So a delete is two steps. `find` reads the list and says which playlist is meant
//! (`Doomed`: its id, its name and its number), and `delete` reads the list again right before it sends and stops when that
//! id no longer has that name. After the speaker says yes the list is read back, and only a list without the playlist counts as done.
//!
//! Only a Sonos playlist can be sent: an id like `SQ:5`. A favourite (`FV:2/9`), a playlist of a music service and an id someone
//! made up are refused before the speaker is asked anything.
//!
//! Renaming a playlist is not here: no source we can rely on says that a speaker renames a playlist (`SQ:`) through
//! `UpdateObject`. The one rename we found is for favourites (`FV:`).

use super::favourites;
use super::ports::{SaidNo, Speaker};
use crate::domain::library::{self, Entry};
use crate::domain::now::clean_text;
use crate::i18n::msg;
use crate::R;

/// The command that shows the playlists, for the sentences that say where to look.
const SEE: &str = "sonostune playlists";

/// The playlist a person means, as it was when they looked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doomed {
    /// The speaker's id of it, like `SQ:5`. Always the form of a Sonos playlist.
    pub id: String,
    pub title: String,
    /// Its place in the list of playlists, counted from 1.
    pub number: usize,
}

impl Doomed {
    /// The playlist an entry of the playlists list is, by its id: for a caller that starts from the entry a person tapped and not from
    /// a typed name or a place in the list. `number` is its place in the list, counted from 1. Refused like `find` refuses: only the form
    /// of a Sonos playlist's id is accepted, so a favourite or a service's playlist is never made into one.
    pub fn of(entry: &Entry, number: usize) -> R<Doomed> {
        let doomed = Doomed { id: entry.id.clone(), title: clean_text(&entry.title), number };
        refuse_other(&doomed)?;
        Ok(doomed)
    }

    /// What deleting it would do, and that it can't be put back.
    pub fn notice(&self) -> String {
        msg!("playlist-delete-ask", name = self.title.as_str())
    }

    /// The notice and the question for the command line.
    pub fn question(&self) -> String {
        super::queue_edit::ask_about(&self.notice())
    }
}

/// The playlist list is not what the person looked at: the playlist is gone, or it is another one under that id now.
/// Nothing was changed. Typed so a caller can tell it from a failure without reading words.
#[derive(Debug)]
pub struct PlaylistsChanged {
    pub title: String,
}

impl std::fmt::Display for PlaylistsChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&msg!("playlist-changed", name = self.title.as_str(), command = SEE))
    }
}

impl std::error::Error for PlaylistsChanged {}

/// The speaker was asked to delete the playlist and what is known afterwards is not "it is gone". Typed so a window can say it in its own
/// words and tell the cases apart without reading words. `Display` is the command line's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotDone {
    /// The speaker said yes, and the list read back still has the playlist.
    StillListed { title: String },
    /// The answer got lost, and the list still has the playlist: it was not deleted.
    LostStillListed { title: String },
    /// The list could not be read afterwards (or came back cut short), so nobody knows. `answered`: the speaker said yes.
    CantTell { title: String, answered: bool },
}

impl NotDone {
    pub fn title(&self) -> &str {
        match self {
            NotDone::StillListed { title } | NotDone::LostStillListed { title } | NotDone::CantTell { title, .. } => title,
        }
    }
}

impl std::fmt::Display for NotDone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.title();
        f.write_str(&match self {
            NotDone::StillListed { .. } => msg!("playlist-still-there", name = name, command = SEE),
            NotDone::LostStillListed { .. } => msg!("playlist-not-deleted", name = name),
            NotDone::CantTell { answered: true, .. } => msg!("playlist-unconfirmed", name = name, command = SEE),
            NotDone::CantTell { answered: false, .. } => msg!("playlist-no-answer", name = name, command = SEE),
        })
    }
}

impl std::error::Error for NotDone {}

/// Is this error the playlists having changed under the person?
pub fn is_changed(e: &(dyn std::error::Error + 'static)) -> bool {
    e.downcast_ref::<PlaylistsChanged>().is_some()
}

/// Is this the id of a Sonos playlist: `SQ:` and a number, and nothing else? A favourite (`FV:2/9`), a song in a playlist
/// (`SQ:5/3`), a playlist of a music service and the list itself (`SQ:`) are not.
pub fn is_sonos_playlist_id(id: &str) -> bool {
    id.strip_prefix("SQ:").is_some_and(|n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn same(e: &Entry, doomed: &Doomed) -> bool {
    e.id == doomed.id && clean_text(&e.title) == doomed.title
}

/// The playlist `query` names: its number in `sonostune playlists`, or its whole name (capitals don't matter). Part of a name is
/// not enough here, because a delete can't be taken back. Two playlists with the same name are refused with their numbers, and so is
/// a number that is also the name of another playlist.
/// Nothing is changed.
pub fn find(sp: &dyn Speaker, query: &str) -> R<Doomed> {
    let list = favourites::playlists(sp)?;
    let see = msg!("library-see-list", command = SEE);
    let at = library::pick_index(&list, |e| &e.title, "playlist", query, msg!("pick-empty", noun = "playlist"), see)?;
    let entry = &list[at];
    let typed = query.trim();
    let by_number = typed.parse::<usize>().is_ok_and(|n| n == at + 1);
    if !by_number && entry.title.trim().to_lowercase() != typed.to_lowercase() {
        return Err(msg!("playlist-delete-whole-name", query = typed, command = SEE).into());
    }
    // a playlist can be called "3": then a 3 is a number and a name, and which one is meant is not ours to guess
    if let Some(named) = list.iter().position(|e| e.title.trim() == typed).filter(|&n| by_number && n != at) {
        let number = named + 1;
        return Err(msg!("playlist-delete-number-or-name", query = typed, name = clean_text(&entry.title), number = number).into());
    }
    let doomed = Doomed { id: entry.id.clone(), title: clean_text(&entry.title), number: at + 1 };
    refuse_other(&doomed)?;
    Ok(doomed)
}

fn refuse_other(doomed: &Doomed) -> R<()> {
    if is_sonos_playlist_id(&doomed.id) {
        return Ok(());
    }
    Err(msg!("playlist-not-sonos", name = doomed.title.as_str()).into())
}

/// Why a delete did not end in "deleted", told apart by type for a caller that has its own words (the window). The command line
/// gets the errors themselves (`into_error`), with the texts it always had.
#[derive(Debug)]
pub enum Failed {
    /// The playlists changed since they were shown: nothing was sent.
    Changed(PlaylistsChanged),
    /// The speaker said no to the delete itself. The error as it came.
    SaidNo(Box<dyn std::error::Error + Send + Sync>),
    /// The speaker was asked and what is known afterwards is not "it is gone".
    NotDone(NotDone),
    /// Nothing was sent: the id is not a Sonos playlist's, or the list could not be read before. The error as it came.
    Other(Box<dyn std::error::Error + Send + Sync>),
}

impl Failed {
    /// The error the command line shows.
    pub fn into_error(self) -> Box<dyn std::error::Error + Send + Sync> {
        match self {
            Failed::Changed(c) => Box::new(c),
            Failed::NotDone(n) => Box::new(n),
            Failed::SaidNo(e) | Failed::Other(e) => e,
        }
    }
}

/// Delete the playlist. The id must be a Sonos playlist's. The list is read again first and nothing is sent unless that id still
/// has the name that was shown. Afterwards the list is read back: done is said only when the playlist is no longer in it. The list
/// also settles it when the speaker's answer got lost, because the delete may have gone through.
pub fn delete(sp: &dyn Speaker, doomed: &Doomed) -> R<String> {
    delete_typed(sp, doomed).map_err(Failed::into_error)
}

/// [delete] with the way it failed told by type.
pub fn delete_typed(sp: &dyn Speaker, doomed: &Doomed) -> Result<String, Failed> {
    refuse_other(doomed).map_err(Failed::Other)?;
    let fresh = favourites::playlists(sp).map_err(Failed::Other)?;
    if !fresh.iter().any(|e| same(e, doomed)) {
        return Err(Failed::Changed(PlaylistsChanged { title: doomed.title.clone() }));
    }
    let lost = match sp.delete_playlist(&doomed.id) {
        Ok(()) => false,
        Err(e) if e.downcast_ref::<SaidNo>().is_some() => return Err(Failed::SaidNo(e)),
        Err(_) => true,
    };
    let name = doomed.title.as_str();
    // a list that is shorter than the speaker's own count, or that lost more than this one playlist, says nothing about what is gone
    let after = favourites::whole_playlists(sp).ok().flatten().filter(|after| after.len() + 1 >= fresh.len());
    let title = doomed.title.clone();
    match (after, lost) {
        (Some(after), _) if !after.iter().any(|e| e.id == doomed.id) => Ok(msg!("playlist-deleted", name = name)),
        (Some(_), false) => Err(Failed::NotDone(NotDone::StillListed { title })),
        (Some(_), true) => Err(Failed::NotDone(NotDone::LostStillListed { title })),
        (None, answered) => Err(Failed::NotDone(NotDone::CantTell { title, answered: !answered })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::domain::library::Kind;

    fn playlist(id: &str, title: &str) -> Entry {
        Entry { id: id.into(), title: title.into(), uri: format!("file:///jffs/settings/savedqueues.rsq#{}", id.trim_start_matches("SQ:")), kind: Kind::Playlist, ..Default::default() }
    }

    fn stocked() -> FakeSpeaker {
        let sp = FakeSpeaker::new();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:5", "Cooking"), playlist("SQ:8", "Mix")]);
        sp
    }

    fn titles(sp: &FakeSpeaker) -> Vec<String> {
        favourites::playlists(sp).unwrap().into_iter().map(|e| e.title).collect()
    }

    #[test]
    fn a_playlist_is_found_by_its_number_or_its_whole_name_and_nothing_is_changed() {
        let sp = stocked();
        let want = Doomed { id: "SQ:5".into(), title: "Cooking".into(), number: 2 };
        assert_eq!(find(&sp, "2").unwrap(), want);
        assert_eq!(find(&sp, "cooking").unwrap(), want);
        assert_eq!(find(&sp, "  COOKING ").unwrap(), want);
        assert!(sp.destroyed().is_empty());
        assert_eq!(titles(&sp), ["Friday", "Cooking", "Mix"]);
    }

    #[test]
    fn part_of_a_name_is_not_enough_to_delete_and_says_what_to_type() {
        let sp = stocked();
        let e = find(&sp, "Cook").unwrap_err().to_string();
        assert!(e.contains("\"Cook\" is only part of a name") && e.contains("whole name or its number") && e.contains("sonostune playlists"), "{e}");
        // a number that is not in the list, a name that is not there and nothing at all
        assert!(find(&sp, "9").unwrap_err().to_string().contains("There is no playlist number 9. You have 3."));
        assert!(find(&sp, "0").is_err());
        assert!(find(&sp, "Nothing like it").unwrap_err().to_string().contains("No playlist is called"));
        assert!(find(&sp, "  ").unwrap_err().to_string().contains("Say which playlist"));
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn a_name_that_two_playlists_have_is_refused_with_their_numbers() {
        let sp = stocked();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:5", "Mix"), playlist("SQ:8", "Mix")]);
        let e = find(&sp, "mix").unwrap_err().to_string();
        assert!(e.contains("More than one playlist matches \"mix\"") && e.contains("2) Mix") && e.contains("3) Mix"), "{e}");
        assert_eq!(find(&sp, "3").unwrap().id, "SQ:8", "its number picks the one");
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn an_empty_list_or_one_that_cant_be_read_says_so() {
        let sp = FakeSpeaker::new();
        assert!(find(&sp, "1").unwrap_err().to_string().contains("no Sonos playlists"));
        sp.refuse_list("SQ:");
        assert!(find(&sp, "1").is_err());
    }

    #[test]
    fn only_the_form_of_a_sonos_playlist_id_is_ever_sent() {
        for good in ["SQ:0", "SQ:5", "SQ:123456789"] {
            assert!(is_sonos_playlist_id(good), "{good}");
        }
        for bad in ["", "SQ:", "SQ:5/3", "SQ:5 ", "SQ:-1", "SQ:1234567890", "sq:5", "FV:2/9", "FV:2", "S://nas/music", "A:PLAYLISTS/Sunday%20morning", "Q:0", "R:0/0/1", "SQ:../x", "SQ:5</ObjectID>"] {
            assert!(!is_sonos_playlist_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_favourite_a_services_playlist_or_a_made_up_id_is_never_sent() {
        let sp = stocked();
        for id in ["FV:2/9", "A:PLAYLISTS/Sunday%20morning", "SQ:", "SQ:5/3", "Q:0", "", "S://nas/a"] {
            let doomed = Doomed { id: id.into(), title: "Friday".into(), number: 1 };
            let e = delete(&sp, &doomed).unwrap_err().to_string();
            assert!(e.contains("is not a Sonos playlist") && e.contains("Nothing was changed"), "{id}: {e}");
        }
        assert!(sp.destroyed().is_empty(), "no call was made: {:?}", sp.destroyed());
        assert!(sp.browses().is_empty(), "the list was not even read");
        // found in the list under such an id (a speaker that lists something else under SQ:): refused when found
        let odd = FakeSpeaker::new();
        odd.put_library("SQ:", vec![playlist("FV:2/9", "Radio"), playlist("A:PLAYLISTS/x", "Service")]);
        for q in ["1", "2"] {
            assert!(find(&odd, q).unwrap_err().to_string().contains("is not a Sonos playlist"), "{q}");
        }
        assert!(odd.destroyed().is_empty());
    }

    #[test]
    fn the_notice_names_the_playlist_and_says_it_cant_be_put_back() {
        let d = Doomed { id: "SQ:5".into(), title: "Cooking".into(), number: 2 };
        assert_eq!(d.notice(), "This deletes the Sonos playlist \"Cooking\". It can't be put back.");
        assert_eq!(d.question(), "This deletes the Sonos playlist \"Cooking\". It can't be put back. Go on? [y/N]");
    }

    #[test]
    fn deleting_takes_that_playlist_and_only_that_one_and_says_so_after_reading_back() {
        let sp = stocked();
        let said = delete(&sp, &find(&sp, "Cooking").unwrap()).unwrap();
        assert_eq!(said, "Deleted the Sonos playlist \"Cooking\".");
        assert_eq!(sp.destroyed(), ["SQ:5"]);
        assert_eq!(titles(&sp), ["Friday", "Mix"]);
    }

    #[test]
    fn a_list_that_changed_after_it_was_shown_stops_with_nothing_deleted() {
        // another playlist took its number: the id now has another name
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:5", "Wedding"), playlist("SQ:8", "Mix")]);
        let e = delete(&sp, &doomed).unwrap_err();
        assert!(is_changed(&*e), "{e}");
        assert!(e.to_string().contains("The playlists changed since you looked") && e.to_string().contains("Nothing was deleted") && e.to_string().contains("sonostune playlists"), "{e}");
        // it was deleted in the Sonos app in the meantime
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:8", "Mix")]);
        assert!(is_changed(&*delete(&sp, &doomed).unwrap_err()));
        // it was deleted and made again: the same name, but another playlist
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:8", "Mix"), playlist("SQ:9", "Cooking")]);
        assert!(is_changed(&*delete(&sp, &doomed).unwrap_err()));
        assert!(sp.destroyed().is_empty(), "nothing was sent");
        // it was renamed in the Sonos app in the meantime
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday"), playlist("SQ:5", "Cooking 2"), playlist("SQ:8", "Mix")]);
        assert!(is_changed(&*delete(&sp, &doomed).unwrap_err()));
        assert!(sp.destroyed().is_empty(), "nothing was sent");
        assert_eq!(titles(&sp), ["Friday", "Cooking 2", "Mix"]);
    }

    #[test]
    fn a_list_that_cant_be_read_before_the_change_stops_it_too() {
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.refuse_list("SQ:");
        assert!(delete(&sp, &doomed).is_err());
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn a_yes_from_the_speaker_is_not_done_until_the_list_says_so() {
        // the speaker says yes and keeps it
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.keep_on_delete(true);
        let e = delete(&sp, &doomed).unwrap_err().to_string();
        assert!(e.contains("still in its list") && !e.contains("Deleted"), "{e}");
        assert_eq!(sp.destroyed(), ["SQ:5"], "it was asked");
        // the speaker says yes and the list can't be read after it
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.unreadable_after_delete(true);
        let e = delete(&sp, &doomed).unwrap_err().to_string();
        assert!(e.contains("could not read the list afterwards") && e.contains("can't say that \"Cooking\" is gone") && e.contains("sonostune playlists"), "{e}");
        assert!(!e.contains("Deleted"), "{e}");
        assert_eq!(sp.destroyed(), ["SQ:5"]);
    }

    #[test]
    fn a_lost_answer_is_settled_by_the_list() {
        // the delete went through and its answer got lost: the list says it is gone
        let sp = stocked();
        sp.lose_delete_answer(true);
        assert_eq!(delete(&sp, &find(&sp, "Cooking").unwrap()).unwrap(), "Deleted the Sonos playlist \"Cooking\".");
        // it never got there: the playlist is still listed, and that is said
        let sp = stocked();
        sp.lose_delete_answer(true);
        sp.keep_on_delete(true);
        assert_eq!(delete(&sp, &find(&sp, "Cooking").unwrap()).unwrap_err().to_string(), "The speaker did not answer, and \"Cooking\" is still in its list, so it was not deleted. Try again.");
        // and with no list either, nobody knows
        let sp = stocked();
        sp.lose_delete_answer(true);
        sp.unreadable_after_delete(true);
        let e = delete(&sp, &find(&sp, "Cooking").unwrap()).unwrap_err().to_string();
        assert!(e.contains("did not answer") && e.contains("can't say if \"Cooking\" is gone") && e.contains("sonostune playlists"), "{e}");
    }

    #[test]
    fn a_list_that_comes_back_cut_short_is_no_proof() {
        for lost in [false, true] {
            let sp = stocked();
            let doomed = find(&sp, "Cooking").unwrap();
            sp.keep_on_delete(true);
            sp.lose_delete_answer(lost);
            sp.short_list_after_delete(1, true);
            let e = delete(&sp, &doomed).unwrap_err().to_string();
            assert!(e.contains("\"Cooking\" is gone") && e.contains("can't say") && e.contains("sonostune playlists"), "{e}");
            assert_eq!(titles(&sp), ["Friday"], "the list was cut before the playlist");
        }
    }

    #[test]
    fn a_list_that_misses_only_this_playlist_is_no_proof_when_the_speaker_counts_more() {
        // the last one of three, and the only one there is
        for (list, name) in [(vec![playlist("SQ:3", "Friday"), playlist("SQ:5", "Cooking"), playlist("SQ:8", "Mix")], "Mix"), (vec![playlist("SQ:3", "Friday")], "Friday")] {
            for lost in [false, true] {
                let sp = FakeSpeaker::new();
                let left = list.len() - 1;
                sp.put_library("SQ:", list.clone());
                let doomed = find(&sp, name).unwrap();
                sp.keep_on_delete(true);
                sp.lose_delete_answer(lost);
                sp.short_list_after_delete(left, false);
                let e = delete(&sp, &doomed).unwrap_err().to_string();
                assert!(e.contains("can't say") && e.contains("sonostune playlists"), "{name}: {e}");
                assert_eq!(titles(&sp).len(), left, "the list misses just the one");
            }
        }
    }

    #[test]
    fn the_last_playlist_there_is_can_be_deleted() {
        let sp = FakeSpeaker::new();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday")]);
        assert_eq!(delete(&sp, &find(&sp, "Friday").unwrap()).unwrap(), "Deleted the Sonos playlist \"Friday\".");
        assert!(titles(&sp).is_empty());
    }

    #[test]
    fn a_number_that_is_also_a_name_is_refused_and_says_how_to_pick_either() {
        let sp = stocked();
        sp.put_library("SQ:", vec![playlist("SQ:3", "3"), playlist("SQ:5", "2"), playlist("SQ:8", "Mix")]);
        let e = find(&sp, "3").unwrap_err().to_string();
        assert_eq!(e, "\"3\" is the number of \"Mix\", and another playlist is called \"3\". Nothing was deleted. To delete \"Mix\", give its name. To delete the one called \"3\", give its number: 1.");
        assert_eq!(find(&sp, "Mix").unwrap().id, "SQ:8", "both ways out work");
        assert_eq!(find(&sp, "1").unwrap().id, "SQ:3");
        assert_eq!(find(&sp, "2").unwrap().id, "SQ:5", "its number and its name are the same playlist");
        assert!(sp.destroyed().is_empty());
    }

    #[test]
    fn a_speaker_that_says_no_keeps_its_own_words_and_the_playlist_stays() {
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.refuse_delete(true);
        let e = delete(&sp, &doomed).unwrap_err();
        assert!(e.downcast_ref::<SaidNo>().is_some(), "{e}");
        assert_eq!(titles(&sp), ["Friday", "Cooking", "Mix"]);
    }

    #[test]
    fn a_doomed_playlist_is_made_from_the_entry_that_was_tapped_by_its_id() {
        let e = playlist("SQ:5", "  Cooking ");
        assert_eq!(Doomed::of(&e, 2).unwrap(), Doomed { id: "SQ:5".into(), title: "Cooking".into(), number: 2 });
        // a favourite, a service's playlist, a song in a playlist, the list itself and an id that is not one: refused, with the same words as the command line
        for id in ["FV:2/9", "A:PLAYLISTS/Sunday%20morning", "SQ:5/3", "SQ:", "", "Q:0", "SQ:5</ObjectID>"] {
            let e = Doomed::of(&playlist(id, "Friday"), 1).unwrap_err().to_string();
            assert!(e.contains("is not a Sonos playlist") && e.contains("Nothing was changed"), "{id}: {e}");
        }
    }

    #[test]
    fn a_delete_that_is_not_settled_is_typed_and_says_the_same_words_as_before() {
        let said = |sp: &FakeSpeaker| delete(sp, &find(sp, "Cooking").unwrap()).unwrap_err();
        let kind = |e: &(dyn std::error::Error + 'static)| e.downcast_ref::<NotDone>().cloned();
        let title = || "Cooking".to_string();
        let sp = stocked();
        sp.keep_on_delete(true);
        let e = said(&sp);
        assert_eq!(kind(&*e), Some(NotDone::StillListed { title: title() }), "{e}");
        assert_eq!(e.to_string(), "The speaker said yes, but \"Cooking\" is still in its list. Run sonostune playlists to see if it is gone, then try again if it is not.");
        let sp = stocked();
        sp.keep_on_delete(true);
        sp.lose_delete_answer(true);
        let e = said(&sp);
        assert_eq!(kind(&*e), Some(NotDone::LostStillListed { title: title() }));
        assert_eq!(e.to_string(), "The speaker did not answer, and \"Cooking\" is still in its list, so it was not deleted. Try again.");
        let sp = stocked();
        sp.unreadable_after_delete(true);
        assert_eq!(kind(&*said(&sp)), Some(NotDone::CantTell { title: title(), answered: true }));
        let sp = stocked();
        sp.unreadable_after_delete(true);
        sp.lose_delete_answer(true);
        let e = said(&sp);
        assert_eq!(kind(&*e), Some(NotDone::CantTell { title: title(), answered: false }));
        assert!(e.to_string().starts_with("The speaker did not answer and its list could not be read"), "{e}");
        // the other outcomes are not this type
        let sp = stocked();
        sp.refuse_delete(true);
        assert!(kind(&*said(&sp)).is_none());
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday")]);
        assert!(kind(&*delete(&sp, &doomed).unwrap_err()).is_none());
    }

    #[test]
    fn a_delete_told_by_type_tells_a_refused_list_from_a_refused_delete() {
        // the speaker refuses to list: nothing was sent, and it is not "the speaker said no to the delete"
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.refuse_list("SQ:");
        assert!(matches!(delete_typed(&sp, &doomed), Err(Failed::Other(_))));
        assert!(sp.destroyed().is_empty());
        // a made up id is refused before anything is read
        let odd = Doomed { id: "FV:2/9".into(), title: "Radio".into(), number: 1 };
        assert!(matches!(delete_typed(&stocked(), &odd), Err(Failed::Other(_))));
        // the delete refused
        let sp = stocked();
        sp.refuse_delete(true);
        assert!(matches!(delete_typed(&sp, &find(&sp, "Cooking").unwrap()), Err(Failed::SaidNo(_))));
        // changed
        let sp = stocked();
        let doomed = find(&sp, "Cooking").unwrap();
        sp.put_library("SQ:", vec![playlist("SQ:3", "Friday")]);
        assert!(matches!(delete_typed(&sp, &doomed), Err(Failed::Changed(_))));
        // the same errors come out of `delete` as the command line has always had
        let sp = stocked();
        sp.refuse_delete(true);
        assert!(delete(&sp, &find(&sp, "Cooking").unwrap()).unwrap_err().downcast_ref::<SaidNo>().is_some());
    }

    #[test]
    fn a_speaker_with_no_way_to_delete_says_so() {
        let e = Speaker::delete_playlist(&crate::adapters::demo::DemoSpeaker::new(), "SQ:5").unwrap_err().to_string();
        assert!(e.contains("can't change its playlists"), "{e}");
    }
}
