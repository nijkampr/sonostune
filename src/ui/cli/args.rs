//! The command line as clap reads it: the options, the commands in groups, and what the commands take.

use super::*;

#[derive(Parser)]
#[command(
    name = "sonostune",
    version,
    about = "Control your Sonos speakers from your computer: sound and EQ levels, profiles that switch by themselves, \
playing files, web radio and favourites, rooms and groups, alarms and a sleep timer, announcements, \
and measuring what Trueplay or any other setting changed.",
    after_help = "Run sonostune without a command to open the window.\n\
Examples:\n  sonostune status\n  sonostune sub 4\n  sonostune film\n  sonostune undo\n  sonostune --room Kitchen volume 20\n  sonostune play song.flac\n  sonostune sleep 30m\n\n\
Run sonostune <command> --help for the options of one command."
)]
pub struct Cli {
    /// Which room to control: its name, or the speaker's address. Without it,
    /// sonostune uses the speaker from last time, or the only one it finds.
    #[arg(long, global = true, value_name = "ROOM")]
    pub(super) room: Option<String>,

    /// Print the answer as one line of JSON for scripts, and errors as JSON too. Works with the commands that show or change something once
    #[arg(long, global = true)]
    pub(super) json: bool,

    /// Try sonostune on a made-up speaker, with no network: nothing is searched or sent, and nothing is saved
    #[arg(long, global = true)]
    pub(super) demo: bool,

    #[command(subcommand)]
    pub(super) command: Option<Cmd>,
}

