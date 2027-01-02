//! The command line. Each command finds the speaker, calls one use case and
//! prints the answer in plain words.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand, ValueEnum};

use crate::adapters::fileserver::{start_file_server, LocalServer};
use crate::adapters::store::FileStore;
use crate::adapters::clock::LocalWall;
use crate::adapters::tags::FileTags;
use crate::adapters::upnp::{leading, UpnpEvents, UpnpNetwork, UpnpServers, UpnpSpeaker};
use crate::adapters::voice::SystemVoice;
use crate::adapters::web::WebLinks;
use crate::app::library::{self as music, Started as MusicStarted};
use crate::app::ports::{QueueSpeaker, Servers};
use crate::app::speakerlib::WithSpeaker;
use crate::domain::musicserver::{self, Node, Server};
use crate::app::coded::{code_of, Code, Coded, Unasked};
use crate::app::session::CantPutBack;
use crate::app::connect::{connect, connect_once, not_found, Connected};
use crate::i18n::{list_comma, msg};
use crate::app::favourites::{self, Started};
use crate::app::leader::Lead;
use crate::app::{auto, backup, ceiling, control, grouping, rooms, share, volume};
use crate::app::announce;
use super::backup::House;
use crate::app::play::play_file;
use crate::app::playlist::{self, is_list, ListPlayer, Step};
use crate::app::queue::{self, Mode, QStep};
use crate::app::queue_edit::{self, Snapshot};
use crate::domain::playqueue::{self as pq, Block};
use crate::domain::tracklist::{is_audio, Listing};
use crate::app::pause_all;
use crate::app::playback::{self, Action};
use crate::app::ports::{LockOutcome, MediaHost, Network, Served, Speaker, Store};
use crate::app::events::{self, Change};
use crate::app::live::{SystemClock, Watcher, FIRST_NOTICE};
use crate::app::sleep;
use crate::app::web;
use crate::domain::link;
use crate::app::tuning;
use crate::app::alarms;
use crate::domain::now::{clean_text, clock, parse_clock};
use crate::domain::alarm::{parse_volume, Recurrence, TimeOfDay};
use crate::domain::library::{self, Entry};
use crate::domain::player::{find_room, looks_like_address, Found};
use crate::domain::{profile, Family, NowPlaying, Player, Setting, State};
use crate::R;

use super::json;

mod args;
mod help;
mod find_speaker;
mod dispatch;
mod json_mode;
mod service_cmd;
#[cfg(feature = "tray")]
mod tray_cmd;
mod library_cmd;
mod alarm_cmd;
mod queue_cmd;
mod transport;
mod gather_cmd;
mod house;
mod settings_cmd;
mod scene_cmd;
mod rules;
mod event_cmd;
mod tuning_cmd;
mod own_tuning_cmd;
mod history_log;
mod play_cmd;
mod placed;
mod measuring;
mod status_view;
mod completions;

pub use self::args::Cli;
use self::args::*;
use self::find_speaker::*;
use self::dispatch::*;
use self::json_mode::*;
use self::library_cmd::*;
#[doc(hidden)]
pub use self::library_cmd::add_to_queue;
use self::alarm_cmd::*;
use self::queue_cmd::*;
use self::transport::*;
use self::house::*;
use self::settings_cmd::*;
use self::scene_cmd::*;
use self::rules::*;
use self::service_cmd::*;
#[cfg(feature = "tray")]
use self::tray_cmd::*;
use self::event_cmd::*;
use self::tuning_cmd::*;
use self::own_tuning_cmd::*;
use self::history_log::*;
use self::play_cmd::*;
use self::placed::*;
use self::measuring::*;
use self::status_view::*;

/// "alarm add --with Kitchen 07:00" reads the time as a room: is this error that one? Found by what was typed and the
/// kind of the error, never by its text.
fn with_before_the_time(e: &clap::Error) -> bool {
    let typed: Vec<_> = std::env::args_os().skip(1).take_while(|a| a != "--").collect();
    e.kind() == clap::error::ErrorKind::MissingRequiredArgument && typed.iter().any(|a| a == "--with")
}

