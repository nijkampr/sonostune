//! Taking a room out of its group for a measurement and putting the group back.
//! The layout is remembered first; putting back checks what the speakers say,
//! so a group that is already whole is left alone.

use super::retry::retry;
use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::i18n::{list_and, msg};
use crate::R;

pub use crate::domain::note::Layout;

fn cant_say(room: &str) -> Box<dyn std::error::Error + Send + Sync> {
    msg!("regroup-cant-say", room = room).into()
}

/// Write down who the room plays with. `mates` are the names it reads as grouped with.
pub fn remember(sp: &dyn Speaker, mates: &[String]) -> R<Layout> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let rooms = sp.layout_rooms().map_err(|_| cant_say(&mine))?;
    let lead = sp.coordinator_of(&me.uuid).map_err(|_| cant_say(&mine))?;
    if lead != me.uuid {
        return rooms.iter().find(|p| p.uuid == lead).map(|p| Layout::Follows(p.clone())).ok_or_else(|| cant_say(&mine));
    }
    let mut members = Vec::new();
    for p in rooms.iter().filter(|p| p.uuid != me.uuid) {
        if sp.coordinator_of(&p.uuid).map_err(|_| cant_say(&mine))? == me.uuid {
            members.push(p.clone());
        }
    }
    // the rooms we found must be the rooms the speaker says it plays with, or we'd put back a different group
    if members.is_empty() || members.len() != mates.len() {
        return Err(cant_say(&mine));
    }
    Ok(Layout::Leads(members))
}

/// Take the room out of its group and check that it is alone.
pub fn take_out(sp: &dyn Speaker) -> R<()> {
    let mine = clean_text(&sp.player().room);
    let say = |e: &dyn std::fmt::Display| msg!("regroup-cant-take-out", room = mine.as_str(), why = e.to_string());
    retry(|| sp.leave()).map_err(|e| say(&e))?;
    match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => Ok(()),
        Ok(_) => Err(say(&msg!("regroup-stayed"))),
        Err(e) => Err(say(&e)),
    }
    .map_err(Into::into)
}

/// Put the room back as `layout` says, and check the result. Ok: what to tell the person. Err: what to do by hand.
pub fn put_back(sp: &dyn Speaker, layout: &Layout) -> Result<String, String> {
    let me = sp.player();
    let mine = clean_text(&me.room);
    let leads = |uuid: &str, lead: &str| sp.coordinator_of(uuid).is_ok_and(|c| c == lead);
    match layout {
        Layout::Follows(lead) => {
            let theirs = clean_text(&lead.room);
            if !leads(&me.uuid, &lead.uuid) {
                let _ = retry(|| sp.join(&lead.uuid));
            }
            if leads(&me.uuid, &lead.uuid) {
                Ok(msg!("regroup-back-follows", room = mine.as_str(), other = theirs.as_str()))
            } else {
                Err(by_hand(&mine, layout, &[]))
            }
        }
        Layout::Leads(members) => {
            let mut lost = Vec::new();
            for m in members {
                if !leads(&m.uuid, &me.uuid) {
                    let _ = retry(|| sp.join_room(m, &me.uuid));
                }
                if !leads(&m.uuid, &me.uuid) {
                    lost.push(clean_text(&m.room));
                }
            }
            if lost.is_empty() {
                Ok(msg!("regroup-back-leads", count = (members.len() as i64), rooms = super::grouping::names(&members.iter().map(|m| m.room.clone()).collect::<Vec<_>>()), room = mine.as_str()))
            } else {
                Err(by_hand(&mine, layout, &lost))
            }
        }
    }
}

/// What to say when the group is not back and we can't tell which rooms are (a crash in the joining).
pub fn join_again(sp: &dyn Speaker, layout: &Layout) -> String {
    let lost: Vec<String> = match layout {
        Layout::Follows(_) => Vec::new(),
        Layout::Leads(members) => members.iter().map(|m| clean_text(&m.room)).collect(),
    };
    by_hand(&clean_text(&sp.player().room), layout, &lost)
}

