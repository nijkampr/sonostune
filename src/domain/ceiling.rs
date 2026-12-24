//! A volume ceiling for a room: the volume it may not stay above. Pure: the number a person types, the
//! rule for what a ceiling may do (only ever lower a volume) and the lines of the file that keeps them.

use super::now::clean_text;
use crate::i18n::msg;

/// Rooms kept at most. A house has a handful; this only stops a broken file from growing.
pub const MAX_KEPT: usize = 64;

/// The ceiling of one room. The room is kept by its unit id; the name is only for messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ceiling {
    pub uuid: String,
    pub room: String,
    /// The highest volume the room may have, 1 to 100.
    pub level: i64,
}

/// What a person typed: a volume from 1 to 100, or "off" for no ceiling (None).
pub fn parse(raw: &str) -> Result<Option<i64>, String> {
    let word = raw.trim().to_lowercase();
    if matches!(word.as_str(), "off" | "none" | "no") {
        return Ok(None);
    }
    match word.parse::<i64>() {
        Ok(n) if (1..=100).contains(&n) => Ok(Some(n)),
        _ => Err(msg!("ceiling-bad", raw = raw.trim())),
    }
}

/// The lower of two ceilings, where None is no ceiling.
pub fn lowest(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// A volume under a ceiling: never more than it, and never changed when it is under it. A ceiling only lowers.
pub fn capped(volume: i64, ceiling: Option<i64>) -> i64 {
    ceiling.map_or(volume, |c| volume.min(c))
}

/// The ceiling of the room with this unit id.
pub fn of(list: &[Ceiling], uuid: &str) -> Option<i64> {
    list.iter().find(|c| c.uuid == uuid).map(|c| c.level)
}

/// Would setting a ceiling for this room go over `MAX_KEPT`? Only a room that has none yet adds an entry.
pub fn full_for(list: &[Ceiling], uuid: &str) -> bool {
    list.len() >= MAX_KEPT && !list.iter().any(|c| c.uuid == uuid)
}

/// Why a ceilings file can't be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    /// This line (counted from 1) isn't a ceiling.
    Line(usize),
    /// More than `MAX_KEPT` rooms.
    TooMany,
}

/// The list with this room's ceiling set, or taken away with None. At most one entry per room. A caller checks `full_for`
/// first: a ceiling that would be the 65th is not added.
pub fn with(list: &[Ceiling], uuid: &str, room: &str, level: Option<i64>) -> Vec<Ceiling> {
    let mut out: Vec<Ceiling> = list.iter().filter(|c| c.uuid != uuid).cloned().collect();
    if let Some(level) = level {
        out.push(Ceiling { uuid: uuid.to_string(), room: clean_text(room), level: level.clamp(1, 100) });
    }
    out.truncate(MAX_KEPT);
    out
}

/// One line per room: the level, the unit id and the room's name, with tabs between.
pub fn to_text(list: &[Ceiling]) -> String {
    list.iter().map(|c| format!("{}\t{}\t{}\n", c.level, c.uuid, clean_text(&c.room).replace('\t', " "))).collect()
}