pub fn main() {
    // one language for the whole run: the environment, then the window's choice, then the computer's language
    // (the demo reads no settings folder)
    let demo = std::env::args_os().skip(1).take_while(|a| a != "--").any(|a| a == "--demo");
    let saved = if demo { None } else { crate::adapters::store::FileStore::open().saved_language() };
    crate::i18n::init(saved.as_deref());
    // with --json even a command line we can't read is answered in JSON; help and the version are not errors
    // (what follows a lone "--" is a value, not a flag)
    let json_asked = std::env::args_os().skip(1).take_while(|a| a != "--").any(|a| a == "--json");
    let cli = match help::try_parse() {
        Ok(cli) => cli,
        Err(e) if json_asked && e.use_stderr() => {
            say_line(&json::usage_error_with(&e.to_string(), if with_before_the_time(&e) { msg!("cli-with-last") } else { msg!("json-see-help") }));
            std::process::exit(2);
        }
        Err(e) => {
            if with_before_the_time(&e) {
                let _ = e.print();
                eprintln!("{}", msg!("cli-with-last"));
                std::process::exit(e.exit_code());
            }
            e.exit()
        }
    };
    if cli.demo {
        // from here on nothing opens a network connection (see adapters::demo), and no real speaker or settings folder is read
        crate::adapters::demo::enter();
        return demo::main(cli.command, cli.json, cli.room.is_some());
    }
    let room = cli.room.clone();
    // `events` keeps running and prints a line per change, so it takes --json itself
    if cli.json && !matches!(cli.command, Some(Cmd::Room(RoomCmd::Events { .. }))) {
        return main_json(cli.command, room.as_deref());
    }
    match cli.command {
        None | Some(Cmd::More(MoreCmd::Window)) => open_window(room),
        Some(cmd) => {
            if let (true, Cmd::Room(RoomCmd::Events { initial })) = (cli.json, &cmd) {
                events_json(room.as_deref(), *initial);
            } else if let Err(e) = run(cmd, room.as_deref()) {
                eprintln!("{}", with_guard(&*e, failure_lines(&*e)));
                std::process::exit(1);
            }
        }
    }
}

/// What a failed command says on screen: the message, and a way to name the speaker when none was found.
/// A speaker that was found with its UPnP switch off is the opposite of "none found", so it gets no address tip.
fn failure_lines(e: &(dyn std::error::Error + Send + Sync + 'static)) -> String {
    let mut s = format!("sonostune: {e}");
    // only when we searched and found nothing: not for an address the person typed that nobody answered at
    if e.downcast_ref::<crate::app::coded::Searched>().is_some() {
        s += &format!("\n\n{}", msg!("cli-address-tip", command = "sonostune use 192.168.1.20"));
    }
    // nothing answered: the check shows what we tried (it is not for a speaker that was found with UPnP off)
    if code_of(e) == Code::NoSpeaker {
        s += &format!("\n\n{}", msg!("cli-check-tip", command = "sonostune check"));
    }
    s
}

mod demo;

#[cfg(feature = "gui")]
fn open_window_demo() {
    if let Err(e) = super::gui::run_demo() {
        eprintln!("sonostune: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(feature = "gui"))]
fn open_window_demo() {
    eprintln!("{}", msg!("cli-no-window", command1 = "sonostune --demo status", command2 = "sonostune --help"));
    std::process::exit(2);
}

#[cfg(feature = "gui")]
fn open_window(room: Option<String>) {
    if let Err(e) = super::gui::run(room) {
        eprintln!("sonostune: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(feature = "gui"))]
fn open_window(_room: Option<String>) {
    eprintln!("{}", msg!("cli-no-window", command1 = "sonostune status", command2 = "sonostune --help"));
    std::process::exit(2);
}

#[cfg(test)]
mod stack_guard {
    use super::*;
    use clap::CommandFactory;

    /// Windows gives a program 1 MB of main stack and build.rs raises that to 8 MB. The command list is split
    /// into flattened groups so that clap's generated code (in a debug build, a stack frame that grows with
    /// every command) fits in the 1 MB Windows starts with: it needs about half of it today. If this fails,
    /// add the new command to a group that is still small, or start a new group, before you raise the number.
    // Only means something in debug builds (CI runs debug): a release build shares stack slots and uses far less.
    #[test]
    fn building_and_parsing_the_command_line_fits_in_the_default_windows_stack() {
        let ok = std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::command();
                cmd.build();
                help::command().build();
                assert!(Cli::try_parse_from(["sonostune", "volume", "5"]).is_ok());
                assert!(Cli::try_parse_from(["sonostune", "--json", "alarm", "add", "07:30"]).is_ok());
                assert!(Cli::try_parse_from(["sonostune", "bogus"]).is_err());
            })
            .unwrap()
            .join()
            .is_ok();
        assert!(ok);
    }
}

/// For tests of what a message tells a person to type: parse the command with the real parser. None when it is not the
/// `undo` command, else the `--room` it names.
#[cfg(test)]
pub(crate) fn room_of_undo_command(text: &str) -> Option<Option<String>> {
    use clap::Parser;
    let mut words: Vec<String> = Vec::new();
    let (mut word, mut quote, mut open) = (String::new(), None::<char>, false);
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => (quote, open) = (Some(c), true),
            (None, ' ') => {
                if open || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                open = false;
            }
            (None, c) => word.push(c),
        }
    }
    if open || !word.is_empty() {
        words.push(word);
    }
    let cli = Cli::try_parse_from(words).ok()?;
    matches!(cli.command, Some(args::Cmd::Profile(args::ProfileCmd::Undo))).then_some(cli.room)
}

#[cfg(test)]
mod tests;
