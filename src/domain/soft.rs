//! Soft alarms: an alarm made with `alarm add --soft` is kept on the speaker at the quietest volume (`START`), and
//! sonostune, while it runs, brings the volume up when the alarm starts to ring. What is kept here is only what the
//! climb needs: which alarm, which room, how loud it gets to and how long it takes. Never what the alarm plays.
//! Pure: nothing here talks to a speaker or a disk.

use std::time::Duration;

use super::alarm::Alarm;

/// The volume a soft alarm is kept at on the speaker. The climb starts here.
pub const START: u8 = 1;

/// One soft alarm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Soft {
    /// The alarm's number on the speaker.
    pub id: String,
    /// The room it rings in (its Sonos unit id).
    pub room: String,
    /// How loud it gets to, above `START` and up to 100.
    pub to: u8,
    /// How long the climb takes.
    pub length: Duration,
}

/// Is this alarm still the one we made: on, and at the quiet volume? An alarm that was turned off, or given another
/// volume in the Sonos app, is the person's now and is left alone.
pub fn is_ours(alarm: &Alarm) -> bool {
    alarm.enabled && alarm.volume_percent() == Some(START)
}

/// The text kept in the settings folder: one soft alarm per line, "id room to seconds".
pub fn to_text(list: &[Soft]) -> String {
    list.iter()
        .filter(|s| ok_word(&s.id) && ok_word(&s.room))
        .map(|s| format!("{} {} {} {}\n", s.id, s.room, s.to, s.length.as_secs()))
        .collect()
}

fn ok_word(w: &str) -> bool {
    !w.is_empty() && !w.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Read the text back. A line that does not read is dropped, never guessed at.
pub fn from_text(text: &str) -> Vec<Soft> {
    let mut out: Vec<Soft> = Vec::new();
    for line in text.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        let [id, room, to, secs] = p[..] else { continue };
        let (Ok(to), Ok(secs)) = (to.parse::<u8>(), secs.parse::<u64>()) else { continue };
        if !(START + 1..=100).contains(&to) || secs == 0 || secs > super::fade::MAX.as_secs() {
            continue;
        }
        if out.iter().any(|s| s.id == id && s.room == room) {
            continue;
        }
        out.push(Soft { id: id.into(), room: room.into(), to, length: Duration::from_secs(secs) });
    }
    out
}

/// The list with this soft alarm in it (replacing the one with the same alarm and room).
pub fn with(list: &[Soft], soft: Soft) -> Vec<Soft> {
    let mut out: Vec<Soft> = list.iter().filter(|s| !(s.id == soft.id && s.room == soft.room)).cloned().collect();
    out.push(soft);
    out
}

/// The list without the soft alarm with this number, in any room.
pub fn without(list: &[Soft], id: &str) -> Vec<Soft> {
    list.iter().filter(|s| s.id != id).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::alarm::{Recurrence, TimeOfDay};

    fn soft(id: &str, to: u8, mins: u64) -> Soft {
        Soft { id: id.into(), room: "RINCON_A".into(), to, length: Duration::from_secs(mins * 60) }
    }

    #[test]
    fn the_text_round_trips() {
        let list = vec![soft("14", 30, 10), soft("15", 100, 180)];
        assert_eq!(from_text(&to_text(&list)), list);
    }

    #[test]
    fn lines_that_do_not_read_are_dropped() {
        let text = "14 RINCON_A 30 600\nnonsense\n15 RINCON_A 1 600\n16 RINCON_A 101 600\n17 RINCON_A 30 0\n18 RINCON_A 30 99999\n19 RINCON_A x 600\n14 RINCON_A 40 60\n20 RINCON_A 30 600 extra\n";
        assert_eq!(from_text(text), vec![soft("14", 30, 10)], "a start volume or less, over 100, no time, too long, a repeat, extra words");
    }

    #[test]
    fn a_word_with_a_space_in_it_is_not_written() {
        let bad = Soft { id: "1 2".into(), ..soft("1", 30, 5) };
        assert_eq!(to_text(&[bad, soft("", 30, 5)]), "");
    }

    #[test]
    fn with_replaces_and_without_removes() {
        let list = with(&[soft("14", 30, 10)], soft("14", 50, 20));
        assert_eq!(list, vec![soft("14", 50, 20)]);
        assert!(without(&list, "14").is_empty());
        assert_eq!(without(&list, "15"), list);
    }

    #[test]
    fn an_alarm_is_ours_only_when_on_and_at_the_quiet_volume() {
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Daily, "RINCON_A", START);
        assert!(is_ours(&a));
        assert!(!is_ours(&a.with_enabled(false)));
        assert!(!is_ours(&Alarm { volume: "20".into(), ..a.clone() }));
        assert!(!is_ours(&Alarm { volume: "x".into(), ..a }));
    }
}
