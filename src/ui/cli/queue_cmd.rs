//! The queue on the command line.

use super::*;

/// What a `queue` command asks for, read before the speaker is asked anything.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum QueuePlan {
    List,
    Play(usize),
    Remove { block: Block, yes: bool, expect: Option<String> },
    Move { from: usize, to: usize, yes: bool, expect: Option<String> },
    Clear { yes: bool },
    Save { name: String, yes: bool },
}

pub(super) fn queue_plan(action: QueueCmd) -> R<QueuePlan> {
    Ok(match action {
        QueueCmd::List => QueuePlan::List,
        QueueCmd::Play { number } => QueuePlan::Play(pq::parse_number(&number)?),
        QueueCmd::Remove { tracks, yes, expect } => QueuePlan::Remove { block: pq::parse_block(&tracks)?, yes, expect },
        QueueCmd::Move { words, yes, expect } => {
            let (from, to) = pq::parse_move(&words)?;
            QueuePlan::Move { from, to, yes, expect }
        }
        QueueCmd::Clear { yes } => QueuePlan::Clear { yes },
        QueueCmd::Save { name, yes } => {
            let name = clean_text(&name.join(" "));
            if name.is_empty() {
                return Err(msg!("cli-queue-name", example = "sonostune queue save \"Friday night\"").into());
            }
            QueuePlan::Save { name, yes }
        }
    })
}

/// The speaker whose queue it is: this room's, or the room that leads its group, and what to say when it is the leader's.
pub(super) fn queue_target(room: Option<&str>) -> R<(UpnpSpeaker, Option<String>)> {
    let sp = speaker(room)?;
    let t = queue_edit::target(&UpnpNetwork, &sp)?;
    Ok(match t.note {
        None => (sp, None),
        Some(note) => (UpnpSpeaker::new(t.player), Some(note)),
    })
}

pub(super) fn queue_command(room: Option<&str>, plan: QueuePlan) -> R<()> {
    let (sp, note) = queue_target(room)?;
    if let Some(note) = note {
        println!("{note}");
    }
    match plan {
        QueuePlan::List => print!("{}", queue_table(&queue_edit::read(&sp)?)),
        plan => queue_run(&sp, plan, &ask_on_terminal)?.show(&|line| line.to_string()),
    }
    Ok(())
}

/// A `queue` command that changes something, as JSON: the same work, the answer as one line, and no question: what would be asked
/// needs `--yes`. The note about whose queue it is goes in the answer.
pub(super) fn json_queue(room: Option<&str>, plan: QueuePlan) -> R<String> {
    let (sp, note) = queue_target(room)?;
    json_queue_on(&sp, note, plan)
}

/// [json_queue] once the speaker whose queue it is, and the note about that, are known.
pub(super) fn json_queue_on(sp: &dyn QueueSpeaker, note: Option<String>, plan: QueuePlan) -> R<String> {
    json_run(|say, ask| {
        if let Some(note) = &note {
            say(note);
        }
        queue_run(sp, plan, ask)
    })
}

/// Change the queue of `sp` (the room whose queue it is). What goes is shown and asked about first (`ask`, unless `--yes`); the
/// speaker also checks the queue is the one we read. A "no" changes nothing.
pub(super) fn queue_run(sp: &dyn QueueSpeaker, plan: QueuePlan, ask: Ask) -> R<Placed> {
    let room = clean_text(&sp.player().room);
    let declined = || Placed::new(&room, msg!("cli-nothing-changed"));
    Ok(match plan {
        QueuePlan::List => unreachable!("the list is shown, it changes nothing"),
        QueuePlan::Play(n) => {
            let snap = queue_edit::read(sp)?;
            let said = queue_edit::play(sp, &snap, n)?;
            Placed::new(&room, said).title(&snap.tracks[n - 1].title).position(n)
        }
        QueuePlan::Remove { block, yes, expect } => {
            let snap = queue_edit::read(sp)?;
            let notice = queue_edit::remove_notice(&snap, block)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, block.first, t)?;
            }
            if !yes && !ask(&notice, &queue_edit::ask_about(&notice))? {
                return Ok(declined());
            }
            Placed::new(&room, queue_edit::remove(sp, &snap, block)?).tracks(block.count()).position(block.first)
        }
        QueuePlan::Move { from, to, yes, expect } => {
            let snap = queue_edit::read(sp)?;
            let notice = queue_edit::move_notice(&snap, from, to)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, from, t)?;
            }
            if !yes && !ask(&notice, &queue_edit::ask_about(&notice))? {
                return Ok(declined());
            }
            Placed::new(&room, queue_edit::move_track(sp, &snap, from, to)?).position(to)
        }
        QueuePlan::Save { name, yes } => {
            let said = match queue_edit::save_checked(sp, &room, &name, yes)? {
                queue_edit::Saved::Done(said) => said,
                queue_edit::Saved::NameTaken(notice) => {
                    if !ask(&notice, &queue_edit::ask_about(&notice))? {
                        return Ok(declined());
                    }
                    match queue_edit::save_checked(sp, &room, &name, true)? {
                        queue_edit::Saved::Done(said) => said,
                        // it was told to save anyway, so this can't come back; if it ever does, nothing was saved and that is an error
                        queue_edit::Saved::NameTaken(notice) => return Err(notice.into()),
                    }
                }
            };
            Placed::new(&room, said).title(&name)
        }
        QueuePlan::Clear { yes } => {
            let e = queue_edit::emptying(sp)?;
            if e.tracks == 0 {
                return Ok(Placed::new(&room, msg!("cli-queue-already-empty", room = e.room.as_str())).tracks(0));
            }
            if !yes && !ask(&e.notice(), &e.question())? {
                return Ok(declined());
            }
            Placed::new(&room, queue_edit::clear(sp, &e.room)?).tracks(e.tracks)
        }
    })
}

/// The queue as lines of text: the number, a marker on the track that plays, the track and its length.
pub(super) fn queue_table(s: &Snapshot) -> String {
    if s.tracks.is_empty() {
        return format!("{}\n{}\n", msg!("cli-queue-is-empty", room = s.room.as_str()), msg!("cli-queue-put-songs", command = "sonostune play <folder> --queue"));
    }
    let w = s.tracks.len().to_string().len();
    let mut out = format!("  {}\n\n", msg!("cli-queue-head", room = s.room.as_str(), tracks = pq::tracks(s.tracks.len())));
    for (i, t) in s.tracks.iter().enumerate() {
        let mark = if s.current == Some(i + 1) { '>' } else { ' ' };
        let len = pq::length(t);
        let len = if len.is_empty() { len } else { format!("  {len}") };
        out += &format!("{mark} {:>w$}  {}{len}\n", i + 1, pq::label(t));
    }
    if s.current.is_some() {
        out += &format!("\n  {}", msg!("cli-queue-marker"));
    }
    out += &format!("\n  {}\n", msg!("cli-queue-change", command = "sonostune queue play <number>, remove <number or 3-5>, move <number> to <place>, clear, save <name>"));
    out
}