#[derive(Subcommand)]
pub(super) enum HistoryCmd {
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
pub(super) enum AutoCmd {
    /// Add a rule, for example: auto add tv 22:00-07:00 Late
    Add {
        /// tv, atmos, surround, stereo (what the TV sends), music, line-in or any; an optional time window like 22:00-07:00; then a profile, +join ROOM, +lead ROOM, ROOM, and/or +light on|off (status light) and +lock on|off (button lock); +play "FAVOURITE" [+volume N] starts a favourite when a clock rule (any, with a time) begins; +days weekdays (or mon,wed,fri) keeps a rule to those days; a tv rule can end with +regroup
        #[arg(required = true, num_args = 1.., value_name = "WHEN [HH:MM-HH:MM] PROFILE")]
        rule: Vec<String>,
    },
    /// Show the rules, in the order they are tried
    List,
    /// Remove a rule by its number from "auto list"
    Remove { number: String },
    /// Switch the rules on (the switch the window has). The background service only follows the rules while this is on
    On,
    /// Switch the rules off. What they changed is put back
    Off,
}

#[derive(Subcommand)]
pub(super) enum SceneCmd {
    /// Save the rooms as they are now (the group of this room and each volume) under a name. A scene with that name is replaced
    Save {
        /// What to call it, for example Dinner
        name: String,
        /// Also apply this profile to each room (built in or one you saved)
        #[arg(long, value_name = "PROFILE", conflicts_with = "sound")]
        profile: Option<String>,
        /// Also keep this room's sound as a new profile with the scene's name, and apply it to each room
        #[arg(long)]
        sound: bool,
        /// Also start this favourite, by title or number, after the rooms play together
        #[arg(long, value_name = "FAVOURITE")]
        favourite: Option<String>,
    },
    /// List the scenes
    #[command(alias = "ls")]
    List,
    /// Show what a scene holds
    Show {
        #[arg(value_name = "SCENE")]
        name: String,
    },
    /// Run a scene: group the rooms, set the volumes and the sound, then start the favourite. "undo" puts the groups, volumes and sound back
    Run {
        #[arg(value_name = "SCENE")]
        name: String,
        /// Only say what it would do
        #[arg(long)]
        dry_run: bool,
        /// Take a room along that shows the TV (it loses the TV sound while it is grouped)
        #[arg(long)]
        anyway: bool,
        /// Start a favourite even when it replaces the queue
        #[arg(long, short)]
        yes: bool,
    },
    /// Remove a scene. It asks first
    Remove {
        #[arg(value_name = "SCENE")]
        name: String,
        /// Remove it without asking, for scripts
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub(super) enum ServiceCmd {
    /// Start sonostune at every sign-in and now, without a window: it keeps the rules, volume ceilings and soft alarms going, and the history when it is on
    Install,
    /// Stop the background service and take it away
    Remove,
    /// Say whether the background service is installed and running (also the default)
    Status,
    /// Let go of every room for a while (the sound is put back first), for a measurement, a restore or a move. It takes the rooms again by itself
    Pause {
        /// How many minutes (1 to 1440, 30 when left out)
        minutes: Option<u64>,
    },
    /// End a pause now
    Resume,
    /// Run the service in this terminal. This is what the sign-in starts; Ctrl-C ends it and puts the sound back
    Run,
}

/// What `tray` can do besides showing the icon.
#[cfg(feature = "tray")]
#[derive(Subcommand)]
pub(super) enum TrayCmd {
    /// Start the small remote at every sign-in, stop that, or say how it is. Alone, it says how it is. It starts or stops no icon now
    Login {
        #[command(subcommand)]
        cmd: Option<LoginCmd>,
    },
    /// Let the keyboard's play, pause, next and previous keys control your room through the small remote, or stop that. Off until you switch it on. Alone, it says how it is. It starts or stops no icon now
    Keys {
        #[command(subcommand)]
        cmd: Option<KeysCmd>,
    },
}

#[cfg(feature = "tray")]
#[derive(Subcommand)]
pub(super) enum KeysCmd {
    /// Switch the media keys on. A running small remote takes them within a second. The small remote then holds the place where your computer shows what plays, so the keys may stop reaching Spotify or Music
    On,
    /// Switch them off. A running small remote gives the place back at once
    Off,
    /// Say whether they are on (also the default)
    Status,
}

#[cfg(feature = "tray")]
#[derive(Subcommand)]
pub(super) enum LoginCmd {
    /// Start the small remote at every sign-in (not now: type sonostune tray for that)
    On,
    /// Stop starting it at sign-in. An icon that is on stays until you close it
    Off,
    /// Say whether it starts at sign-in (also the default)
    Status,
}

/// A profile for a while: `late --for 2h`.
#[derive(clap::Args, Clone, Debug, Default)]
pub(super) struct Hold {
    /// Keep it on for this long (for example 30m, 2h or 1h30m, at most 12h), then put back the sound from before. Only what is still as the profile left it is put back. Keep sonostune running until then; Ctrl-C ends it early.
    #[arg(long = "for", value_name = "TIME")]
    pub(super) for_a_while: Option<String>,
}

/// The commands, in a few groups so that no one function builds the whole list (clap's generated code for it
/// takes a stack frame that grows with every command). The groups are flattened: the command line is one list.
#[derive(Subcommand)]
pub(super) enum Cmd {
    #[command(flatten)]
    Room(RoomCmd),
    #[command(flatten)]
    Sound(SoundCmd),
    #[command(flatten)]
    Profile(ProfileCmd),
    #[command(flatten)]
    #[cfg(feature = "measure")]
    Measure(MeasureCmd),
    #[command(flatten)]
    Playback(PlaybackCmd),
    #[command(flatten)]
    More(MoreCmd),
}

#[derive(Subcommand)]
pub(super) enum RoomCmd {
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
        /// Compare which speaker does which job in each room with this backup file. Without it, the file sonostune-backup.txt in this folder is used when it is there. Only reads
        #[arg(long, value_name = "FILE", conflicts_with = "watch")]
        backup: Option<std::path::PathBuf>,
        /// Show what each speaker of the room counts about its own network link: errors and drops, traffic, noise, and how fast it answers. Looks twice, 10 seconds apart. Ctrl-C stops it. Only reads and makes no sound
        #[arg(long, conflicts_with_all = ["watch", "backup"])]
        nerds: bool,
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
}

#[derive(Subcommand)]
pub(super) enum SoundCmd {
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
    /// Turn the sound off. The volume is kept, so unmute brings it back as it was. In a group of rooms it mutes every room
    Mute {
        /// Change only this room, not the rooms it plays together with
        #[arg(long)]
        room_only: bool,
    },
    /// Turn the sound back on, at the volume the speaker has. In a group of rooms it unmutes every room
    Unmute {
        /// Change only this room, not the rooms it plays together with
        #[arg(long)]
        room_only: bool,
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
    /// How far the left rear speaker is from where you sit: far (more than 3 m), middle (0.6 to 3 m) or near (less than 0.6 m) (needs rear speakers)
    #[command(name = "left-rear", alias = "leftrear")]
    LeftRear { value: Option<String> },
    /// How far the right rear speaker is from where you sit: far (more than 3 m), middle (0.6 to 3 m) or near (less than 0.6 m) (needs rear speakers)
    #[command(name = "right-rear", alias = "rightrear")]
    RightRear { value: Option<String> },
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
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
    },
}

#[derive(Subcommand)]
pub(super) enum ProfileCmd {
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
        #[arg(value_name = "PROFILE")]
        name: String,
        #[command(flatten)]
        hold: Hold,
    },
    /// Save the current sound as a profile. Film, music, late or party keeps it as your own version of that profile
    Save { name: String },
    /// List the profiles
    #[command(alias = "ls")]
    Profiles,
    /// Remove a profile you saved, or put back the original of film, music, late or party. It asks first. A profile an automatic rule uses stays. For film, music, late or party it takes your own sound away and the original is back
    Remove {
        #[arg(value_name = "SAVED_PROFILE")]
        name: String,
        /// Remove it without asking, for scripts
        #[arg(long, short)]
        yes: bool,
    },
    /// Turn a profile into a short text to send to someone, or to use on another computer or phone
    Export {
        #[arg(value_name = "PROFILE")]
        name: String,
        /// Also draw it as a QR code for a phone's camera
        #[arg(long)]
        qr: bool,
    },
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
        /// How many rounds (5 to 10)
        #[arg(long, default_value_t = 5)]
        rounds: usize,
        /// Keep the winner without asking (when there is one)
        #[arg(long)]
        keep: bool,
    },
    /// Save what sonostune can read of every room (sound settings, groups), your profiles, alarms, pinned rooms, automatic rules and scenes in one text file. Trueplay tuning can't be written back, so it is not in it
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
}

#[derive(Subcommand)]
pub(super) enum MeasureCmd {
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
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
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
        #[arg(long, default_value_t = crate::app::subfit::DEFAULT_SECS)]
        secs: f64,
        /// How many pairs of passes per level (at least 2)
        #[arg(long, default_value_t = crate::app::subfit::DEFAULT_PAIRS)]
        pairs: usize,
        /// How far either side of the sub's level to go, 1 to 8
        #[arg(long, default_value_t = crate::app::subfit::DEFAULT_RANGE)]
        range: i64,
        /// The size of a step, 1 to 4 and not more than the range
        #[arg(long, default_value_t = crate::app::subfit::DEFAULT_STEP)]
        step: i64,
        /// Measure even though the TV or music is playing
        #[arg(long)]
        force: bool,
        /// If the room is grouped, take it out of the group for the measurement and put it back after
        #[arg(long)]
        ungroup: bool,
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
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
}

#[derive(Subcommand)]
pub(super) enum PlaybackCmd {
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
    /// Shuffle the speaker's own queue: "shuffle on", "shuffle off", or alone to see it. Applies to the whole group; not for radio, TV or line-in
    Shuffle {
        #[arg(value_name = "on|off")]
        value: Option<String>,
    },
    /// Repeat the speaker's own queue: "repeat all" goes round again, "repeat one" plays the same track again, "repeat off" stops at the end. Alone it shows it
    Repeat {
        #[arg(value_name = "off|all|one")]
        value: Option<String>,
    },
    /// Fade one track into the next on the speaker's own queue: "crossfade on", "crossfade off", or alone to see it
    Crossfade {
        #[arg(value_name = "on|off")]
        value: Option<String>,
    },
    /// Jump to a time in the track: seconds (83) or minutes and seconds (1:23)
    Seek {
        #[arg(allow_hyphen_values = true)]
        time: String,
    },

