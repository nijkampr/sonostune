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
use crate::app::library::{self as music, Started as MusicStarted, Target};
use crate::app::ports::{QueueSpeaker, Servers};
use crate::domain::musicserver::{self, Node, Server};
use crate::app::coded::{code_of, Code, Coded};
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

#[derive(Parser)]
#[command(
    name = "sonostune",
    version,
    about = "Control a Sonos speaker from your computer: volume, EQ, sub and surround levels, speech enhancement, \
undo, profiles, the TV audio format, playing local files, and measuring what Trueplay changed.",
    after_help = "Run sonostune without a command to open the window.\n\
Examples:\n  sonostune status\n  sonostune sub 4\n  sonostune film\n  sonostune undo\n  sonostune --room Kitchen volume 20"
)]
pub struct Cli {
    /// Which room to control: its name, or the speaker's address. Without it,
    /// sonostune uses the speaker from last time, or the only one it finds.
    #[arg(long, global = true, value_name = "ROOM")]
    room: Option<String>,

    /// Print the answer as one line of JSON for scripts, and errors as JSON too. Works with the commands that show or change something once
    #[arg(long, global = true)]
    json: bool,

    /// Try sonostune on a made-up speaker, with no network: nothing is searched or sent, and nothing is saved
    #[arg(long, global = true)]
    demo: bool,

    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum HistoryCmd {
    /// Show what played, newest first. Words narrow it down: every word has to be in the song, the artist, the album, the room or the source
    #[command(visible_alias = "search")]
    Show {
        /// Words to look for, in any case
        words: Vec<String>,
        /// How many to show at most (0 shows all)
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Start keeping a history of what plays (on this computer only)
    On,
    /// Stop keeping it. What was kept stays until you run "history clear"
    Off,
    /// Empty the history for good
    Clear,
    /// Save the history to a new file for a spreadsheet (CSV). It never replaces a file that is there
    Export { file: std::path::PathBuf },
    /// Stay running and keep what this room plays, until Ctrl-C. The history only sees what plays while this or the window runs
    Record,
}

#[derive(Subcommand)]
enum AutoCmd {
    /// Add a rule, for example: auto add tv 22:00-07:00 Late
    Add {
        /// tv, atmos, surround, stereo (what the TV sends), music, line-in or any; an optional time window like 22:00-07:00; then a profile, +join ROOM, +lead ROOM, ROOM, and/or +light on|off (status light) and +lock on|off (button lock); a tv rule can end with +regroup
        #[arg(required = true, num_args = 1.., value_name = "WHEN [HH:MM-HH:MM] PROFILE")]
        rule: Vec<String>,
    },
    /// Show the rules, in the order they are tried
    List,
    /// Remove a rule by its number from "auto list"
    Remove { number: String },
}

/// A profile for a while: `late --for 2h`.
#[derive(clap::Args, Clone, Debug, Default)]
struct Hold {
    /// Keep it on for this long (for example 30m, 2h or 1h30m, at most 12h), then put back the sound from before. Only what is still as the profile left it is put back. Keep sonostune running until then; Ctrl-C ends it early.
    #[arg(long = "for", value_name = "TIME")]
    for_a_while: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show everything: volume, EQ, the TV audio format, what's playing
    Status {
        /// On a speaker that plays Atmos: why the TV is not sending it, and what to check
        #[arg(long)]
        why: bool,
    },
    /// List the rooms sonostune can see on the network
    #[command(alias = "discover")]
    Rooms,
    /// Control this room from now on (a room name or the speaker's address)
    Use { room: String },
    /// Put a room at the top of the list of rooms (pinned rooms come first, in the order you pinned them)
    Pin { room: String },
    /// Take a room off the top of the list of rooms
    Unpin { room: String },
    /// Show where sonostune keeps its settings, profiles and measurements
    Paths,
    /// Check what sonostune can see on your network, and make a report you can copy to ask for help. Changes nothing and makes no sound
    Check {
        /// Keep watching and write down when a speaker stops answering and when it is back. Ctrl-C stops it and shows the summary
        #[arg(long)]
        watch: bool,
        /// With --watch: seconds between looks, 5 to 3600. Less than 5 becomes 5 and more than 3600 becomes 3600
        #[arg(long, default_value_t = crate::domain::dropoff::DEFAULT_EVERY, requires = "watch")]
        interval: u64,
    },
    /// Print each change of the TV audio format (Atmos, Dolby, PCM). Ctrl-C stops it.
    Watch {
        /// Seconds between checks
        #[arg(short, long, default_value_t = 2)]
        interval: u64,
    },

    /// Print one line for each change on the speaker: volume, mute, play state, track, source, group and TV audio format. With --json, one line of JSON each, for scripts. Ctrl-C stops it
    Events {
        /// Start with the current value of every kind of change, marked "initial"
        #[arg(long)]
        initial: bool,
    },

    /// Volume, 0 to 100 (no number: show it). In a group of rooms it sets the whole group and keeps the balance
    #[command(alias = "vol")]
    Volume {
        value: Option<String>,
        /// Change only this room, not the rooms it plays together with
        #[arg(long, requires = "value", conflicts_with = "level_all")]
        room_only: bool,
        /// Put every room it plays together with at this same volume
        #[arg(long, requires = "value")]
        level_all: bool,
    },
    /// Bass, -10 to 10
    Bass {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// Treble, -10 to 10
    Treble {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// Sub level, -15 to 15 (needs a Sonos Sub)
    Sub {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// Surround level, -15 to 15 (needs surround speakers)
    Surround {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// Height (Atmos) level, -10 to 10 (needs a speaker with up-firing drivers)
    Height {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// Surround speakers: on or off (needs surround speakers)
    Surrounds { value: Option<String> },
    /// How the surround speakers play music: ambient (quiet, at the back) or full (needs surround speakers)
    #[command(name = "music-mode", alias = "musicmode")]
    MusicMode { value: Option<String> },
    /// Surround level for music, -15 to 15 (needs surround speakers). The `surround` command is the level for TV.
    #[command(name = "music-surround", alias = "musicsurround")]
    MusicSurround {
        #[arg(allow_negative_numbers = true)]
        value: Option<String>,
    },
    /// TV delay (dialog sync), 0 to 5: holds the sound back so it lines up with the picture (needs a soundbar)
    Delay { value: Option<String> },
    /// Sub crossover in Hz, 50 to 110: sounds below this pitch go to the sub (a Sonos Amp only)
    Crossover { value: Option<String> },
    /// Loudness: on or off
    Loudness { value: Option<String> },
    /// Night sound (quiet sounds louder, loud ones softer): on or off
    Night { value: Option<String> },
    /// Speech enhancement: off, low, med, high or max
    Speech { value: Option<String> },
    /// The status light on the speaker: on or off
    Light { value: Option<String> },
    /// Lock the buttons on the speaker: on or off
    Lock { value: Option<String> },
    /// Trueplay room tuning: on or off (to hear the difference)
    Trueplay { value: Option<String> },
    /// The volume the speaker jumps to when the TV turns on, 0 to 100, or off
    #[command(name = "tv-volume", alias = "tvvol")]
    TvVolume { value: String },
    /// Switch the speaker back to the TV
    Tv,
    /// Play the line-in (a cable plugged into the speaker), or with --from another room's line-in
    #[command(name = "line-in", alias = "linein")]
    LineIn {
        /// The room whose line-in to play here, for example "Shed". Without it, this room's own.
        #[arg(long, value_name = "ROOM")]
        from: Option<String>,
    },

    /// Film profile: more sub and height
    Film(Hold),
    /// Music profile: close to flat, a little sub
    Music(Hold),
    /// Late profile: night sound and clearer speech
    Late(Hold),
    /// Party profile: more sub and bass
    Party(Hold),
    /// Apply a profile by name (built in or one you saved)
    Profile {
        name: String,
        #[command(flatten)]
        hold: Hold,
    },
    /// Save the current sound as a profile
    Save { name: String },
    /// List the profiles
    #[command(alias = "ls")]
    Profiles,
    /// Turn a profile into a short text to send to someone, or to use on another computer or phone
    Export { name: String },
    /// Save a profile from a text made by export. It only saves: apply it with profile <name>
    Import {
        /// The text that starts with sonostune1:
        text: String,
        /// Save it under this name instead of the one it came with
        #[arg(long)]
        name: Option<String>,
    },
    /// Put back the sound from before the last change
    Undo,
    /// A blind listening test of a setting. Your own music keeps playing and sonostune plays nothing.
    /// It switches the setting between two values at random and you say which you like better.
    /// At the end it tells you which was which.
    Blind {
        /// The setting: trueplay, loudness, night, bass, treble, sub, surround or height
        setting: String,
        /// For a level (bass, treble, sub, ...): the two values to compare, like 0 4. A switch takes none
        #[arg(num_args = 0..=2, allow_negative_numbers = true)]
        values: Vec<String>,
        /// How many rounds (3 to 10)
        #[arg(long, default_value_t = 5)]
        rounds: usize,
        /// Keep the winner without asking (when there is one)
        #[arg(long)]
        keep: bool,
    },
    /// Save what sonostune can read of every room (sound settings, groups), your profiles, alarms, pinned rooms and automatic rules in one text file. Trueplay tuning can't be written back, so it is not in it
    Backup {
        /// Where to save it. Nothing is replaced: a name that is taken is refused (default: sonostune-backup.txt)
        file: Option<PathBuf>,
    },
    /// Put a backup back. It shows what would change, room by room, and asks first. A room that is gone or is another model is skipped and named
    Restore {
        /// The backup file (default: sonostune-backup.txt)
        file: Option<PathBuf>,
        /// Put it back without asking, for scripts
        #[arg(long, short)]
        yes: bool,
    },

    /// Measure what a setting changed (Trueplay unless you name another): plays pink noise, switches the setting
    /// and listens with this computer's microphone. Everything is put back at the end.
    #[cfg(feature = "measure")]
    Measure {
        /// Volume to measure at (default: the current volume; never above 40)
        #[arg(long)]
        volume: Option<i64>,
        /// Seconds of noise per pass
        #[arg(long, default_value_t = 10.0)]
        secs: f64,
        /// How many on/off pairs (at least 2)
        #[arg(long, default_value_t = 3)]
        pairs: usize,
        /// Measure even though the TV or music is playing
        #[arg(long)]
        force: bool,
        /// If the room is grouped, take it out of the group for the measurement and put it back after
        #[arg(long)]
        ungroup: bool,
        /// Start without asking first
        #[arg(long, short)]
        yes: bool,
        /// Only check the microphone; nothing plays
        #[arg(long, conflicts_with_all = ["show", "picture"])]
        mic_test: bool,
        /// Show a saved measurement instead ("last", or the path of a .csv)
        #[arg(long, value_name = "WHICH")]
        show: Option<String>,
        /// With --show: save the chart as a picture (a .png file) instead of printing it. Nothing plays.
        #[arg(long, value_name = "FILE", requires = "show")]
        picture: Option<PathBuf>,
        /// The setting to measure: trueplay (the default), loudness, night, sub, surround, height, bass or treble
        #[arg(long, value_name = "SETTING")]
        setting: Option<String>,
        /// For a level (sub, surround, height, bass, treble): the two values to compare, like 0,4
        #[arg(long, value_name = "A,B", requires = "setting", allow_hyphen_values = true)]
        values: Option<String>,
        /// Name the seat you measure at (like sofa), to compare seats later with: sonostune seats
        #[arg(long, value_name = "NAME")]
        seat: Option<String>,
    },

    /// Put the seats you measured side by side and say where they differ most. Reads saved files only: it never
    /// touches a speaker or the microphone. Measure each seat with: sonostune measure --seat sofa
    #[cfg(feature = "measure")]
    Seats {
        /// Compare the room itself (Trueplay off) instead of what you hear now (Trueplay on)
        #[arg(long)]
        room_only: bool,
    },

    /// Step the sub through a few levels, measure each, and say which is flattest where the sub and the bar meet (50 to 150 Hz).
    /// Plays pink noise and listens with this computer's microphone. The sub is put back at the end unless you pick a result.
    #[cfg(feature = "measure")]
    SubHelper {
        /// Volume to measure at (default: the current volume; never above 40)
        #[arg(long)]
        volume: Option<i64>,
        /// Seconds of noise per pass
        #[arg(long, default_value_t = 8.0)]
        secs: f64,
        /// How many pairs of passes per level (at least 2)
        #[arg(long, default_value_t = 3)]
        pairs: usize,
        /// How far either side of the sub's level to go, 1 to 8
        #[arg(long, default_value_t = 4)]
        range: i64,
        /// The size of a step, 1 to 4 and not more than the range
        #[arg(long, default_value_t = 2)]
        step: i64,
        /// Measure even though the TV or music is playing
        #[arg(long)]
        force: bool,
        /// If the room is grouped, take it out of the group for the measurement and put it back after
        #[arg(long)]
        ungroup: bool,
        /// Start without asking first
        #[arg(long, short)]
        yes: bool,
        /// Set the sub to the flattest level when one is clearly the flattest, without asking
        #[arg(long)]
        apply: bool,
    },

    /// Compare two saved measurements, for example before and after moving the sofa. Reads saved files only:
    /// it never touches a speaker or the microphone. No files: the newest against the one before it.
    #[cfg(feature = "measure")]
    Compare {
        /// The measurement from before (a .csv file)
        before: Option<PathBuf>,
        /// The measurement from after (a .csv file)
        after: Option<PathBuf>,
        /// Compare the room itself (Trueplay off) instead of what you hear now (Trueplay on)
        #[arg(long)]
        room_only: bool,
        /// Always explain what the numbers mean (otherwise only when something is marked or couldn't be judged)
        #[arg(long)]
        explain: bool,
    },

    /// Say what stands out in your newest measurement and one small thing to try. It is only a suggestion: it reads
    /// saved measurements and the speaker's settings, never plays a sound, and changes nothing unless you add --try.
    #[cfg(feature = "measure")]
    Suggest {
        /// Try the suggestion now. Undo takes it back
        #[arg(long = "try")]
        try_it: bool,
    },

    /// Show what's playing: the track, where it comes from and how far in it is
    Now,
    /// Pause what's playing. With --all: every room that is playing (rooms playing the TV are left alone, because a TV can't be paused)
    Pause {
        /// Pause every room that is playing, a group once. Remembers which, for `resume --all`
        #[arg(long)]
        all: bool,
    },
    /// Carry on playing after a pause. With --all: start again only the rooms that `pause --all` paused
    Resume {
        /// Start again the rooms `pause --all` paused, except any you started or changed since
        #[arg(long)]
        all: bool,
    },
    /// Skip to the next track
    Next,
    /// Go back to the previous track
    #[command(alias = "prev")]
    Previous,
    /// Jump to a time in the track: seconds (83) or minutes and seconds (1:23)
    Seek {
        #[arg(allow_hyphen_values = true)]
        time: String,
    },

    /// Play together with another room: the selected room joins it
    Group {
        /// The room to join, for example "Kitchen"
        other_room: String,
    },
    /// Leave the group and play on this room's own
    Ungroup,
    /// Move what plays here to another room: it goes on there, and stops here
    Move {
        /// The room to move the music to, for example "Kitchen"
        to_room: String,
    },
    /// Look for a note that a killed measurement or automatic loop left, and put the speaker back. `--forget` throws the note away instead
    Recover {
        /// Remove the note and put nothing back: the speaker stays as it is now
        #[arg(long)]
        forget: bool,
    },
    /// Change the volume slowly: "in" starts quiet and gets louder (waking up), "out" gets quieter and then pauses (winding down).
    /// Give the length: 10m, 1h, 1h30m or 90 (minutes). Keep this open until it is done; Ctrl-C stops it and puts the volume back
    Fade {
        #[arg(value_enum)]
        way: FadeWay,
        // a minus sign stays a value, so our own message can explain it
        #[arg(allow_negative_numbers = true)]
        time: String,
        /// For "in": how loud it gets to, 1 to 100. Without it, the volume the room has now
        #[arg(long)]
        to: Option<i64>,
    },
    /// A highest volume for a room: "ceiling 40" sets it, "ceiling off" takes it away, "ceiling" shows them, and "ceiling watch" keeps them (it stays running). Only works while sonostune runs. It only ever turns a volume down
    Ceiling {
        // a minus sign stays a value, so our own message can explain it; "--room" is still the room
        #[arg(allow_negative_numbers = true, value_name = "40|off|watch")]
        level: Option<String>,
    },
    /// Stop the music after a while: 30m, 1h, 1h30m or 90 (minutes). "off" cancels it; with nothing it shows the time left
    Sleep {
        // a minus sign stays a value, so our own message can explain it; "--room" is still the room
        #[arg(allow_negative_numbers = true)]
        time: Option<String>,
        /// Fade the volume down over the last part of the time, for example --fade 5m, then stop and put the volume back. Only works while sonostune stays open; without it the timer still stops the music
        #[arg(long, value_name = "LENGTH")]
        fade: Option<String>,
    },

    /// See the speaker's queue and change it: play a track, remove, move, empty, save. Alone, it lists the tracks
    Queue {
        #[command(subcommand)]
        action: Option<QueueCmd>,
    },

    /// A history of what each room played, kept on this computer when you turn it on. Alone, it shows the newest
    #[command(args_conflicts_with_subcommands = true)]
    History {
        #[command(subcommand)]
        cmd: Option<HistoryCmd>,
        /// Words to look for, in any case: every word has to be in the song, the artist, the album, the room or the source
        words: Vec<String>,
        /// How many to show at most (0 shows all)
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },

    /// Switch profiles by themselves while this runs, following your rules. Ctrl-C ends it and puts the sound back.
    Auto {
        #[command(subcommand)]
        cmd: Option<AutoCmd>,
    },

    /// See and set the speaker's alarms (the Sonos app shows the same ones). Alone, it lists them
    Alarm {
        #[command(subcommand)]
        action: Option<AlarmCmd>,
    },

    /// Browse a music server on your network, such as a NAS (a storage box) or a computer sharing its music, and play from it. On its own, lists the servers it finds
    #[command(alias = "nas")]
    Library {
        /// The server, by its number or its name (see: sonostune library)
        server: Option<String>,
        /// Where to look in it: names or numbers with a / between, like Music/Beatles/1. Leave it out for the top
        path: Option<String>,
        /// A folder by its own id (--json shows them) instead of a path
        #[arg(long, value_name = "ID", conflicts_with = "path")]
        id: Option<String>,
        /// Play it now: an album or folder replaces the queue (and asks first when the queue holds songs), one song plays on its own
        #[arg(long, requires = "server", conflicts_with = "add")]
        play: bool,
        /// Put it at the end of the speaker's queue instead, and leave what plays alone
        #[arg(long, requires = "server")]
        add: bool,
        /// With --play: replace the queue without asking
        #[arg(long, short, requires = "play")]
        yes: bool,
    },
    /// List the speaker's Sonos favourites, numbered. Play one with: sonostune play --favourite 2
    Favourites,
    /// List the Sonos playlists the speaker keeps. Play one with: sonostune play --playlist Friday
    Playlists,

    /// Room tuning (experimental): keep a copy of what the speaker reports for its Trueplay tuning. Changes nothing
    Tuning {
        #[command(subcommand)]
        action: TuningCmd,
    },

    /// Play an audio file from this computer on the speaker, a web radio link, or a Sonos favourite or playlist
    Play {
        /// A file, a folder of songs, a playlist file (.m3u or .m3u8), or a web link (http:// or https://) to a radio stream or an audio file
        #[arg(required_unless_present_any = ["favourite", "playlist"])]
        file: Option<PathBuf>,
        /// Show how long the speaker took to start fetching it
        #[arg(long)]
        timing: bool,
        /// Play a folder or playlist in a random order
        #[arg(long)]
        shuffle: bool,
        /// Put the songs in the speaker's own queue (the Sonos app shows them) and play from the first. Replaces what is in the queue
        #[arg(long, conflicts_with_all = ["add", "favourite", "playlist"])]
        queue: bool,
        /// Put the songs at the end of the speaker's queue instead, and leave what plays alone
        #[arg(long, conflicts_with_all = ["favourite", "playlist"])]
        add: bool,
        /// Play a Sonos favourite, by its number or its name (see: sonostune favourites)
        #[arg(long, value_name = "NAME", conflicts_with_all = ["file", "playlist", "timing", "shuffle"])]
        favourite: Option<String>,
        /// Play a Sonos playlist, by its number or its name (see: sonostune playlists)
        #[arg(long, value_name = "NAME", conflicts_with_all = ["file", "timing", "shuffle"])]
        playlist: Option<String>,
        /// With --queue, --favourite or --playlist: replace the queue without asking
        #[arg(long, short)]
        yes: bool,
    },
    /// Share an audio file on the network without playing it
    Serve { file: PathBuf },
    /// Say something through the speaker, in this room or with --all in every room, then put the music back. Uses the voice of this computer
    Say {
        text: Vec<String>,
        /// Say it in every room (a group once, through its leader)
        #[arg(long)]
        all: bool,
        /// How loud it is, 0 to 100 (default: each room's own volume). The volume goes back afterwards
        #[arg(long, value_parser = clap::value_parser!(i64).range(0..=100))]
        volume: Option<i64>,
    },
    /// Play a sound file as an announcement (a doorbell, say), then put the music back at its place and volume
    Announce {
        file: PathBuf,
        /// Play it in every room (a group once, through its leader)
        #[arg(long)]
        all: bool,
        /// How loud it is, 0 to 100 (default: each room's own volume). The volume goes back afterwards
        #[arg(long, value_parser = clap::value_parser!(i64).range(0..=100))]
        volume: Option<i64>,
    },

    /// Show a scrolling spectrum of an audio file in the terminal
    #[cfg(feature = "spectrum")]
    Spectrum {
        file: PathBuf,
        /// How many frequency bands
        #[arg(short, long, default_value_t = 32)]
        bands: usize,
    },

    /// Open the window (the same as running sonostune on its own)
    #[command(alias = "gui")]
    Window,
}

#[derive(Subcommand)]
enum TuningCmd {
    /// Ask the speaker for its room tuning and save it to a file. Nothing on the speaker changes
    Save,
    /// Show a saved file in a readable way
    Show { file: PathBuf },
}

// A minus sign stays a value in these, so our own message can explain it; "--room" is still the room.
#[derive(Subcommand)]
enum QueueCmd {
    /// Show the tracks in the queue, numbered, with the one that plays marked
    List,
    /// Play the queue from this track on
    Play {
        #[arg(allow_negative_numbers = true)]
        number: String,
    },
    /// Take a track out of the queue, or a block of them, for example: queue remove 4 or queue remove 4-6
    Remove {
        #[arg(allow_negative_numbers = true)]
        tracks: String,
        /// Don't ask. The tracks that go are still named
        #[arg(long, short)]
        yes: bool,
        /// With --yes: the name of the first track you mean. If track N has another name, nothing changes
        #[arg(long, requires = "yes", value_name = "TITLE")]
        expect: Option<String>,
    },
    /// Move a track to another place, for example: queue move 5 to 2
    Move {
        #[arg(num_args = 2..=3, allow_negative_numbers = true, value_names = ["FROM", "to", "TO"])]
        words: Vec<String>,
        /// Don't ask
        #[arg(long, short)]
        yes: bool,
        /// With --yes: the name of the track you mean to move. If it has another name, nothing changes
        #[arg(long, requires = "yes", value_name = "TITLE")]
        expect: Option<String>,
    },
    /// Empty the queue. It asks first, because it can't be put back
    Clear {
        /// Don't ask
        #[arg(long, short)]
        yes: bool,
    },
    /// Keep the queue as a Sonos playlist, for example: queue save Friday night
    Save {
        #[arg(required = true, num_args = 1..)]
        name: Vec<String>,
        /// Don't ask when a playlist with this name exists (a second one is made)
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum AlarmCmd {
    /// Show every alarm, in every room
    List,
    /// Add an alarm in this room. It plays the Sonos chime, or a Sonos favourite you pick, for example: alarm add 07:30 --days weekdays --play "Morning radio"
    Add {
        /// The time on the speaker's own clock, 24 hours: 07:30
        time: String,
        /// once, daily, weekdays, weekends, or days like mon,wed,fri
        #[arg(long, default_value = "once")]
        days: String,
        /// 1 to 100
        #[arg(long, default_value = "20", allow_negative_numbers = true)]
        volume: String,
        /// Play a Sonos favourite, by its number or its name (see: sonostune favourites), instead of the chime
        #[arg(long, value_name = "FAVOURITE")]
        play: Option<String>,
        /// Start quiet and climb to the volume over this long, for example --soft 10m. Only works while "alarm soft" runs on a computer that stays on; otherwise the alarm rings at the quietest volume
        #[arg(long, value_name = "LENGTH")]
        soft: Option<String>,
    },
    /// Keep sonostune open to bring soft alarms up from quiet when they ring (it stays running)
    Soft,
    /// Turn an alarm on (the number is in alarm list)
    On { id: String },
    /// Turn an alarm off without removing it
    Off { id: String },
    /// Remove an alarm for good
    Remove { id: String },
}

pub fn main() {
    // one language for the whole run, from the environment; English when it is not set
    crate::i18n::init_from_env();
    // with --json even a command line we can't read is answered in JSON; help and the version are not errors
    // (what follows a lone "--" is a value, not a flag)
    let json_asked = std::env::args_os().skip(1).take_while(|a| a != "--").any(|a| a == "--json");
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if json_asked && e.use_stderr() => {
            say_line(&json::usage_error(&e.to_string()));
            std::process::exit(2);
        }
        Err(e) => e.exit(),
    };
    if cli.demo {
        // from here on nothing opens a network connection (see adapters::demo), and no real speaker or settings folder is read
        crate::adapters::demo::enter();
        return demo::main(cli.command, cli.json, cli.room.is_some());
    }
    let room = cli.room.clone();
    // `events` keeps running and prints a line per change, so it takes --json itself
    if cli.json && !matches!(cli.command, Some(Cmd::Events { .. })) {
        return main_json(cli.command, room.as_deref());
    }
    match cli.command {
        None | Some(Cmd::Window) => open_window(room),
        Some(cmd) => {
            if let (true, Cmd::Events { initial }) = (cli.json, &cmd) {
                events_json(room.as_deref(), *initial);
            } else if let Err(e) = run(cmd, room.as_deref()) {
                eprintln!("{}", with_guard(&*e, failure_lines(&*e)));
                std::process::exit(1);
            }
        }
    }
}

/// Look at the speakers and report. Reads only: nothing changes and nothing plays.
fn run_check() -> crate::domain::check::Report {
    crate::app::check::check(&crate::adapters::upnp::UpnpSurvey, &|address| Box::new(UpnpEvents::new(address)), crate::app::check::REACH_WAIT)
}

/// `check --watch`: look at every speaker every little while until Ctrl-C, and write down the ones that stop answering.
/// Reads only: nothing changes and nothing plays. The lines go to the screen as they happen, the summary at the end.
fn check_watch(interval: u64) -> R<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP: the first ends the watch with its summary, a second leaves at once
    if let Err(e) = ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        if presses.fetch_add(1, Ordering::SeqCst) > 0 {
            std::process::exit(130);
        }
    }) {
        return Err(msg!("dropoff-no-ctrlc", why = e.to_string()).into());
    }
    let every = Duration::from_secs(crate::domain::dropoff::clamp_every(interval));
    use crate::app::dropoff::Told;
    let summary = crate::app::dropoff::watch(
        &crate::adapters::upnp::UpnpSurvey,
        &SystemClock::new(),
        every,
        &mut |by| {
            let until = Instant::now() + by;
            while !stop.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(200).min(until.saturating_duration_since(Instant::now())));
            }
            !stop.load(Ordering::SeqCst)
        },
        // a closed pipe must not end the watch. The offset from UTC is read again for every line: summer time can start in a long run
        &mut |told| {
            let line = match told {
                Told::Started { count, missed } => {
                    let start = msg!("dropoff-start", count = (*count as i64), every = (every.as_secs() as i64), zone = crate::domain::dropoff::zone(crate::adapters::clock::local_offset()));
                    if missed.is_empty() { start } else { format!("{start}\n{}", msg!("dropoff-not-watched", count = (missed.len() as i64), list = list_comma(missed))) }
                }
                Told::Change(change) => crate::domain::dropoff::change_text(change, crate::adapters::clock::local_offset()),
            };
            let _ = writeln!(std::io::stdout(), "{line}");
            let _ = std::io::stdout().flush();
        },
    )?;
    // a closed pipe is not worth an error: the summary was asked for and the person is gone
    let _ = writeln!(std::io::stdout(), "\n{}", summary.text(crate::adapters::clock::local_offset()));
    Ok(())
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

/// Every room on the network, or what to check when there are none.
fn found_rooms() -> R<Vec<Player>> {
    let found = UpnpNetwork.find()?;
    if found.is_empty() {
        return Err(not_found());
    }
    Ok(found)
}

/// The speaker to control, or a sentence on what to do about it.
fn speaker(room: Option<&str>) -> R<UpnpSpeaker> {
    let sp = speaker_without_recovery(room)?;
    // a run that was killed halfway left a note: put the speaker back first. Said on stderr, so --json stays clean.
    use crate::app::recover::Looked;
    if let Looked::Said(said) | Looked::Stuck(said) | Looked::LockFailed(said) = crate::app::recover::recover(&sp, &FileStore::open()) {
        eprintln!("{said}");
    }
    Ok(sp)
}

/// The room, found the same way, without looking for a note (`recover --forget` throws the note away unread).
fn speaker_without_recovery(room: Option<&str>) -> R<UpnpSpeaker> {
    let store = FileStore::open();
    match connect_once(&UpnpNetwork, &store, room)? {
        Connected::Ready(p) => Ok(UpnpSpeaker::new(p)),
        Connected::Pick(list) => Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
    }
}

/// `recover`: the start of any command already puts the speaker back, so this says where things stand; with
/// `--forget` it throws the note away instead.
fn recover_cmd(room: Option<&str>, forget: bool) -> R<()> {
    use crate::app::recover::{recover, Looked};
    let store = FileStore::open();
    let sp = speaker_without_recovery(room)?;
    if forget {
        println!("{}", crate::app::recover::forget(sp.player(), &store)?);
        return Ok(());
    }
    let name = clean_text(&sp.player().room);
    match recover(&sp, &store) {
        Looked::Nothing => println!("{}", msg!("cli-recover-nothing", name = name.as_str())),
        Looked::Stuck(m) => return Err(m.into()),
        Looked::Said(m) => println!("{m}"),
        Looked::Busy => return Err(msg!("cli-recover-busy").into()),
        Looked::LockFailed(m) => return Err(m.into()),
    }
    Ok(())
}

/// The speaker to ask to play something directly: the room that leads the
/// group when the room we picked plays together with others (asking a member
/// takes it out of the group), and the line to say when a group plays it.
fn playing_speaker(room: Option<&str>) -> R<(UpnpSpeaker, Lead)> {
    leading(&UpnpNetwork, speaker(room)?)
}

fn pick_message(list: &[Player]) -> String {
    // rooms that share a name can only be told apart by address
    let arg = |p: &Player| if matches!(find_room(list, &p.room), Found::Several(_)) { clean_text(&p.address) } else { p.room_arg() };
    let mut s = msg!("cli-pick-head");
    for p in list {
        s += &format!("\n  sonostune use {}", arg(p));
    }
    let first = list.first().map(arg).unwrap_or_else(|| "\"Kitchen\"".into());
    s += &format!("\n{}", msg!("cli-pick-tail", command = format!("sonostune --room {first} status")));
    s
}

fn run(cmd: Cmd, room: Option<&str>) -> R<()> {
    let store = FileStore::open();
    let paint = Paint::stdout();
    match cmd {
        Cmd::Rooms => {
            let found = UpnpNetwork.find()?;
            if found.is_empty() {
                return Err(not_found());
            }
            let last = store.remembered().map(|p| p.uuid);
            let (listed, warning) = rooms::list(&store, found);
            let unreadable = warning.is_some();
            if let Some(w) = warning {
                eprintln!("{w}");
            }
            let width = listed.iter().map(|l| l.player.room.chars().count()).max().unwrap_or(4).max(4);
            for l in &listed {
                let p = &l.player;
                let marks: Vec<String> = [(l.pinned, msg!("cli-room-pinned")), (last.as_deref() == Some(p.uuid.as_str()), msg!("cli-room-in-use"))].into_iter().filter(|(on, _)| *on).map(|(_, w)| w).collect();
                let mark = if marks.is_empty() { String::new() } else { format!("  ({})", list_comma(&marks)) };
                println!("  {:width$}  {}{}", p.room, paint.dim(&p.address), mark);
            }
            if listed.len() > 1 && last.is_none() {
                println!("\n  {}", msg!("cli-rooms-pick", command = format!("sonostune use \"{}\"", listed[0].player.room)));
            }
            if listed.len() > 1 && !unreadable && !listed.iter().any(|l| l.pinned) {
                println!("  {}", msg!("cli-rooms-pin", command = format!("sonostune pin \"{}\"", listed[0].player.room)));
            }
        }
        Cmd::Pin { room } => println!("{}", rooms::pin(&store, &found_rooms()?, &room)?),
        Cmd::Unpin { room } => println!("{}", rooms::unpin(&store, &room)?),
        Cmd::Use { room } => match connect(&UpnpNetwork, &store, Some(&room))? {
            Connected::Ready(p) => println!("{}", msg!("cli-now-controls", room = p.room.as_str(), address = p.address.as_str())),
            Connected::Pick(list) => return Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
        },
        Cmd::Check { watch: true, interval } => check_watch(interval)?,
        Cmd::Check { .. } => {
            // on stderr, so `sonostune check > report.txt` holds only the report
            eprintln!("{}", msg!("cli-check-working"));
            println!("{}", run_check().text());
        }
        Cmd::Paths => {
            match (store.dir(), store.curves_dir(), store.tuning_dir()) {
                (Some(dir), Some(curves), Some(tuning)) => {
                    println!("  {}", msg!("cli-paths-settings", path = dir.display().to_string()));
                    println!("  {}", msg!("cli-paths-profiles", path = dir.join("profiles").display().to_string()));
                    println!("  {}", msg!("cli-paths-measurements", path = curves.display().to_string()));
                    println!("  {}", msg!("cli-paths-tuning", path = tuning.display().to_string()));
                    println!("\n  {}", msg!("cli-paths-footer"));
                }
                _ => println!("  {}", msg!("cli-paths-none", variable = "SONOSTUNE_CONFIG")),
            }
        }
        Cmd::Status { why } => {
            let sp = speaker(room)?;
            let st = sp.read()?;
            show_status(sp.player(), &st, &paint);
            if why {
                println!();
                for line in crate::app::atmos::lines(&st) {
                    println!("  {line}");
                }
            }
        }
        Cmd::Watch { interval } => {
            let sp = speaker(room)?;
            println!("{}", msg!("cli-watch-start", room = sp.player().room.as_str()));
            let t0 = Instant::now();
            control::watch(&sp, Duration::from_secs(interval.max(1)), |f| {
                let s = t0.elapsed().as_secs();
                println!("  {}", msg!("cli-watch-line", time = format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), format = f.name()));
            })?;
        }

        Cmd::Events { initial } => events_cmd(room, false, initial)?,

        Cmd::Volume { value, room_only, level_all } => volume_cmd(room, &store, value, volume_way(room_only, level_all))?,
        Cmd::Bass { value } => setting(room, &store, Setting::Bass, value)?,
        Cmd::Treble { value } => setting(room, &store, Setting::Treble, value)?,
        Cmd::Sub { value } => setting(room, &store, Setting::Sub, value)?,
        Cmd::Surround { value } => setting(room, &store, Setting::Surround, value)?,
        Cmd::Height { value } => setting(room, &store, Setting::Height, value)?,
        Cmd::Surrounds { value } => setting(room, &store, Setting::SurroundsOn, value)?,
        Cmd::MusicMode { value } => setting(room, &store, Setting::MusicMode, value)?,
        Cmd::MusicSurround { value } => setting(room, &store, Setting::MusicSurround, value)?,
        Cmd::Delay { value } => setting(room, &store, Setting::AudioDelay, value)?,
        Cmd::Crossover { value } => setting(room, &store, Setting::Crossover, value)?,
        Cmd::Loudness { value } => setting(room, &store, Setting::Loudness, value)?,
        Cmd::Night { value } => setting(room, &store, Setting::Night, value)?,
        Cmd::Speech { value } => setting(room, &store, Setting::Speech, value)?,
        Cmd::Light { value } => setting(room, &store, Setting::Light, value)?,
        Cmd::Lock { value } => setting(room, &store, Setting::Lock, value)?,
        Cmd::Trueplay { value } => setting(room, &store, Setting::Trueplay, value)?,
        Cmd::TvVolume { value } => setting(room, &store, Setting::TvVolume, Some(value))?,
        Cmd::Tv => println!("{}", control::select_tv(&speaker(room)?)?),
        Cmd::LineIn { from } => println!("{}", select_line_in(room, from.as_deref())?),

        Cmd::Film(hold) => apply_or_hold(room, &store, "film", &hold)?,
        Cmd::Music(hold) => apply_or_hold(room, &store, "music", &hold)?,
        Cmd::Late(hold) => apply_or_hold(room, &store, "late", &hold)?,
        Cmd::Party(hold) => apply_or_hold(room, &store, "party", &hold)?,
        Cmd::Profile { name, hold } => apply_or_hold(room, &store, &name, &hold)?,
        Cmd::Save { name } => println!("{}", control::save_profile(&speaker(room)?, &store, &name)?),
        Cmd::Profiles => {
            for (name, saved) in control::profiles(&store) {
                let about = if saved { msg!("cli-profile-saved") } else { profile::about(&name).unwrap_or_default() };
                println!("  {name:14} {}", paint.dim(&about));
            }
            println!("\n  {}", msg!("cli-profiles-hint", apply = "sonostune profile <name>", save = "sonostune save <name>"));
        }
        Cmd::Export { name } => println!("{}", share::export(&store, &name)?),
        Cmd::Import { text, name } => println!("{}", share::import_with(&store, &text, name.as_deref(), || import_room(room))?),
        Cmd::Undo => println!("{}", control::undo(&speaker(room)?, &store)?),
        Cmd::Blind { setting, values, rounds, keep } => {
            blind_cmd(room, &store, &setting, &values, rounds, keep, false)?;
        }
        Cmd::Backup { file } => println!("{}", back_up(room, file)?),
        Cmd::Restore { file, yes } => println!("{}", restore(room, file, yes, false)?),

        #[cfg(feature = "measure")]
        Cmd::Measure { volume, secs, pairs, force, ungroup, yes, mic_test, show, picture, setting, values, seat } => {
            measure_cmd(room, &store, &paint, volume, secs, pairs, force, ungroup, yes, mic_test, show, picture, setting, values, seat)?
        }

        #[cfg(feature = "measure")]
        Cmd::SubHelper { volume, secs, pairs, range, step, force, ungroup, yes, apply } => {
            sub_helper_cmd(room, &store, volume, secs, pairs, range, step, force, ungroup, yes, apply)?
        }

        #[cfg(feature = "measure")]
        Cmd::Seats { room_only } => print!("{}", seats_text(&store, room_only, &paint)?),

        #[cfg(feature = "measure")]
        Cmd::Compare { before, after, room_only, explain } => {
            let files = compare_files(before, after)?;
            print!("{}", compare_text(&store, files, room_only, explain, &paint)?);
        }

        #[cfg(feature = "measure")]
        Cmd::Suggest { try_it } => print!("{}", suggest_text(&crate::app::suggest::run(&speaker(room)?, &store, try_it)?, &paint)),

        Cmd::Now => {
            let sp = speaker(room)?;
            let rooms = || UpnpNetwork.find().unwrap_or_default();
            let (n, leader) = playback::now_with_leader(&sp, &ours, &rooms, &open)?;
            println!();
            println!("  {}  {}", paint.bold(&clean_text(&sp.player().room)), paint.dim(&clean_text(&sp.player().address)));
            if let Some(leader) = leader {
                println!("  {}", msg!("cli-plays-with", leader = leader.as_str()));
            }
            for (name, val) in now_lines(&n) {
                println!("  {name:9} {val}");
            }
            println!();
        }
        Cmd::Pause { all: true } => {
            let report = everywhere(room, pause_all::Which::Pause)?;
            println!("{}", report.text());
            report_ok(&report)?
        }
        Cmd::Resume { all: true } => {
            let report = everywhere(room, pause_all::Which::Resume)?;
            println!("{}", report.text());
            report_ok(&report)?
        }
        Cmd::Pause { .. } => do_action(room, Action::Pause)?,
        Cmd::Resume { .. } => do_action(room, Action::Resume)?,
        Cmd::Next => do_action(room, Action::Next)?,
        Cmd::Previous => do_action(room, Action::Previous)?,
        Cmd::Seek { time } => {
            do_action(room, Action::Seek(seek_time(&time)?))?
        }

        Cmd::Group { other_room } => {
            let sp = speaker(room)?;
            let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address)
                .map_err(|_| msg!("cli-cant-see-rooms"))?;
            println!("{}", grouping::group(&sp, &rooms, &other_room)?);
        }
        Cmd::Ungroup => println!("{}", grouping::ungroup(&speaker(room)?)?),
        Cmd::Move { to_room } => println!("{}", move_music_to(room, &to_room)?),
        Cmd::Recover { forget } => recover_cmd(room, forget)?,
        Cmd::Tuning { action } => match action {
            TuningCmd::Save => {
                let sp = speaker(room)?;
                println!("{}", msg!("cli-tuning-asking", room = clean_text(&sp.player().room)));
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let saved = tuning::save(&sp, &UpnpEvents::new(&sp.player().address), &store, now, FIRST_NOTICE)?;
                for w in &saved.warnings {
                    println!("{w}");
                }
                println!("{}", msg!("cli-tuning-saved", file = saved.path.display().to_string()));
                println!("{}", saved.tuning.summary());
            }
            TuningCmd::Show { file } => println!("{}", tuning::show(&store, &file)?),
        },
        Cmd::Fade { way, time, to } => println!("{}", fade_cmd(room, way, &time, to, &store, false)?),
        Cmd::Ceiling { level } => match level.as_deref().map(str::trim) {
            Some(w) if w.eq_ignore_ascii_case("watch") => ceiling_watch(room, &store)?,
            Some(raw) => println!("{}", ceiling::set(&speaker(room)?, &store, crate::domain::ceiling::parse(raw)?, ceiling::Via::Terminal)?),
            None => println!("{}", ceiling::show(&store)?),
        },
        Cmd::Sleep { time, fade: Some(fade) } => println!("{}", sleep_fading(room, time.as_deref(), &fade, &store, false)?),
        Cmd::Sleep { time, fade: None } => {
            let sp = speaker(room)?;
            println!(
                "{}",
                match time {
                    Some(t) => sleep::set(&sp, crate::domain::sleep::parse(&t)?)?,
                    None => sleep::status(&sp)?,
                }
            );
        }

        Cmd::Queue { action } => queue_command(room, queue_plan(action.unwrap_or(QueueCmd::List))?)?,

        Cmd::History { cmd: Some(HistoryCmd::Record), .. } => history_record(room)?,
        Cmd::History { cmd, words, limit } => history_cmd(&store, cmd.unwrap_or(HistoryCmd::Show { words, limit }))?,
        Cmd::Auto { cmd } => match cmd {
            Some(AutoCmd::Add { rule }) => println!("{}", auto::add(&store, &rule.iter().map(String::as_str).collect::<Vec<_>>())?),
            Some(AutoCmd::Remove { number }) => println!("{}", auto::remove(&store, &number)?),
            Some(AutoCmd::List) => auto_list(room, &store)?,
            None => auto_run(room, &store)?,
        },
        Cmd::Alarm { action: Some(AlarmCmd::Soft) } => alarm_soft_run(room, &store)?,
        Cmd::Alarm { action } => {
            let sp = speaker(room)?;
            match action.unwrap_or(AlarmCmd::List) {
                AlarmCmd::List => print!("{}", alarm_table(&alarms::list(&sp, sp.player())?)),
                AlarmCmd::Add { time, days, volume, play, soft } => println!("{}", alarm_add(&sp, &time, &days, &volume, play.as_deref(), soft.as_deref())?),
                AlarmCmd::On { id } => println!("{}", alarms::set_enabled(&sp, &id, true)?),
                AlarmCmd::Off { id } => println!("{}", alarms::set_enabled(&sp, &id, false)?),
                AlarmCmd::Remove { id } => println!("{}", crate::app::soft::remove(&sp, &store, &id)?),
                AlarmCmd::Soft => unreachable!("handled before the speaker is asked for"),
            }
        }

        Cmd::Library { server, path, id, play, add, yes } => library_command(room, server, path, id, play, add, yes)?,
        Cmd::Favourites => {
            let sp = speaker(room)?;
            print!("{}", library_table(&favourites::favourites(&sp)?, true));
        }
        Cmd::Playlists => {
            let sp = speaker(room)?;
            print!("{}", library_table(&favourites::playlists(&sp)?, false));
        }
        Cmd::Play { favourite: Some(q), yes, .. } => play_library(room, true, &q, yes)?,
        Cmd::Play { playlist: Some(q), yes, .. } => play_library(room, false, &q, yes)?,
        Cmd::Play { file, timing, shuffle, queue, add, yes, .. } => {
            let file = file.ok_or_else(|| msg!("cli-say-what-to-play"))?;
            if link::looks_like_link(&file.to_string_lossy()) {
                let used: Vec<String> = [(queue, "--queue"), (add, "--add"), (shuffle, "--shuffle"), (timing, "--timing"), (yes, "--yes")].into_iter().filter(|(on, _)| *on).map(|(_, n)| n.to_string()).collect();
                if !used.is_empty() {
                    return Err(msg!("cli-link-only", flags = list_comma(&used), count = (used.len() as i64)).into());
                }
                // checked before the speaker is asked anything
                let ready = web::prepare(&WebLinks, &file.to_string_lossy())?;
                let (sp, lead) = playing_speaker(room)?;
                web::start(&sp, &ready)?;
                println!("{}", lead.playing(&ready.title).unwrap_or_else(|| msg!("cli-playing-on", title = ready.title.as_str(), room = sp.player().room.as_str())));
                println!("{}", paint.dim(&msg!("cli-web-hint", command = "sonostune pause")));
                return Ok(());
            }
            if queue || add {
                if yes && add {
                    return Err(msg!("cli-add-no-yes").into());
                }
                if timing {
                    return Err(msg!("cli-timing-queue").into());
                }
                return queue_list(room, &file, shuffle, if add { Mode::Add } else { Mode::Replace }, yes, &paint);
            }
            if yes {
                return Err(msg!("cli-yes-needs").into());
            }
            if is_list(&file) {
                if timing {
                    return Err(msg!("cli-timing-one").into());
                }
                return play_list(room, &file, shuffle, &paint);
            }
            if shuffle {
                return Err(msg!("cli-shuffle-needs").into());
            }
            let (sp, lead) = playing_speaker(room)?;
            let served = play_file(&sp, &LocalServer, &file)?;
            println!("{}", lead.playing(&name_of(&file)).unwrap_or_else(|| msg!("cli-playing-on", title = name_of(&file), room = sp.player().room.as_str())));
            println!("{}", paint.dim(&msg!("cli-keep-open")));
            let hint = crate::app::play::firewall_hint(&*served, crate::app::play::FETCH_WAIT);
            if timing {
                match served.first_fetch_ms() {
                    0 => println!("{}", msg!("cli-timing-never")),
                    ms => println!("{}", msg!("cli-timing-ms", ms = ms.to_string())),
                }
            }
            if let Some(h) = hint {
                eprintln!("{h}");
            }
            hold(&*served);
        }
        Cmd::Serve { file } => {
            // only used to pick the right network; nothing is sent
            let toward = speaker(room).map(|s| s.player().address.clone()).unwrap_or_else(|_| "1.1.1.1".into());
            let srv = start_file_server(&file, &toward)?;
            println!("{}", msg!("cli-sharing", name = name_of(&file), url = srv.url.as_str()));
            println!("{}", paint.dim(&msg!("cli-share-warning")));
            hold(&srv);
        }
        Cmd::Say { text, all, volume } => {
            let words = text.join(" ");
            if words.trim().is_empty() {
                return Err(msg!("cli-say-what", command = "sonostune say dinner is ready").into());
            }
            announce_done(&announced(room, all, volume, Heard::Words(words))?)?
        }
        Cmd::Announce { file, all, volume } => announce_done(&announced(room, all, volume, Heard::File(file))?)?,

        #[cfg(feature = "spectrum")]
        Cmd::Spectrum { file, bands } => super::spectrum::terminal_spectrum(&file, bands.clamp(4, 200))?,

        Cmd::Window => unreachable!("handled in main"),
    }
    Ok(())
}

/// The two files given to `compare`, or none to compare the newest two.
#[cfg(feature = "measure")]
fn compare_files(before: Option<PathBuf>, after: Option<PathBuf>) -> R<Option<(PathBuf, PathBuf)>> {
    match (before, after) {
        (Some(a), Some(b)) => Ok(Some((a, b))),
        (None, None) => Ok(None),
        _ => Err(msg!("cli-compare-two", example = "sonostune compare before.csv after.csv").into()),
    }
}

// ------------------------------------------------------------------ --json

/// The commands that keep running or ask questions have no one-line answer, so --json refuses them by name.
/// A new command goes on one side here or in `json_answer` below (both name every command), and in the
/// test `every_command_is_answered_in_json_or_refused_by_name`.
fn not_for_json(cmd: &Cmd) -> Option<&'static str> {
    match cmd {
        Cmd::Watch { .. } => Some("watch"),
        // without --yes it asks a question; with it the one answer is the result
        Cmd::Restore { yes: false, .. } => Some("restore"),
        Cmd::Check { watch: true, .. } => Some("check --watch"),
        Cmd::Paths => Some("paths"),
        Cmd::Alarm { action: Some(AlarmCmd::Soft) } => Some("alarm soft"),
        Cmd::Recover { .. } => Some("recover"),
        Cmd::Play { .. } => Some("play"),
        Cmd::Serve { .. } => Some("serve"),
        Cmd::Tuning { .. } => Some("tuning"),
        Cmd::Auto { cmd: None } => Some("auto"),
        Cmd::Ceiling { level: Some(w) } if w.trim().eq_ignore_ascii_case("watch") => Some("ceiling watch"),
        Cmd::History { cmd: Some(HistoryCmd::Record), .. } => Some("history record"),
        Cmd::Window => Some("window"),
        // a profile for a while keeps running until the time is up
        Cmd::Film(Hold { for_a_while: Some(_) }) | Cmd::Music(Hold { for_a_while: Some(_) }) | Cmd::Late(Hold { for_a_while: Some(_) }) | Cmd::Party(Hold { for_a_while: Some(_) }) => Some("--for"),
        Cmd::Profile { hold: Hold { for_a_while: Some(_) }, .. } => Some("--for"),
        // looking around a music server has a JSON answer; putting something on the speaker doesn't
        Cmd::Library { play: true, .. } => Some("library play"),
        Cmd::Library { add: true, .. } => Some("library add"),
        // only looking at the queue has a JSON answer; changes to it stay plain text
        Cmd::Queue { action: Some(a) } => match a {
            QueueCmd::List => None,
            QueueCmd::Play { .. } => Some("queue play"),
            QueueCmd::Remove { .. } => Some("queue remove"),
            QueueCmd::Move { .. } => Some("queue move"),
            QueueCmd::Clear { .. } => Some("queue clear"),
            QueueCmd::Save { .. } => Some("queue save"),
        },
        #[cfg(feature = "measure")]
        Cmd::Measure { .. } => Some("measure"),
        #[cfg(feature = "measure")]
        Cmd::SubHelper { .. } => Some("sub-helper"),
        #[cfg(feature = "spectrum")]
        Cmd::Spectrum { .. } => Some("spectrum"),
        _ => None,
    }
}

/// A bug must not leave a script with a Rust backtrace: it gets the error object like any other failure.
fn json_panic_hook() {
    std::panic::set_hook(Box::new(|_| {
        say_line(&json::error(
            Code::Bug,
            &msg!("cli-bug"),
            &msg!("cli-bug-advice", url = "https://github.com/nijkampr/sonostune/issues"),
        ));
        std::process::exit(1);
    }));
}

/// `events --json`: a line of JSON for each change; a failure is the error object, as for every other command.
fn events_json(room: Option<&str>, initial: bool) {
    json_panic_hook();
    if let Err(e) = events_cmd(room, true, initial) {
        say_line(&json::error_from(code_of(&*e), &e.to_string()));
        std::process::exit(1);
    }
}

/// `--json`: print one line of JSON, or the error as JSON and a non-zero exit. Nothing else goes to the screen.
fn main_json(cmd: Option<Cmd>, room: Option<&str>) {
    json_panic_hook();
    let out = match cmd {
        None => Err(json::error(Code::Usage, &msg!("cli-json-needs-command"), &msg!("cli-json-needs-command-advice", command = "sonostune --json status"))),
        Some(cmd) => match not_for_json(&cmd) {
            Some(name) => Err(json::not_for_json(name)),
            None => json_answer(cmd, room).map_err(|e| match e.downcast_ref::<json::Structured>() {
                // already an answer of its own, with the fields of what happened
                Some(s) => s.0.clone(),
                None => json::error_from(code_of(&*e), &with_guard(&*e, e.to_string())),
            }),
        },
    };
    match out {
        Ok(line) => say_line(&line),
        Err(line) => {
            say_line(&line);
            std::process::exit(1);
        }
    }
}

/// A failure to reach a speaker with, when the switch for no network is on, the reason why nothing reached it.
fn with_guard(e: &(dyn std::error::Error + Send + Sync + 'static), text: String) -> String {
    if matches!(code_of(e), Code::NoSpeaker) && crate::adapters::demo::network_off() {
        format!("{text} {}", msg!("net-guard", var = crate::adapters::demo::NO_NETWORK))
    } else {
        text
    }
}

/// One line on stdout, flushed. False when nobody reads it any more (a closed pipe).
fn try_say_line(line: &str) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").and_then(|_| out.flush()).is_ok()
}

/// One line on stdout. A reader that went away (a closed pipe, `| head -0`) is its own business: no panic, no second message.
fn say_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|_| out.flush());
}

