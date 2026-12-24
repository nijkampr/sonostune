//! What a person touches: the command line and the window. Both call the
//! same use cases in `app`.

pub mod backup;
pub mod cli;
pub mod everywhere;
pub mod json;
pub mod pipe;
#[cfg(feature = "gui")]
pub mod gui;
#[cfg(feature = "measure")]
pub mod picture;
#[cfg(feature = "spectrum")]
pub mod spectrum;
#[cfg(feature = "tray")]
pub mod tray;