/// The rooms to join again and how, on the command line and in the window. `lost` is only read for a room that led.
fn by_hand(mine: &str, layout: &Layout, lost: &[String]) -> String {
    let commands = commands(mine, layout, lost);
    match layout {
        Layout::Follows(lead) => msg!("regroup-by-hand-follows", room = mine, other = clean_text(&lead.room), commands = commands),
        Layout::Leads(_) => msg!("regroup-by-hand-leads", rooms = super::grouping::names(lost), room = mine, commands = commands),
    }
}

/// The commands that put the rooms back together.
fn commands(mine: &str, layout: &Layout, lost: &[String]) -> String {
    match layout {
        Layout::Follows(lead) => join_command(mine, &clean_text(&lead.room)),
        Layout::Leads(_) => list_and(&lost.iter().map(|r| join_command(r, mine)).collect::<Vec<_>>()),
    }
}

/// The commands that put the rooms back together, for the third Ctrl-C when we quit before the group is back.
/// A room that followed rejoins its coordinator; for a room that led, each member joins the room.
pub fn join_hint(mine: &str, layout: &Layout) -> String {
    let lost: Vec<String> = match layout {
        Layout::Follows(_) => Vec::new(),
        Layout::Leads(members) => members.iter().map(|m| clean_text(&m.room)).collect(),
    };
    msg!("regroup-join-again", commands = commands(mine, layout, &lost))
}

/// The command that makes `room` join `other`.
fn join_command(room: &str, other: &str) -> String {
    format!("sonostune --room {} group {}", shell_word(room), shell_word(other))
}

/// A room name as one word of a command a person pastes. On Mac and Linux that is single quotes, in which a shell
/// reads nothing but the closing quote as more than text: each ' becomes '\'' . On Windows single quotes mean
/// nothing to cmd.exe, so it is double quotes there, with each " escaped the way the program reads its own
/// command line. PowerShell would still read $ and ` inside them: room names with those need typing by hand.
pub fn shell_word(name: &str) -> String {
    if cfg!(windows) {
        double_quoted(name)
    } else {
        single_quoted(name)
    }
}

/// A word for a command line a person pastes: as it is when a shell reads it as one plain word, else quoted the way
/// `shell_word` does for this system (names and ids can hold quotes, `$`, `&` and spaces).
pub fn quoted(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_./:%+=@,".contains(c)) { s.to_string() } else { shell_word(s) }
}

fn single_quoted(name: &str) -> String {
    format!("'{}'", name.replace('\'', "'\\''"))
}

fn double_quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Player;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    #[test]
    fn a_room_name_is_one_word_that_a_shell_reads_as_text() {
        assert_eq!(single_quoted("Living Room"), "'Living Room'");
        assert_eq!(single_quoted("Tom's Den"), r"'Tom'\''s Den'");
        assert_eq!(single_quoted(r#"The "Den" $HOME! `x` \"#), r#"'The "Den" $HOME! `x` \'"#, "inside single quotes only ' is special");
        assert_eq!(single_quoted("''"), r"''\'''\'''");
        assert_eq!(double_quoted("Living Room"), "\"Living Room\"");
        assert_eq!(double_quoted(r#"The "Den""#), r#""The \"Den\"""#);
        assert_eq!(double_quoted("Tom's Den!"), "\"Tom's Den!\"");
        assert_eq!(shell_word("Den"), if cfg!(windows) { "\"Den\"" } else { "'Den'" });
    }

    #[test]
    fn a_room_that_followed_is_told_to_join_its_coordinator() {
        // Office followed Kitchen, and Kitchen is the coordinator: not the first room named, not a mate
        let hint = join_hint("Office", &Layout::Follows(p("Kitchen", "RINCON_K")));
        assert_eq!(hint, format!("To join again, run: sonostune --room {} group {}", shell_word("Office"), shell_word("Kitchen")));
    }

    #[test]
    fn a_room_that_led_is_told_to_have_each_member_join_it() {
        let hint = join_hint("Living Room", &Layout::Leads(vec![p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]));
        assert_eq!(
            hint,
            format!("To join again, run: sonostune --room {k} group {l} and sonostune --room {o} group {l}", k = shell_word("Kitchen"), l = shell_word("Living Room"), o = shell_word("Office"))
        );
    }
}