/// Show one setting, or change it, as JSON.
fn json_setting(room: Option<&str>, store: &FileStore, s: Setting, value: Option<String>) -> R<String> {
    let sp = speaker(room)?;
    Ok(match value {
        None => json::setting(s, &sp.read()?),
        Some(raw) => json::ok(&control::change(&sp, store, s, s.parse(&raw)?, true)?),
    })
}

/// The same commands as `run`, answered as JSON. The answer comes from the same use case; only the printing differs.
fn json_answer(cmd: Cmd, room: Option<&str>) -> R<String> {
    let store = FileStore::open();
    Ok(match cmd {
        Cmd::Rooms => {
            let found = UpnpNetwork.find()?;
            if found.is_empty() {
                return Err(not_found());
            }
            // a pin file that can't be read only costs the order, so the warning stays out of the JSON
            let (listed, _) = rooms::list(&store, found);
            json::rooms(&listed, store.remembered().map(|p| p.uuid).as_deref())
        }
        Cmd::Check { .. } => json::check(&run_check()),
        Cmd::Pin { room } => json::ok(&rooms::pin(&store, &found_rooms()?, &room)?),
        Cmd::Unpin { room } => json::ok(&rooms::unpin(&store, &room)?),
        Cmd::Use { room } => match connect(&UpnpNetwork, &store, Some(&room))? {
            Connected::Ready(p) => json::ok(&msg!("cli-now-controls", room = p.room.as_str(), address = p.address.as_str())),
            Connected::Pick(list) => return Err(Coded::boxed(Code::SeveralRooms, pick_message(&list))),
        },
        Cmd::Status { .. } => {
            let sp = speaker(room)?;
            json::status(sp.player(), &sp.read()?)
        }

        Cmd::Volume { value, room_only, level_all } => json_volume(room, &store, value, volume_way(room_only, level_all))?,
        Cmd::Bass { value } => json_setting(room, &store, Setting::Bass, value)?,
        Cmd::Treble { value } => json_setting(room, &store, Setting::Treble, value)?,
        Cmd::Sub { value } => json_setting(room, &store, Setting::Sub, value)?,
        Cmd::Surround { value } => json_setting(room, &store, Setting::Surround, value)?,
        Cmd::Height { value } => json_setting(room, &store, Setting::Height, value)?,
        Cmd::Surrounds { value } => json_setting(room, &store, Setting::SurroundsOn, value)?,
        Cmd::MusicMode { value } => json_setting(room, &store, Setting::MusicMode, value)?,
        Cmd::MusicSurround { value } => json_setting(room, &store, Setting::MusicSurround, value)?,
        Cmd::Delay { value } => json_setting(room, &store, Setting::AudioDelay, value)?,
        Cmd::Crossover { value } => json_setting(room, &store, Setting::Crossover, value)?,
        Cmd::Loudness { value } => json_setting(room, &store, Setting::Loudness, value)?,
        Cmd::Night { value } => json_setting(room, &store, Setting::Night, value)?,
        Cmd::Speech { value } => json_setting(room, &store, Setting::Speech, value)?,
        Cmd::Light { value } => json_setting(room, &store, Setting::Light, value)?,
        Cmd::Lock { value } => json_setting(room, &store, Setting::Lock, value)?,
        Cmd::Trueplay { value } => json_setting(room, &store, Setting::Trueplay, value)?,
        Cmd::TvVolume { value } => json_setting(room, &store, Setting::TvVolume, Some(value))?,
        Cmd::Tv => json::ok(&control::select_tv(&speaker(room)?)?),
        Cmd::LineIn { from } => json::ok(&select_line_in(room, from.as_deref())?),

        // a profile for a while is refused by not_for_json before this runs
        Cmd::Film(_) => json::ok(&control::apply_profile(&speaker(room)?, &store, "film")?),
        Cmd::Music(_) => json::ok(&control::apply_profile(&speaker(room)?, &store, "music")?),
        Cmd::Late(_) => json::ok(&control::apply_profile(&speaker(room)?, &store, "late")?),
        Cmd::Party(_) => json::ok(&control::apply_profile(&speaker(room)?, &store, "party")?),
        Cmd::Profile { name, .. } => json::ok(&control::apply_profile(&speaker(room)?, &store, &name)?),
        Cmd::Save { name } => json::ok(&control::save_profile(&speaker(room)?, &store, &name)?),
        Cmd::Profiles => json::profiles(&control::profiles(&store)),
        Cmd::Export { name } => json::ok(&share::export(&store, &name)?),
        Cmd::Import { text, name } => json::ok(&share::import_with(&store, &text, name.as_deref(), || import_room(room))?),
        Cmd::Undo => json::ok(&control::undo(&speaker(room)?, &store)?),
        // asks its questions on stderr and reads the answers from stdin, so the one line on stdout is the result
        Cmd::Blind { setting, values, rounds, keep } => json::blind(&blind_cmd(room, &store, &setting, &values, rounds, keep, true)?),
        Cmd::Backup { file } => json::ok(&back_up(room, file)?),
        Cmd::Restore { file, yes } => json::ok(&restore(room, file, yes, true)?),

        #[cfg(feature = "measure")]
        Cmd::Compare { before, after, room_only, .. } => {
            use crate::app::compare::compare_saved;
            use crate::domain::compare::Which;
            let files = compare_files(before, after)?;
            let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
            json::compare(&compare_saved(&store, files.as_ref().map(|(a, b)| (a.as_path(), b.as_path())), which)?)
        }

        #[cfg(feature = "measure")]
        Cmd::Suggest { try_it } => json::suggest(&crate::app::suggest::run(&speaker(room)?, &store, try_it)?),

        Cmd::Now => {
            let sp = speaker(room)?;
            json::now(sp.player(), &playback::now(&sp, ours(&sp).as_deref())?)
        }
        Cmd::Pause { all: true } => json_everywhere(room, pause_all::Which::Pause)?,
        Cmd::Resume { all: true } => json_everywhere(room, pause_all::Which::Resume)?,
        Cmd::Pause { .. } => json::ok(&act(room, Action::Pause)?),
        Cmd::Resume { .. } => json::ok(&act(room, Action::Resume)?),
        Cmd::Next => json::ok(&act(room, Action::Next)?),
        Cmd::Previous => json::ok(&act(room, Action::Previous)?),
        Cmd::Seek { time } => json::ok(&act(room, Action::Seek(seek_time(&time)?))?),

        Cmd::Group { other_room } => {
            let sp = speaker(room)?;
            let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address)
                .map_err(|_| msg!("cli-cant-see-rooms"))?;
            json::ok(&grouping::group(&sp, &rooms, &other_room)?)
        }
        Cmd::Ungroup => json::ok(&grouping::ungroup(&speaker(room)?)?),
        Cmd::Move { to_room } => json::ok(&move_music_to(room, &to_room)?),
        Cmd::Fade { way, time, to } => json::ok(&fade_cmd(room, way, &time, to, &store, true)?),
        Cmd::Ceiling { level } => match level.as_deref().map(str::trim) {
            Some(w) if w.eq_ignore_ascii_case("watch") => return Err(msg!("cli-json-not-that").into()),
            Some(raw) => json::ok(&ceiling::set(&speaker(room)?, &store, crate::domain::ceiling::parse(raw)?, ceiling::Via::Terminal)?),
            None => json::ceilings(&ceiling::all(&store)?),
        },
        Cmd::Sleep { time, fade: Some(fade) } => json::ok(&sleep_fading(room, time.as_deref(), &fade, &store, true)?),
        Cmd::Sleep { time, fade: None } => {
            let sp = speaker(room)?;
            match time {
                Some(t) => json::ok(&sleep::set(&sp, crate::domain::sleep::parse(&t)?)?),
                None => json::sleep(sleep::remaining(&sp)?),
            }
        }

        Cmd::History { cmd, words, limit } => match cmd.unwrap_or(HistoryCmd::Show { words, limit }) {
            HistoryCmd::Show { words, limit } => json::history(&crate::app::history::find(&store, &words.join(" "), limit)?),
            HistoryCmd::On => json::ok(&crate::app::history::switch(&store, true)?),
            HistoryCmd::Off => json::ok(&crate::app::history::switch(&store, false)?),
            HistoryCmd::Clear => json::ok(&crate::app::history::clear(&store)?),
            HistoryCmd::Export { file } => json::ok(&history_export(&store, &file)?),
            // refused by not_for_json before this runs
            HistoryCmd::Record => return Err(msg!("cli-json-not-that").into()),
        },
        Cmd::Auto { cmd } => match cmd {
            Some(AutoCmd::Add { rule }) => json::ok(&auto::add(&store, &rule.iter().map(String::as_str).collect::<Vec<_>>())?),
            Some(AutoCmd::Remove { number }) => json::ok(&auto::remove(&store, &number)?),
            Some(AutoCmd::List) => {
                let file = store.load_auto()?;
                let caps = list_caps(room, &store);
                json::auto_rules(&file, caps.as_ref())
            }
            None => return Err(msg!("cli-json-not-auto").into()),
        },
        Cmd::Alarm { action } => {
            let sp = speaker(room)?;
            match action.unwrap_or(AlarmCmd::List) {
                AlarmCmd::List => json::alarms(&alarms::list(&sp, sp.player())?, sp.player()),
                AlarmCmd::Add { time, days, volume, play, soft } => json::ok(&alarm_add(&sp, &time, &days, &volume, play.as_deref(), soft.as_deref())?),
                AlarmCmd::On { id } => json::ok(&alarms::set_enabled(&sp, &id, true)?),
                AlarmCmd::Off { id } => json::ok(&alarms::set_enabled(&sp, &id, false)?),
                AlarmCmd::Remove { id } => json::ok(&crate::app::soft::remove(&sp, &store, &id)?),
                AlarmCmd::Soft => unreachable!("handled before the speaker is asked for"),
            }
        }

        Cmd::Queue { action: None | Some(QueueCmd::List) } => json::queue(&queue_edit::read(&queue_target(room)?.0)?),
        Cmd::Queue { .. } => return Err(msg!("cli-json-not-that").into()),
        Cmd::Library { play: true, .. } | Cmd::Library { add: true, .. } => return Err(msg!("cli-json-not-that").into()),
        Cmd::Library { server: None, .. } => json::music_servers(&music::servers(&UpnpServers)?),
        Cmd::Library { server: Some(q), path, id, .. } => {
            let list = music::servers(&UpnpServers)?;
            let server = music::pick_server(&list, &q)?;
            let view = music::look(&*UpnpServers.open(server), path.as_deref(), id.as_deref())?;
            json::music_listing(server, &view)
        }
        Cmd::Say { text, all, volume } => {
            let words = text.join(" ");
            if words.trim().is_empty() {
                return Err(msg!("cli-say-what", command = "sonostune say dinner is ready").into());
            }
            json_announced(room, all, volume, Heard::Words(words))?
        }
        Cmd::Announce { file, all, volume } => json_announced(room, all, volume, Heard::File(file))?,
        Cmd::Favourites => json::favourites(&favourites::favourites(&speaker(room)?)?),
        Cmd::Playlists => json::playlists(&favourites::playlists(&speaker(room)?)?),

        // refused by not_for_json before this runs. Named one by one, so a new command has to be put on one side or the other to compile.
        Cmd::Events { .. } | Cmd::Watch { .. } | Cmd::Paths | Cmd::Play { .. } | Cmd::Serve { .. } | Cmd::Tuning { .. } | Cmd::Recover { .. } | Cmd::Window => return Err(msg!("cli-json-not-that").into()),
        #[cfg(feature = "measure")]
        Cmd::Measure { .. } | Cmd::SubHelper { .. } | Cmd::Seats { .. } => return Err(msg!("cli-json-not-that").into()),
        #[cfg(feature = "spectrum")]
        Cmd::Spectrum { .. } => return Err(msg!("cli-json-not-that").into()),
    })
}

