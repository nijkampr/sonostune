//! sonostune: control a Sonos speaker from your computer.
//!
//! Layered as ports and adapters around a plain domain:
//!
//! * `domain`: the settings catalogue, profiles, a speaker's state and
//!   hardware, choosing a room, and the measurement maths. No I/O.
//! * `app`: the use cases (connect, change, undo, profiles, play, measure)
//!   written against the ports in `app::ports`, tested with in-memory fakes.
//! * `adapters`: the real world behind those ports: UPnP to the speaker, the
//!   settings folder, the local file server, the microphone.
//! * `ui`: the command line and the window.

pub mod adapters;
pub mod app;
pub mod domain;
pub mod i18n;
pub mod ui;

/// Every fallible call returns this. The errors are written to be shown to a
/// person as they are.
pub type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
