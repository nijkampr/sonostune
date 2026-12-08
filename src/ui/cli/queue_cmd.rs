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

pub(super) fn queue_speaker(room: Option<&str>) -> R<UpnpSpeaker> {
    let (sp, note) = queue_target(room)?;
    if let Some(note) = note {
        println!("{note}");
    }
    Ok(sp)
}

pub(super) fn queue_command(room: Option<&str>, plan: QueuePlan) -> R<()> {
    let sp = queue_speaker(room)?;
    match plan {
        QueuePlan::List => print!("{}", queue_table(&queue_edit::read(&sp)?)),
        QueuePlan::Play(n) => println!("{}", queue_edit::play(&sp, &queue_edit::read(&sp)?, n)?),
        // what goes is shown and asked about first; the speaker also checks the queue is the one we read
        QueuePlan::Remove { block, yes, expect } => {
            let snap = queue_edit::read(&sp)?;
            let question = queue_edit::remove_question(&snap, block)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, block.first, t)?;
            }
            if yes || ask(&question)? {
                println!("{}", queue_edit::remove(&sp, &snap, block)?);
            } else {
                declined();
            }
        }
        QueuePlan::Move { from, to, yes, expect } => {
            let snap = queue_edit::read(&sp)?;
            let question = queue_edit::move_question(&snap, from, to)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, from, t)?;
            }
            if yes || ask(&question)? {
                println!("{}", queue_edit::move_track(&sp, &snap, from, to)?);
            } else {
                declined();
            }
        }
        QueuePlan::Save { name, yes } => match queue_edit::save_checked(&sp, &clean_text(&sp.player().room), &name, yes)? {
            queue_edit::Saved::Done(said) => println!("{said}"),
            queue_edit::Saved::NameTaken(question) => {
                if ask(&question)? {
                    if let queue_edit::Saved::Done(said) = queue_edit::save_checked(&sp, &clean_text(&sp.player().room), &name, true)? {
                        println!("{said}");
                    }
                } else {
                    declined();
                }
            }
        },
        QueuePlan::Clear { yes } => {
            let e = queue_edit::emptying(&sp)?;
            if e.tracks == 0 {
                println!("{}", msg!("cli-queue-already-empty", room = e.room.as_str()));
            } else if yes || ask(&e.question())? {
                println!("{}", queue_edit::clear(&sp, &e.room)?);
            } else {
                declined();
            }
        }
    }
    Ok(())
}

/// The question was answered with no.
pub(super) fn declined() {
    println!("{}", msg!("cli-nothing-changed"));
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