/// A word for a command line: in quotes when it has a space in it.
fn quoted(s: &str) -> String {
    if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() }
}

/// The servers, numbered, with how to look inside one.
fn servers_table(list: &[Server]) -> String {
    let n_w = list.len().to_string().len();
    let name_w = list.iter().map(|s| clean_text(&s.name).chars().count()).max().unwrap_or(4).min(40);
    let mut out = String::new();
    for (i, s) in list.iter().enumerate() {
        out += &format!("  {:>n_w$}  {:name_w$}  {}\n", i + 1, clean_text(&s.name), s.address);
    }
    out += &format!("\n  {}\n", msg!("cli-servers-hint", one = "sonostune library 1", two = format!("sonostune library {}", quoted(&clean_text(&list[0].name)))));
    out
}

/// What is in a folder, numbered, with how to open one and how to play it.
fn music_table(server: &Server, path: &str, view: &music::View) -> String {
    let mut out = String::new();
    let name = quoted(&clean_text(&server.name));
    let (title, children) = match view {
        music::View::Song(t) => {
            let len = t.duration.map(|d| format!("  {}", musicserver::length(d))).unwrap_or_default();
            let by = if t.artist.is_empty() { String::new() } else { format!("  {}", t.artist) };
            out += &format!("  {}\n\n  {}\n  {}\n", msg!("cli-music-song", details = format!("{}{by}{len}", t.title)), msg!("cli-music-play-it", command = format!("sonostune library {name} {} --play", quoted(path))), msg!("cli-music-or-add"));
            return out;
        }
        music::View::Folder { title, children, .. } => (title, children),
    };
    if children.nodes.is_empty() {
        out += &format!("  {}\n", msg!("cli-music-empty", title = clean_text(title)));
    }
    let n_w = children.nodes.len().to_string().len();
    let kind_w = children.nodes.iter().map(|n| n.shown().chars().count()).max().unwrap_or(4);
    let title_w = children.nodes.iter().map(|n| clean_text(n.title()).chars().count()).max().unwrap_or(5).min(48);
    for (i, n) in children.nodes.iter().enumerate() {
        let extra = match n {
            Node::Track(t) => [Some(t.artist.clone()).filter(|a| !a.is_empty()), t.duration.map(musicserver::length)].into_iter().flatten().collect::<Vec<_>>().join("  "),
            Node::Folder(f) => f.count.map(|c| msg!("cli-items-count", count = (c as i64))).unwrap_or_default(),
        };
        out += &format!("  {:>n_w$}  {:kind_w$}  {:title_w$}  {extra}\n", i + 1, n.shown(), clean_text(n.title()));
    }
    if children.truncated {
        out += &format!("\n  {}\n", msg!("cli-music-truncated", shown = (children.nodes.len() as i64), total = (children.total as i64)));
    }
    if children.elsewhere > 0 {
        out += &format!("\n  {}\n", musicserver::elsewhere_note(children.elsewhere, server));
    }
    if children.skipped > 0 {
        out += &format!("\n  {}\n", msg!("cli-music-skipped", count = (children.skipped as i64)));
    }
    if !children.nodes.is_empty() {
        let at = |n: usize| if path.is_empty() { n.to_string() } else { format!("{}/{n}", path.trim_matches('/')) };
        out += &format!("\n  {}\n", msg!("cli-music-open", command = format!("sonostune library {name} {}", quoted(&at(1)))));
        if !path.trim_matches('/').is_empty() {
            out += &format!("  {}\n", msg!("cli-music-play-all", command = format!("sonostune library {name} {} --play", quoted(path.trim_matches('/')))));
        }
    }
    out
}

/// Browse a music server, or put an album or a song from it on the speaker.
fn library_command(room: Option<&str>, server: Option<String>, path: Option<String>, id: Option<String>, play: bool, add: bool, yes: bool) -> R<()> {
    let list = music::servers(&UpnpServers)?;
    let Some(query) = server else {
        print!("{}", servers_table(&list));
        return Ok(());
    };
    let server = music::pick_server(&list, &query)?;
    let ms = UpnpServers.open(server);
    if !(play || add) {
        let view = music::look(&*ms, path.as_deref(), id.as_deref())?;
        print!("{}", music_table(server, path.as_deref().unwrap_or(""), &view));
        return Ok(());
    }
    let target = match (&id, &path) {
        (Some(id), _) => Target::Folder { id: id.clone(), title: id.clone() },
        (None, Some(p)) if !p.trim().trim_matches('/').is_empty() => music::resolve(&*ms, p)?,
        _ => return Err(msg!("cli-library-say-what", command = "sonostune library").into()),
    };
    let what = music::prepare(&*ms, target)?;
    let mode = if play { Mode::Replace } else { Mode::Add };
    let (sp, lead) = playing_speaker(room)?;
    if !what.one {
        if let Some(note) = lead.queue() {
            println!("{note}");
        }
    }
    let done = match music::start(&sp, &what, mode, yes)? {
        MusicStarted::Done(d) => d,
        MusicStarted::Replaces(replacing) => {
            if !ask(&replacing.question())? {
                nothing_changed();
                return Ok(());
            }
            match music::start(&sp, &what, mode, true)? {
                MusicStarted::Done(d) => d,
                MusicStarted::Replaces(_) => return Err(msg!("cli-queue-changed-asking").into()),
            }
        }
    };
    match (done.direct, lead.playing(&done.title)) {
        (true, Some(group)) => println!("{group}"),
        _ => println!("{}", done.words()),
    }
    println!("{}", msg!("cli-fetches", server = clean_text(&done.from)));
    Ok(())
}

/// The numbered list of favourites or playlists, with a hint on how to play one.
fn library_table(list: &[Entry], favourites: bool) -> String {
    // the words to type, never translated
    let noun = if favourites { "favourite" } else { "playlist" };
    if list.is_empty() {
        let command = format!("sonostune {noun}s");
        return format!("{}\n", if favourites { msg!("cli-no-favourites", command = command) } else { msg!("cli-no-playlists", command = command) });
    }
    let n_w = list.len().to_string().len();
    let kind_w = list.iter().map(|e| e.kind.shown().chars().count()).max().unwrap_or(5);
    let title_w = list.iter().map(|e| e.title.chars().count()).max().unwrap_or(5).min(48);
    let mut out = String::new();
    for (i, e) in list.iter().enumerate() {
        let from = if e.service.is_empty() { String::new() } else { format!("  {}", e.service) };
        out += &format!("  {:>n_w$}  {:kind_w$}  {:title_w$}{from}\n", i + 1, e.kind.shown(), clean_text(&e.title));
    }
    let first = &list[0];
    let name = if first.title.contains(' ') { format!("\"{}\"", first.title) } else { first.title.clone() };
    out += &format!("\n  {}\n", msg!("cli-entries-hint", one = format!("sonostune play --{noun} 1"), two = format!("sonostune play --{noun} {name}")));
    out
}

/// The answer to "no" to the replace question.
fn nothing_changed() {
    println!("{}", msg!("cli-nothing-changed"));
}

/// Play a favourite or a Sonos playlist. When it goes in the queue and the
/// queue holds songs, ask first, the same way `play --queue` does.
fn play_library(room: Option<&str>, favourite: bool, query: &str, yes: bool) -> R<()> {
    let (sp, lead) = playing_speaker(room)?;
    let (noun, list) = if favourite { ("favourite", favourites::favourites(&sp)?) } else { ("playlist", favourites::playlists(&sp)?) };
    let entry = library::pick(&list, noun, query)?;
    if matches!(entry.how(), library::How::Queue) {
        if let Some(note) = lead.queue() {
            println!("{note}");
        }
    }
    if let Started::Replaces(replacing) = favourites::start(&sp, entry, yes)? {
        if !ask(&replacing.question())? {
            nothing_changed();
            return Ok(());
        }
        favourites::start(&sp, entry, true)?;
    }
    println!("{}", lead.playing(&entry.title).unwrap_or_else(|| msg!("cli-playing-on", title = clean_text(&entry.title), room = sp.player().room.as_str())));
    Ok(())
}

/// Make an alarm from what was typed. Everything typed is read, and the favourite looked up (one that is
/// gone, or that matches twice, is said), before the speaker is asked to make anything.
fn alarm_add(sp: &UpnpSpeaker, time: &str, days: &str, volume: &str, play: Option<&str>, soft: Option<&str>) -> R<String> {
    let (time, days, volume) = (TimeOfDay::parse_typed(time)?, Recurrence::parse_typed(days)?, parse_volume(volume)?);
    let length = soft.map(crate::domain::fade::parse).transpose()?;
    let program = play.map(|q| alarms::resolve(sp, q)).transpose()?;
    match length {
        Some(length) => crate::app::soft::add(sp, &FileStore::open(), sp.player(), time, &days, volume, program.as_ref(), length),
        None => alarms::add_under(sp, &FileStore::open(), sp.player(), time, &days, volume, program.as_ref()),
    }
}

/// The alarms as lines of text: number, on or off, time, days, what it plays, and the room when it isn't this one.
fn alarm_table(l: &alarms::Listing) -> String {
    let mut out = String::new();
    if l.rows.is_empty() {
        out += &format!("{}\n{}\n", msg!("cli-alarms-none"), msg!("cli-alarms-add", command = "sonostune alarm add 07:30 --days weekdays"));
    }
    let id_w = l.rows.iter().map(|r| r.alarm.id.chars().count()).max().unwrap_or(1);
    let time_w = l.rows.iter().map(|r| r.alarm.time_words().chars().count()).max().unwrap_or(5);
    let days_w = l.rows.iter().map(|r| r.alarm.days().words().chars().count()).max().unwrap_or(4);
    let (on, off) = (msg!("cli-alarm-on"), msg!("cli-alarm-off"));
    let state_w = on.chars().count().max(off.chars().count());
    for r in &l.rows {
        let a = &r.alarm;
        let volume = a.volume_percent().map(|v| msg!("cli-alarm-volume", volume = v.to_string())).unwrap_or_default();
        let room = r.room.as_ref().map(|n| format!("   {}", msg!("cli-alarm-in", room = n.as_str()))).unwrap_or_default();
        let state = if a.enabled { &on } else { &off };
        out += &format!("  {:>id_w$}  {state:state_w$}  {:time_w$}  {:days_w$}  {}{volume}{room}\n", a.id, a.time_words(), a.days().words(), a.plays());
    }
    if l.unreadable > 0 {
        out += &format!("\n  {}\n", msg!("cli-alarms-unreadable", count = (l.unreadable as i64)));
    }
    if !l.rows.is_empty() {
        out += &format!("\n  {}\n", msg!("cli-alarms-footer", command = "sonostune alarm on|off|remove <number>"));
    }
    out
}

/// What a `queue` command asks for, read before the speaker is asked anything.
#[derive(Debug, PartialEq, Eq)]
enum QueuePlan {
    List,
    Play(usize),
    Remove { block: Block, yes: bool, expect: Option<String> },
    Move { from: usize, to: usize, yes: bool, expect: Option<String> },
    Clear { yes: bool },
    Save { name: String, yes: bool },
}

fn queue_plan(action: QueueCmd) -> R<QueuePlan> {
    Ok(match action {
        QueueCmd::List => QueuePlan::List,
        QueueCmd::Play { number } => QueuePlan::Play(pq::parse_number(&number)?),
        QueueCmd::Remove { tracks, yes, expect } => QueuePlan::Remove { block: pq::parse_block(&tracks)?, yes, expect },
        QueueCmd::Move { words, yes, expect } => {
            let (from, to) = pq::parse_move(&words)?;
            QueuePlan::Move { from, to, yes, expect }
        }
        QueueCmd::Clear { yes } => QueuePlan::Clear { yes },
        QueueCmd::Save { name, yes } => {
            let name = clean_text(&name.join(" "));
            if name.is_empty() {
                return Err(msg!("cli-queue-name", example = "sonostune queue save \"Friday night\"").into());
            }
            QueuePlan::Save { name, yes }
        }
    })
}

/// The speaker whose queue it is: this room's, or the room that leads its group, and what to say when it is the leader's.
fn queue_target(room: Option<&str>) -> R<(UpnpSpeaker, Option<String>)> {
    let sp = speaker(room)?;
    let t = queue_edit::target(&UpnpNetwork, &sp)?;
    Ok(match t.note {
        None => (sp, None),
        Some(note) => (UpnpSpeaker::new(t.player), Some(note)),
    })
}

fn queue_speaker(room: Option<&str>) -> R<UpnpSpeaker> {
    let (sp, note) = queue_target(room)?;
    if let Some(note) = note {
        println!("{note}");
    }
    Ok(sp)
}

fn queue_command(room: Option<&str>, plan: QueuePlan) -> R<()> {
    let sp = queue_speaker(room)?;
    match plan {
        QueuePlan::List => print!("{}", queue_table(&queue_edit::read(&sp)?)),
        QueuePlan::Play(n) => println!("{}", queue_edit::play(&sp, &queue_edit::read(&sp)?, n)?),
        // what goes is shown and asked about first; the speaker also checks the queue is the one we read
        QueuePlan::Remove { block, yes, expect } => {
            let snap = queue_edit::read(&sp)?;
            let question = queue_edit::remove_question(&snap, block)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, block.first, t)?;
            }
            if yes || ask(&question)? {
                println!("{}", queue_edit::remove(&sp, &snap, block)?);
            } else {
                declined();
            }
        }
        QueuePlan::Move { from, to, yes, expect } => {
            let snap = queue_edit::read(&sp)?;
            let question = queue_edit::move_question(&snap, from, to)?;
            if let Some(t) = &expect {
                queue_edit::expect(&snap, from, t)?;
            }
            if yes || ask(&question)? {
                println!("{}", queue_edit::move_track(&sp, &snap, from, to)?);
            } else {
                declined();
            }
        }
        QueuePlan::Save { name, yes } => match queue_edit::save_checked(&sp, &clean_text(&sp.player().room), &name, yes)? {
            queue_edit::Saved::Done(said) => println!("{said}"),
            queue_edit::Saved::NameTaken(question) => {
                if ask(&question)? {
                    if let queue_edit::Saved::Done(said) = queue_edit::save_checked(&sp, &clean_text(&sp.player().room), &name, true)? {
                        println!("{said}");
                    }
                } else {
                    declined();
                }
            }
        },
        QueuePlan::Clear { yes } => {
            let e = queue_edit::emptying(&sp)?;
            if e.tracks == 0 {
                println!("{}", msg!("cli-queue-already-empty", room = e.room.as_str()));
            } else if yes || ask(&e.question())? {
                println!("{}", queue_edit::clear(&sp, &e.room)?);
            } else {
                declined();
            }
        }
    }
    Ok(())
}

