//! Pause or resume every room of the house, for the command line and the window: the real speakers and
//! settings folder behind `app::pause_all`.

use crate::adapters::fileserver::LocalServer;
use crate::adapters::store::FileStore;
use crate::adapters::upnp::UpnpSpeaker;
use crate::app::pause_all::{self, Report, Which};
use crate::app::ports::{MediaHost, Speaker};
use crate::app::recover::unix_now;
use crate::domain::Player;

/// Do `which` over these rooms.
pub fn run(players: Vec<Player>, which: Which) -> Report {
    let speakers: Vec<UpnpSpeaker> = players.into_iter().map(UpnpSpeaker::new).collect();
    let rooms: Vec<&dyn Speaker> = speakers.iter().map(|s| s as &dyn Speaker).collect();
    let ours = |s: &dyn Speaker| LocalServer.url_prefix(&s.player().address);
    pause_all::run(&FileStore::open(), &rooms, &ours, which, unix_now())
}
