//! Taking a room out of its group for a measurement and putting the group back.
//! The layout is remembered first; putting back checks what the speakers say,
//! so a group that is already whole is left alone.

use super::retry::retry;
use super::ports::Speaker;
use crate::domain::now::clean_text;
use crate::domain::Player;
use crate::R;

/// How the room was grouped before it left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// The room followed this room's group.
    Follows(Player),
    /// The room led its group; these rooms followed it.
    Leads(Vec<Player>),
}

fn cant_say(room: &str) -> Box<dyn std::error::Error + Send + Sync> {
    format!("Couldn't work out how {room} is grouped, so we can't put the group back afterwards. Check that it is on and on the same Wi-Fi, then try again.").into()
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
    let say = |e: &dyn std::fmt::Display| format!("Couldn't take {mine} out of its group ({e}). Check the Sonos app to see how it is grouped.");
    retry(|| sp.leave()).map_err(|e| say(&e))?;
    match sp.grouped_with() {
        Ok(mates) if mates.is_empty() => Ok(()),
        Ok(_) => Err(say(&"it stayed in the group")),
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
                Ok(format!("group back, {mine} plays with {theirs}"))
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
                Ok(format!("group back, {} play with {mine}", super::grouping::names(&members.iter().map(|m| m.room.clone()).collect::<Vec<_>>())))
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
    let (who, cmds) = parts(mine, layout, lost);
    format!("Couldn't put {who}. To join again, run: {cmds}, or use the join... menu in the window.")
}

/// Who is to be put back with whom, and the commands for it.
fn parts(mine: &str, layout: &Layout, lost: &[String]) -> (String, String) {
    match layout {
        Layout::Follows(lead) => {
            let theirs = clean_text(&lead.room);
            (format!("{mine} back with {theirs}"), join_command(mine, &theirs))
        }
        Layout::Leads(_) => {
            let cmds: Vec<String> = lost.iter().map(|r| join_command(r, mine)).collect();
            (format!("{} back with {mine}", super::grouping::names(lost)), cmds.join(" and "))
        }
    }
}

/// The commands that put the rooms back together, for the third Ctrl-C when we quit before the group is back.
/// A room that followed rejoins its coordinator; for a room that led, each member joins the room.
pub fn join_hint(mine: &str, layout: &Layout) -> String {
    let lost: Vec<String> = match layout {
        Layout::Follows(_) => Vec::new(),
        Layout::Leads(members) => members.iter().map(|m| clean_text(&m.room)).collect(),
    };
    let (_, cmds) = parts(mine, layout, &lost);
    format!("To join again, run: {cmds}")
}

/// The command that makes `room` join `other`.
fn join_command(room: &str, other: &str) -> String {
    format!("sonostune --room \"{room}\" group \"{other}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: "192.0.2.9".into(), uuid: uuid.into(), room: room.into() }
    }

    #[test]
    fn a_room_that_followed_is_told_to_join_its_coordinator() {
        // Office followed Kitchen, and Kitchen is the coordinator: not the first room named, not a mate
        let hint = join_hint("Office", &Layout::Follows(p("Kitchen", "RINCON_K")));
        assert_eq!(hint, "To join again, run: sonostune --room \"Office\" group \"Kitchen\"");
    }

    #[test]
    fn a_room_that_led_is_told_to_have_each_member_join_it() {
        let hint = join_hint("Living Room", &Layout::Leads(vec![p("Kitchen", "RINCON_K"), p("Office", "RINCON_O")]));
        assert_eq!(
            hint,
            "To join again, run: sonostune --room \"Kitchen\" group \"Living Room\" and sonostune --room \"Office\" group \"Living Room\""
        );
    }
}
