//! The use cases: what a person can do with a speaker, written against the
//! ports so they run the same over the network, in the window and in tests.

pub mod auto;
pub mod clock;
pub mod alarms;
pub mod atmos;
pub mod check;
pub mod coded;
#[cfg(feature = "measure")]
pub mod demo;
pub mod connect;
pub mod control;
pub mod fast_volume;
pub mod favourite;
pub mod favourites;
pub mod find;
pub mod leader;
pub mod library;
pub mod live;
pub mod grouping;
pub mod play;
pub mod playlist;
pub mod playback;
pub mod ports;
pub mod queue;
pub mod queue_edit;
pub mod retry;
pub mod recover;
pub mod rooms;
pub mod sleep;
pub mod tuning;
pub mod upnp_off;
pub mod volume;
pub mod web;

#[cfg(feature = "measure")]
pub mod compare;
#[cfg(feature = "measure")]
pub mod measure;
#[cfg(feature = "measure")]
pub mod regroup;

#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod language_tests;
