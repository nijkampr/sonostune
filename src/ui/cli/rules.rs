//! The rules that change the sound by themselves, and the volume ceiling.

use super::*;

pub(super) fn auto_list(room: Option<&str>, store: &FileStore) -> R<()> {
    let file = store.load_auto()?;
    if file.rules.is_empty() && file.unread.is_empty() {
        println!("{}", msg!("cli-auto-none", command = "sonostune auto add tv 22:00-07:00 Late"));
        return Ok(());
    }
    let caps = list_caps(room, store);
    for line in auto::list(&file, caps.as_ref()) {
        println!("  {line}");
    }
    println!("\n  {}", msg!("cli-auto-list-footer", run = "sonostune auto", remove = "sonostune auto remove <number>"));
    Ok(())
}

/// What a person is told when another sonostune has the room: when that is the background service, it says so and how to
/// pause it, otherwise `other`.
pub(super) fn held_elsewhere(store: &FileStore, sp: &UpnpSpeaker, other: String) -> String {
    if crate::app::service::running(store) {
        crate::app::service::keeps_room(&clean_text(&sp.player().room))
    } else {
        other
    }
}

/// `auto`: follow the rules in the foreground until Ctrl-C.
pub(super) fn auto_run(room: Option<&str>, store: &FileStore) -> R<()> {
    let file = store.load_auto()?;
    if file.rules.is_empty() {
        return Err(msg!("cli-auto-none-run", command = "sonostune auto add tv 22:00-07:00 Late").into());
    }
    let sp = speaker(room)?;
    // one loop per room on this computer: held until the sound is back, except while a fade or an announcement has the room
    let lock = match store.lock_auto(&sp.player().uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(auto::busy_here().into()),
        LockOutcome::HeldElsewhere => return Err(held_elsewhere(store, &sp, auto::already_running(&clean_text(&sp.player().room))).into()),
    };
    let room_name = clean_text(&sp.player().room);
    let lease = crate::app::lease::Lease::new(store, &sp.player().uuid, lock).with_waiting(|| eprintln!("{}", msg!("cli-waiting-for-job", room = room_name.as_str())));
    let caps = sp.read().ok().map(|st| st.caps);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): all of them end it the same way
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-auto-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-auto-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-auto-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}", msg!("cli-auto-header", room = clean_text(&sp.player().room)));
    for line in auto::list(&file, caps.as_ref()) {
        println!("  {line}");
    }
    println!("{}\n", msg!("cli-auto-intro"));
    let wall = LocalWall::new();
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    let env = auto::Env { sp: &sp, store, wall: &wall, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(250), gated: false, window: false, switched: None, lease: Some(&lease) };
    let res = auto::run(&env, &mut watcher, &mut |m| {
        let now = auto::Wall::minute(&wall);
        // a closed pipe must not end the loop before the sound is put back
        let _ = writeln!(std::io::stdout(), "  {:02}:{:02}  {m}", now / 60, now % 60);
    });
    watcher.finish();
    res
}

/// `ceiling watch`: keep the volume ceilings in the foreground until Ctrl-C. Nothing is put back on the way out:
/// the only change it makes is turning a volume down, and that stays.
pub(super) fn ceiling_watch(room: Option<&str>, store: &FileStore) -> R<()> {
    let kept = ceiling::show(store).and_then(|shown| ceiling::all(store).map(|l| (shown, l.is_empty())))?;
    if kept.1 {
        return Err(msg!("cli-ceiling-none-run", command = "sonostune ceiling 40").into());
    }
    let sp = speaker(room)?;
    // one loop per room on this computer, the same lock the automatic profiles use (they keep the ceilings too): two
    // of them looking at one room would only get in each other's way
    let lock = match store.lock_auto(&sp.player().uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(auto::busy_here().into()),
        LockOutcome::HeldElsewhere => return Err(held_elsewhere(store, &sp, msg!("cli-ceiling-already-running", room = clean_text(&sp.player().room))).into()),
    };
    let room_name = clean_text(&sp.player().room);
    let lease = crate::app::lease::Lease::new(store, &sp.player().uuid, lock).with_waiting(|| eprintln!("{}", msg!("cli-waiting-for-job", room = room_name.as_str())));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    if let Err(e) = ctrlc::set_handler(move || {
        stop_signal(&flag, &presses);
        eprintln!("\n{}", msg!("cli-ceiling-stopping"));
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}\n{}\n", kept.0, msg!("cli-ceiling-intro"));
    let wall = LocalWall::new();
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    ceiling::run(&sp, store, &stop, Duration::from_millis(250), &mut watcher, Some(&lease), &mut |m| {
        let now = auto::Wall::minute(&wall);
        // a closed pipe must not end the loop
        let _ = writeln!(std::io::stdout(), "  {:02}:{:02}  {}", now / 60, now % 60, m.text());
    });
    watcher.finish();
    Ok(())
}
