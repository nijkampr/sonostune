//! A speaker that may change its address while it is watched (a router that hands out new numbers, a restart): it is
//! found again by its unit id in the room layout after it could not be reached for a while.
//!
//! It only reads: the layout question and the tuning status question, and the notices (see `UpnpEvents`).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use super::discovery::{address_of_unit, topology_within};
use super::{UpnpEvents, UpnpSpeaker};
use crate::app::ports::{About, EventService, Events, RoomTuning, Subscription};
use crate::domain::tuning::Field;
use crate::domain::Player;
use crate::R;

/// How many times in a row a speaker can't be subscribed to before the layout is read again.
const REREAD_AFTER: usize = 3;
/// How long the layout question may take, from one speaker.
const LAYOUT_FOR: std::time::Duration = std::time::Duration::from_secs(4);

pub struct Roaming {
    player: Player,
    now: Mutex<String>,
    /// Where to ask for the room layout: the addresses the units had when the watch started.
    peers: Vec<String>,
    failures: AtomicUsize,
}

impl Roaming {
    /// The unit `uuid`, now at `address`; `peers` are the addresses to ask for the layout when it is lost.
    pub fn new(player: Player, peers: Vec<String>) -> Roaming {
        Roaming { now: Mutex::new(player.address.clone()), player, peers, failures: AtomicUsize::new(0) }
    }

    pub fn address(&self) -> String {
        self.now.lock().map(|a| a.clone()).unwrap_or_default()
    }

    fn speaker(&self) -> UpnpSpeaker {
        UpnpSpeaker::new(Player::new(&self.address(), &self.player.uuid, &self.player.room))
    }

    /// Read the layout from whoever answers, and move to the address it gives this unit.
    fn find_again(&self) {
        let here = self.address();
        for peer in self.peers.iter().chain(std::iter::once(&here)) {
            let Ok(layout) = topology_within(peer, LAYOUT_FOR) else { continue };
            if let Some(found) = address_of_unit(&layout, &self.player.uuid) {
                if let Ok(mut a) = self.now.lock() {
                    *a = found;
                }
            }
            return;
        }
    }
}

impl Events for Roaming {
    fn subscribe(&self, services: &[EventService], cancel: &AtomicBool) -> R<Box<dyn Subscription>> {
        match UpnpEvents::new(&self.address()).keeping_bursts().subscribe(services, cancel) {
            Ok(s) => {
                self.failures.store(0, Ordering::SeqCst);
                Ok(s)
            }
            Err(e) => {
                if self.failures.fetch_add(1, Ordering::SeqCst) + 1 >= REREAD_AFTER {
                    self.failures.store(0, Ordering::SeqCst);
                    self.find_again();
                }
                Err(e)
            }
        }
    }
}

impl RoomTuning for Roaming {
    /// The player as it was when the watch started: only its unit id and room are ever used.
    fn player(&self) -> &Player {
        &self.player
    }

    fn about(&self) -> R<About> {
        self.speaker().about()
    }

    fn calibration_status(&self) -> R<Vec<Field>> {
        self.speaker().calibration_status()
    }

    fn watch_status(&self) -> R<Vec<Field>> {
        self.speaker().watch_status()
    }

    fn calibration_actions(&self) -> R<Vec<String>> {
        self.speaker().calibration_actions()
    }
}
