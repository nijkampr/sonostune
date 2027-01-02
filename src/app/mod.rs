//! The use cases: what a person can do with a speaker, written against the
//! ports so they run the same over the network, in the window and in tests.

pub mod auto;
pub mod clock;
pub mod alarms;
pub mod announce;
pub mod service;
pub mod session;
pub mod atmos;
pub mod ceiling;
pub mod guard;
pub mod backup;
pub mod blind;
pub mod check;
pub mod coded;
pub mod complete;
#[cfg(feature = "measure")]
pub mod demo;
pub mod connect;
pub mod dropoff;
pub mod nerds;
pub mod control;
pub mod fast_volume;
pub mod events;
pub mod fade;
pub mod lease;
pub mod soft;
pub mod player_guard;
pub mod favourite;
pub mod favourites;
pub mod find;
pub mod leader;
pub mod leave;
pub mod library;
pub mod speakerlib;
pub mod line_in;
pub mod live;
pub mod gather;
pub mod gather_window;
pub mod grouping;
pub mod incoming;
pub mod inside;
pub mod history;
pub mod hold;
pub mod move_music;
pub mod pause_all;
pub mod play;
pub mod phone_backup;
pub mod phone_mic;
pub mod phone_text;
pub mod phone_touch;
pub mod phone_voice;
pub mod playlist;
pub mod playback;
pub mod ports;
pub mod queue;
pub mod playlist_edit;
pub mod queue_edit;
pub mod retry;
pub mod recover;
pub mod regroup;
pub mod rulegroup;
pub mod ruleplay;
pub mod screen;
pub mod rooms;
pub mod scene;
pub mod scene_window;
pub mod room_list;
pub mod share;
pub mod sleep;
pub mod tag;
pub mod media_keys;
pub mod tray;
pub mod tray_login;
pub mod tuning;
pub mod tuning_watch;
pub mod own_tuning;
pub mod upnp_off;
pub mod version;
pub mod mute;
pub mod playmode;
pub mod volume;
pub mod web;

#[cfg(feature = "measure")]
pub mod compare;
#[cfg(feature = "measure")]
pub mod measure;
#[cfg(feature = "measure")]
pub mod suggest;
#[cfg(feature = "measure")]
pub mod picture;
#[cfg(feature = "measure")]
pub mod subfit;
#[cfg(feature = "measure")]
pub mod seats;
#[cfg(feature = "measure")]
pub mod update_notice;

#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod own_builtin_tests;
#[cfg(test)]
mod layout_tests;