/// The question was answered with no.
fn declined() {
    println!("{}", msg!("cli-nothing-changed"));
}

/// The queue as lines of text: the number, a marker on the track that plays, the track and its length.
fn queue_table(s: &Snapshot) -> String {
    if s.tracks.is_empty() {
        return format!("{}\n{}\n", msg!("cli-queue-is-empty", room = s.room.as_str()), msg!("cli-queue-put-songs", command = "sonostune play <folder> --queue"));
    }
    let w = s.tracks.len().to_string().len();
    let mut out = format!("  {}\n\n", msg!("cli-queue-head", room = s.room.as_str(), tracks = pq::tracks(s.tracks.len())));
    for (i, t) in s.tracks.iter().enumerate() {
        let mark = if s.current == Some(i + 1) { '>' } else { ' ' };
        let len = pq::length(t);
        let len = if len.is_empty() { len } else { format!("  {len}") };
        out += &format!("{mark} {:>w$}  {}{len}\n", i + 1, pq::label(t));
    }
    if s.current.is_some() {
        out += &format!("\n  {}", msg!("cli-queue-marker"));
    }
    out += &format!("\n  {}\n", msg!("cli-queue-change", command = "sonostune queue play <number>, remove <number or 3-5>, move <number> to <place>, clear, save <name>"));
    out
}

/// The time `seek` was given, or a sentence on what to type instead.
fn seek_time(text: &str) -> R<Duration> {
    if text.trim_start().starts_with('-') {
        return Err(msg!("cli-seek-negative").into());
    }
    parse_clock(text).ok_or_else(|| msg!("cli-seek-unreadable", text = text).into())
}

/// How our own file server's addresses start, as this speaker sees them.
fn ours(sp: &dyn Speaker) -> Option<String> {
    LocalServer.url_prefix(&sp.player().address)
}

/// `backup`: save every room to a new file.
fn back_up(room: Option<&str>, file: Option<PathBuf>) -> R<String> {
    if room.is_some() {
        return Err(msg!("cli-backup-and-room").into());
    }
    let path = file.unwrap_or_else(|| PathBuf::from(backup::DEFAULT_FILE));
    // a name that is taken is refused before anything is read from the speakers
    if path.exists() {
        return Err(msg!("backup-file-exists", file = path.display().to_string()).into());
    }
    House::new(found_rooms()?).back_up(&path)
}

/// `restore`: show what would change, ask, then write it.
/// With `json` nothing is printed on the way: the one answer is the caller's.
fn restore(room: Option<&str>, file: Option<PathBuf>, yes: bool, json: bool) -> R<String> {
    if room.is_some() {
        return Err(msg!("cli-backup-and-room").into());
    }
    let path = file.unwrap_or_else(|| PathBuf::from(backup::DEFAULT_FILE));
    // the file is read and checked before the network is asked anything
    let saved = super::backup::read(&path)?;
    let house = House::new(found_rooms()?);
    let plan = house.plan(&saved)?;
    // every room of the backup is gone or another model: a script must see that nothing was put back
    if plan.nothing_restorable() {
        return Err(Coded::boxed(Code::NothingRestored, plan.text()));
    }
    if let Some(why) = plan.refused() {
        return Err(why.to_string().into());
    }
    // nothing to write: the preview says so, once
    if !plan.can_apply() {
        return Ok(plan.text());
    }
    if !json {
        println!("{}\n", plan.text());
    }
    if !yes && !ask(&msg!("cli-restore-ask"))? {
        return Ok(msg!("cli-restore-cancelled"));
    }
    // Ctrl-C (and SIGTERM, SIGHUP) stops the restore and puts back what was written; without the handler a Ctrl-C
    // would end the program halfway, so it doesn't start then
    // A second press while things are being put back only says so: leaving then would leave rooms half changed.
    let stop = Arc::new(backup::Stopper::default());
    let flag = stop.clone();
    if let Err(e) = ctrlc::set_handler(move || match flag.press() {
        backup::Press::Stopping => eprintln!("\n{}", msg!("cli-restore-stopping")),
        backup::Press::StillPuttingBack => eprintln!("\n{}", msg!("cli-restore-still-putting-back")),
        backup::Press::Leave => std::process::exit(130),
    }) {
        return Err(msg!("cli-restore-no-ctrlc", why = e.to_string()).into());
    }
    house.put_back(&plan, &stop)
}

/// Pause or resume every room of the house.
fn everywhere(room: Option<&str>, which: pause_all::Which) -> R<pause_all::Report> {
    if room.is_some() {
        return Err(msg!("cli-all-and-room").into());
    }
    Ok(super::everywhere::run(found_rooms()?, which))
}

/// A run where a room could not be reached or refused ends with a message and a failing exit code, so a script notices.
fn report_ok(report: &pause_all::Report) -> R<()> {
    match (report.any_failed(), report.resuming) {
        (false, _) => Ok(()),
        (true, false) => Err(msg!("everywhere-some-failed").into()),
        (true, true) => Err(msg!("everywhere-some-failed-resume").into()),
    }
}

/// `--json` for `pause --all` and `resume --all`: the fields of the report, and a failing exit code when a room failed.
fn json_everywhere(room: Option<&str>, which: pause_all::Which) -> R<String> {
    let report = everywhere(room, which)?;
    let line = json::everywhere(&report);
    if report.any_failed() {
        return Err(Box::new(json::Structured(line)));
    }
    Ok(line)
}

fn do_action(room: Option<&str>, action: Action) -> R<()> {
    println!("{}", act(room, action)?);
    Ok(())
}

fn act(room: Option<&str>, action: Action) -> R<String> {
    let sp = speaker(room)?;
    let rooms = || UpnpNetwork.find().unwrap_or_default();
    playback::act_following(&sp, &ours, &rooms, &open, action)
}

/// Switch the room to a line-in. Rooms are only looked up when another room's line-in is asked for.
fn select_line_in(room: Option<&str>, from: Option<&str>) -> R<String> {
    let sp = speaker(room)?;
    let rooms = match from {
        Some(_) => crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?,
        None => Vec::new(),
    };
    crate::app::line_in::select_line_in(&sp, &rooms, &open, from)
}

/// Move what plays in the selected room to the room called `to`.
fn move_music_to(room: Option<&str>, to: &str) -> R<String> {
    let sp = speaker(room)?;
    let rooms = crate::adapters::upnp::discovery::rooms(&sp.player().address).map_err(|_| msg!("cli-cant-see-rooms"))?;
    crate::app::move_music::move_music(&sp, &rooms, &ours, &open, to, &FileStore::open())
}

/// The speaker of another room, for what a room that plays together with it shows and does.
fn open(p: Player) -> Box<dyn Speaker> {
    Box::new(UpnpSpeaker::new(p))
}

/// What `sonostune now` prints: only what the speaker said and the source allows.
fn now_lines(n: &NowPlaying) -> Vec<(String, String)> {
    let label = |name: &str| msg!("cli-label", name = name);
    let mut out = vec![(label("source"), n.source.explained())];
    for (name, v) in [("title", &n.title), ("artist", &n.artist), ("album", &n.album)] {
        if !v.is_empty() {
            out.push((label(name), v.clone()));
        }
    }
    match (n.position, n.duration) {
        (Some(p), Some(d)) => out.push((label("time"), format!("{} / {}", clock(p), clock(d)))),
        (Some(p), None) if !p.is_zero() => out.push((label("time"), clock(p))),
        _ => {}
    }
    out.push((label("state"), msg!("cli-play-state", state = n.state.word())));
    let c = n.controls;
    let buttons: Vec<&str> =
        [(c.pause, "pause"), (c.next, "next"), (c.previous, "previous"), (c.seek, "seek")].into_iter().filter(|b| b.0).map(|b| b.1).collect();
    out.push((label("controls"), if buttons.is_empty() { msg!("cli-no-controls") } else { buttons.join(", ") }));
    if let Some(art) = &n.art {
        out.push((label("art"), art.clone()));
    }
    out
}

/// What `get` prints. The fixed key and value, not the words of the language: scripts read this line.
fn get_line(st: &crate::domain::State, s: Setting) -> String {
    if let Some(why) = st.missing(s) { return why; }
    match st.value(s) {
        Some(v) => msg!("cli-get-value", setting = s.key(), value = v.text()),
        None => msg!("cli-get-unknown", setting = s.key()),
    }
}

/// Show a setting, or change it.
fn setting(room: Option<&str>, store: &FileStore, s: Setting, value: Option<String>) -> R<()> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        let st = sp.read()?;
        println!("{}", get_line(&st, s));
        return Ok(());
    };
    let msg = control::change(&sp, store, s, s.parse(&raw)?, true)?;
    println!("{}", msg!("cli-undo-hint", said = msg, command = "sonostune undo"));
    Ok(())
}

fn volume_way(room_only: bool, level_all: bool) -> volume::Way {
    match (room_only, level_all) {
        (true, _) => volume::Way::RoomOnly,
        (_, true) => volume::Way::LevelAll,
        _ => volume::Way::Group,
    }
}

/// Show the volume, or change it. A room in a group moves the whole group unless it was told otherwise.
fn volume_cmd(room: Option<&str>, store: &FileStore, value: Option<String>, way: volume::Way) -> R<()> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        println!("{}", get_line(&sp.read()?, Setting::Volume));
        if let Some(l) = volume::levels(&sp) {
            let rooms = l.rooms.iter().map(|(p, v)| format!("{} {v}", clean_text(&p.room))).collect::<Vec<_>>().join(", ");
            println!("{}", msg!("cli-volume-group", group = l.group, rooms = rooms));
        }
        return Ok(());
    };
    let said = volume::set(&sp, store, volume::parse(&raw)?, way, true)?;
    println!("{}", msg!("cli-undo-hint", said = said, command = "sonostune undo"));
    Ok(())
}

/// The same as `volume_cmd`, answered as JSON. A room in a group also lists how loud the group and each room are.
fn json_volume(room: Option<&str>, store: &FileStore, value: Option<String>, way: volume::Way) -> R<String> {
    let sp = speaker(room)?;
    let Some(raw) = value else {
        let st = sp.read()?;
        return Ok(match volume::levels(&sp) {
            Some(l) => json::volume_in_group(&st, &l),
            None => json::setting(Setting::Volume, &st),
        });
    };
    let said = volume::set(&sp, store, volume::parse(&raw)?, way, true)?;
    Ok(match volume::levels(&sp) {
        Some(l) => json::ok_in_group(&said, &l),
        None => json::ok(&said),
    })
}

/// The room to compare an imported profile with: the one asked for, or last time's, if it answers within a moment. It
/// never searches, and finding it and reading it together are given up on after two seconds, so an import with no
/// speaker around, or a slow one, is not held up. It reads only.
fn import_room(room: Option<&str>) -> share::Room {
    let wanted = room.map(str::to_string);
    share::within(share::ROOM_WAIT, move || {
        share::room_to_compare(&UpnpNetwork, &FileStore::open(), wanted.as_deref(), share::ROOM_WAIT).room(|p| UpnpSpeaker::new(p).read().ok())
    })
    .unwrap_or(share::Room::Unchecked)
}

/// A profile now, or with `--for` for a while. The length is read before anything is looked for on the network.
fn apply_or_hold(room: Option<&str>, store: &FileStore, name: &str, hold: &Hold) -> R<()> {
    match &hold.for_a_while {
        None => apply(room, store, name),
        Some(text) => {
            let length = crate::domain::hold::parse(text)?;
            // a profile that isn't there is said before the speaker is looked for
            control::profile_sound(store, name)?;
            hold_profile(room, store, name, length)
        }
    }
}

/// `late --for 2h`: switch, wait in the foreground, put the sound back. Ctrl-C ends it early.
fn hold_profile(room: Option<&str>, store: &FileStore, name: &str, length: Duration) -> R<()> {
    use crate::app::hold;
    let sp = speaker(room)?;
    // one run per room on this computer, the same lock the automatic profiles use: held until the sound is back
    let _lock = match store.lock_auto(&sp.player().uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(auto::busy_here().into()),
        LockOutcome::HeldElsewhere => return Err(auto::already_running(&clean_text(&sp.player().room)).into()),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): all of them end it the same way. Without the handler
    // a Ctrl-C would leave the profile on, so it doesn't start then.
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-hold-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-hold-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-hold-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("hold-no-ctrlc", why = e.to_string()).into());
    }
    println!("{}\n", msg!("cli-hold-intro"));
    let env = hold::Env { sp: &sp, store, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(250), switched: None };
    hold::run(&env, name, length, &mut hold::Nap, &mut |told| match told {
        // a closed pipe must not end the run before the sound is back
        crate::app::recover::Told::News(m) => {
            let _ = writeln!(std::io::stdout(), "{m}");
        }
        crate::app::recover::Told::Stuck(m) => say_err(&m),
    })
    .map(|_| ())
}

fn apply(room: Option<&str>, store: &FileStore, name: &str) -> R<()> {
    let said = control::apply_profile(&speaker(room)?, store, name)?;
    println!("{}", msg!("cli-undo-hint", said = said, command = "sonostune undo"));
    Ok(())
}

fn name_of(file: &Path) -> String {
    file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| file.display().to_string())
}

/// `auto list`: the rules, marking any this speaker can't use when it can be asked.
/// What the speaker can do, for `auto list` to say which rules it could never use. Asks only a speaker we already
/// know (`--room` with an address, or the remembered one); it never searches the network and never changes
/// which speaker is remembered. Without an answer the list is shown without that note.
fn list_caps(room: Option<&str>, store: &FileStore) -> Option<crate::domain::Capabilities> {
    let known = match room {
        Some(w) if looks_like_address(w) => UpnpNetwork.resolve(w).ok(),
        Some(_) => None,
        None => store.remembered(),
    }?;
    UpnpSpeaker::new(known).read().ok().map(|st| st.caps)
}

fn auto_list(room: Option<&str>, store: &FileStore) -> R<()> {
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

/// What a stop signal means for `auto`.
#[derive(Debug, PartialEq, Eq)]
enum Signal {
    /// The first one: stop, and put the sound back.
    Stopping,
    /// Another while that is going on.
    Waiting,
    /// Too impatient: leave without putting it back.
    Quit,
}

/// A stop signal arrived: set the flag the loop watches and say what comes next.
fn stop_signal(stop: &AtomicBool, presses: &std::sync::atomic::AtomicU8) -> Signal {
    stop.store(true, Ordering::SeqCst);
    match presses.fetch_add(1, Ordering::SeqCst) {
        0 => Signal::Stopping,
        1 => Signal::Waiting,
        _ => Signal::Quit,
    }
}

/// What an `events` change says, for a person.
fn change_text(c: &Change) -> String {
    match c {
        Change::Volume(v) => msg!("cli-events-volume", value = v.to_string()),
        Change::Muted(true) => msg!("cli-events-muted"),
        Change::Muted(false) => msg!("cli-events-unmuted"),
        Change::State(p) => msg!("cli-events-state", state = p.word()),
        Change::Track { title, artist, .. } => {
            let track = [title.as_str(), artist.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" - ");
            if track.is_empty() { msg!("cli-events-track-none") } else { msg!("cli-events-track", track = track) }
        }
        Change::Source(s) => msg!("cli-events-source", source = s.word()),
        Change::Group(rooms) if rooms.is_empty() => msg!("cli-events-group-none"),
        Change::Group(rooms) => msg!("cli-events-group", rooms = rooms.join(", ")),
        Change::Format(f) => msg!("cli-events-format", format = f.name()),
        Change::Reachable(false) => msg!("events-unreachable"),
        Change::Reachable(true) => msg!("events-reachable"),
    }
}

/// `events`: say each change until Ctrl-C. Reads only; nothing on the speaker changes. In JSON mode stdout holds
/// nothing but the JSON lines (the note about live updates goes to stderr). Every line is flushed at once. A
/// closed pipe (`| head -1`) or a signal ends it with exit code 0 after telling the speaker we are done.
fn events_cmd(room: Option<&str>, json: bool, initial: bool) -> R<()> {
    let sp = speaker(room)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP (the terminal closed): the speaker is told we are done before it ends.
    // A second press quits at once; the speaker's subscription then lapses on its own.
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-events-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-events-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let name = sp.player().room.clone();
    if !json && !try_say_line(&msg!("cli-events-start", room = clean_text(&name))) {
        return Ok(());
    }
    let t0 = Instant::now();
    let prefix = ours(&sp);
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    let plan = events::Plan { tick: Duration::from_millis(250), fast: Duration::from_secs(2), gap: Duration::from_millis(250), initial };
    events::run(
        &sp,
        prefix.as_deref(),
        &mut watcher,
        &stop,
        plan,
        &mut |c, first| {
            if json {
                // a script reads the line; a person watching stderr gets the words, with what to check
                if matches!(c, Change::Reachable(_)) {
                    say_err(&change_text(c));
                }
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                try_say_line(&json::event(&name, at, c, first))
            } else if first {
                try_say_line(&format!("  {}", msg!("cli-events-initial", what = change_text(c))))
            } else {
                let s = t0.elapsed().as_secs();
                try_say_line(&format!("  {}", msg!("cli-events-line", time = format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), what = change_text(c))))
            }
        },
        &mut |note| say_err(&note),
    )
}

/// `history`: look, switch on or off, empty, or save to a file. None of it touches a speaker.
fn history_cmd(store: &FileStore, cmd: HistoryCmd) -> R<()> {
    use crate::app::history as hist;
    match cmd {
        HistoryCmd::Show { words, limit } => {
            let query = words.join(" ");
            let found = hist::find(store, &query, limit)?;
            if found.entries.is_empty() {
                println!("{}", found.nothing(&query));
                return Ok(());
            }
            let offset = crate::adapters::clock::local_offset();
            for e in &found.entries {
                println!("  {}", e.text(offset));
            }
            if let Some(more) = found.more() {
                println!("\n  {more}");
            }
        }
        HistoryCmd::On => println!("{}", hist::switch(store, true)?),
        HistoryCmd::Off => println!("{}", hist::switch(store, false)?),
        HistoryCmd::Clear => println!("{}", hist::clear(store)?),
        HistoryCmd::Export { file } => println!("{}", history_export(store, &file)?),
        // handled before this: it needs a speaker
        HistoryCmd::Record => unreachable!("history record is started by run"),
    }
    Ok(())
}

/// Save the whole history to a new file. A file that is there is never replaced.
fn history_export(store: &FileStore, file: &std::path::Path) -> R<String> {
    let (csv, count) = crate::app::history::export_text(store)?;
    crate::adapters::store::save_new_file(file, &csv)?;
    Ok(crate::app::history::exported(count, &file.display().to_string()))
}

/// `history record`: keep what this room plays until Ctrl-C. Reads only: nothing on the speaker changes. It asks the
/// store whether the history is on for every song, so `history off` from another window stops the writing at once.
fn history_record(room: Option<&str>) -> R<()> {
    use crate::app::history::Recorder;
    let store = FileStore::open();
    if !store.history_enabled() {
        return Err(msg!("cli-history-record-off", command = "sonostune history on").into());
    }
    let sp = speaker(room)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-events-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-events-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let name = clean_text(&sp.player().room);
    println!("{}", msg!("cli-history-recording", room = name.as_str()));
    let prefix = ours(&sp);
    let mut watcher = Watcher::start_with(Arc::new(UpnpEvents::new(&sp.player().address)), SystemClock::new(), stop.clone());
    let plan = events::Plan { tick: Duration::from_millis(250), fast: Duration::from_secs(2), gap: Duration::from_millis(250), initial: true };
    let (mut recorder, mut failed) = (Recorder::new(), false);
    events::run(
        &sp,
        prefix.as_deref(),
        &mut watcher,
        &stop,
        plan,
        &mut |c, _| {
            // a change only says that something changed. The source, the state and the track of a station arrive one
            // by one, so what plays is read whole each time, and only its words are kept
            if !matches!(c, Change::Source(_) | Change::State(_) | Change::Track { .. }) {
                return true;
            }
            match recorder.observe_speaker(&store, &sp, prefix.as_deref(), crate::app::recover::unix_now()) {
                Ok(_) => failed = false,
                // said once, until a song is kept again
                Err(e) if !std::mem::replace(&mut failed, true) => say_err(&failure_lines(&*e)),
                Err(_) => {}
            }
            true
        },
        &mut |note| say_err(&note),
    )
}

/// A line on stderr. A closed stderr is nobody's problem here: no panic, and the run goes on.
fn say_err(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// Which way `fade` goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FadeWay {
    In,
    Out,
}

/// `fade`: change the volume slowly, in the foreground, until it is done or Ctrl-C. The volume is put back on every
/// way out. Progress goes to stdout (stderr in JSON mode, which has the answer alone on stdout).
fn fade_cmd(room: Option<&str>, way: FadeWay, time: &str, to: Option<i64>, store: &FileStore, json: bool) -> R<String> {
    use crate::app::fade::{fade, Opts, Waiting};
    use crate::domain::fade::{self as plan, Way};
    let length = plan::parse(time)?;
    let sp = speaker(room)?;
    let stop = fade_stop_flag(&sp)?;
    let o = Opts { way: if way == FadeWay::In { Way::In } else { Way::Out }, length, to };
    let done = fade(&sp, store, &o, &Waiting(&stop), &mut |m| if json { say_err(m) } else { println!("{m}") })?;
    if done.trouble {
        return Err(done.said.into());
    }
    Ok(done.said)
}

/// The flag that a Ctrl-C sets, for a command that changes the volume and must put it right on the way out.
fn fade_stop_flag(sp: &UpnpSpeaker) -> R<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    let command = format!("sonostune recover --room {}", crate::app::regroup::shell_word(&sp.player().room));
    // without this handler a Ctrl-C would end the program with the volume half way: don't start then
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => say_err(&msg!("cli-fade-stopping")),
        Signal::Waiting => say_err(&msg!("cli-fade-waiting")),
        Signal::Quit => {
            say_err(&msg!("cli-fade-quitting", command = command.as_str()));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-fade-no-ctrlc", why = e.to_string()).into());
    }
    Ok(stop)
}

/// The time of a sleep timer that has a fade: "off" and no time have nothing to fade.
fn sleep_fade_time(time: Option<&str>) -> R<Duration> {
    match time.map(crate::domain::sleep::parse).transpose()?.flatten() {
        Some(after) => Ok(after),
        None => Err(msg!("cli-sleep-fade-needs-time", command = "sonostune sleep 30m --fade 5m").into()),
    }
}

/// `sleep <time> --fade <length>`: the timer, and a fade down over its last part. It stays open until it is done.
fn sleep_fading(room: Option<&str>, time: Option<&str>, fade: &str, store: &FileStore, json: bool) -> R<String> {
    use crate::app::fade::Waiting;
    let after = sleep_fade_time(time)?;
    let length = crate::domain::fade::parse(fade)?;
    let sp = speaker(room)?;
    let stop = fade_stop_flag(&sp)?;
    let done = sleep::set_fading(&sp, store, after, length, &Waiting(&stop), &mut |m| if json { say_err(m) } else { println!("{m}") })?;
    if done.trouble {
        return Err(done.said.into());
    }
    Ok(done.said)
}

/// `alarm soft`: bring soft alarms up from quiet when they ring, in the foreground until Ctrl-C.
fn alarm_soft_run(room: Option<&str>, store: &FileStore) -> R<()> {
    use crate::app::fade::{Pace, Waiting};
    use crate::app::soft;
    let sp = speaker(room)?;
    let room_name = clean_text(&sp.player().room);
    // alarms that were removed in the Sonos app are forgotten first; a failure here costs nothing
    let _ = soft::prune(&sp, store, &sp.player().uuid);
    if !store.load_soft()?.iter().any(|s| s.room == sp.player().uuid) {
        return Err(msg!("cli-soft-none", room = room_name.as_str(), command = "sonostune alarm add 07:00 --volume 30 --soft 10m").into());
    }
    let stop = fade_stop_flag(&sp)?;
    println!("{}", msg!("cli-soft-header", room = room_name.as_str()));
    let (mut watch, pace) = (soft::Watch::default(), Waiting(&stop));
    loop {
        soft::step(&sp, &sp, store, &mut watch, &pace, &mut |m| println!("{m}"));
        if !pace.wait(Duration::from_secs(5)) {
            return Ok(());
        }
    }
}