    /// Play together with another room: the selected room joins it. With --here, other rooms join this one. With --all, every room does
    Group {
        /// The room to join, for example "Kitchen". With --here: the rooms that join this room, for example "Kitchen" "Bath"
        #[arg(value_name = "ROOM")]
        rooms: Vec<String>,
        /// The named rooms join this room (or the room that leads its group), instead of this room joining one
        #[arg(long)]
        here: bool,
        /// Every other room that can be joined joins this room (or the room that leads its group)
        #[arg(long)]
        all: bool,
        /// Join a room although it plays something, shows the TV or is in another group, so that is lost
        #[arg(long)]
        anyway: bool,
    },
    /// Leave the group and play on this room's own. With --all, every room of the group does, and the room that leads keeps the music
    Ungroup {
        /// Every room of the group plays on its own again; the room that leads keeps the music
        #[arg(long)]
        all: bool,
    },
    /// Move what plays here to another room: it goes on there, and stops here
    Move {
        /// The room to move the music to, for example "Kitchen"
        to_room: String,
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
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
}

#[derive(Subcommand)]
pub(super) enum MoreCmd {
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

    /// The background service: one process that starts at sign-in and keeps the rules, volume ceilings, soft alarms and history going with no window open. Alone, it says how it is
    Service {
        #[command(subcommand)]
        cmd: Option<ServiceCmd>,
    },

