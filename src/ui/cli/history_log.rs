//! The history of what played.

use super::*;

/// `history`: look, switch on or off, empty, or save to a file. None of it touches a speaker.
pub(super) fn history_cmd(store: &FileStore, cmd: HistoryCmd) -> R<()> {
    use crate::app::history as hist;
    match cmd {
        HistoryCmd::Show { words, limit } => {
            let query = words.join(" ");
            let found = hist::find(store, &query, limit)?;
            if found.entries.is_empty() {
                println!("{}", found.nothing(&query));
                return Ok(());
            }
            let offset = crate::adapters::clock::local_offset();
            for e in &found.entries {
                println!("  {}", e.text(offset));
            }
            if let Some(more) = found.more() {
                println!("\n  {more}");
            }
        }
        HistoryCmd::On => println!("{}", hist::switch(store, true)?),
        HistoryCmd::Off => println!("{}", hist::switch(store, false)?),
        HistoryCmd::Clear => println!("{}", hist::clear(store)?),
        HistoryCmd::Export { file } => println!("{}", history_export(store, &file)?),
        // handled before this: it needs a speaker
        HistoryCmd::Record => unreachable!("history record is started by run"),
    }
    Ok(())
}

/// Save the whole history to a new file. A file that is there is never replaced.
pub(super) fn history_export(store: &FileStore, file: &std::path::Path) -> R<String> {
    let (csv, count) = crate::app::history::export_text(store)?;
    crate::adapters::store::save_new_file(file, &csv)?;
    Ok(crate::app::history::exported(count, &file.display().to_string()))
}

/// `history record`: keep what this room plays until Ctrl-C. Reads only: nothing on the speaker changes. It asks the
/// store whether the history is on for every song, so `history off` from another window stops the writing at once.
pub(super) fn history_record(room: Option<&str>) -> R<()> {
    use crate::app::history::Recorder;
    let store = FileStore::open();
    if !store.history_enabled() {
        return Err(msg!("cli-history-record-off", command = "sonostune history on").into());
    }
    let sp = speaker(room)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-events-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-events-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let name = clean_text(&sp.player().room);
    println!("{}", msg!("cli-history-recording", room = name.as_str()));
    let prefix = ours(&sp);
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    let plan = events::Plan { tick: Duration::from_millis(250), fast: Duration::from_secs(2), gap: Duration::from_millis(250), initial: true };
    let (mut recorder, mut failed) = (Recorder::new(), false);
    events::run(
        &sp,
        prefix.as_deref(),
        &mut watcher,
        &stop,
        plan,
        &mut |c, _| {
            // a change only says that something changed. The source, the state and the track of a station arrive one
            // by one, so what plays is read whole each time, and only its words are kept
            if !matches!(c, Change::Source(_) | Change::State(_) | Change::Track { .. }) {
                return true;
            }
            match recorder.observe_speaker(&store, &sp, prefix.as_deref(), crate::app::recover::unix_now()) {
                Ok(_) => failed = false,
                // said once, until a song is kept again
                Err(e) if !std::mem::replace(&mut failed, true) => say_err(&failure_lines(&*e)),
                Err(_) => {}
            }
            true
        },
        &mut |note| say_err(&note),
    )
}