/// `auto`: follow the rules in the foreground until Ctrl-C.
fn auto_run(room: Option<&str>, store: &FileStore) -> R<()> {
    let file = store.load_auto()?;
    if file.rules.is_empty() {
        return Err(msg!("cli-auto-none-run", command = "sonostune auto add tv 22:00-07:00 Late").into());
    }
    let sp = speaker(room)?;
    // one loop per room on this computer: held until the sound is back, except while a fade or an announcement has the room
    let lock = match store.lock_auto(&sp.player().uuid)? {
        LockOutcome::Got(l) => l,
        LockOutcome::HeldHere => return Err(auto::busy_here().into()),
        LockOutcome::HeldElsewhere => return Err(auto::already_running(&clean_text(&sp.player().room)).into()),
    };
    let lease = crate::app::lease::Lease::new(store, &sp.player().uuid, lock);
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
    let env = auto::Env { sp: &sp, store, wall: &wall, clock: &SystemClock, stop: &stop, tick: Duration::from_millis(250), gated: false, switched: None, lease: Some(&lease) };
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
fn ceiling_watch(room: Option<&str>, store: &FileStore) -> R<()> {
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
        LockOutcome::HeldElsewhere => return Err(msg!("cli-ceiling-already-running", room = clean_text(&sp.player().room)).into()),
    };
    let lease = crate::app::lease::Lease::new(store, &sp.player().uuid, lock);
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

/// Play a folder or playlist file track after track. Reads "n" (next), "p"
/// (previous) and "q" (quit) from the keyboard; Ctrl-C stops it like it does
/// for a single file. Ends when the list does, or when something else starts
/// playing on the speaker.
fn play_list(room: Option<&str>, path: &Path, shuffle: bool, paint: &Paint) -> R<()> {
    let seed = shuffle.then(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let found = playlist::load(path, seed)?;
    let (sp, lead) = playing_speaker(room)?;
    let shown = name_of(path);
    let count = found.tracks.len() as i64;
    let head = match lead.playing(&shown) {
        Some(together) => msg!("cli-list-to-play-group", count = count, together = together),
        None => msg!("cli-list-to-play", count = count, room = sp.player().room.as_str()),
    };
    println!("{head}{}", if shuffle { format!(" {}", msg!("cli-shuffled")) } else { String::new() });
    if let Some(left) = found.left_out() {
        println!("{left}");
    }
    let (mut list, first) = ListPlayer::start(&sp, &LocalServer, found.tracks, Instant::now())?;
    println!("{}", paint.dim(&msg!("cli-list-help")));
    let (tx, keys) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut step = first;
    loop {
        if let Some(said) = step.say() {
            println!("{said}");
        }
        if step.is_over() {
            return Ok(());
        }
        // wait up to a second for a key; the speaker is asked once per second
        let line = match keys.recv_timeout(Duration::from_secs(1)) {
            Ok(l) => Some(l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // no keyboard (input closed): keep playing the list
                std::thread::sleep(Duration::from_secs(1));
                None
            }
        };
        step = match line.as_deref().map(|l| l.trim().to_lowercase()) {
            None => list.poll(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "n" || k == "next" => list.next(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "p" || k == "prev" || k == "previous" => list.previous(&sp, &LocalServer, Instant::now())?,
            Some(k) if k == "q" || k == "quit" => list.quit(&sp)?,
            Some(k) if k.is_empty() => Step::Same,
            Some(_) => {
                println!("{}", paint.dim(&msg!("cli-list-help-short")));
                Step::Same
            }
        };
    }
}

/// What to say when a question needs a yes and nobody is at the keyboard.
fn needs_yes() -> String {
    msg!("cli-needs-yes")
}

/// Ask a yes or no question on the terminal. Anything but yes is a no. With no terminal (a script, a
/// pipe, cron) it is an error instead, so a script never reads "nothing changed" as success.
fn ask(question: &str) -> R<bool> {
    ask_from(question, std::io::stdin().is_terminal(), &mut std::io::stdin().lock())
}

fn ask_from(question: &str, terminal: bool, input: &mut dyn std::io::BufRead) -> R<bool> {
    if !terminal {
        return Err(Coded::boxed(Code::NeedsYes, needs_yes()));
    }
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    Ok(input.read_line(&mut line).is_ok() && queue::answered_yes(&line))
}

/// Put a folder, a playlist or one song in the speaker's own queue, then keep
/// serving the files until the queue has moved on to something else, q and
/// Enter, or Ctrl-C. Ctrl-C ends the program and with it the serving; the
/// speaker is left as it is.
fn queue_list(room: Option<&str>, path: &Path, shuffle: bool, mode: Mode, yes: bool, paint: &Paint) -> R<()> {
    let seed = shuffle.then(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let found = if path.is_file() && is_audio(path) {
        Listing { tracks: vec![path.to_path_buf()], ..Default::default() }
    } else {
        playlist::load(path, seed)?
    };
    let (sp, lead) = playing_speaker(room)?;
    println!("{}{}", msg!("cli-queue-to-load", count = (found.tracks.len() as i64), room = sp.player().room.as_str()), if shuffle { format!(" {}", msg!("cli-shuffled")) } else { String::new() });
    if let Some(line) = lead.queue().or_else(|| lead.playing(&name_of(path))) {
        println!("{line}");
    }
    if let Some(left) = found.left_out() {
        println!("{left}");
    }
    if let Some(replacing) = queue::prepare(&sp, mode, yes)? {
        if !ask(&replacing.question())? {
            nothing_changed();
            return Ok(());
        }
    }
    let mut list = queue::load(&sp, &LocalServer, &FileTags, &found.tracks, mode)?;
    println!("{}", list.started());
    println!("{}", paint.dim(&queue::keep_open()));
    let (tx, keys) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        let line = match keys.recv_timeout(Duration::from_secs(1)) {
            Ok(l) => Some(l),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // no keyboard (input closed): keep serving
                std::thread::sleep(Duration::from_secs(1));
                None
            }
        };
        let step = match line.as_deref().map(|l| l.trim().to_lowercase()) {
            None => list.poll(&sp)?,
            Some(k) if k == "q" || k == "quit" => list.quit(&sp)?,
            Some(k) if k.is_empty() => QStep::Same,
            Some(_) => {
                println!("{}", paint.dim(&msg!("cli-queue-help")));
                QStep::Same
            }
        };
        if let Some(said) = list.say(&step) {
            println!("{said}");
        }
        if step.is_over() {
            return Ok(());
        }
    }
}

/// Keep serving until Ctrl-C.
fn hold(_served: &dyn Served) -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// What an announcement plays.
enum Heard {
    File(PathBuf),
    Words(String),
}

/// \`say\` and \`announce\`: play it in this room (through the room that leads its group) or in every room, and put
/// everything back. Ctrl-C stops it early, and everything is put back then too. \`json\` keeps stdout clean.
fn announced(room: Option<&str>, all: bool, volume: Option<i64>, what: Heard) -> R<announce::Report> {
    if all && room.is_some() {
        return Err(msg!("cli-all-and-room").into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // Ctrl-C, and also SIGTERM and SIGHUP: the first ends the announcement and puts everything back, a third quits at once
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping | Signal::Waiting => say_err(&msg!("cli-announce-stopping")),
        Signal::Quit => {
            say_err(&msg!("cli-announce-quitting", command = "sonostune recover"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-auto-no-ctrlc", why = e.to_string()).into());
    }
    let speakers: Vec<UpnpSpeaker> = if all { found_rooms()?.into_iter().map(UpnpSpeaker::new).collect() } else { vec![playing_speaker(room)?.0] };
    let rooms: Vec<&dyn QueueSpeaker> = speakers.iter().map(|s| s as &dyn QueueSpeaker).collect();
    let (store, o) = (FileStore::open(), announce::Options::new(volume, &stop));
    let report = match what {
        Heard::File(file) => announce::announce(&rooms, &LocalServer, &store, &file, &o),
        Heard::Words(words) => {
            // the folder for the sound file goes when we leave, whichever way
            let tmp = Scratch::new()?;
            announce::say(&SystemVoice, &tmp.0, &words, &rooms, &LocalServer, &store, &o)?
        }
    };
    Ok(report)
}

/// What an announcement says in plain words, and a failing exit code when it did not play or something is not back.
fn announce_done(report: &announce::Report) -> R<()> {
    let text = report.text();
    if !text.is_empty() {
        println!("{text}");
    }
    if report.stopped {
        println!("{}", msg!("cli-announce-stopped"));
    }
    match report.any_failed() {
        false => Ok(()),
        true => Err(msg!("announce-some-failed").into()),
    }
}

/// \`--json\` for \`say\` and \`announce\`: the fields of the report, and a failing exit code when it did not play or
/// something is not back.
fn json_announced(room: Option<&str>, all: bool, volume: Option<i64>, what: Heard) -> R<String> {
    let report = announced(room, all, volume, what)?;
    let line = json::announce(&report);
    if report.any_failed() {
        return Err(Box::new(json::Structured(line)));
    }
    Ok(line)
}

/// A fresh private folder for `say`'s files, removed again however we leave.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> R<Scratch> {
        let base = std::env::temp_dir();
        for n in 0..100u32 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            let dir = base.join(format!("sonostune-{}-{nanos:x}-{n}", std::process::id()));
            // create_dir fails if anything, including a planted link, is already there
            #[allow(unused_mut)] // only changed where there are file modes
            let mut make = std::fs::DirBuilder::new();
            // only this person may look in it
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
            if make.create(&dir).is_ok() {
                return Ok(Scratch(dir));
            }
        }
        Err(msg!("cli-no-temp-folder").into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Measuring makes noise, so someone has to say it is fine: at a keyboard by pressing Enter, anywhere else with `--yes`.
#[cfg(feature = "measure")]
fn ask_first(yes: bool, at_keyboard: bool) -> R<()> {
    if yes || at_keyboard {
        return Ok(());
    }
    Err(msg!("cli-ask-first").into())
}

#[cfg(feature = "measure")]
#[allow(clippy::too_many_arguments)]
fn measure_cmd(
    room: Option<&str>,
    store: &FileStore,
    paint: &Paint,
    volume: Option<i64>,
    secs: f64,
    pairs: usize,
    force: bool,
    ungroup: bool,
    yes: bool,
    mic_test: bool,
    show: Option<String>,
    picture: Option<PathBuf>,
    setting: Option<String>,
    values: Option<String>,
    seat: Option<String>,
) -> R<()> {
    use std::io::{BufRead, Write};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use crate::adapters::mic::CpalMic;
    use crate::app::measure::{measure, mic_check, preflight};
    use crate::app::ports::Microphone;
    use crate::domain::measurement::{measurement_volume, noise_seconds, Opts, MAX_PAIRS, MAX_SECS, MIN_PAIRS, MIN_SECS};
    use crate::domain::Change;

    if mic_test {
        println!("{}", msg!("cli-listening-3"));
        println!("{}", mic_check(&mut CpalMic::open()?, 3.0)?);
        return Ok(());
    }
    if let Some(which) = show {
        let c = crate::app::picture::pick(store, &which)?;
        match picture {
            Some(file) => {
                crate::ui::picture::save(&c, crate::adapters::clock::local_offset(), &file, false)?;
                println!("{}", msg!("picture-saved", file = file.display().to_string()));
            }
            None => print_curve(&c, paint),
        }
        return Ok(());
    }
    if !(MIN_SECS..=MAX_SECS).contains(&secs) {
        return Err(msg!("cli-bad-secs", min = format!("{MIN_SECS:.0}"), max = format!("{MAX_SECS:.0}")).into());
    }
    if !(MIN_PAIRS..=MAX_PAIRS).contains(&pairs) {
        return Err(msg!("cli-bad-pairs", min = MIN_PAIRS.to_string(), max = MAX_PAIRS.to_string()).into());
    }
    // what to switch is read before the speaker is asked anything
    let change = match setting {
        None => Change::trueplay(),
        Some(key) => Change::parse(Setting::from_key(&key).ok_or_else(|| msg!("control-no-setting", key = key.as_str()))?, values.as_deref())?,
    };
    // the name is read before the speaker is asked anything
    let seat = seat.map(|s| crate::domain::seats::clean_name(&s)).transpose()?;
    // the noise is never started for nobody: with no one at a keyboard to say it is fine, the person has to say so up front
    ask_first(yes, std::io::stdin().is_terminal())?;
    let sp = speaker(room)?;
    // automatic profiles would change the sound in the middle of the measurement: hold the room's
    // lock while measuring, so none start, and don't measure while another sonostune runs them
    let _auto_lock = auto::measure_guard(store, &sp.player().uuid, &clean_text(&sp.player().room))?;
    let st = sp.read()?;
    if let Err(b) = preflight(&st, &sp.player().room, force, ungroup, &change) {
        let hint = if b.can_force { format!("\n{}", msg!("cli-measure-force")) } else { String::new() };
        return Err(format!("{}{hint}", b.why).into());
    }
    let o = Opts { vol: volume, secs, pairs, force, ungroup, change, seat: seat.clone().unwrap_or_default(), ..Opts::default() };
    let vol = measurement_volume(volume, st.volume);
    println!("{}", msg!("cli-measure-intro", secs = format!("{secs:.0}"), room = sp.player().room.as_str(), noise = format!("{:.0}", noise_seconds(&o)), vol = vol.to_string()));
    if ungroup && !st.grouped_with.is_empty() {
        println!("{}", msg!("cli-measure-grouped", room = sp.player().room.as_str(), names = crate::app::grouping::names(&st.grouped_with)));
    }
    // told before the noise, never instead of asking: the measurement below still needs the person's yes
    if let Some(line) = update_line(&sp, store, store, &change) {
        println!("{line}");
    }
    println!("{}", msg!("cli-measure-switching", kind = change.kind_key(), name = change.setting.name(), first = change.shown(change.first), second = change.shown(change.second)));
    println!("{}", msg!("cli-measure-restores", name = change.setting.name()));
    // the walk to the seat: the person has the time between this line and Enter
    if let Some(seat) = &seat {
        println!("{}", msg!("cli-measure-seat", seat = seat.as_str()));
    }
    if !yes && std::io::stdin().is_terminal() {
        print!("{} ", msg!("cli-measure-enter"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
    }

    let cancel = Arc::new(AtomicBool::new(false));
    stop_on_ctrl_c(&cancel, group_hint(&sp, &st, ungroup))?;
    let mut open = || -> R<Box<dyn Microphone>> { Ok(Box::new(CpalMic::open()?)) };
    let c = match measure(&sp, &LocalServer, store, &mut open, &o, &cancel, &mut |m| println!("  {m}")) {
        Ok(c) => c,
        Err(e) => {
            // the group is not back, but a finished measurement is still the result they came for
            if let Some(c) = e.downcast_ref::<crate::app::measure::NotPutBack>().and_then(|g| g.curve.as_ref()) {
                print_curve(c, paint);
            }
            return Err(e);
        }
    };
    print_curve(&c, paint);
    if let Some(seat) = &seat {
        println!("  {}\n", msg!("cli-measure-seat-saved", seat = seat.as_str(), next = format!("sonostune measure --seat {}", another_seat(seat)), compare = "sonostune seats"));
    }
    Ok(())
}

/// Said on the third Ctrl-C: when the room left its group, how to join it again (empty when it did not).
#[cfg(feature = "measure")]
fn group_hint(sp: &dyn crate::app::ports::Speaker, st: &State, ungroup: bool) -> String {
    if ungroup && !st.grouped_with.is_empty() {
        let room = clean_text(&sp.player().room);
        let how = match crate::app::regroup::remember(sp, &st.grouped_with) {
            Ok(layout) => crate::app::regroup::join_hint(&room, &layout),
            // we can't say who was with whom, so no command that might be wrong
            Err(_) => msg!("cli-measure-join-menu", command = "sonostune group"),
        };
        format!("\n{}", msg!("cli-measure-out-of-group", room = room.as_str(), how = how))
    } else {
        String::new()
    }
}

/// The first Ctrl-C stops the measurement and puts everything back, the second waits for that, the third quits.
/// Without this handler a Ctrl-C would end the program with the speaker still measuring: don't start then.
#[cfg(feature = "measure")]
fn stop_on_ctrl_c(cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>, group_hint: String) -> R<()> {
    use std::sync::atomic::Ordering;
    let flag = cancel.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
        match presses.fetch_add(1, Ordering::SeqCst) {
            0 => eprintln!("\n{}", msg!("cli-measure-stopping")),
            1 => eprintln!("\n{}", msg!("cli-measure-waiting")),
            _ => {
                eprintln!("\n{}{group_hint}", msg!("cli-measure-quitting"));
                std::process::exit(130);
            }
        }
    })
    .map_err(|e| msg!("cli-measure-no-ctrlc", why = e.to_string()).into())
}

/// Step the sub through a few levels, measure each, and say which is flattest where the sub and the bar meet.
#[cfg(feature = "measure")]
#[allow(clippy::too_many_arguments)]
fn sub_helper_cmd(room: Option<&str>, store: &FileStore, volume: Option<i64>, secs: f64, pairs: usize, range: i64, step: i64, force: bool, ungroup: bool, yes: bool, apply: bool) -> R<()> {
    use std::io::{BufRead, Write};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use crate::adapters::mic::CpalMic;
    use crate::app::measure::preflight;
    use crate::app::ports::Microphone;
    use crate::app::subfit::{self, Plan};
    use crate::domain::measurement::{measurement_volume, Opts, MAX_PAIRS, MAX_SECS, MIN_PAIRS, MIN_SECS};
    use crate::domain::Change;

    if !(MIN_SECS..=MAX_SECS).contains(&secs) {
        return Err(msg!("cli-bad-secs", min = format!("{MIN_SECS:.0}"), max = format!("{MAX_SECS:.0}")).into());
    }
    if !(MIN_PAIRS..=MAX_PAIRS).contains(&pairs) {
        return Err(msg!("cli-bad-pairs", min = MIN_PAIRS.to_string(), max = MAX_PAIRS.to_string()).into());
    }
    // the range and the step are checked before anyone is asked anything
    subfit::levels(0, range, step)?;
    ask_first(yes, std::io::stdin().is_terminal())?;
    let sp = speaker(room)?;
    // automatic profiles would change the sound in the middle of the measurement: hold the room's lock
    let _auto_lock = auto::measure_guard(store, &sp.player().uuid, &clean_text(&sp.player().room))?;
    // an old note is dealt with before the speaker is read, so the levels the person agrees to are the real ones
    let subfit::Start { state: st, tried } = subfit::start(&sp, store, range, step, &mut |m| println!("  {m}"))?;
    // the same checks as a measurement of the sub, so a refusal is said before any noise
    let probe = Change { setting: Setting::Sub, first: crate::domain::Value::Level(st.sub), second: crate::domain::Value::Level(tried[0]) };
    if let Err(b) = preflight(&st, &sp.player().room, force, ungroup, &probe) {
        let hint = if b.can_force { format!("\n{}", msg!("cli-measure-force")) } else { String::new() };
        return Err(format!("{}{hint}", b.why).into());
    }
    let plan = Plan { opts: Opts { vol: volume, secs, pairs, force, ungroup, ..Opts::default() }, range, step };
    println!("{}", subfit::intro(&sp.player().room, st.sub, &tried, subfit::noise_seconds(&plan, tried.len()), measurement_volume(volume, st.volume)));
    if ungroup && !st.grouped_with.is_empty() {
        println!("{}", msg!("cli-measure-grouped", room = sp.player().room.as_str(), names = crate::app::grouping::names(&st.grouped_with)));
    }
    if !yes && std::io::stdin().is_terminal() {
        print!("{} ", msg!("cli-measure-enter"));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    stop_on_ctrl_c(&cancel, group_hint(&sp, &st, ungroup))?;
    let mut open = || -> R<Box<dyn Microphone>> { Ok(Box::new(CpalMic::open()?)) };
    let out = subfit::fit(&sp, &LocalServer, store, &mut open, &plan, &cancel, &mut |m| println!("  {m}"))?;
    println!();
    println!("{}", out.text());
    let Some(level) = out.better_level() else {
        println!("{}", msg!("subfit-left", now = Setting::Sub.shown(crate::domain::Value::Level(out.was))));
        return Ok(());
    };
    let now = Setting::Sub.shown(crate::domain::Value::Level(out.was));
    // a Ctrl-C while the answer is awaited ends it here: nothing is set
    let stopped = || cancel.load(std::sync::atomic::Ordering::SeqCst);
    let go = if apply {
        true
    } else if std::io::stdin().is_terminal() {
        print!("{} ", msg!("subfit-ask", level = Setting::Sub.shown(crate::domain::Value::Level(level)), now = now.as_str()));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line.trim().eq_ignore_ascii_case("y") && !stopped()
    } else {
        false
    };
    if stopped() {
        println!("{}", msg!("subfit-left", now = now.as_str()));
        return Ok(());
    }
    if go {
        println!("{}", subfit::pick(&sp, level)?);
    } else {
        println!("{}", msg!("subfit-left", now = now.as_str()));
        println!("{}", msg!("subfit-hint", level = Setting::Sub.shown(crate::domain::Value::Level(level)), command = format!("sonostune sub {level}")));
    }
    Ok(())
}

/// `blind`: the questions go to the screen, or to stderr with --json so that stdout holds only the result.
fn blind_cmd(room: Option<&str>, store: &FileStore, setting: &str, values: &[String], rounds: usize, keep: bool, json: bool) -> R<crate::app::blind::Outcome> {
    use crate::app::blind::{self, Opts};
    use crate::domain::blind::Label;
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};

    // what to compare and how long is read before the speaker is asked anything. The speaker is read once, by the use case.
    let setting = Setting::from_key(setting).ok_or_else(|| msg!("control-no-setting", key = setting))?;
    let change = blind::parse(setting, values)?;
    blind::check_rounds(rounds)?;
    let sp = speaker(room)?;

    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let presses = std::sync::atomic::AtomicU8::new(0);
    // without this handler a Ctrl-C would end the program with the setting still switched: don't start then
    if let Err(e) = ctrlc::set_handler(move || match stop_signal(&flag, &presses) {
        Signal::Stopping => eprintln!("\n{}", msg!("cli-blind-stopping")),
        Signal::Waiting => eprintln!("\n{}", msg!("cli-blind-waiting")),
        Signal::Quit => {
            eprintln!("\n{}", msg!("cli-blind-quitting"));
            std::process::exit(130);
        }
    }) {
        return Err(msg!("cli-blind-no-ctrlc", why = e.to_string()).into());
    }

    // the keyboard on a thread of its own, so that a Ctrl-C is noticed while we wait for a line
    let (tx, keys): (_, Receiver<String>) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    struct Keys<'a> {
        keys: Receiver<String>,
        cancel: &'a AtomicBool,
        keep: bool,
        json: bool,
        shown: bool,
    }
    impl Keys<'_> {
        /// The next line typed; None when stdin ended or a Ctrl-C came.
        fn line(&self) -> Option<String> {
            loop {
                if self.cancel.load(Ordering::SeqCst) {
                    return None;
                }
                match self.keys.recv_timeout(Duration::from_millis(100)) {
                    Ok(l) => return Some(l),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
            }
        }
    }
    impl blind::Judge for Keys<'_> {
        fn judge(&mut self, round: usize, rounds: usize, hear: &mut dyn FnMut(Label) -> R<()>) -> R<Option<crate::domain::blind::Answer>> {
            use crate::domain::blind::Answer;
            blind_say(self.json, &format!("\n{}", msg!("cli-blind-round", round = (round as i64), rounds = (rounds as i64))));
            loop {
                for (label, name) in [(Label::A, "A"), (Label::B, "B")] {
                    hear(label)?;
                    blind_say(self.json, &msg!("cli-blind-listen", label = name));
                    // q stops here too, not only at the question
                    match self.line() {
                        Some(l) if !l.trim().eq_ignore_ascii_case("q") => {}
                        _ => return Ok(None),
                    }
                }
                loop {
                    blind_say(self.json, &msg!("cli-blind-pick"));
                    let Some(answer) = self.line() else { return Ok(None) };
                    match answer.trim().to_lowercase().as_str() {
                        "a" => return Ok(Some(Answer::Prefer(Label::A))),
                        "b" => return Ok(Some(Answer::Prefer(Label::B))),
                        "s" => return Ok(Some(Answer::Same)),
                        "q" => return Ok(None),
                        "r" => break,
                        _ => blind_say(self.json, &msg!("cli-blind-bad-answer")),
                    }
                }
            }
        }

        fn start(&mut self, change: &crate::domain::Change, was: crate::domain::Value, room: &str, rounds: usize) {
            let s = change.setting;
            blind_say(self.json, &msg!("cli-blind-intro", name = s.name(), room = room, rounds = (rounds as i64)));
            blind_say(self.json, &msg!("cli-blind-restores", name = s.name(), value = s.shown(was)));
        }

        fn silent(&mut self, _round: usize) -> R<bool> {
            blind_say(self.json, &msg!("cli-blind-silent"));
            Ok(self.line().is_some_and(|l| !l.trim().eq_ignore_ascii_case("q")))
        }

        fn finish(&mut self, out: &blind::Outcome) -> R<bool> {
            let s = out.change.setting;
            blind_say(self.json, "");
            for l in blind::reveal(out) {
                blind_say(self.json, &l);
            }
            self.shown = true;
            let Some(w) = out.winner else { return Ok(false) };
            if self.keep {
                return Ok(true);
            }
            // a script has no one to ask: it says --keep up front
            if self.json {
                return Ok(false);
            }
            blind_say(self.json, &msg!("cli-blind-keep-ask", name = s.name(), value = s.shown(w), was = s.shown(out.was)));
            Ok(self.line().is_some_and(|l| matches!(l.trim().to_lowercase().as_str(), "y" | "yes")))
        }
    }

    let mut judge = Keys { keys, cancel: &cancel, keep, json, shown: false };
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let o = Opts { change, rounds, seed };
    let out = blind::blind(&sp, store, &o, &cancel, &mut judge, &mut |m| blind_say(json, m))?;
    // a Ctrl-C ends the questions before the reveal: the rounds so far are still shown
    if !judge.shown && !out.rounds.is_empty() {
        blind_say(json, "");
        for l in blind::reveal(&out) {
            blind_say(json, &l);
        }
    }
    blind_say(json, &blind::closing(&out));
    Ok(out)
}

/// A line for the person: on the screen, or on stderr with --json so that stdout holds only the result.
fn blind_say(json: bool, line: &str) {
    if json {
        say_err(line);
    } else {
        let _ = writeln!(std::io::stdout(), "{line}");
    }
}

// ------------------------------------------------------------------ printing

/// Colour only when printing to a terminal.
struct Paint {
    on: bool,
}

impl Paint {
    fn stdout() -> Paint {
        Paint { on: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() && crate::adapters::console::colours_work() }
    }
    fn c(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn dim(&self, s: &str) -> String {
        self.c("2", s)
    }
    fn bold(&self, s: &str) -> String {
        self.c("1", s)
    }
    #[cfg(feature = "measure")]
    fn accent(&self, s: &str) -> String {
        self.c("38;2;77;214;255", s)
    }
}

/// A little slider: `─────●───────`.
fn bar(v: i64, lo: i64, hi: i64) -> String {
    let width = 17i64;
    let pos = (((v - lo) as f64 / (hi - lo).max(1) as f64) * (width - 1) as f64).round() as i64;
    let pos = pos.clamp(0, width - 1);
    (0..width).map(|i| if i == pos { '●' } else { '─' }).collect()
}

fn on_off(b: bool) -> String {
    msg!("setting-value", value = if b { "on" } else { "off" })
}

/// Status lines, hiding what this speaker doesn't have.
fn status_lines(st: &State) -> Vec<(String, String)> {
    let label = |name: &str| msg!("cli-label", name = name);
    let mut v = Vec::new();
    v.push((label("volume"), format!("{:>3}{}", st.volume, if st.mute { format!("  {}", msg!("cli-muted")) } else { String::new() })));
    let level = |s: Setting, x: i64| {
        let (lo, hi) = match s.kind() {
            crate::domain::Kind::Level { min, max } => (min, max),
            _ => (-10, 10),
        };
        let shown = if x == 0 { "0".to_string() } else { format!("{x:+}") };
        format!("{}  {shown}", bar(x, lo, hi))
    };
    v.push((label("bass"), level(Setting::Bass, st.bass)));
    v.push((label("treble"), level(Setting::Treble, st.treble)));
    if st.caps.sub {
        v.push((label("sub"), level(Setting::Sub, st.sub)));
    }
    if st.caps.surrounds {
        v.push((label("surround"), level(Setting::Surround, st.surround)));
    }
    if st.caps.height {
        v.push((label("height"), level(Setting::Height, st.height)));
    }
    if let Some(on) = st.surrounds_on.filter(|_| st.supports(Setting::SurroundsOn)) {
        v.push((label("surrounds"), on_off(on)));
    }
    if let Some(m) = st.music_mode.filter(|_| st.supports(Setting::MusicMode)) {
        v.push((label("music-mode"), crate::domain::Value::MusicMode(m).shown()));
    }
    if let Some(n) = st.music_surround.filter(|_| st.supports(Setting::MusicSurround)) {
        v.push((label("music-surround"), level(Setting::MusicSurround, n)));
    }
    if let Some(n) = st.audio_delay.filter(|_| st.supports(Setting::AudioDelay)) {
        v.push((label("delay"), n.to_string()));
    }
    if let Some(n) = st.crossover.filter(|_| st.supports(Setting::Crossover)) {
        v.push((label("crossover"), format!("{n} Hz")));
    }
    v.push((label("loudness"), on_off(st.loudness)));
    if st.caps.tv {
        v.push((label("night"), on_off(st.night)));
        v.push((label("speech"), crate::domain::Value::Speech(st.speech).shown()));
    }
    if let Some(l) = st.light {
        v.push((label("light"), on_off(l)));
    }
    if let Some(l) = st.lock {
        v.push((label("lock"), on_off(l)));
    }
    v.push((label("trueplay"), match st.trueplay {
        crate::domain::Trueplay::On => on_off(true),
        crate::domain::Trueplay::Off => on_off(false),
        crate::domain::Trueplay::NotTuned => msg!("cli-not-tuned"),
    }));
    v
}

fn show_status(p: &Player, st: &State, paint: &Paint) {
    let lines = status_lines(st);
    // the labels line up, and a longer one (in another language too) moves the values rather than running into them
    let width = lines.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0).max(9);
    println!();
    println!("  {}  {}", paint.bold(&p.room), paint.dim(&p.address));
    if st.caps.tv {
        let (code, label) = match st.format.family() {
            Family::Atmos => ("33", "ATMOS"),
            Family::Dolby => ("32", "DOLBY"),
            Family::Pcm => ("36", "PCM"),
            Family::Silent => ("2", "QUIET"),
            Family::Other => ("37", "OTHER"),
        };
        println!("  {:width$} {}  {}", msg!("cli-label", name = "tv-input"), paint.c(code, &format!("{label:<6}")), st.format.name());
    }
    for (name, val) in lines {
        println!("  {name:width$} {val}");
    }
    if !st.transport.is_empty() {
        let nothing = msg!("cli-nothing");
        let now = if st.now.is_empty() { nothing.as_str() } else { st.now.as_str() };
        let how = match st.transport.as_str() {
            "PLAYING" => String::new(),
            "PAUSED_PLAYBACK" => format!("  {}", paint.dim(&msg!("cli-transport", state = "paused", raw = ""))),
            "STOPPED" => format!("  {}", paint.dim(&msg!("cli-transport", state = "stopped", raw = ""))),
            "TRANSITIONING" => format!("  {}", paint.dim(&msg!("cli-transport", state = "transitioning", raw = ""))),
            other => format!("  {}", paint.dim(&msg!("cli-transport", state = "other", raw = other.to_lowercase().replace('_', " ")))),
        };
        println!("  {:9} {now}{how}", msg!("cli-label", name = "playing"));
    }
    println!();
}

/// The line `sonostune measure` says before the noise when the speaker's software changed since the last Trueplay
/// measurement of this room. Only for a Trueplay measurement: that is the one `compare` can hold against the last.
#[cfg(feature = "measure")]
fn update_line(sp: &dyn crate::app::ports::Speaker, curves: &dyn crate::app::ports::CurveStore, store: &dyn crate::app::ports::Store, change: &crate::domain::Change) -> Option<String> {
    if !change.is_trueplay() {
        return None;
    }
    crate::app::update_notice::check(sp, curves, store).map(|u| u.cli_text("sonostune compare"))
}

/// A name to show in the hint for the next seat: one that is not the seat just measured.
#[cfg(feature = "measure")]
fn another_seat(seat: &str) -> &'static str {
    if seat.to_lowercase() == "desk" { "sofa" } else { "desk" }
}

/// What `sonostune seats` prints: the seats side by side and where they differ most. Only reads saved files.
#[cfg(feature = "measure")]
fn seats_text(store: &dyn crate::app::ports::CurveStore, room_only: bool, paint: &Paint) -> R<String> {
    use crate::domain::compare::Which;

    let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
    let found = crate::app::seats::seats(store, which)?;
    let map = &found.map;
    let hz = |hz: f64| if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") };
    let mut s = format!("\n  {}   {}\n\n", paint.bold(&msg!("cli-seats-title")), paint.dim(&which.describe()));
    for skip in &found.skipped {
        s += &format!("  {skip}\n");
    }
    for c in &map.seats {
        let file = c.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| msg!("cli-compare-unnamed", when = c.when.to_string()));
        s += &format!("  {}\n", msg!("cli-seats-line", name = c.seat.as_str(), vol = c.vol.to_string(), file = file));
    }
    if found.other_room > 0 {
        s += &format!("  {}\n", msg!("seats-other-room", count = (found.other_room as i64)));
    }
    s += "\n";
    let sentence = if map.nothing_in_common {
        msg!("seats-no-bands")
    } else if map.cannot_judge {
        msg!("seats-cant-judge")
    } else if let Some(w) = &map.widest {
        let db = format!("{:.0}", w.db.max(1.0));
        if (w.to_hz - w.from_hz).abs() < 1.0 {
            msg!("seats-widest-one", hz = hz(w.from_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        } else {
            msg!("seats-widest", from = hz(w.from_hz), to = hz(w.to_hz), louder = w.louder.as_str(), quieter = w.quieter.as_str(), db = db)
        }
    } else {
        msg!("seats-none-differ")
    };
    s += &format!("  {sentence}\n");
    if map.too_quiet > 0 {
        s += &format!("  {}\n", msg!("seats-too-quiet", count = (map.too_quiet as i64)));
    }
    // a difference between seats may be the microphone or an update: said plainly, whatever was found
    if map.mixed_mics {
        s += &format!("  {}\n", msg!("seats-different-mic"));
    }
    if map.mixed_software {
        s += &format!("  {}\n", msg!("seats-different-software"));
    }
    let differing: Vec<_> = map.rows.iter().filter(|r| r.differs).collect();
    if !differing.is_empty() {
        s += &format!("\n  {}\n\n", paint.dim(&msg!("cli-seats-table")));
        let width = map.seats.iter().map(|c| c.seat.chars().count()).max().unwrap_or(0).max(7);
        s += &format!("  {:>6}   ", "Hz");
        for c in &map.seats {
            s += &format!("{:>width$}  ", c.seat);
        }
        s += "\n";
        for r in differing {
            s += &format!("  {:>6}   ", hz(r.hz));
            for l in &r.levels {
                s += &format!("{l:>width$.1}  ");
            }
            s += "\n";
        }
    }
    if map.widest.is_some() || map.cannot_judge {
        s += "\n";
        for line in crate::domain::compare::wobble_lines() {
            s += &format!("  {}\n", paint.dim(&line));
        }
    }
    s += "\n";
    Ok(s)
}

/// What `sonostune compare` prints. Only reads saved files.
#[cfg(feature = "measure")]
fn compare_text(store: &dyn crate::app::ports::CurveStore, files: Option<(PathBuf, PathBuf)>, room_only: bool, explain: bool, paint: &Paint) -> R<String> {
    use crate::app::compare::compare_saved;
    use crate::domain::compare::Which;

    let which = if room_only { Which::RoomOnly } else { Which::TrueplayOn };
    let c = compare_saved(store, files.as_ref().map(|(a, b)| (a.as_path(), b.as_path())), which)?;
    let name = |c: &crate::domain::measurement::Curve| match &c.file {
        Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        None => msg!("cli-compare-unnamed", when = c.when.to_string()),
    };
    let mut s = format!("\n  {}   {}\n\n", paint.bold(&msg!("cli-compare-title")), paint.dim(&which.describe()));
    for skip in &c.skipped {
        s += &format!("  {skip}\n");
    }
    if !c.skipped.is_empty() {
        s += "\n";
    }
    s += &format!("  {}\n  {}\n", msg!("cli-compare-before", name = name(&c.before)), msg!("cli-compare-after", name = name(&c.after)));
    if let Some(note) = &c.software_note {
        s += &format!("  {note}\n");
    }
    s += "\n";
    s += &format!("  {}\n", c.result.summary());
    let changed: Vec<_> = c.result.bands.iter().filter(|b| b.counts).collect();
    if !changed.is_empty() {
        s += "\n";
        for b in changed {
            let hz = if b.hz >= 1000.0 { format!("{:.1}k", b.hz / 1000.0) } else { format!("{:.0}", b.hz) };
            let way = if b.diff_db > 0.0 { msg!("cli-compare-louder") } else { msg!("cli-compare-quieter") };
            s += &format!("  {hz:>6} Hz  {:+5.1} dB  {way}  {}\n", b.diff_db, paint.dim(&msg!("cli-compare-wobble", db = format!("{:.1}", b.wobble_db))));
        }
    }
    s += "\n";
    if let Some(note) = c.result.overall_note() {
        s += &format!("  {note}\n");
    }
    if c.before.vol != c.after.vol {
        s += &format!("  {}\n", msg!("cli-compare-volumes", before = c.before.vol.to_string(), after = c.after.vol.to_string()));
    }
    // the long explanation is for when it is needed: something is marked, or something couldn't be judged
    let r = &c.result;
    if explain || r.bands.iter().any(|b| b.counts) || r.bands.is_empty() || r.judged < r.bands.len() {
        for line in crate::domain::compare::wobble_lines() {
            s += &format!("  {}\n", paint.dim(&line));
        }
    } else {
        s += &format!("  {}\n", paint.dim(&msg!("cli-compare-explain", command = "sonostune compare --explain")));
    }
    s += "\n";
    Ok(s)
}

/// What `sonostune suggest` prints.
#[cfg(feature = "measure")]
fn suggest_text(o: &crate::app::suggest::Outcome, paint: &Paint) -> String {
    use crate::domain::suggest::Verdict;
    let mut s = format!("\n  {}\n\n  {}\n", paint.bold(&msg!("cli-suggest-title")), o.suggested.verdict.say());
    if let Some(old) = o.suggested.age_days.and_then(|d| crate::domain::suggest::age_note_for(&o.suggested.verdict, d, crate::domain::suggest::Surface::Command)) {
        s += &format!("  {old}\n");
    }
    if let Verdict::Try(t) = &o.suggested.verdict {
        s += &format!("  {}\n\n", paint.dim(&t.confidence()));
        match &o.tried {
            Some(done) => s += &format!("  {}\n", crate::app::suggest::tried_text(done)),
            None => s += &format!("  {}\n", msg!("cli-suggest-try", command = "sonostune suggest --try")),
        }
    }
    s + "\n"
}

/// The measurement as a terminal chart: cuts to the left, boosts to the right.
#[cfg(feature = "measure")]
fn print_curve(c: &crate::domain::measurement::Curve, paint: &Paint) {
    let half = 22usize;
    let scale = 9.0;
    println!();
    let title = if c.change.is_trueplay() {
        msg!("cli-curve-title")
    } else {
        msg!("cli-curve-title-change", kind = c.change.kind_key(), name = c.change.setting.name(), first = c.change.shown(c.change.first), second = c.change.shown(c.change.second))
    };
    println!(
        "  {}   {}",
        paint.bold(&title),
        paint.dim(&msg!("cli-curve-legend", db = format!("{scale:.0}")))
    );
    println!();
    for b in c.bands.iter().step_by(2) {
        let d = c.shape(b);
        let d = if d.abs() < 0.05 { 0.0 } else { d }; // no "-0.0"
        let sig = b.significant(c.offset_db);
        let n = ((d.abs() / scale) * half as f64).round().min(half as f64) as usize;
        let blocks = if sig { "█" } else { "░" }.repeat(n);
        let blocks = if sig { paint.accent(&blocks) } else { paint.dim(&blocks) };
        let label = if b.hz >= 1000.0 { format!("{:.1}k", b.hz / 1000.0) } else { format!("{:.0}", b.hz) };
        let (l, r) = if d < 0.0 {
            (format!("{}{blocks}", " ".repeat(half - n)), " ".repeat(half))
        } else {
            (" ".repeat(half), format!("{blocks}{}", " ".repeat(half - n)))
        };
        let ci = if b.ci_db.is_finite() { format!("±{:.1}", b.ci_db) } else { String::new() };
        let mark = if sig { " " } else { "~" };
        let low = if b.snr_db < 6.0 { format!(" {}", paint.dim(&msg!("cli-curve-quiet"))) } else { String::new() };
        println!("  {label:>6} Hz {l}│{r} {mark}{d:+5.1} {}{low}", paint.dim(&format!("{ci:>5}")));
    }
    let sig = c.bands.iter().filter(|b| b.significant(c.offset_db)).count();
    println!();
    println!("  {}", msg!("cli-curve-summary", changed = (sig as i64), total = (c.bands.len() as i64), db = format!("{:.1}", c.typical_null_db())));
    println!("  {} {}", msg!("cli-curve-overall", db = format!("{:+.1}", c.offset_db)), paint.dim(&msg!("cli-curve-overall-note")));
    println!("  {}", msg!("cli-curve-run", pairs = (c.pairs as i64), secs = format!("{:.0}", c.secs), vol = c.vol.to_string(), mic = c.mic.as_str(), rate = c.mic_sr.to_string()));
    if let Some(p) = &c.file {
        println!("  {}", paint.dim(&msg!("cli-curve-numbers", file = p.display().to_string())));
    }
}

#[cfg(test)]
mod stack_guard {
    use super::*;
    use clap::CommandFactory;

    /// Windows gives a program 1 MB of main stack and build.rs raises that to 8 MB. In a debug build clap's
    /// generated code for the command list takes a stack frame that grows with every command (close to 1 MB
    /// at the moment), so this fails well before the 8 MB runs out, on every OS. If it fails, split the
    /// command list (flatten groups of commands into their own enums) before you raise the number.
    // Only means something in debug builds (CI runs debug): a release build shares stack slots and uses far less.
    #[test]
    fn building_and_parsing_the_command_line_fits_in_half_the_windows_stack() {
        let ok = std::thread::Builder::new()
            .stack_size(4 * 1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::command();
                cmd.build();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Capabilities;

    #[test]
    fn get_prints_the_fixed_key_in_every_language() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::ports::Speaker;
        let st = FakeSpeaker::new().read().unwrap();
        let en = get_line(&st, Setting::Volume);
        assert!(en.starts_with("vol is "), "{en}");
        let xx = crate::i18n::tests::in_language("xx", || get_line(&st, Setting::Volume));
        assert!(xx.contains("vol is "), "the key is not translated: {xx}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_sub_helper_has_its_own_command_with_a_range_and_a_step() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
        let Ok(Some(Cmd::SubHelper { range, step, apply, yes, .. })) = parse(&["sub-helper"]) else { panic!("should parse") };
        assert_eq!((range, step, apply, yes), (4, 2, false, false), "nothing is set unless asked");
        let Ok(Some(Cmd::SubHelper { range, step, apply, .. })) = parse(&["sub-helper", "--range", "6", "--step", "3", "--apply"]) else { panic!("should parse") };
        assert_eq!((range, step, apply), (6, 3, true));
        assert!(parse(&["sub-helper", "--range", "x"]).is_err());
    }

    #[cfg(feature = "measure")]
    #[test]
    fn measure_takes_a_setting_and_two_values_for_a_level() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
        let Ok(Some(Cmd::Measure { setting, values, .. })) = parse(&["measure", "--setting", "sub", "--values", "0,4"]) else { panic!("should parse") };
        assert_eq!((setting.as_deref(), values.as_deref()), (Some("sub"), Some("0,4")));
        let Ok(Some(Cmd::Measure { setting, values, .. })) = parse(&["measure"]) else { panic!("should parse") };
        assert_eq!((setting, values), (None, None), "Trueplay as before");
        let Ok(Some(Cmd::Measure { values, .. })) = parse(&["measure", "--setting", "bass", "--values", "-3,3"]) else { panic!("a negative first value should parse") };
        assert_eq!(values.as_deref(), Some("-3,3"));
        assert!(parse(&["measure", "--values", "0,4"]).is_err(), "values without a setting is a mistake");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn noise_needs_a_person_at_the_keyboard_or_yes() {
        assert!(ask_first(false, true).is_ok(), "at a keyboard, Enter is the question");
        assert!(ask_first(true, false).is_ok(), "--yes says it up front");
        let e = ask_first(false, false).unwrap_err().to_string();
        assert!(e.contains("--yes") && e.contains("try again"), "{e}");
    }

    #[test]
    fn blind_takes_a_setting_two_levels_and_a_number_of_rounds() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
        let Ok(Some(Cmd::Blind { setting, values, rounds, keep })) = parse(&["blind", "loudness"]) else { panic!("should parse") };
        assert_eq!((setting.as_str(), values.len(), rounds, keep), ("loudness", 0, 5, false));
        let Ok(Some(Cmd::Blind { values, rounds, keep, .. })) = parse(&["blind", "bass", "-2", "3", "--rounds", "7", "--keep"]) else { panic!("negative values should parse") };
        assert_eq!((values, rounds, keep), (vec!["-2".to_string(), "3".to_string()], 7, true));
        assert!(parse(&["blind"]).is_err(), "a setting is needed");
        assert!(parse(&["blind", "sub", "1", "2", "3"]).is_err(), "two values at most");
    }

    /// Every command is on one side: answered in JSON, or refused by name. json_answer names the refused ones
    /// too, so a new command doesn't compile until it is put on a side; this keeps the two lists agreeing.
    #[test]
    fn every_command_is_answered_in_json_or_refused_by_name() {
        let answered: &[&[&str]] = &[
            &["rooms"], &["check"], &["use", "Kitchen"], &["pin", "Kitchen"], &["unpin", "Kitchen"], &["status"], &["volume"], &["volume", "20"], &["bass", "1"], &["treble", "1"], &["sub", "1"], &["surround", "1"],
            &["height", "1"], &["loudness", "on"], &["night", "on"], &["speech", "low"], &["light", "on"], &["lock", "on"], &["trueplay", "on"], &["tv-volume", "20"],
            &["tv"], &["line-in"], &["line-in", "--from", "Shed"], &["events"], &["film"], &["music"], &["late"], &["party"], &["profile", "film"], &["save", "mine"], &["profiles"], &["export", "mine"], &["import", "sonostune1:x"], &["undo"], &["blind", "loudness"], &["blind", "sub", "0", "4", "--rounds", "3"], &["blind", "bass", "-2", "3", "--keep"], &["backup"], &["backup", "a.txt"], &["restore", "a.txt", "--yes"], &["now"], &["pause"], &["pause", "--all"], &["resume", "--all"],
            &["ceiling"], &["ceiling", "40"], &["ceiling", "off"], &["fade", "out", "10m"], &["fade", "in", "10m", "--to", "25"], &["resume"], &["next"], &["previous"], &["seek", "5"], &["group", "Kitchen"], &["ungroup"], &["sleep"], &["sleep", "30m"], &["sleep", "30m", "--fade", "5m"], &["queue"], &["queue", "list"],
            &["auto", "list"], &["auto", "add", "tv", "Late"], &["auto", "remove", "1"], &["alarm"], &["alarm", "list"], &["alarm", "add", "07:30"],
            &["alarm", "on", "1"], &["alarm", "off", "1"], &["alarm", "remove", "1"], &["favourites"], &["playlists"], &["library"], &["library", "nas"], &["library", "nas", "Music/1"], &["library", "nas", "--id", "5"], &["say", "hi"], &["say", "hi", "--all"], &["announce", "doorbell.mp3"], &["announce", "doorbell.mp3", "--all", "--volume", "40"],
            #[cfg(feature = "measure")]
            &["compare"],
            #[cfg(feature = "measure")]
            &["suggest"],
            #[cfg(feature = "measure")]
            &["suggest", "--try"],
        ];
        let refused: &[(&[&str], &str)] = &[
            (&["paths"], "paths"), (&["restore"], "restore"), (&["restore", "a.txt"], "restore"), (&["recover"], "recover"), (&["watch"], "watch"), (&["check", "--watch"], "check --watch"), (&["play", "a.mp3"], "play"), (&["play", "http://radio.example/live"], "play"), (&["serve", "a.mp3"], "serve"),
            (&["tuning", "save"], "tuning"), (&["tuning", "show", "f"], "tuning"), (&["auto"], "auto"), (&["late", "--for", "2h"], "--for"), (&["profile", "film", "--for", "30m"], "--for"), (&["party", "--for", "1h"], "--for"), (&["window"], "window"), (&["alarm", "soft"], "alarm soft"), (&["ceiling", "watch"], "ceiling watch"), (&["queue", "play", "1"], "queue play"),
            (&["queue", "remove", "1"], "queue remove"), (&["queue", "move", "1", "to", "2"], "queue move"), (&["queue", "clear"], "queue clear"),
            (&["queue", "save", "mine"], "queue save"), (&["library", "nas", "Music/1", "--play"], "library play"), (&["library", "nas", "Music/1", "--add"], "library add"),
            #[cfg(feature = "measure")]
            (&["measure"], "measure"),
            #[cfg(feature = "spectrum")]
            (&["spectrum", "a.mp3"], "spectrum"),
        ];
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap_or_else(|e| panic!("{args:?}: {e}")).command.unwrap();
        for args in answered {
            assert_eq!(not_for_json(&parse(args)), None, "{args:?} should have a JSON answer");
        }
        for (args, name) in refused {
            assert_eq!(not_for_json(&parse(args)), Some(*name), "{args:?} should be refused");
            assert!(json::REFUSED.contains(name), "{name} is refused but not in json::REFUSED, so the README list would miss it");
        }
    }

    #[test]
    fn events_say_each_change_in_the_language() {
        use crate::domain::{AudioFormat, Play, Source};
        crate::i18n::tests::in_language("xx", || {
            let all = [
                Change::Volume(3), Change::Muted(true), Change::Muted(false), Change::State(Play::Paused), Change::State(Play::Busy),
                Change::Track { title: "T".into(), artist: "A".into(), album: "".into() }, Change::Track { title: "".into(), artist: "".into(), album: "".into() },
                Change::Source(Source::Radio), Change::Group(vec!["Den".into(), "Hall".into()]), Change::Group(vec![]), Change::Format(AudioFormat(59)), Change::Reachable(false), Change::Reachable(true),
            ];
            for c in &all {
                let said = change_text(c);
                assert!(said.starts_with("xx: "), "{c:?}: {said}");
            }
            assert_eq!(change_text(&all[5]), "xx: track: T - A");
            assert!(change_text(&all[8]).ends_with("Den, Hall"));
        });
        assert_eq!(change_text(&Change::Muted(true)), "muted");
    }

    /// The list the refusal and the README both come from: every name in it is one the command line can give,
    /// and the README says each one.
    #[test]
    fn the_refused_commands_are_one_list_and_the_readme_names_each() {
        let readme = include_str!("../../README.md");
        for name in json::REFUSED {
            assert!(readme.contains(&format!("`{name}`")), "the README doesn't list `{name}` among the commands --json refuses");
        }
        // and nothing else is claimed: a command the README calls refused is in the list
        let line = readme.lines().find(|l| l.starts_with("`--json` works with the commands that answer once.")).expect("the README refusal paragraph");
        let refused = line.split("It refuses ").nth(1).and_then(|r| r.split(", because").next()).expect("the sentence that lists them");
        for word in refused.split('`').skip(1).step_by(2) {
            assert!(json::REFUSED.contains(&word), "the README refuses `{word}` but json::REFUSED doesn't");
        }
    }

    #[test]
    fn a_question_with_no_one_to_answer_is_an_error_not_a_no() {
        let e = ask_from("Replace the queue?", false, &mut "y\n".as_bytes()).unwrap_err();
        assert_eq!(code_of(&*e), Code::NeedsYes, "even a piped yes is not an answer");
        assert!(e.to_string().contains("--yes") && e.to_string().contains("-y"), "{e}");
        assert!(ask_from("Replace the queue?", true, &mut "yes\n".as_bytes()).unwrap());
        assert!(!ask_from("Replace the queue?", true, &mut "n\n".as_bytes()).unwrap());
        assert!(!ask_from("Replace the queue?", true, &mut "".as_bytes()).unwrap(), "a closed input at a terminal is a no");
    }

    #[test]
    fn a_speaker_with_upnp_off_gets_its_own_message_and_never_the_no_speaker_one() {
        use crate::app::fakes::{FakeNet, FakeSpeaker};
        use crate::app::ports::{Network, Speaker, Store};
        let p = crate::domain::Player::new("192.0.2.49", "RINCON_FAKE", "Living Room");
        let net = FakeNet::with_upnp_off(vec![p.clone()]);
        let store = crate::app::fakes::MemStore::default();
        // searching: found, and it won't take control calls
        let e = connect(&net, &store, None).unwrap_err();
        assert_eq!(code_of(&*e), Code::UpnpOff);
        let said = failure_lines(&*e);
        assert!(said.contains("UPnP") && said.contains("Sonos app") && said.contains("Sonos advises"), "{said}");
        assert!(!said.contains("To use an address") && !said.contains("could not find"), "{said}");
        // by address, and by name
        for wanted in ["192.0.2.49", "Living Room"] {
            let e = connect(&net, &store, Some(wanted)).unwrap_err();
            assert_eq!(code_of(&*e), Code::UpnpOff, "{wanted}: {e}");
        }
        let e = net.find().unwrap_err();
        assert_eq!(failure_lines(&*e), format!("sonostune: {}", crate::app::upnp_off::text()));
        // a control call on a speaker that was already picked
        let sp = FakeSpeaker::with_player(p);
        sp.upnp_off(true);
        let e = sp.read().unwrap_err();
        assert_eq!(code_of(&*e), Code::UpnpOff);
        assert!(store.remembered().is_none(), "nothing is remembered about a speaker we can't use");
        // and the plain "none found" still has its tip
        assert!(failure_lines(&*not_found()).contains("To use an address"));
    }

    #[test]
    fn nothing_found_points_to_the_check_and_a_speaker_with_upnp_off_does_not() {
        use crate::app::fakes::FakeNet;
        let store = crate::app::fakes::MemStore::default();
        let searched = connect(&FakeNet::new(vec![]), &store, None).unwrap_err();
        let typed = connect(&FakeNet::new(vec![]), &store, Some("192.0.2.99")).unwrap_err();
        for e in [searched, typed] {
            let said = failure_lines(&*e);
            assert!(said.contains("Run sonostune check to see what we tried"), "{said}");
            assert!(!said.contains(['\u{2014}', '\u{2013}']));
        }
        let p = crate::domain::Player::new("192.0.2.49", "RINCON_FAKE", "Living Room");
        let off = connect(&FakeNet::with_upnp_off(vec![p]), &store, None).unwrap_err();
        assert!(!failure_lines(&*off).contains("sonostune check"), "found, so not a search that found nothing");
    }

    #[test]
    fn the_address_tip_is_for_a_search_that_found_nothing_only() {
        use crate::app::fakes::FakeNet;
        let net = FakeNet::new(vec![]);
        let store = crate::app::fakes::MemStore::default();
        let searched = connect(&net, &store, None).unwrap_err();
        assert_eq!(code_of(&*searched), Code::NoSpeaker);
        assert!(failure_lines(&*searched).contains("To use an address"), "searched and found nothing");
        let typed = connect(&net, &store, Some("192.0.2.99")).unwrap_err();
        assert_eq!(code_of(&*typed), Code::NoSpeaker, "the code for a script is the same");
        let said = failure_lines(&*typed);
        assert!(!said.contains("To use an address") && said.contains("192.0.2.99"), "a typed address nobody answered at: {said}");
    }

    #[test]
    fn y_is_short_for_yes_wherever_yes_exists() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap_or_else(|e| panic!("{args:?}: {e}"));
        assert!(matches!(parse(&["play", "a", "--queue", "-y"]).command, Some(Cmd::Play { yes: true, .. })));
        assert!(matches!(parse(&["play", "--favourite", "1", "-y"]).command, Some(Cmd::Play { yes: true, .. })));
        assert!(matches!(parse(&["queue", "clear", "-y"]).command, Some(Cmd::Queue { action: Some(QueueCmd::Clear { yes: true }) })));
        assert!(matches!(parse(&["queue", "remove", "1", "-y"]).command, Some(Cmd::Queue { action: Some(QueueCmd::Remove { yes: true, .. }) })));
        assert!(matches!(parse(&["queue", "move", "1", "to", "2", "-y"]).command, Some(Cmd::Queue { action: Some(QueueCmd::Move { yes: true, .. }) })));
        assert!(matches!(parse(&["queue", "save", "x", "-y"]).command, Some(Cmd::Queue { action: Some(QueueCmd::Save { yes: true, .. }) })));
        assert!(matches!(parse(&["library", "nas", "a", "--play", "-y"]).command, Some(Cmd::Library { yes: true, .. })));
    }

    #[test]
    fn rooms_with_one_name_are_offered_by_address() {
        let a = Player { address: "192.0.2.5".into(), uuid: "A".into(), room: "Kitchen".into() };
        let b = Player { address: "192.0.2.6".into(), uuid: "B".into(), room: "kitchen".into() };
        let den = Player { address: "192.0.2.7".into(), uuid: "C".into(), room: "Den".into() };
        let said = pick_message(&[a, b, den]);
        assert!(said.contains("sonostune use 192.0.2.5") && said.contains("sonostune use 192.0.2.6") && said.contains("sonostune use \"Den\""), "{said}");
        assert!(!said.contains("use \"Kitchen\"") && !said.contains("use \"kitchen\""), "{said}");
    }

    #[test]
    fn the_servers_are_numbered_with_a_hint_and_a_folder_shows_its_songs_with_how_to_play_them() {
        use crate::app::fakes::FakeMediaServer;
        use crate::domain::musicserver::{Folder, FolderKind, Track};
        let s = FakeMediaServer::new("Living room NAS");
        let t = servers_table(&[s.info()]);
        assert!(t.contains("1  Living room NAS  192.0.2.50:8200") && t.contains("sonostune library 1") && t.contains("sonostune library \"Living room NAS\""), "{t}");
        s.put("0", vec![Node::Folder(Folder { id: "a".into(), title: "Abbey Road".into(), kind: FolderKind::Album, count: Some(17) }), Node::Track(Track { id: "t".into(), title: "Loose".into(), artist: "X".into(), duration: Some(Duration::from_secs(201)), ..Default::default() })]);
        let top = music::look(&s, None, None).unwrap();
        let t = music_table(&s.info(), "", &top);
        assert!(t.contains("1  album  Abbey Road  17 items") && t.contains("2  song   Loose") && t.contains("X  3:21"), "{t}");
        assert!(t.contains("sonostune library \"Living room NAS\" 1") && !t.contains("--play"), "{t}");
        s.put("a", vec![]);
        let inside = music::look(&s, Some("Abbey Road"), None).unwrap();
        let t = music_table(&s.info(), "Abbey Road", &inside);
        assert!(t.contains("Abbey Road is empty"), "{t}");
        let song = music::look(&s, Some("2"), None).unwrap();
        let t = music_table(&s.info(), "2", &song);
        assert!(t.contains("song  Loose") && t.contains("--play") && t.contains("--add"), "{t}");
    }

    #[test]
    fn a_library_command_reads_its_flags() {
        let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
        assert!(p(&["library", "nas", "Music", "--play", "--yes"]).is_ok());
        assert!(p(&["library", "nas", "--id", "5", "--add"]).is_ok());
        assert!(p(&["library", "nas", "Music", "--play", "--add"]).is_err(), "play and add are two different things");
        assert!(p(&["library", "--play"]).is_err(), "play needs a server");
        assert!(p(&["library", "nas", "--yes"]).is_err(), "--yes belongs to --play");
        assert!(p(&["library", "nas", "Music", "--id", "5"]).is_err());
    }

    #[test]
    fn status_shows_the_home_theatre_extras_only_where_they_are() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::ports::Speaker;
        let names = |st: &State| status_lines(st).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        let bar = FakeSpeaker::new().read().unwrap();
        let n = names(&bar);
        assert!(["surrounds", "music at back", "music level", "TV delay"].iter().all(|l| n.iter().any(|x| x == l)), "{n:?}");
        assert!(!n.iter().any(|x| x == "crossover"), "a bar has no crossover");
        let amp = FakeSpeaker::new().amp().read().unwrap();
        let line = status_lines(&amp).into_iter().find(|(n, _)| n == "crossover").unwrap();
        assert_eq!(line.1, "80 Hz");
        let plain = FakeSpeaker::new().without_surrounds_or_sub().read().unwrap();
        let n = names(&plain);
        assert!(!n.iter().any(|x| matches!(x.as_str(), "surrounds" | "music at back" | "music level" | "crossover")), "{n:?}");
        assert!(n.iter().any(|x| x == "TV delay"));
    }

    #[test]
    fn the_home_theatre_commands_read_their_values() {
        let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
        for args in [&["surrounds", "off"][..], &["music-mode", "full"], &["musicmode"], &["music-surround", "-3"], &["musicsurround", "4"], &["delay", "2"], &["crossover", "80"], &["crossover"]] {
            assert!(p(args).is_ok(), "{args:?}");
        }
        assert!(p(&["delay", "2", "3"]).is_err(), "one value at most");
    }

    #[test]
    fn status_hides_hardware_the_speaker_lacks() {
        let st = State { caps: Capabilities { sub: true, surrounds: false, height: false, tv: false, line_in: false }, ..Default::default() };
        let names: Vec<String> = status_lines(&st).into_iter().map(|(n, _)| n).collect();
        assert!(names.iter().any(|n| n == "sub"));
        assert!(!names.iter().any(|n| n == "surround" || n == "height"));
        assert!(!names.iter().any(|n| n == "night"), "night sound is a TV feature");
    }

    #[cfg(feature = "measure")]
    fn saved(store: &crate::app::fakes::MemStore, when: u64, bass_db: f64) -> PathBuf {
        saved_as(store, when, bass_db, "", "")
    }

    #[cfg(feature = "measure")]
    fn saved_as(store: &crate::app::fakes::MemStore, when: u64, bass_db: f64, software: &str, room: &str) -> PathBuf {
        use crate::app::ports::CurveStore;
        use crate::domain::measurement::{Band, Curve};
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }
        };
        let bands = [(63.0, bass_db), (100.0, 0.0), (200.0, 0.0), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        let c = Curve {
            bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(),
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 12,
            mic: "Fake Mic".into(),
            mic_sr: 48_000,
            when,
            change: crate::domain::Change::trueplay(),
            software: software.into(),
            room: room.into(),
            dials: Vec::new(), seat: String::new(), file: None,
        };
        store.save_curve(&c).unwrap()
    }

    #[cfg(feature = "measure")]
    fn saved_with(store: &crate::app::fakes::MemStore, when: u64, software: &str, room: &str) {
        saved_as(store, when, 0.0, software, room);
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_says_when_the_files_come_from_different_software() {
        let store = crate::app::fakes::MemStore::default();
        saved_with(&store, 1, "98.1-83231", "");
        saved_with(&store, 2, "99.9-12345", "");
        let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
        assert!(text.lines().any(|l| l.contains("software changed") && l.contains("98.1-83231") && l.contains("99.9-12345")), "{text}");
        let same = crate::app::fakes::MemStore::default();
        saved_with(&same, 1, "98.1-83231 (16.2)", "");
        saved_with(&same, 2, "98.1-83231", "");
        let text = compare_text(&same, None, false, false, &Paint { on: false }).unwrap();
        assert!(!text.contains("software changed"), "the same build is the same software: {text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn measure_says_an_update_before_the_noise_and_only_for_trueplay() {
        use crate::domain::{Change, Setting};
        let (sp, store) = (crate::app::fakes::FakeSpeaker::new(), crate::app::fakes::MemStore::default());
        saved_with(&store, 1, "98.1-83231", &sp.player().uuid);
        sp.set_software(Some("99.9-12345"));
        let said = update_line(&sp, &store, &store, &Change::trueplay()).expect("the update is said");
        assert!(said.contains("98.1-83231") && said.contains("99.9-12345") && said.contains("sonostune compare"), "{said}");
        assert_eq!(update_line(&sp, &store, &store, &Change::levels(Setting::Sub, 0, 4).unwrap()), None, "compare is for Trueplay only");
        sp.set_software(Some("98.1-83231 (16.2)"));
        assert_eq!(update_line(&sp, &store, &store, &Change::trueplay()), None);
    }

    #[cfg(feature = "measure")]
    #[test]
    fn suggest_reads_its_flag_and_prints_a_sentence_a_button_and_how_to_try() {
        use crate::app::suggest::Outcome;
        use crate::app::suggest::Suggested;
        use crate::domain::suggest::{Suggestion, Verdict};
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command.unwrap());
        assert!(matches!(parse(&["suggest"]).unwrap(), Cmd::Suggest { try_it: false }));
        assert!(matches!(parse(&["suggest", "--try"]).unwrap(), Cmd::Suggest { try_it: true }));
        assert!(parse(&["suggest", "--now"]).is_err());
        let s = Suggestion { setting: Setting::Sub, from: 2, to: 0, hz: 63.0, from_hz: 50.0, to_hz: 80.0, db: 6.0, wobble_db: 0.5 };
        let asked = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Try(s.clone()) }, tried: None };
        let text = suggest_text(&asked, &Paint { on: false });
        assert!(text.contains("the bass is 6 dB louder") && text.contains("only a suggestion") && text.contains("sonostune suggest --try") && text.contains("differs from itself by about 0.5 dB at that one spot") && text.contains("a step away"), "{text}");
        assert!(!text.contains('\x1b'));
        let tried = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Try(s) }, tried: Some("sub -> 0".into()) };
        let text = suggest_text(&tried, &Paint { on: false });
        assert!(text.contains("Tried it: sub -> 0") && text.contains("sonostune undo") && !text.contains("To try it"), "{text}");
        let none = Outcome { suggested: Suggested { when: 1, age_days: Some(0), verdict: Verdict::Flat }, tried: None };
        // an old one says how old, in words that name a command
        let old = Outcome { suggested: Suggested { when: 1, age_days: Some(45), verdict: Verdict::Flat }, tried: None };
        let text = suggest_text(&old, &Paint { on: false });
        assert!(text.contains("45 days old") && text.contains("sonostune measure"), "{text}");
        let young = Outcome { suggested: Suggested { when: 1, age_days: Some(29), verdict: Verdict::Flat }, tried: None };
        assert!(!suggest_text(&young, &Paint { on: false }).contains("days old"));
        let text = suggest_text(&none, &Paint { on: false });
        assert!(text.contains("nothing to try") && !text.contains("--try"), "{text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_tells_what_moved_between_the_newest_two() {
        let store = crate::app::fakes::MemStore::default();
        saved(&store, 1, 0.0);
        saved(&store, 2, 0.0);
        saved(&store, 3, 4.0);
        let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
        assert!(text.contains("Bass around 63 Hz is 4 dB louder, and no other band changed enough to count."), "{text}");
        assert!(text.contains("before  measurement 2") && text.contains("after   measurement 3"), "{text}");
        assert!(text.contains("Trueplay on"), "{text}");
        assert!(text.contains("how much a measurement differs from itself") && text.contains("same seat"), "{text}");
        assert!(!text.contains('\x1b'), "no colour codes when not on a terminal");
        let room = compare_text(&store, None, true, false, &Paint { on: false }).unwrap();
        assert!(room.contains("Trueplay off (the room itself)"), "{room}");
    }

    /// Save a seat measurement (a bump of `bass_db` at 63 Hz) and let `tweak` change it before it is saved.
    #[cfg(feature = "measure")]
    fn put_seat(store: &crate::app::fakes::MemStore, name: &str, when: u64, bass_db: f64, tweak: impl FnOnce(&mut crate::domain::measurement::Curve)) {
        use crate::app::ports::CurveStore;
        let mut c = store.load_curve(&saved_as(store, when, bass_db, "", "R")).unwrap();
        c.seat = name.into();
        c.when = when + 100;
        tweak(&mut c);
        store.save_curve(&c).unwrap();
    }

    #[cfg(feature = "measure")]
    fn plain() -> Paint {
        Paint { on: false }
    }

    /// The rows of the table in the text: the frequency and then a level per seat.
    #[cfg(feature = "measure")]
    fn table_rows(text: &str) -> Vec<Vec<String>> {
        text.lines().map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>()).filter(|w| w.len() >= 3 && w.iter().all(|t| t.trim_end_matches('k').parse::<f64>().is_ok())).collect()
    }

    #[cfg(feature = "measure")]
    #[test]
    fn seats_show_side_by_side_and_name_where_they_differ_most() {
        let store = crate::app::fakes::MemStore::default();
        put_seat(&store, "Desk", 1, 0.0, |_| {});
        put_seat(&store, "Sofa", 2, 6.0, |_| {});
        let text = seats_text(&store, false, &plain()).unwrap();
        assert!(text.contains("The seats differ most around 63 Hz: Sofa is 6 dB louder than Desk there."), "{text}");
        assert_eq!(table_rows(&text), vec![vec!["63", "0.0", "6.0"]], "{text}");
        assert!(!text.contains('\x1b'));
        assert!(!text.contains("same microphone") && !text.contains("different speaker software"), "nothing to flag: {text}");
        // one seat is not a map, and the error says what to do
        let one = crate::app::fakes::MemStore::default();
        put_seat(&one, "Desk", 1, 0.0, |_| {});
        let e = seats_text(&one, false, &plain()).unwrap_err().to_string();
        assert!(e.contains("sonostune measure --seat"), "{e}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn three_seats_have_every_level_on_the_scale_of_the_sentence() {
        let store = crate::app::fakes::MemStore::default();
        // Bed is 3 dB louder overall, which is not a difference of the seat; Sofa has 6 dB more bass
        put_seat(&store, "Bed", 1, 0.0, |c| c.bands.iter_mut().for_each(|b| (b.on_db, b.off_db) = (b.on_db + 3.0, b.off_db + 3.0)));
        put_seat(&store, "Desk", 2, 0.0, |_| {});
        put_seat(&store, "Sofa", 3, 6.0, |_| {});
        let text = seats_text(&store, false, &plain()).unwrap();
        assert!(text.contains("Sofa is 6 dB louder than"), "{text}");
        // only the bass row differs; the seats come in name order, each on the scale of the first (Bed)
        assert_eq!(table_rows(&text), vec![vec!["63", "3.0", "3.0", "9.0"]], "{text}");
        let header = text.lines().find(|l| l.contains("Bed") && l.contains("Desk") && l.contains("Sofa")).expect("a header with the seat names");
        assert!(header.find("Bed") < header.find("Desk") && header.find("Desk") < header.find("Sofa"), "{header}");
        // a seat's own line says its volume and file
        assert_eq!(text.lines().filter(|l| l.contains("was measured at volume 12")).count(), 3, "{text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn seats_say_when_nothing_can_be_judged_or_a_band_was_too_quiet() {
        let none = crate::app::fakes::MemStore::default();
        for (name, when) in [("Desk", 1), ("Sofa", 2)] {
            put_seat(&none, name, when, 6.0 * (when - 1) as f64, |c| c.bands.iter_mut().for_each(|b| b.ci_db = f64::NAN));
        }
        let text = seats_text(&none, false, &plain()).unwrap();
        assert!(text.contains("older version") && text.contains("nothing could be judged"), "{text}");
        assert!(!text.contains("differ most"), "no claim without a wobble: {text}");
        assert!(table_rows(&text).is_empty(), "{text}");

        let quiet = crate::app::fakes::MemStore::default();
        put_seat(&quiet, "Desk", 1, 0.0, |_| {});
        put_seat(&quiet, "Sofa", 2, 6.0, |c| c.bands.iter_mut().filter(|b| b.hz > 1000.0).for_each(|b| b.snr_db = 2.0));
        let text = seats_text(&quiet, false, &plain()).unwrap();
        assert!(text.contains("1 band was too quiet to judge"), "{text}");
        assert!(text.contains("Sofa is 6 dB louder than Desk"), "the quiet band does not stop the others: {text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn seats_say_when_the_microphone_or_the_software_was_not_the_same() {
        let store = crate::app::fakes::MemStore::default();
        put_seat(&store, "Desk", 1, 0.0, |c| c.software = "98.1-83231".into());
        put_seat(&store, "Sofa", 2, 6.0, |c| (c.mic, c.software) = ("Headset".into(), "99.9-12345".into()));
        let text = seats_text(&store, false, &plain()).unwrap();
        assert!(text.contains("not measured with the same microphone") && text.contains("may come from the microphone"), "{text}");
        assert!(text.contains("different speaker software") && text.contains("update"), "{text}");
        assert!(text.contains("Sofa is 6 dB louder"), "the result is still shown: {text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_next_seat_hint_has_a_real_name_in_it() {
        assert_eq!(another_seat("sofa"), "desk");
        assert_eq!(another_seat("Desk"), "sofa");
        assert_eq!(another_seat("a b"), "desk");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_whole_seats_text_and_the_measure_hints_come_from_the_language_file() {
        let store = crate::app::fakes::MemStore::default();
        let wide = |c: &mut crate::domain::measurement::Curve| c.bands.iter_mut().filter(|b| b.hz <= 100.0).for_each(|b| (b.on_db, b.off_db) = (b.on_db + 6.0, b.off_db + 6.0));
        put_seat(&store, "Cabin", 0, 0.0, |c| c.room = "OTHER".into());
        put_seat(&store, "Desk", 1, 0.0, |c| c.software = "98.1-83231".into());
        put_seat(&store, "Sofa", 2, 0.0, |c| {
            wide(c);
            c.mic = "Headset".into();
            c.software = "99.9-12345".into();
            c.bands.iter_mut().filter(|b| b.hz > 1000.0).for_each(|b| b.snr_db = 2.0);
        });
        let marked = |text: &str| -> Vec<String> { text.lines().filter(|l| !l.trim().is_empty()).filter(|l| !l.contains(" Hz") || l.contains("xx:")).filter(|l| !l.trim_start().starts_with("xx: ") && table_rows(l).is_empty()).map(str::to_string).collect() };
        let text = crate::i18n::tests::in_language("xx", || seats_text(&store, false, &plain()).unwrap());
        assert!(text.contains("xx: The seats differ most between 63 and 100 Hz"), "{text}");
        assert!(text.contains("xx: 1 seat was measured in another room"), "{text}");
        assert!(text.contains("xx: THE SEATS, SIDE BY SIDE") && text.contains("xx: 1 band was too quiet"), "{text}");
        let unmarked = marked(&text);
        // what is left is the header of the table (the seat names), not a message
        assert!(unmarked.iter().all(|l| l.contains("Desk") && l.contains("Sofa")), "{unmarked:?}");
        // one band wide
        let one = crate::app::fakes::MemStore::default();
        put_seat(&one, "Desk", 1, 0.0, |_| {});
        put_seat(&one, "Sofa", 2, 6.0, |_| {});
        let single = crate::i18n::tests::in_language("xx", || seats_text(&one, true, &plain()).unwrap());
        assert!(single.contains("xx: The seats differ most around 63 Hz"), "{single}");
        // no seats: the error and the other messages
        let said = crate::i18n::tests::in_language("xx", || {
            let e = seats_text(&crate::app::fakes::MemStore::default(), false, &plain()).unwrap_err().to_string();
            [e, msg!("seat-bad-name", max = 40, command = "x"), msg!("cli-measure-seat", seat = "Sofa"), msg!("cli-measure-seat-saved", seat = "Sofa", next = "sonostune measure --seat desk", compare = "sonostune seats"), msg!("seats-no-bands"), msg!("seats-cant-judge"), msg!("seats-none-differ")]
        });
        for m in &said {
            assert!(m.starts_with("xx: "), "{m}");
        }
        assert!(said[3].contains("sonostune measure --seat desk") && !said[3].contains('<'), "{}", said[3]);
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_seat_flag_and_the_seats_command_parse() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
        let Ok(Some(Cmd::Measure { seat, .. })) = parse(&["measure", "--seat", "sofa left"]) else { panic!("should parse") };
        assert_eq!(seat.as_deref(), Some("sofa left"));
        let Ok(Some(Cmd::Measure { seat, .. })) = parse(&["measure"]) else { panic!("should parse") };
        assert_eq!(seat, None);
        assert!(matches!(parse(&["seats"]), Ok(Some(Cmd::Seats { room_only: false }))));
        assert!(matches!(parse(&["seats", "--room-only"]), Ok(Some(Cmd::Seats { room_only: true }))));
        // a seat name that is empty is refused before anything is asked of the speaker
        assert!(crate::domain::seats::clean_name("  ").is_err());
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_explains_only_when_it_matters_or_when_asked() {
        let store = crate::app::fakes::MemStore::default();
        saved(&store, 1, 0.0);
        saved(&store, 2, 0.0);
        let plain = Paint { on: false };
        let short = compare_text(&store, None, false, false, &plain).unwrap();
        assert!(short.contains("Run sonostune compare --explain for what the numbers mean."), "{short}");
        assert!(!short.contains("Wobble:") && !short.contains("same seat"), "{short}");
        let asked = compare_text(&store, None, false, true, &plain).unwrap();
        assert!(asked.contains("Wobble:") && asked.contains("same seat") && !asked.contains("--explain"), "{asked}");
        // something marked: explained without asking
        saved(&store, 3, 4.0);
        let marked = compare_text(&store, None, false, false, &plain).unwrap();
        assert!(marked.contains("Wobble:") && !marked.contains("--explain"), "{marked}");
        // something that couldn't be judged: explained too
        let quiet = crate::app::fakes::MemStore::default();
        saved(&quiet, 1, 0.0);
        saved(&quiet, 2, 0.0);
        let mut c = crate::app::ports::CurveStore::curves(&quiet, 1).remove(0);
        c.bands[0].snr_db = 1.0;
        c.when = 3;
        crate::app::ports::CurveStore::save_curve(&quiet, &c).unwrap();
        let text = compare_text(&quiet, None, false, false, &plain).unwrap();
        assert!(text.contains("too quiet") && text.contains("Wobble:"), "{text}");
        let cli = <Cli as clap::Parser>::try_parse_from(["sonostune", "compare", "--explain"]).unwrap();
        assert!(matches!(cli.command, Some(Cmd::Compare { explain: true, .. })));
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_says_when_it_skipped_a_file() {
        let store = crate::app::fakes::MemStore::default();
        saved(&store, 1, 0.0);
        saved(&store, 2, 4.0);
        store.unreadable.lock().unwrap().push("Skipped trueplay-9.csv: it is broken.".into());
        let text = compare_text(&store, None, false, false, &Paint { on: false }).unwrap();
        assert!(text.contains("Skipped trueplay-9.csv: it is broken."), "{text}");
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_with_two_files_and_with_too_few() {
        let store = crate::app::fakes::MemStore::default();
        let empty = compare_text(&store, None, false, false, &Paint { on: false }).unwrap_err().to_string();
        assert!(empty.contains("sonostune measure"), "{empty}");
        let a = saved(&store, 1, 4.0);
        let b = saved(&store, 2, 0.0);
        let text = compare_text(&store, Some((a, b)), false, false, &Paint { on: false }).unwrap();
        assert!(text.contains("is 4 dB quieter"), "{text}");
        let missing = compare_text(&store, Some((PathBuf::from("nope.csv"), PathBuf::from("memory/2.csv"))), false, false, &Paint { on: false });
        assert!(missing.unwrap_err().to_string().contains("nope.csv"));
    }

    #[cfg(feature = "measure")]
    #[test]
    fn compare_is_its_own_command_that_takes_files_and_a_flag() {
        use clap::Parser;
        let cli = Cli::try_parse_from(["sonostune", "compare", "a.csv", "b.csv", "--room-only"]).unwrap();
        assert!(matches!(cli.command, Some(Cmd::Compare { before: Some(_), after: Some(_), room_only: true, explain: false })));
        let cli = Cli::try_parse_from(["sonostune", "compare"]).unwrap();
        assert!(matches!(cli.command, Some(Cmd::Compare { before: None, after: None, room_only: false, explain: false })));
    }

    #[test]
    fn pin_and_unpin_take_a_room_name() {
        assert!(matches!(Cli::try_parse_from(["sonostune", "pin", "Living Room"]).unwrap().command, Some(Cmd::Pin { room }) if room == "Living Room"));
        assert!(matches!(Cli::try_parse_from(["sonostune", "unpin", "Den"]).unwrap().command, Some(Cmd::Unpin { room }) if room == "Den"));
        assert!(Cli::try_parse_from(["sonostune", "pin"]).is_err(), "pin needs a room");
        assert!(Cli::try_parse_from(["sonostune", "unpin"]).is_err(), "unpin needs a room");
    }

    #[test]
    fn several_rooms_say_how_to_pick() {
        let list = vec![
            Player { address: "192.0.2.10".into(), uuid: "A".into(), room: "Den".into() },
            Player { address: "192.0.2.11".into(), uuid: "B".into(), room: "Kitchen".into() },
        ];
        let m = pick_message(&list);
        assert!(m.contains("sonostune use \"Den\"") && m.contains("sonostune use \"Kitchen\"") && m.contains("--room"), "{m}");
    }

    #[test]
    fn now_shows_what_the_speaker_said_and_the_buttons_that_work() {
        use crate::domain::{Play, Source};
        use std::time::Duration;
        let s = Duration::from_secs;
        let n = NowPlaying {
            title: "Song".into(),
            artist: "Band".into(),
            art: Some("http://192.0.2.1:1400/getaa?s=1".into()),
            position: Some(s(83)),
            duration: Some(s(296)),
            state: Play::Paused,
            ..Default::default()
        }
        .with_source(Source::Spotify);
        let l = now_lines(&n);
        let get = |k: &str| l.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("source"), Some("Spotify"));
        assert_eq!(get("time"), Some("1:23 / 4:56"));
        assert_eq!(get("state"), Some("paused"));
        assert_eq!(get("controls"), Some("pause, next, previous, seek"));
        assert_eq!(get("art"), Some("http://192.0.2.1:1400/getaa?s=1"));
        assert_eq!(get("album"), None, "an album the speaker didn't give is not shown");
        let tv = now_lines(&NowPlaying::default().with_source(Source::Tv));
        assert!(tv.iter().any(|(k, v)| *k == "controls" && v == "none for this source"));
        assert!(!tv.iter().any(|(k, _)| matches!(k.as_str(), "title" | "time" | "art")));
        let radio = now_lines(&NowPlaying { position: Some(s(720)), ..Default::default() }.with_source(Source::Radio));
        assert!(radio.iter().any(|(k, v)| *k == "time" && v == "12:00"), "radio shows how long you've listened");
        assert!(radio.iter().any(|(k, v)| *k == "controls" && v == "pause"));
    }

    #[test]
    fn rooms_with_quotes_or_hidden_characters_are_named_by_address() {
        let list = [
            Player { address: "192.0.2.5".into(), uuid: "A".into(), room: "Den".into() },
            Player { address: "192.0.2.6".into(), uuid: "B".into(), room: "The \"Big\" Room".into() },
            Player { address: "192.0.2.7".into(), uuid: "C".into(), room: "Kit\x1b[2Jchen".into() },
        ];
        let m = pick_message(&list);
        assert!(m.contains("sonostune use \"Den\"") && m.contains("sonostune use 192.0.2.6\n") && m.contains("sonostune use 192.0.2.7\n"), "{m}");
        assert!(!m.contains("Big") && !m.chars().any(|c| c == '\x1b'), "{m:?}");
        let odd_first = pick_message(&list[1..]);
        assert!(odd_first.contains("--room 192.0.2.6 status"), "{odd_first}");
        assert!(pick_message(&list).contains("--room \"Den\" status"));
    }

    #[test]
    fn seek_takes_a_time_from_the_start_and_says_so_otherwise() {
        assert_eq!(seek_time("1:23").unwrap(), Duration::from_secs(83));
        assert_eq!(seek_time("83").unwrap(), Duration::from_secs(83));
        for bad in ["-5", " -1:23", "-0"] {
            assert_eq!(seek_time(bad).unwrap_err().to_string(), "Use a time from the start of the track, like 1:23.", "{bad}");
        }
        let e = seek_time("soon").unwrap_err().to_string();
        assert!(e.starts_with("Couldn't read \"soon\" as a time.") && e.contains("1:23"), "{e}");
    }

    #[test]
    fn now_explains_the_line_in_and_calls_a_stream_an_internet_stream() {
        use crate::domain::Source;
        let src = |s| now_lines(&NowPlaying::default().with_source(s)).remove(0).1;
        assert_eq!(src(Source::LineIn), "the line-in (a cable plugged into the speaker)");
        assert_eq!(src(Source::Stream), "an internet stream");
        assert_eq!(src(Source::Tv), "TV");
    }

    #[test]
    fn bars_stay_inside() {
        assert_eq!(bar(-99, -10, 10).find('●'), Some(0));
        assert!(bar(99, -10, 10).ends_with('●'));
        assert_eq!(bar(0, -10, 10).chars().position(|c| c == '●'), Some(8));
    }

    #[test]
    fn tuning_can_be_saved_and_shown_and_there_is_no_way_to_send_one_back() {
        assert!(matches!(Cli::try_parse_from(["sonostune", "tuning", "save"]).unwrap().command, Some(Cmd::Tuning { action: TuningCmd::Save })));
        assert!(matches!(Cli::try_parse_from(["sonostune", "tuning", "show", "a.txt"]).unwrap().command, Some(Cmd::Tuning { action: TuningCmd::Show { .. } })));
        assert!(Cli::try_parse_from(["sonostune", "tuning", "show"]).is_err(), "show needs a file");
        for word in ["restore", "load", "apply", "set", "write"] {
            assert!(Cli::try_parse_from(["sonostune", "tuning", word, "a.txt"]).is_err(), "{word}");
            // `restore` is the backup's (it never touches tuning: see app/backup.rs), so only the other words are checked at the top
            if word != "restore" {
                assert!(Cli::try_parse_from(["sonostune", word, "a.txt"]).is_err(), "{word}");
            }
        }
    }

    #[test]
    fn backup_and_restore_take_a_file_and_restore_takes_yes() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command);
        assert!(matches!(parse(&["backup"]).unwrap(), Some(Cmd::Backup { file: None })));
        assert!(matches!(parse(&["backup", "my backup.txt"]).unwrap(), Some(Cmd::Backup { file: Some(f) }) if f.as_os_str() == "my backup.txt"));
        assert!(matches!(parse(&["restore"]).unwrap(), Some(Cmd::Restore { file: None, yes: false })));
        assert!(matches!(parse(&["restore", "a.txt", "--yes"]).unwrap(), Some(Cmd::Restore { file: Some(_), yes: true })));
        assert!(parse(&["backup", "--yes"]).is_err(), "a backup asks nothing");
        // a backup covers every room
        assert!(back_up(Some("Kitchen"), None).unwrap_err().to_string().contains("--room can't be used"));
        assert!(restore(Some("Kitchen"), None, true, false).unwrap_err().to_string().contains("--room can't be used"));
    }

    #[test]
    fn history_has_one_command_with_words_and_a_limit() {
        let h = |args: &[&str]| Cli::try_parse_from(["sonostune", "history"].into_iter().chain(args.iter().copied()));
        assert!(matches!(h(&[]).unwrap().command, Some(Cmd::History { cmd: None, limit: 20, .. })));
        assert!(matches!(h(&["miles", "blue", "--limit", "5"]).unwrap().command, Some(Cmd::History { cmd: None, ref words, limit: 5 }) if words == &["miles", "blue"]), "words straight after history search too");
        assert!(h(&["clear", "--limit", "5"]).is_err(), "a subcommand takes no search options");
        assert!(matches!(h(&["show", "miles", "blue"]).unwrap().command, Some(Cmd::History { cmd: Some(HistoryCmd::Show { ref words, limit: 20 }), .. }) if words == &["miles", "blue"]));
        assert!(matches!(h(&["search", "--limit", "0"]).unwrap().command, Some(Cmd::History { cmd: Some(HistoryCmd::Show { limit: 0, .. }), .. })));
        assert!(matches!(h(&["export", "out.csv"]).unwrap().command, Some(Cmd::History { cmd: Some(HistoryCmd::Export { .. }), .. })));
        assert!(matches!(h(&["record"]).unwrap().command, Some(Cmd::History { cmd: Some(HistoryCmd::Record), .. })));
        assert!(h(&["export"]).is_err(), "a file name is needed");
        for word in ["on", "off", "clear"] {
            assert!(h(&[word]).is_ok(), "{word}");
        }
    }

    #[test]
    fn play_takes_queue_add_and_yes() {
        let play = |args: &[&str]| Cli::try_parse_from(["sonostune", "play"].into_iter().chain(args.iter().copied()));
        assert!(matches!(play(&["Music"]).unwrap().command, Some(Cmd::Play { queue: false, add: false, yes: false, .. })));
        assert!(matches!(play(&["Music", "--queue"]).unwrap().command, Some(Cmd::Play { queue: true, add: false, yes: false, .. })));
        assert!(matches!(play(&["Music", "--queue", "--yes", "--shuffle"]).unwrap().command, Some(Cmd::Play { queue: true, yes: true, shuffle: true, .. })));
        assert!(matches!(play(&["Music", "--add"]).unwrap().command, Some(Cmd::Play { queue: false, add: true, .. })));
        assert!(play(&["Music", "--queue", "--add"]).is_err(), "replace or add, not both");
    }

    #[test]
    fn the_command_line_parses() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let c = Cli::try_parse_from(["sonostune", "--room", "Den", "sub", "-3"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"));
        assert!(matches!(c.command, Some(Cmd::Sub { value: Some(ref v) }) if v == "-3"));
        assert!(Cli::try_parse_from(["sonostune", "vol", "20"]).is_ok());
        assert!(Cli::try_parse_from(["sonostune"]).unwrap().command.is_none());
        assert!(matches!(Cli::try_parse_from(["sonostune", "prev"]).unwrap().command, Some(Cmd::Previous)));
        assert!(matches!(Cli::try_parse_from(["sonostune", "seek", "1:23"]).unwrap().command, Some(Cmd::Seek { ref time }) if time == "1:23"));
        assert!(Cli::try_parse_from(["sonostune", "seek"]).is_err(), "seek needs a time");
        assert!(matches!(Cli::try_parse_from(["sonostune", "seek", "-5"]).unwrap().command, Some(Cmd::Seek { ref time }) if time == "-5"), "-5 is read as a value");
        let c = Cli::try_parse_from(["sonostune", "seek", "1:23", "--room", "Den"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"), "a flag after the time is still a flag");
        let c = Cli::try_parse_from(["sonostune", "--room", "Den", "seek", "1:23"]).unwrap();
        assert!(matches!(c.command, Some(Cmd::Seek { ref time }) if time == "1:23"));
        assert!(matches!(Cli::try_parse_from(["sonostune", "sleep"]).unwrap().command, Some(Cmd::Sleep { time: None, .. })));
        assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "1h30m"]).unwrap().command, Some(Cmd::Sleep { time: Some(ref t), .. }) if t == "1h30m"));
        assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "off"]).unwrap().command, Some(Cmd::Sleep { time: Some(ref t), .. }) if t == "off"));
        assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "-5"]).unwrap().command, Some(Cmd::Sleep { time: Some(ref t), .. }) if t == "-5"), "-5 reaches our own message");
        assert!(crate::domain::sleep::parse("-5").unwrap_err().starts_with("Couldn't read \"-5\""));
        let c = Cli::try_parse_from(["sonostune", "sleep", "--room", "Den"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"), "--room is the room, not the time");
        assert!(matches!(c.command, Some(Cmd::Sleep { time: None, .. })));
        let c = Cli::try_parse_from(["sonostune", "sleep", "30m", "--room", "Den"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"));
        assert!(matches!(c.command, Some(Cmd::Sleep { time: Some(ref t), .. }) if t == "30m"));
        let c = Cli::try_parse_from(["sonostune", "sleep", "--room", "Den", "off"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"));
        assert!(matches!(c.command, Some(Cmd::Sleep { time: Some(ref t), .. }) if t == "off"));
        // the fade goes with the time, before or after it
        for args in [&["sonostune", "sleep", "30m", "--fade", "5m"][..], &["sonostune", "sleep", "--fade", "5m", "30m"][..]] {
            assert!(matches!(Cli::try_parse_from(args).unwrap().command, Some(Cmd::Sleep { time: Some(ref t), fade: Some(ref f) }) if t == "30m" && f == "5m"), "{args:?}");
        }
        assert!(matches!(Cli::try_parse_from(["sonostune", "sleep", "30m"]).unwrap().command, Some(Cmd::Sleep { fade: None, .. })));
        assert!(Cli::try_parse_from(["sonostune", "sleep", "30m", "--fade"]).is_err(), "--fade needs a length");
        assert_eq!(sleep_fade_time(Some("30m")).unwrap(), Duration::from_secs(1800));
        for none in [None, Some("off")] {
            let e = sleep_fade_time(none).unwrap_err().to_string();
            assert!(e.contains("sonostune sleep 30m --fade 5m"), "{e}");
        }
        assert!(sleep_fade_time(Some("soon")).is_err());
        // a soft alarm, and the command that brings it up
        let soft = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
            Some(Cmd::Alarm { action: Some(AlarmCmd::Add { soft, .. }) }) => soft,
            _ => panic!("not an alarm add"),
        };
        assert_eq!(soft(&["sonostune", "alarm", "add", "07:00", "--soft", "10m"]).as_deref(), Some("10m"));
        assert_eq!(soft(&["sonostune", "alarm", "add", "07:00"]), None);
        assert!(matches!(Cli::try_parse_from(["sonostune", "alarm", "soft"]).unwrap().command, Some(Cmd::Alarm { action: Some(AlarmCmd::Soft) })));
        assert!(matches!(Cli::try_parse_from(["sonostune", "auto"]).unwrap().command, Some(Cmd::Auto { cmd: None })));
        assert!(matches!(Cli::try_parse_from(["sonostune", "auto", "list"]).unwrap().command, Some(Cmd::Auto { cmd: Some(AutoCmd::List) })));
        assert!(matches!(Cli::try_parse_from(["sonostune", "auto", "remove", "2"]).unwrap().command, Some(Cmd::Auto { cmd: Some(AutoCmd::Remove { ref number }) }) if number == "2"));
        let c = Cli::try_parse_from(["sonostune", "auto", "add", "tv", "22:00-07:00", "Late"]).unwrap();
        assert!(matches!(c.command, Some(Cmd::Auto { cmd: Some(AutoCmd::Add { ref rule }) }) if rule == &["tv", "22:00-07:00", "Late"]));
        let c = Cli::try_parse_from(["sonostune", "auto", "add", "any", "Movie night", "--room", "Den"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"), "--room after a rule is still the room");
        assert!(matches!(c.command, Some(Cmd::Auto { cmd: Some(AutoCmd::Add { ref rule }) }) if rule == &["any", "Movie night"]));
        assert!(Cli::try_parse_from(["sonostune", "auto", "add"]).is_err(), "a rule needs words");
        let (stop, presses) = (AtomicBool::new(false), std::sync::atomic::AtomicU8::new(0));
        assert_eq!(stop_signal(&stop, &presses), Signal::Stopping);
        assert!(stop.load(Ordering::SeqCst), "the first signal sets the flag the loop watches");
        assert_eq!(stop_signal(&stop, &presses), Signal::Waiting);
        assert_eq!(stop_signal(&stop, &presses), Signal::Quit);
        for word in ["now", "pause", "resume", "next", "previous"] {
            assert!(Cli::try_parse_from(["sonostune", word]).is_ok(), "{word}");
        }
    }

    #[test]
    fn favourites_and_playlists_parse_and_play_takes_one_thing_at_a_time() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied()));
        assert!(matches!(p(&["favourites"]).unwrap().command, Some(Cmd::Favourites)));
        assert!(matches!(p(&["playlists"]).unwrap().command, Some(Cmd::Playlists)));
        assert!(matches!(p(&["play", "--favourite", "Radio 2"]).unwrap().command, Some(Cmd::Play { favourite: Some(ref f), file: None, yes: false, .. }) if f == "Radio 2"));
        assert!(matches!(p(&["play", "--playlist", "3", "--yes"]).unwrap().command, Some(Cmd::Play { playlist: Some(ref f), yes: true, .. }) if f == "3"));
        assert!(matches!(p(&["play", "song.flac"]).unwrap().command, Some(Cmd::Play { file: Some(_), favourite: None, playlist: None, .. })));
        assert!(p(&["play"]).is_err(), "play needs something to play");
        assert!(p(&["play", "song.flac", "--favourite", "1"]).is_err());
        assert!(p(&["play", "--favourite", "1", "--playlist", "2"]).is_err());
        assert!(p(&["play", "--favourite", "1", "--shuffle"]).is_err());
        assert!(p(&["play", "--favourite", "1", "--queue"]).is_err() && p(&["play", "--playlist", "1", "--add"]).is_err());
    }

    #[test]
    fn the_list_of_favourites_is_numbered_and_says_what_each_is() {
        use crate::domain::library::Kind;
        let e = |title: &str, kind, service: &str| Entry { title: title.into(), kind, service: service.into(), ..Default::default() };
        let t = library_table(&[e("Radio 2", Kind::Radio, "TuneIn"), e("Today's Top Hits", Kind::Playlist, ""), e("Kind of Blue", Kind::Album, "Spotify")], true);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "  1  radio     Radio 2           TuneIn");
        assert_eq!(lines[1], "  2  playlist  Today's Top Hits");
        assert_eq!(lines[2], "  3  album     Kind of Blue      Spotify");
        assert!(t.contains("sonostune play --favourite 1") && t.contains("--favourite \"Radio 2\""), "{t}");
        let none = library_table(&[], false);
        let none_fav = library_table(&[], true);
        assert!(none_fav.contains("favourites yet") && none_fav.contains("sonostune favourites") && !none.contains("favourites"), "{none_fav}");
        crate::i18n::tests::in_language("xx", || {
            assert!(library_table(&[], true).starts_with("xx: ") && library_table(&[], false).starts_with("xx: "));
        });
        assert!(none.contains("Sonos app") && none.contains("sonostune playlists"), "{none}");
        // ten or more: the numbers line up on the right
        let many: Vec<Entry> = (0..10).map(|i| e(&format!("S{i}"), Kind::Radio, "")).collect();
        let t = library_table(&many, true);
        assert!(t.lines().next().unwrap().starts_with("   1  ") && t.lines().nth(9).unwrap().starts_with("  10  "), "{t}");
    }

    #[test]
    fn alarm_commands_parse() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let p = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap().command;
        assert!(matches!(p(&["alarm"]), Some(Cmd::Alarm { action: None })));
        assert!(matches!(p(&["alarm", "list"]), Some(Cmd::Alarm { action: Some(AlarmCmd::List) })));
        match p(&["alarm", "add", "07:30"]) {
            Some(Cmd::Alarm { action: Some(AlarmCmd::Add { time, days, volume, .. }) }) => assert_eq!((time.as_str(), days.as_str(), volume.as_str()), ("07:30", "once", "20")),
            _ => panic!("not an add"),
        }
        match p(&["--room", "Kitchen", "alarm", "add", "6:45", "--days", "mon,wed", "--volume", "-3"]) {
            Some(Cmd::Alarm { action: Some(AlarmCmd::Add { time, days, volume, .. }) }) => assert_eq!((time.as_str(), days.as_str(), volume.as_str()), ("6:45", "mon,wed", "-3"), "-3 reaches our own message"),
            _ => panic!("not an add"),
        }
        match p(&["alarm", "add", "07:30", "--play", "Morning radio"]) {
            Some(Cmd::Alarm { action: Some(AlarmCmd::Add { play, .. }) }) => assert_eq!(play.as_deref(), Some("Morning radio")),
            _ => panic!("not an add"),
        }
        for bad in [&["alarm", "add", "7:00", "--play"][..], &["alarm", "add", "7:00", "--playlist", "Rise"], &["alarm", "add", "7:00", "--link", "http://x.example/"]] {
            assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
        }
        assert!(matches!(p(&["alarm", "on", "14"]), Some(Cmd::Alarm { action: Some(AlarmCmd::On { ref id }) }) if id == "14"));
        assert!(matches!(p(&["alarm", "off", "14"]), Some(Cmd::Alarm { action: Some(AlarmCmd::Off { .. }) })));
        assert!(matches!(p(&["alarm", "remove", "14"]), Some(Cmd::Alarm { action: Some(AlarmCmd::Remove { .. }) })));
        for bad in [&["alarm", "add"][..], &["alarm", "on"], &["alarm", "remove"], &["alarm", "wake"]] {
            assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_alarm_list_reads_as_a_table() {
        use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
        let mk = |id: &str, h, on: bool, days: Recurrence, room: Option<&str>| alarms::Row {
            alarm: Alarm { id: id.into(), ..Alarm::new(TimeOfDay { hour: h, minute: 30 }, &days, "RINCON_A", 25).with_enabled(on) },
            room: room.map(Into::into),
        };
        let l = alarms::Listing {
            rows: vec![mk("4", 7, true, Recurrence::Weekdays, None), mk("12", 9, false, Recurrence::Once, Some("Kitchen"))],
            unreadable: 0,
        };
        let want = [
            "   4  on   07:30  Mon to Fri  the Sonos chime, volume 25",
            "  12  off  09:30  Once        the Sonos chime, volume 25   in Kitchen",
            "",
            "  Times are the speaker's own clock. Change one with: sonostune alarm on|off|remove <number>",
            "",
        ];
        assert_eq!(alarm_table(&l), want.join("\n"));
    }

    #[test]
    fn an_empty_list_says_how_to_add_one_and_unreadable_ones_are_counted() {
        let t = alarm_table(&alarms::Listing::default());
        assert_eq!(t, "No alarms.\nAdd one with: sonostune alarm add 07:30 --days weekdays\n");
        let t = alarm_table(&alarms::Listing { rows: vec![], unreadable: 2 });
        assert!(t.contains("2 alarms couldn't be read here. Use the Sonos app to see them."), "{t}");
        let t = alarm_table(&alarms::Listing { rows: vec![], unreadable: 1 });
        assert!(t.contains("1 alarm couldn't be read here. Use the Sonos app to see it."), "{t}");
    }

    #[test]
    fn queue_commands_parse_and_numbers_are_read_before_the_speaker_is_asked() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let plan = |args: &[&str]| -> R<QueuePlan> {
            match Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).unwrap().command {
                Some(Cmd::Queue { action }) => queue_plan(action.unwrap_or(QueueCmd::List)),
                _ => panic!("not a queue command"),
            }
        };
        assert_eq!(plan(&["queue"]).unwrap(), QueuePlan::List);
        assert_eq!(plan(&["queue", "list"]).unwrap(), QueuePlan::List);
        assert_eq!(plan(&["queue", "play", "4"]).unwrap(), QueuePlan::Play(4));
        assert_eq!(plan(&["queue", "remove", "4"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 4 }, yes: false, expect: None });
        assert_eq!(plan(&["queue", "remove", "4-6"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 6 }, yes: false, expect: None });
        assert_eq!(plan(&["queue", "move", "5", "to", "2"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: false, expect: None });
        assert_eq!(plan(&["queue", "move", "5", "2"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: false, expect: None });
        assert_eq!(plan(&["queue", "remove", "4", "--yes", "--expect", "So What"]).unwrap(), QueuePlan::Remove { block: Block { first: 4, last: 4 }, yes: true, expect: Some("So What".into()) });
        assert_eq!(plan(&["queue", "move", "5", "to", "2", "--yes", "--expect", "Blue"]).unwrap(), QueuePlan::Move { from: 5, to: 2, yes: true, expect: Some("Blue".into()) });
        assert!(Cli::try_parse_from(["sonostune", "queue", "remove", "4", "--expect", "x"]).is_err(), "--expect goes with --yes");
        assert_eq!(plan(&["queue", "clear"]).unwrap(), QueuePlan::Clear { yes: false });
        assert_eq!(plan(&["queue", "clear", "--yes"]).unwrap(), QueuePlan::Clear { yes: true });
        assert_eq!(plan(&["queue", "save", "Friday", "night"]).unwrap(), QueuePlan::Save { name: "Friday night".into(), yes: false });
        assert_eq!(plan(&["queue", "save", "Mix"]).unwrap(), QueuePlan::Save { name: "Mix".into(), yes: false });
        // our own sentence for a number that can't be a track, not clap's
        assert!(plan(&["queue", "play", "-2"]).unwrap_err().to_string().contains("Couldn't read \"-2\""));
        assert!(plan(&["queue", "play", "0"]).unwrap_err().to_string().starts_with("Track numbers start at 1"));
        assert!(plan(&["queue", "remove", "5-3"]).unwrap_err().to_string().contains("like 3-5"));
        assert!(plan(&["queue", "move", "5", "into", "2"]).unwrap_err().to_string().contains("queue move 5 to 2"));
        assert!(plan(&["queue", "save", " "]).unwrap_err().to_string().contains("Give the playlist a name"));
        for bad in [&["queue", "play"][..], &["queue", "remove"], &["queue", "move", "5"], &["queue", "save"], &["queue", "juggle"]] {
            assert!(Cli::try_parse_from(std::iter::once("sonostune").chain(bad.iter().copied())).is_err(), "{bad:?}");
        }
        let c = Cli::try_parse_from(["sonostune", "queue", "play", "3", "--room", "Den"]).unwrap();
        assert_eq!(c.room.as_deref(), Some("Den"), "--room after the number is still the room");
    }

    #[test]
    fn the_queue_reads_as_a_numbered_list_with_the_playing_track_marked() {
        use crate::domain::tracklist::TrackInfo;
        let t = |title: &str, artist: &str, secs: u64| TrackInfo { title: title.into(), artist: artist.into(), duration: (secs > 0).then(|| Duration::from_secs(secs)), ..Default::default() };
        let mut tracks: Vec<TrackInfo> = (0..9).map(|i| t(&format!("Song {i}"), "", 0)).collect();
        tracks.push(t("So What", "Miles Davis", 562));
        let s = Snapshot { room: "Kitchen".into(), tracks, update_id: 1, current: Some(10) };
        let out = queue_table(&s);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "  Queue in Kitchen: 10 tracks");
        assert_eq!(lines[2], "   1  Song 0");
        assert_eq!(lines[11], "> 10  Miles Davis - So What  9:22");
        assert!(out.contains("> is playing.") && out.contains("sonostune queue play"), "{out}");
        let quiet = queue_table(&Snapshot { current: None, ..s.clone() });
        assert!(!quiet.contains("> is playing") && !quiet.lines().any(|l| l.starts_with('>')), "{quiet}");
        let empty = queue_table(&Snapshot { room: "Kitchen".into(), ..Default::default() });
        assert_eq!(empty, "The queue in Kitchen is empty.\nPut songs in it with: sonostune play <folder> --queue\n");
    }

    #[test]
    fn pause_and_resume_everywhere_parse_and_there_is_no_tv_option() {
        let parse = |args: &[&str]| Cli::try_parse_from(std::iter::once("sonostune").chain(args.iter().copied())).map(|c| c.command.unwrap());
        assert!(matches!(parse(&["pause"]).unwrap(), Cmd::Pause { all: false }));
        assert!(matches!(parse(&["pause", "--all"]).unwrap(), Cmd::Pause { all: true }));
        assert!(matches!(parse(&["resume", "--all"]).unwrap(), Cmd::Resume { all: true }));
        assert!(parse(&["pause", "--all", "--tv"]).is_err(), "a TV can't be paused, so there is no option for it");
    }

    #[test]
    fn everywhere_with_a_room_is_refused_before_anything_is_searched_for() {
        for which in [pause_all::Which::Pause, pause_all::Which::Resume] {
            let e = everywhere(Some("Den"), which).unwrap_err().to_string();
            assert!(e.contains("--all") && e.contains("--room") && e.contains("Leave one of them out"), "{e}");
        }
    }
}