    /// Scenes: one name for rooms that play together, their volumes, a sound profile and a favourite. Alone, it lists them
    Scene {
        #[command(subcommand)]
        cmd: Option<SceneCmd>,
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

    /// Browse a music server on your network, such as a NAS (a storage box) or a computer sharing its music, and play from it. Also the music library set up in the Sonos app, when the speaker has one. On its own, lists what it finds
    #[command(alias = "nas")]
    Library {
        /// The server, by its number or its name (see: sonostune library)
        server: Option<String>,
        /// Where to look in it: names or numbers with a / between, like Music/Beatles/1. Leave it out for the top
        path: Option<String>,
        /// A folder by its own id (--json shows them) instead of a path
        #[arg(long, value_name = "ID", conflicts_with = "path")]
        id: Option<String>,
        /// Look for names with these words in them, in a group of the speaker's own library (Albums, Artists, Songs, ...). Works only there
        #[arg(long, value_name = "WORDS", requires = "server", conflicts_with_all = ["play", "add"])]
        search: Option<String>,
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
    /// List the Sonos playlists the speaker keeps, or show the songs in one: sonostune playlists Friday. Play one with: sonostune play --playlist Friday. Delete one with: sonostune playlists Friday --delete
    Playlists {
        /// A playlist's number or name (see: sonostune playlists): show the songs in it instead of the list
        #[arg(value_name = "PLAYLIST")]
        which: Option<String>,
        /// Delete this playlist. It asks first, and a deleted playlist can't be put back. Give its whole name or its number
        #[arg(long, requires = "which")]
        delete: bool,
        /// With --delete: delete without asking
        #[arg(long, short, requires = "delete")]
        yes: bool,
    },

    /// Room tuning (experimental): keep a copy of what the speaker reports for its Trueplay tuning, listen while you run Trueplay, or send a tuning of your own. Only send and remove change a speaker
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
        /// Put the songs, or with --favourite or --playlist that one, at the end of the speaker's queue instead, and leave what plays alone
        #[arg(long)]
        add: bool,
        /// With --favourite or --playlist: put it in the queue right after the track that plays now, and leave what plays alone. With shuffle on, the speaker may put it elsewhere, and the answer names no place
        #[arg(long, conflicts_with_all = ["queue", "add", "yes", "shuffle", "timing"])]
        next: bool,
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
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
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
        /// Go on although what plays (the Spotify app, AirPlay) can't be put back by sonostune
        #[arg(long)]
        anyway: bool,
    },

    /// Show a scrolling spectrum of an audio file in the terminal
    #[cfg(feature = "spectrum")]
    Spectrum {
        file: PathBuf,
        /// How many frequency bands
        #[arg(short, long, default_value_t = 32)]
        bands: usize,
    },

    /// Show which version of sonostune you have. With --check it asks GitHub once whether a newer one is out, and says what is new and where to download it. Nothing is downloaded or installed
    Version {
        /// Ask GitHub for the newest version (the only time sonostune asks)
        #[arg(long)]
        check: bool,
    },

    /// Open the window (the same as running sonostune on its own)
    #[command(alias = "gui")]
    Window,

    /// A small icon in the menu bar (Mac) or the tray (Windows, Linux): what plays, play and pause, the volume and your profiles, with no window open. It runs until you close it from its menu or press Ctrl-C. The music and the rules carry on. "tray login on" starts it at every sign-in
    #[cfg(feature = "tray")]
    #[command(args_conflicts_with_subcommands = true)]
    Tray {
        #[command(subcommand)]
        cmd: Option<TrayCmd>,
        /// What the sign-in item passes: wait longer for the desktop's tray to appear
        #[arg(long, hide = true)]
        at_sign_in: bool,
    },

    /// Print a script that completes commands, options, room names and profile names when you press Tab. Pick your shell: bash, zsh, fish or powershell. The README says where to put it
    Completions {
        #[arg(value_enum)]
        shell: completions::ShellKind,
    },

    /// What Tab should offer for the word being typed. The scripts from "completions" call this; it reads only the settings folder and never asks a speaker
    #[command(hide = true)]
    Complete {
        /// The word being typed, which may be empty
        #[arg(long, default_value = "")]
        current: String,
        /// The words typed before it, the program's name first
        #[arg(last = true)]
        words: Vec<String>,
    },
}

#[derive(Subcommand)]
pub(super) enum TuningCmd {
    /// Ask the speaker for its room tuning and save it to a file. Nothing on the speaker changes
    Save,
    /// Show a saved file in a readable way
    Show { file: PathBuf },
    /// Listen while you run Trueplay in the Sonos app, and keep every room tuning value the speakers announce (the main speaker and each sub or surround bonded to it). Only listens: nothing on the speakers is changed and nothing plays. Ctrl-C stops it
    Watch {
        /// Stop by itself after this long (for example 30m or 1h, at most 12h). Without it, it runs until Ctrl-C
        #[arg(long = "for", value_name = "TIME")]
        for_a_while: Option<String>,
    },
    /// Send a room tuning of your own (a text file of filters, described at https://github.com/nijkampr/sonostune/blob/main/docs/own-tuning.md) to the speakers of the room (experimental). It replaces the Trueplay tuning, which can't be read back. Asks first
    Send {
        /// The text file with the tuning
        #[arg(conflicts_with = "number", required_unless_present = "number")]
        file: Option<PathBuf>,
        /// Send one you sent before, by the number `tuning list` shows
        #[arg(long, value_name = "NUMBER")]
        number: Option<u32>,
        /// Send without asking, for scripts
        #[arg(long, short)]
        yes: bool,
    },
    /// Take the tuning off every speaker of the room (experimental). The Trueplay tuning that was there can't be read back. Asks first
    Remove {
        /// Remove without asking, for scripts
        #[arg(long, short)]
        yes: bool,
    },
    /// Show the tunings of your own that sonostune sent, by room. Asks no speaker
    List,
}

// A minus sign stays a value in these, so our own message can explain it; "--room" is still the room.
#[derive(Subcommand)]
pub(super) enum QueueCmd {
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
pub(super) enum AlarmCmd {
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
        /// Ring in these rooms too. Put it last, after the time and the other options, because it takes every word after it: alarm add 07:00 --days weekdays --with Kitchen, Bathroom. The rooms join this room a few minutes before the alarm and go back to their own groups after it. Only works while sonostune runs the rules ("sonostune auto"); it can't be used with --days once or --soft
        #[arg(long, value_name = "ROOMS", num_args = 1..)]
        with: Vec<String>,
    },
    /// Change an alarm: only what you name changes, the rest stays as the speaker has it, for example: alarm edit 14 07:45 --days weekdays
    Edit {
        /// The alarm's number (see: alarm list)
        id: String,
        /// The new time on the speaker's own clock, 24 hours: 07:30
        time: Option<String>,
        /// once, daily, weekdays, weekends, or days like mon,wed,fri
        #[arg(long)]
        days: Option<String>,
        /// 1 to 100
        #[arg(long, allow_negative_numbers = true)]
        volume: Option<String>,
        /// Play a Sonos favourite, by its number or its name (see: sonostune favourites), instead of what it plays now
        #[arg(long, value_name = "FAVOURITE", conflicts_with = "chime")]
        play: Option<String>,
        /// Play the Sonos chime instead of what it plays now
        #[arg(long)]
        chime: bool,
        /// How long the alarm plays before it stops, for example --length 45m
        #[arg(long, value_name = "LENGTH")]
        length: Option<String>,
        /// Start quiet and climb to the volume over this long, for example --soft 10m (see: alarm add)
        #[arg(long, value_name = "LENGTH", conflicts_with = "no_soft")]
        soft: Option<String>,
        /// Stop the soft start: the alarm rings at the volume it climbed to
        #[arg(long)]
        no_soft: bool,
        /// Ring in these rooms too (replaces the rooms it has). Put it last, because it takes every word after it
        #[arg(long, value_name = "ROOMS", num_args = 1.., conflicts_with = "no_with")]
        with: Vec<String>,
        /// Stop ringing in other rooms
        #[arg(long)]
        no_with: bool,
        /// Move the alarm to this room, by its name
        #[arg(long = "in", value_name = "ROOM")]
        in_room: Option<String>,
    },
    /// Snooze the alarm that rings in this room now, for 10 minutes or as long as you say: alarm snooze 5m
    Snooze {
        /// 1 minute to 1 hour, for example 10m
        length: Option<String>,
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
