//! The background service: put it in, take it out, say how it is, and run it (what the sign-in starts).

use super::*;
use crate::adapters::login_item;
use crate::app::auto::Wake;
use crate::app::ports::Device;
use crate::app::service::{self, Gate, Late, Make, OwnedWaiting, Service};
use crate::domain::Player;

pub(super) fn service_cmd(cmd: ServiceCmd, store: &FileStore) -> R<()> {
    let program = || std::env::current_exe().map_err(|_| msg!("service-cant-find-program"));
    match cmd {
        ServiceCmd::Install => {
            // it changes the computer's login items: not in a demo, and not in a test that runs the program
            crate::adapters::demo::refuse()?;
            println!("{}", service::install(&*login_item::for_this_system(&crate::domain::service::SERVICE)?, &program()?)?);
        }
        ServiceCmd::Remove => {
            crate::adapters::demo::refuse()?;
            // the service did not end by itself: look in every room for what it left, and put it back (only into the room itself)
            let mut after_kill = || service::put_back_rooms(store, &|p| Box::new(UpnpSpeaker::new(p.clone())), &store.remembered_house());
            println!("{}", service::remove(&*login_item::for_this_system(&crate::domain::service::SERVICE)?, store, &program()?, service::REMOVE_WAIT, &mut after_kill)?);
        }
        ServiceCmd::Status => {
            // it asks the system's own tools: not in a demo, and not in a test that runs the program
            crate::adapters::demo::refuse()?;
            let (text, left) = service::status_text(&*login_item::for_this_system(&crate::domain::service::SERVICE)?, store, &program()?, now())?;
            // what was shown is taken away only when it reached a person: the print worked and a terminal reads it
            let shown = writeln!(std::io::stdout(), "{text}").is_ok() && std::io::stdout().is_terminal();
            // "shown once" is said only when it is true: they are really gone
            if shown && !left.is_empty() && service::seen(store, &left) {
                println!("{}", service::left_once());
            }
        }
        ServiceCmd::Pause { minutes } => println!("{}", service::pause(store, minutes.unwrap_or(service::PAUSE_MINUTES), now())?),
        ServiceCmd::Resume => println!("{}", service::resume(store, now())?),
        ServiceCmd::Run => service_run()?,
    }
    Ok(())
}

fn now() -> u64 {
    crate::app::recover::unix_now()
}

/// What the service makes for each room: the real speaker, its notices, its pace.
struct Real {
    stop: Arc<AtomicBool>,
}

impl Make for Real {
    fn speaker(&self, room: &Player) -> Arc<dyn Device> {
        Arc::new(UpnpSpeaker::new(room.clone()))
    }

    fn wake(&self, room: &Player) -> Box<dyn Wake + Send> {
        let (address, stop) = (room.address.clone(), self.stop.clone());
        // subscribed on the loop's own thread, so a speaker that does not answer holds up nothing else
        Box::new(Late::new(move || Box::new(Watcher::start_with(Arc::new(UpnpEvents::new(&address)), SystemClock::new(), stop))))
    }

    fn pace(&self, stop: Arc<Gate>) -> Box<dyn crate::app::fade::Pace + Send + Sync> {
        Box::new(OwnedWaiting(stop))
    }

    fn ours(&self, room: &Player) -> Option<String> {
        LocalServer.url_prefix(&room.address)
    }
}

/// `service run`: the loops of every room, until a stop signal. It prints to the terminal it was started in; the
/// login items send that nowhere.
fn service_run() -> R<()> {
    crate::adapters::demo::refuse()?;
    let store = FileStore::open();
    // one service at a time on this computer
    // a login item starts it again after a failure only: a copy that runs already is a clean end, not a failure
    let Some(lock) = service::take_lock(&store)? else {
        println!("{}", msg!("service-already-running"));
        return Ok(());
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and SIGTERM and SIGHUP (the system stopping it): all end it the same way, with the sound put back
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => say_err(&msg!("service-run-stopping")),
        Signal::Waiting => say_err(&msg!("cli-auto-waiting")),
        Signal::Quit => {
            say_err(&msg!("cli-auto-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}", msg!("service-run-header"));
    let wall = Arc::new(LocalWall::new());
    let clock = wall.clone();
    let say: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |s: &str| {
        let now = auto::Wall::minute(&*clock);
        // a closed pipe must not end the service
        let _ = writeln!(std::io::stdout(), "  {:02}:{:02}  {s}", now / 60, now % 60);
    });
    let mut running = Service::new(Arc::new(store), wall, Arc::new(Real { stop: stop.clone() }), say);
    running.run(&stop);
    drop(lock);
    Ok(())
}
