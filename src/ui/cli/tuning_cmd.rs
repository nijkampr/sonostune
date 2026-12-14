//! `tuning watch`: listen while Trueplay runs in the Sonos app.

use super::*;
use crate::app::tuning_watch::{self, hms, Ended, Happened, Plan, Unit};
use crate::adapters::upnp::Roaming;
use crate::domain::tuning::Role;

/// Listen to the room's main speaker and each speaker bonded to it until Ctrl-C or the time is up, and keep what they
/// announce about the room tuning in a file. Reads only: no call that changes a speaker is made, and nothing plays.
pub(super) fn watch_cmd(room: Option<&str>, for_a_while: Option<&str>) -> R<()> {
    // every error this command can print goes through here: no speaker address is ever shown
    watch_run(room, for_a_while).map_err(tuning_watch::without_addresses)
}

fn watch_run(room: Option<&str>, for_a_while: Option<&str>) -> R<()> {
    // the length is read before anything is looked for on the network
    let limit = for_a_while.map(crate::domain::hold::parse).transpose()?;
    crate::adapters::demo::refuse()?;
    // not `speaker`: that puts a speaker back first when an earlier run left a note, and that is a change
    let sp = speaker_without_recovery(room)?;
    let player = sp.player().clone();
    let name = clean_text(&player.room);
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, presses) = (stop.clone(), std::sync::atomic::AtomicU8::new(0));
    // Ctrl-C, SIGTERM and SIGHUP: every speaker is told we are done before it ends. A second press quits at once.
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-events-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-events-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}", msg!("cli-tuning-watch-start", room = name.as_str()));
    let bonded = match crate::adapters::upnp::discovery::topology(&player.address) {
        Ok(layout) => crate::adapters::upnp::discovery::bonded_in(&layout, &player.uuid),
        Err(e) => {
            say_err(&msg!("cli-tuning-watch-no-bonded", room = name.as_str(), why = tuning_watch::hide_addresses(&e.to_string())));
            Vec::new()
        }
    };
    // each unit can be found again at a new address if it is lost for a while; the main one is asked for the layout first
    let peers: Vec<String> = std::iter::once(player.address.clone()).chain(bonded.iter().map(|b| b.address.clone())).collect();
    let main = Roaming::new(player.clone(), peers.clone());
    let others: Vec<Roaming> = bonded.iter().map(|b| Roaming::new(Player::new(&b.address, &b.uuid, &player.room), peers.clone())).collect();
    let mut units = vec![Unit { role: Role::Main, events: &main, speaker: &main }];
    units.extend(bonded.iter().zip(&others).map(|(b, r)| Unit { role: b.role, events: r, speaker: r }));
    let now = crate::app::tuning_watch::system_unix();
    let store = FileStore::open();
    let done = tuning_watch::watch(&units, &store, now, &player.room, Plan::new(limit), &stop, &mut |at, happened| {
        let text = happened.text();
        // the line that says to start has no time in front of it
        let shown = if matches!(happened, Happened::Ready { .. }) { text } else { format!("  {}", msg!("cli-events-line", time = hms(at), what = text)) };
        if !try_say_line(&shown) {
            // nobody reads any more (a closed pipe): finish quietly
            stop.store(true, Ordering::SeqCst);
        }
    })?;
    println!();
    println!("{}", if done.ended == Ended::TimeUp { msg!("tuning-watch-time-up", time = hms(done.elapsed)) } else { msg!("tuning-watch-stopped", time = hms(done.elapsed)) });
    for u in &done.units {
        println!(
            "{}",
            if u.heard {
                msg!("tuning-watch-unit-got", speaker = u.speaker.as_str(), notices = (u.notices as i64), changes = (u.values as i64))
            } else if u.refused {
                msg!("tuning-watch-unit-asked", speaker = u.speaker.as_str(), changes = (u.values as i64))
            } else {
                msg!("tuning-watch-unit-silent", speaker = u.speaker.as_str())
            }
        );
        if !u.others.is_empty() {
            let names = crate::i18n::list_comma(&u.others.iter().map(|n| clean_text(n)).collect::<Vec<_>>());
            println!("{}", msg!("tuning-watch-unit-others", speaker = u.speaker.as_str(), names = names, link = "https://github.com/nijkampr/sonostune/issues/271"));
        }
    }
    println!("{}", if done.tuning_came_in() { msg!("tuning-watch-got-tuning") } else { msg!("tuning-watch-got-nothing") });
    println!("{}", msg!("tuning-watch-file", file = done.path.display().to_string()));
    keep_unsaved(&done.unsaved, now);
    Ok(())
}

/// What the watch file never took (the disk was full, the folder was gone): a file in the current folder, and when that
/// fails too the text itself, so nothing is lost. It holds tuning values and names, never a notice.
fn keep_unsaved(unsaved: &str, now: u64) {
    if unsaved.is_empty() {
        return;
    }
    let copy = std::path::PathBuf::from(format!("sonostune-watch-unsaved-{}.txt", crate::domain::tuning::stamp(now)));
    match crate::adapters::store::save_new_file(&copy, unsaved) {
        Ok(()) => println!("{}", msg!("cli-tuning-watch-unsaved-copy", copy = copy.display().to_string())),
        Err(e) => {
            println!("{}", tuning_watch::hide_addresses(&e.to_string()));
            println!("{}", msg!("cli-tuning-watch-unsaved-shown"));
            println!("{unsaved}");
        }
    }
}
