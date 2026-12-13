//! What the background service could not put back, kept until a person has seen it. On a Mac and on Windows the service's
//! own output goes nowhere, so a message it says there reaches nobody.
//!
//! An entry holds facts, not text: which room, what happened, when, and the names of what stayed changed. The words are
//! made when it is shown. It never holds account data or a notice, and the list is short: one entry per room and kind,
//! a few rooms, and old ones go.

/// The most entries kept. The oldest go first.
pub const MAX: usize = 12;

/// How long an entry stays when nobody looks at it: a month. Whatever it told is not news by then.
pub const KEEP: u64 = 30 * 24 * 3600;

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The note was older than a day: nothing was written, because the sound may have been changed on purpose since.
    TooOld,
    /// The note could not be used (damaged or from a newer version): it was taken away and nothing was written.
    Unusable,
    /// Another speaker answers at the room's address, so nothing is written there, and the new address was not found.
    Moved,
}

impl Why {
    fn key(self) -> &'static str {
        match self {
            Why::TooOld => "old",
            Why::Unusable => "unusable",
            Why::Moved => "moved",
        }
    }

    fn from_key(key: &str) -> Option<Why> {
        [Why::TooOld, Why::Unusable, Why::Moved].into_iter().find(|w| w.key() == key)
    }
}

/// One thing the service could not put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// The room's unit id.
    pub uuid: String,
    /// The room's name, as it was then.
    pub room: String,
    pub why: Why,
    /// When it was noticed (seconds since 1970).
    pub at: u64,
    /// How old the note was (seconds), for `TooOld`; 0 otherwise.
    pub age: u64,
    /// What stayed changed, in words (the settings' names), for `TooOld`; empty otherwise.
    pub held: String,
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

impl Left {
    pub fn new(uuid: &str, room: &str, why: Why, at: u64, age: u64, held: &str) -> Left {
        Left { uuid: clean(uuid, 80), room: clean(room, 80), why, at, age, held: clean(held, 300) }
    }

    fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}\t{}\t{}\n", self.uuid, self.room, self.why.key(), self.at, self.age, self.held)
    }

    fn parse(line: &str) -> Option<Left> {
        let mut f = line.split('\t');
        let (uuid, room, why, at, age, held) = (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
        if f.next().is_some() || uuid.is_empty() {
            return None;
        }
        Some(Left::new(uuid, room, Why::from_key(why)?, at.parse().ok()?, age.parse().ok()?, held))
    }
}

/// The entries in a file's text. A line that does not read is skipped, not trusted.
pub fn from_text(text: &str) -> Vec<Left> {
    text.lines().filter_map(Left::parse).take(MAX).collect()
}

/// The text of a list, for the file.
pub fn to_text(list: &[Left]) -> String {
    list.iter().map(Left::line).collect()
}

/// `new` added to `list`: it replaces the entry of the same room and kind, old entries go, and only the newest `MAX` stay.
pub fn add(mut list: Vec<Left>, new: Left, now: u64) -> Vec<Left> {
    list.retain(|l| !(l.uuid == new.uuid && l.why == new.why) && now.saturating_sub(l.at) <= KEEP);
    list.push(new);
    let extra = list.len().saturating_sub(MAX);
    list.drain(..extra);
    list
}

/// `list` without the entries in `seen` (compared whole, so one that was added after they were read stays).
pub fn without(list: Vec<Left>, seen: &[Left]) -> Vec<Left> {
    list.into_iter().filter(|l| !seen.contains(l)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(uuid: &str, why: Why, at: u64) -> Left {
        Left::new(uuid, "Den", why, at, 0, "")
    }

    #[test]
    fn an_entry_goes_through_the_file_text_and_back_and_holds_no_line_breaks_or_tabs() {
        let l = Left::new("RINCON_A", "Den\n\tRoom", Why::TooOld, 5, 90_000, "volume, night\tmode");
        let back = from_text(&to_text(std::slice::from_ref(&l)));
        assert_eq!(back, vec![l]);
        assert!(!back[0].room.contains(['\n', '\t']) && !back[0].held.contains(['\n', '\t']));
    }

    #[test]
    fn lines_that_do_not_read_are_skipped() {
        let text = format!("garbage\nRINCON_A\tDen\tnope\t1\t0\t\n{}", to_text(&[left("RINCON_B", Why::Moved, 1)]));
        assert_eq!(from_text(&text).len(), 1);
    }

    #[test]
    fn one_entry_per_room_and_kind_a_short_list_and_old_ones_go() {
        let now = 10_000_000;
        let mut list = add(Vec::new(), left("A", Why::TooOld, now - 100), now);
        list = add(list, left("A", Why::TooOld, now), now);
        assert_eq!(list.len(), 1, "the same room and kind replaces");
        list = add(list, left("A", Why::Moved, now), now);
        assert_eq!(list.len(), 2, "another kind is another entry");
        for i in 0..40 {
            list = add(list, left(&format!("R{i}"), Why::TooOld, now), now);
        }
        assert_eq!(list.len(), MAX);
        assert!(list.iter().any(|l| l.uuid == "R39") && !list.iter().any(|l| l.uuid == "A"), "the newest stay");
        let list = add(list, left("Z", Why::TooOld, now + KEEP + 1), now + KEEP + 1);
        assert_eq!(list.len(), 1, "a month later the rest is gone");
    }

    #[test]
    fn only_what_was_seen_is_taken_away() {
        let (a, b) = (left("A", Why::TooOld, 1), left("B", Why::TooOld, 2));
        assert_eq!(without(vec![a.clone(), b.clone()], std::slice::from_ref(&a)), vec![b]);
        let newer = Left { at: 9, ..a.clone() };
        assert_eq!(without(vec![newer.clone()], std::slice::from_ref(&a)), vec![newer], "an entry that changed since is not taken");
    }
}
