//! The domain: what a speaker's sound is made of and the rules around it,
//! independent of how we talk to the speaker. No I/O in here: plain data,
//! rules and maths, all of it tested without a network.

pub mod atmos;
pub mod fold;
pub mod service;
pub mod backup;
pub mod battery;
pub mod auto;
pub mod blind;
pub mod ceiling;
pub mod chance;
pub mod change;
pub mod channels;
pub mod check;
pub mod setup;
pub mod clock;
pub mod dropoff;
pub mod nerds;
pub mod phone_mics;
pub mod fade;
pub mod alarm;
pub mod format;
pub mod library;
pub mod musicserver;
pub mod speakerlib;
pub mod note;
pub mod left;
pub mod link;
pub mod history;
pub mod hold;
pub mod now;
pub mod paused;
pub mod player;
pub mod playmode;
pub mod playqueue;
pub mod profile;
pub mod qr;
pub mod release;
pub mod rooms;
pub mod scene;
pub mod session;
pub mod shell;
pub mod setting;
pub mod share;
pub mod sleep;
pub mod soft;
pub mod state;
pub mod strip;
pub mod tracklist;
pub mod tuning;
pub mod own_tuning;
pub mod own_tuning_record;
pub mod tuning_wire;

#[cfg(feature = "measure")]
pub mod compare;
#[cfg(feature = "measure")]
pub mod measurement;
#[cfg(feature = "measure")]
pub mod suggest;
#[cfg(feature = "measure")]
pub mod subfit;
#[cfg(feature = "measure")]
pub mod seats;

pub use change::Change;
pub use format::{AudioFormat, Family};
pub use now::{Controls, NowPlaying, Play, Source};
pub use player::{choose, Choice, Media, Player};
pub use profile::Sound;
pub use session::Session;
pub use setting::{Kind, Needs, Setting, Speech, Value};
pub use state::{Capabilities, State, Trueplay};