/// The list from the file. A line that can't be read is an error with its number (counted from 1, comments and
/// empty lines too), so a hand-edited level of 0 or 101 is never dropped without a word. A room named twice keeps its first line.
/// More than `MAX_KEPT` rooms is an error too, not a list that quietly loses the rest.
pub fn from_text(text: &str) -> Result<Vec<Ceiling>, Bad> {
    let mut out: Vec<Ceiling> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let (Some(level), Some(uuid)) = (parts.next(), parts.next()) else { return Err(Bad::Line(i + 1)) };
        let Some(level) = level.trim().parse::<i64>().ok().filter(|n| (1..=100).contains(n)) else { return Err(Bad::Line(i + 1)) };
        let uuid = uuid.trim();
        if uuid.is_empty() {
            return Err(Bad::Line(i + 1));
        }
        if out.iter().any(|c| c.uuid == uuid) {
            continue;
        }
        if out.len() >= MAX_KEPT {
            return Err(Bad::TooMany);
        }
        out.push(Ceiling { uuid: uuid.to_string(), room: clean_text(parts.next().unwrap_or("")), level });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_from_one_to_a_hundred_or_off_is_a_ceiling() {
        assert_eq!(parse("40").unwrap(), Some(40));
        assert_eq!(parse(" 1 ").unwrap(), Some(1));
        assert_eq!(parse("100").unwrap(), Some(100));
        for off in ["off", "OFF", "none", "no"] {
            assert_eq!(parse(off).unwrap(), None, "{off}");
        }
    }

    #[test]
    fn nonsense_is_refused_and_the_answer_says_what_to_type() {
        for bad in ["0", "101", "-5", "loud", "", "4.5", "40%"] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains("1 to 100") && e.contains("off"), "{bad}: {e}");
        }
    }

    #[test]
    fn a_ceiling_only_lowers() {
        assert_eq!(capped(55, Some(40)), 40);
        assert_eq!(capped(40, Some(40)), 40);
        assert_eq!(capped(12, Some(40)), 12, "a quiet volume is never raised to the ceiling");
        assert_eq!(capped(90, None), 90);
        assert_eq!(lowest(Some(40), Some(30)), Some(30));
        assert_eq!(lowest(Some(40), None), Some(40));
        assert_eq!(lowest(None, Some(30)), Some(30));
        assert_eq!(lowest(None, None), None);
    }

    #[test]
    fn a_room_has_one_ceiling_and_off_takes_it_away() {
        let one = with(&[], "RINCON_1", "Den", Some(40));
        let two = with(&one, "RINCON_2", "Kitchen", Some(30));
        assert_eq!((of(&two, "RINCON_1"), of(&two, "RINCON_2"), of(&two, "RINCON_3")), (Some(40), Some(30), None));
        let again = with(&two, "RINCON_1", "Den", Some(50));
        assert_eq!((again.len(), of(&again, "RINCON_1")), (2, Some(50)));
        let off = with(&again, "RINCON_1", "Den", None);
        assert_eq!((off.len(), of(&off, "RINCON_1")), (1, None));
        assert_eq!(with(&[], "RINCON_1", "Den", None), []);
    }

    #[test]
    fn the_file_round_trips_and_a_line_that_cannot_be_read_is_an_error_with_its_number() {
        let list = with(&with(&[], "RINCON_1", "Living Room", Some(40)), "RINCON_2", "Kid's room", Some(25));
        assert_eq!(to_text(&list), "40\tRINCON_1\tLiving Room\n25\tRINCON_2\tKid's room\n");
        assert_eq!(from_text(&to_text(&list)).unwrap(), list);
        assert_eq!(from_text("# mine\n\n30\tRINCON_6\n30\tRINCON_6\tAgain\n").unwrap().len(), 1, "a room named twice keeps its first line");
        for (bad, line) in [("garbage\n", 1), ("40\tRINCON_1\tA\n0\tRINCON_3\tX\n", 2), ("101\tRINCON_4\tX\n", 1), ("40\tRINCON_1\tA\n\nloud\tRINCON_5\tX\n", 3), ("30\t\tNo id\n", 1), ("-5\tRINCON_7\tX\n", 1)] {
            assert_eq!(from_text(bad), Err(Bad::Line(line)), "{bad:?}");
        }
    }

    #[test]
    fn a_ceiling_for_a_room_past_the_limit_is_not_added_and_a_file_past_it_is_an_error() {
        let full: Vec<Ceiling> = (0..MAX_KEPT).map(|i| Ceiling { uuid: format!("RINCON_{i}"), room: "R".into(), level: 10 }).collect();
        assert!(full_for(&full, "RINCON_NEW"));
        assert!(!full_for(&full, "RINCON_3"), "a room that has one already can change it");
        assert!(!full_for(&full[..MAX_KEPT - 1], "RINCON_NEW"));
        assert_eq!(of(&with(&full, "RINCON_3", "R", Some(30)), "RINCON_3"), Some(30));
        let text: String = (0..MAX_KEPT + 1).map(|i| format!("30\tRINCON_{i}\tR\n")).collect();
        assert_eq!(from_text(&text), Err(Bad::TooMany));
        assert_eq!(from_text(&text.lines().take(MAX_KEPT).collect::<Vec<_>>().join("\n")).unwrap().len(), MAX_KEPT);
    }
}
