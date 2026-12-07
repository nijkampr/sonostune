//! Which rooms come first: the ones you pinned, in the order you pinned them,
//! then the rest from A to Z. Names are matched without regard to case.

use super::Player;

/// Do these two names mean the same room? Capitals don't matter, for any letter (É and é match).
pub fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Can this room name be kept in the pinned file? Not when it is empty or has hidden characters.
pub fn can_pin(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

/// Is this room in the pinned list?
pub fn is_pinned(pinned: &[String], room: &str) -> bool {
    pinned.iter().any(|p| same(p, room))
}

/// The rooms in the order to show them. A pinned name that matches no room (the
/// speaker may be switched off) is left out here but stays in the list.
pub fn order(mut found: Vec<Player>, pinned: &[String]) -> Vec<Player> {
    // the sort is stable, so rooms with the same name keep the order they were found in
    found.sort_by_key(|p| {
        let rank = pinned.iter().position(|n| same(n, &p.room));
        (rank.is_none(), rank, p.room.to_lowercase())
    });
    found
}

/// The list with this room added at the end. None when it is already there.
pub fn with_pin(pinned: &[String], room: &str) -> Option<Vec<String>> {
    if is_pinned(pinned, room) {
        return None;
    }
    let mut list = pinned.to_vec();
    list.push(room.trim().to_string());
    Some(list)
}

/// The list without this room. None when it wasn't there.
pub fn without_pin(pinned: &[String], room: &str) -> Option<Vec<String>> {
    if !is_pinned(pinned, room) {
        return None;
    }
    Some(pinned.iter().filter(|p| !same(p, room)).cloned().collect())
}

/// The pinned list as a text file: one room name per line.
pub fn to_text(pinned: &[String]) -> String {
    pinned.iter().map(|n| format!("{n}\n")).collect()
}

/// Read the text file back. Empty lines, names with hidden characters and a name
/// that comes twice are left out, so any text reads as some list.
pub fn from_text(text: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    // Notepad saves a byte order mark at the start of a text file
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.lines().map(str::trim).filter(|l| can_pin(l)) {
        if !is_pinned(&list, line) {
            list.push(line.to_string());
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(room: &str) -> Player {
        Player { address: format!("192.0.2.{}", room.len()), uuid: format!("RINCON_{room}"), room: room.into() }
    }

    fn names(v: &[Player]) -> Vec<&str> {
        v.iter().map(|p| p.room.as_str()).collect()
    }

    fn list(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn nothing_pinned_is_a_to_z_without_regard_to_case() {
        let found = vec![p("kitchen"), p("Den"), p("Bedroom"), p("attic")];
        assert_eq!(names(&order(found, &[])), ["attic", "Bedroom", "Den", "kitchen"]);
    }

    #[test]
    fn pinned_rooms_come_first_in_the_order_they_were_pinned() {
        let found = vec![p("Bedroom"), p("Den"), p("Kitchen"), p("Office")];
        assert_eq!(names(&order(found, &list(&["Office", "Den"]))), ["Office", "Den", "Bedroom", "Kitchen"]);
    }

    #[test]
    fn a_pinned_room_that_is_not_there_does_not_show_and_does_not_move_the_others() {
        let found = vec![p("Bedroom"), p("Den")];
        assert_eq!(names(&order(found, &list(&["Garage", "Den"]))), ["Den", "Bedroom"]);
    }

    #[test]
    fn pins_match_without_regard_to_case_or_spaces_around() {
        let found = vec![p("Bedroom"), p("Living Room")];
        assert_eq!(names(&order(found, &list(&[" living room "]))), ["Living Room", "Bedroom"]);
        assert!(is_pinned(&list(&["Den"]), "DEN"));
        assert!(!is_pinned(&list(&["Den"]), "Den 2"));
    }

    #[test]
    fn names_with_accents_match_in_either_case() {
        let found = vec![p("Bedroom"), p("école")];
        assert_eq!(names(&order(found, &list(&["ÉCOLE"]))), ["école", "Bedroom"]);
        assert!(same("ÉCOLE", " école "));
        assert!(is_pinned(&list(&["Zoë"]), "ZOË"));
    }

    #[test]
    fn only_a_plain_name_can_be_pinned() {
        assert!(can_pin("Living Room"));
        assert!(!can_pin("  ") && !can_pin("") && !can_pin("Kit\x1b[2Jchen") && !can_pin("a\nb"));
    }

    #[test]
    fn pinning_adds_at_the_end_and_unpinning_takes_out() {
        let one = list(&["Den"]);
        assert_eq!(with_pin(&one, " Kitchen "), Some(list(&["Den", "Kitchen"])));
        assert_eq!(with_pin(&one, "den"), None, "already pinned");
        assert_eq!(without_pin(&list(&["Den", "Kitchen"]), "DEN"), Some(list(&["Kitchen"])));
        assert_eq!(without_pin(&one, "Kitchen"), None, "was not pinned");
    }

    #[test]
    fn the_text_file_round_trips_and_any_text_reads_as_some_list() {
        let l = list(&["Den", "Living Room"]);
        assert_eq!(from_text(&to_text(&l)), l);
        assert_eq!(from_text(""), Vec::<String>::new());
        assert_eq!(from_text("\u{feff}Den\nKitchen\n"), list(&["Den", "Kitchen"]), "a byte order mark is not part of the first name");
        assert_eq!(from_text("Den\n\u{feff}Kitchen\n").len(), 2, "only one at the very start is a mark");
        assert_eq!(from_text("Den\n\n  \nden\nKit\x1b[2Jchen\r\n Office \n"), list(&["Den", "Office"]), "blank, repeated and hidden-character lines are left out");
    }
}
