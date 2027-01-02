//! Machine-readable output for `--json`: one line of JSON per command, for scripts and
//! home automation. Every answer is an object with `"version": 1`; a failure is
//! `{"version":1,"error":{"message":...,"what_to_do":...}}`, and a change is `{"version":1,"ok":true,"message":...}`.
//!
//! The structs here are the contract and are kept apart from the domain types on purpose: the
//! field names are documented in docs/scripts.md and don't change within version 1, whatever happens to
//! the code behind them. Each function takes what a use case returned and gives back the line to print.

use std::time::Duration;

use serde::Serialize;

use crate::app::alarms::Listing;
use crate::app::coded::{code_of, Code, Unasked};
use crate::app::events::Change;
use crate::app::library::View;
use crate::domain::battery::{Power, Reading};
use crate::domain::dropoff::Link;
use crate::domain::musicserver::{Node, Server};
use crate::domain::setup::SetupState;
use crate::app::queue_edit::Snapshot;
use crate::app::rooms::Listed;
use crate::app::volume::Levels;
use crate::domain::auto::{Action, AutoFile};
use crate::domain::library::Entry;
use crate::domain::now::clean_text;
use crate::domain::state::Capabilities;
use crate::domain::{Family, NowPlaying, Play, Player, Setting, Source, State, Trueplay, Value};
use crate::i18n::msg;

/// The version of the output. Fields are added, never renamed or removed, within one version.
pub const VERSION: u32 = 1;

/// Every answer: the version, then the command's own fields.
#[derive(Serialize)]
struct Out<T: Serialize> {
    version: u32,
    #[serde(flatten)]
    body: T,
}

fn line<T: Serialize>(body: T) -> String {
    serde_json::to_string(&Out { version: VERSION, body }).unwrap_or_else(|_| error(Code::Failed, &msg!("json-cant-write"), &msg!("json-run-again")))
}

/// Text from the speaker or a file, without control or look-alike characters (the same cleaning the plain output gets).
fn text(s: &str) -> String {
    clean_text(s)
}

/// Empty text is "nothing", which JSON says as null.
fn some(s: &str) -> Option<String> {
    Some(text(s)).filter(|t| !t.is_empty())
}

/// Decibels and hertz to two decimals, so 3.0000000000000004 never reaches a script.
#[cfg(feature = "measure")]
fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

// ------------------------------------------------------------------ check

#[derive(Serialize)]
struct CheckSpeaker {
    /// Its place in the list, from 1: the label that tells speakers apart when the addresses are masked.
    number: usize,
    room: String,
    model: Option<String>,
    software: Option<String>,
    /// The address with its last part hidden, for example "192.168.1.x".
    address: String,
    /// "answers", "upnp_off" or "no_answer".
    control: &'static str,
    /// "yes", "no", "failed" or "not_checked".
    reaches_us: &'static str,
    /// "wifi" or "cable"; null when the speaker doesn't say.
    connection: Option<&'static str>,
    /// "good", "fair" or "weak"; null when the speaker doesn't report a signal.
    signal: Option<&'static str>,
    /// Only for a stereo pair whose other half is connected in another way: that way ("wifi" or "cable").
    pair_other_connection: Option<&'static str>,
    /// Only when the battery is low and the speaker is not charging: the level, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    battery_low_percent: Option<u8>,
    stereo_pair: bool,
    sub: bool,
    surrounds: bool,
    grouped_with: Vec<String>,
    /// What each speaker of the room does; null when the speaker gives no map of its room.
    layout: Option<CheckLayout>,
    /// Set when a backup was compared with other rooms and this speaker was left out: `why` is `no_commands` (it takes no commands)
    /// or `no_layout` (the backup does not say which speaker does which job in its room).
    backup_not_compared: Option<CheckNotCompared>,
}

#[derive(Serialize)]
struct CheckLayout {
    /// "read" (`speakers` is filled in; a map with one speaker in it is one place), "no_map" (the speaker gave no map of its room,
    /// which counts as the speaker alone in it: `speakers` is empty and `compared_with` is given; with no backup the whole
    /// `layout` is null),
    /// "map_unreadable" (the speaker gave a map we cannot read) or "layout_not_read" (the room's
    /// layout could not be read from the network just now, so nothing is known). `speakers` is empty unless "read".
    state: &'static str,
    speakers: Vec<CheckPlace>,
    /// How it compares with a backup; null when no backup was given or it has nothing for this room.
    compared_with: Option<CheckCompared>,
}

#[derive(Serialize)]
struct CheckPlace {
    /// "front", "front-left", "front-right", "left-rear", "right-rear", "rears" (one unit that plays both rears), "sub",
    /// "pair-left", "pair-right" or "unknown".
    job: &'static str,
    model: Option<String>,
    /// "answers", "silent" (the room lists it and it does not answer) or "not_listed" (the map names it, the room's layout does not).
    status: &'static str,
}

#[derive(Serialize)]
struct CheckCompared {
    /// The name of the backup file used, without its folder, or null.
    backup_file: Option<String>,
    /// When the backup was made, as local date and time, or null when the backup does not say.
    backup_made: Option<String>,
    differences: Vec<CheckDifference>,
}

#[derive(Serialize)]
struct CheckDifference {
    /// "gone", "added", "swapped" or "changed".
    change: &'static str,
    /// The job it is about. For "swapped" the first of the two, for "changed" the job in the backup.
    job: &'static str,
    /// For "swapped" the other of the two, for "changed" the job now. Null for the others.
    other_job: Option<&'static str>,
}

#[derive(Serialize)]
struct CheckChange {
    /// "room", "pair", "surrounds" or "sub".
    part: &'static str,
    room: String,
    /// "gone" or "new".
    change: &'static str,
}

#[derive(Serialize)]
struct CheckSetup {
    /// "first", "same", "changed" or "not_compared".
    state: &'static str,
    /// When the setup was last as before, as local date and time. Only when it changed.
    last_whole: Option<String>,
    changes: Vec<CheckChange>,
    /// The rooms whose UPnP setting is off, when that is why nothing was compared.
    upnp_off_rooms: Vec<String>,
    /// True when the note of this setup could not be kept for the next check.
    not_kept: bool,
}

#[derive(Serialize)]
struct CheckTried {
    searched_from: Vec<String>,
    /// False where the list of connections can't be read (Windows).
    connections_known: bool,
    vpn_may_be_on: bool,
    search_failed: bool,
    sonos_answered: usize,
}

#[derive(Serialize)]
struct CheckNotCompared {
    why: &'static str,
    /// The backup file's name without its folder, or null.
    backup_file: Option<String>,
    backup_made: Option<String>,
}

#[derive(Serialize)]
struct Check {
    sonostune: String,
    system: String,
    speakers: Vec<CheckSpeaker>,
    /// Only when no speaker was found.
    tried: Option<CheckTried>,
    /// Whether the setup is still what it was at the last check. Left out when no speaker was found.
    setup: Option<CheckSetup>,
    /// Set when a backup was given and nothing was compared with it: `why` is `unreadable`, `no_answer`, `no_commands`, `no_rooms` or `no_layout`.
    backup_not_compared: Option<CheckNotCompared>,
    /// The same report as plain text, in the language of this run.
    text: String,
}

/// What each speaker of the room does, and how that compares with a backup. Null when the speaker is on its own and no backup
/// was compared.
fn check_layout(s: &crate::domain::check::SpeakerLine) -> Option<CheckLayout> {
    use crate::domain::channels::Layout;
    let (state, places) = match &s.layout {
        // a speaker with no map is alone in its room; its comparison with a backup is still given
        Layout::Nothing if s.compared.is_none() => return None,
        Layout::Nothing => ("no_map", Vec::new()),
        Layout::Unreadable => ("map_unreadable", Vec::new()),
        Layout::NotRead => ("layout_not_read", Vec::new()),
        Layout::Places(p) => ("read", p.iter().map(|p| CheckPlace { job: p.job.key(), model: some(&p.model), status: p.presence.key() }).collect()),
    };
    let compared_with = s.compared.as_ref().map(|c| CheckCompared {
        backup_file: some(&c.file), backup_made: some(&c.when),
        differences: c.differences.iter().map(|d| CheckDifference { change: d.key(), job: d.jobs().0.key(), other_job: d.jobs().1.map(|j| j.key()) }).collect(),
    });
    Some(CheckLayout { state, speakers: places, compared_with })
}

fn not_compared(n: &crate::domain::channels::NotCompared) -> CheckNotCompared {
    CheckNotCompared { why: n.why.key(), backup_file: some(&n.file), backup_made: some(&n.when) }
}

/// `check`: what we see of the speakers, as the report shows it. It holds the same masked values and never a
/// unit id, serial number, token or full address.
pub fn check(r: &crate::domain::check::Report) -> String {
    let speakers = r
        .speakers
        .iter()
        .enumerate()
        .map(|(i, s)| CheckSpeaker {
            number: i + 1,
            room: text(&s.room),
            model: some(&s.model),
            software: some(&s.software),
            address: text(&s.address),
            control: s.control.key(),
            reaches_us: s.reach.key(),
            connection: known_link(s.link),
            signal: s.signal.filter(|_| s.link == Link::Wifi).map(|g| g.key()),
            pair_other_connection: s.pair_link.and_then(known_link),
            battery_low_percent: s.battery.battery().filter(|b| b.is_low()).map(|b| b.percent),
            stereo_pair: s.pairing.stereo_pair,
            sub: s.pairing.sub,
            surrounds: s.pairing.surrounds,
            grouped_with: s.pairing.group.iter().map(|n| text(n)).collect(),
            layout: check_layout(s),
            backup_not_compared: s.not_compared.as_ref().map(not_compared),
        })
        .collect();
    let tried = r.tried.as_ref().map(|t| CheckTried { searched_from: t.sources.clone(), connections_known: t.sources_known, vpn_may_be_on: t.vpn_may_be_on, search_failed: t.search_failed, sonos_answered: t.answered });
    let setup = r.setup.as_ref().map(|s| {
        let upnp_off_rooms = match &s.state {
            SetupState::NotCompared { upnp_off, .. } => upnp_off.iter().map(|r| text(r)).collect(),
            _ => Vec::new(),
        };
        let (last_whole, changes) = match &s.state {
            SetupState::Changed { when, changes } => (Some(when.clone()), changes.iter().map(|c| CheckChange { part: c.part.key(), room: text(&c.room), change: if c.gone { "gone" } else { "new" } }).collect()),
            _ => (None, Vec::new()),
        };
        CheckSetup { state: s.state.key(), last_whole, changes, upnp_off_rooms, not_kept: s.not_kept.is_some() }
    });
    line(Check { sonostune: r.version.clone(), system: r.system.clone(), speakers, tried, setup, backup_not_compared: r.not_compared.as_ref().map(not_compared), text: r.text() })
}

// ------------------------------------------------------------------ check --nerds

#[derive(Serialize)]
struct NerdsSpeaker {
    /// Its place in the list, from 1.
    number: usize,
    room: String,
    /// "main", "sub", "left-rear", "right-rear", "left", "right" or "other-N".
    role: String,
    model: Option<String>,
    /// "station" (on the home Wi-Fi), "satellite" (linked to the main speaker of a home theatre) or "other"; null when it doesn't say.
    wifi_mode: Option<&'static str>,
    /// The Wi-Fi channel number, for example 36; null when it doesn't say.
    channel: Option<u32>,
    /// The channel of a link of its own (a soundbar to its sub and rears), when it names a different one.
    own_link_channel: Option<u32>,
    /// The background radio noise in dBm; null when it doesn't say.
    noise_floor_dbm: Option<i32>,
    /// Megabits and packets per second over the radio and the cable, between the two looks. Null when there is no number.
    in_mbit_s: Option<f64>,
    out_mbit_s: Option<f64>,
    in_packets_s: Option<f64>,
    out_packets_s: Option<f64>,
    /// Errors and dropped packets on the radio and the cable that came between the two looks. Null when there is no number.
    errors: Option<u64>,
    dropped: Option<u64>,
    /// Signals the radio heard and could not make out between the two looks. Not a fault on its own, so not in the verdict.
    phy_errors: Option<u64>,
    /// Everything since the speaker started counting, over the radio and the cable. Null when there is no number. The two
    /// about errors are also null when the links of the speaker count nothing and only its bridge has traffic.
    total_in_bytes: Option<u64>,
    total_out_bytes: Option<u64>,
    total_errors: Option<u64>,
    total_dropped: Option<u64>,
    /// The speaker started counting again during the look, so its numbers are left out.
    counting_restarted: bool,
    /// How many times it was asked to answer, and how many answers did not come.
    answers_asked: u32,
    answers_missed: u32,
    /// Milliseconds of the fastest, the middle and the slowest answer; null when none came.
    answer_ms_lowest: Option<u64>,
    answer_ms_middle: Option<u64>,
    answer_ms_highest: Option<u64>,
    /// Its Trueplay tuning: "on" (it has one and it is on), "off" (it has one, switched off) or "unavailable" (it says there is none it can use); null when the speaker did not say.
    trueplay_tuning: Option<&'static str>,
}

#[derive(Serialize)]
struct Nerds {
    sonostune: String,
    /// "clean", "errors", "partly", "no_numbers" or "stopped".
    verdict: &'static str,
    /// The speakers with errors, drops or answers that did not come: room, job and model, as in the text.
    errors_on: Vec<String>,
    /// The speakers that gave no count of errors between the two looks, named the same way.
    not_checked: Vec<String>,
    /// How many of the rooms asked for could not be read at all. They are not in `speakers`, and the verdict is never "clean" then.
    rooms_not_read: usize,
    /// The rooms (by name) where some speakers have a Trueplay tuning and others have none. Trueplay may not switch on for such a set.
    rooms_partly_tuned: Vec<String>,
    /// How many seconds apart the two looks were.
    seconds: u64,
    speakers: Vec<NerdsSpeaker>,
    /// The same report as plain text, in the language of this run.
    text: String,
}

/// Two decimals, so 7.9000000000000004 never reaches a script.
fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// `check --nerds`: what each speaker of the room counts about its own network link.
pub fn nerds(r: &crate::domain::nerds::Report) -> String {
    use crate::domain::check::scrub;
    let speakers = r
        .speakers
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let t = s.traffic.value();
            let l = s.losses.value();
            let radio = s.radio.as_ref();
            NerdsSpeaker {
                number: i + 1,
                room: scrub(&s.room),
                role: s.role.key(),
                model: some(&scrub(&s.model)),
                wifi_mode: radio.and_then(|x| x.mode).map(|m| m.key()),
                channel: radio.and_then(|x| x.channel),
                own_link_channel: radio.and_then(|x| x.own_channel),
                noise_floor_dbm: radio.and_then(|x| x.noise_dbm),
                in_mbit_s: t.map(|t| round2(t.in_mbit)),
                out_mbit_s: t.map(|t| round2(t.out_mbit)),
                in_packets_s: t.map(|t| round2(t.in_packets)),
                out_packets_s: t.map(|t| round2(t.out_packets)),
                errors: l.map(|l| l.errors),
                dropped: l.map(|l| l.dropped),
                phy_errors: s.phy_errors.value().copied(),
                total_in_bytes: s.totals.map(|t| t.rx_bytes),
                total_out_bytes: s.totals.map(|t| t.tx_bytes),
                total_errors: s.totals.filter(|t| !t.losses_unknown()).map(|t| t.errors),
                total_dropped: s.totals.filter(|t| !t.losses_unknown()).map(|t| t.dropped),
                counting_restarted: s.restarted(),
                answers_asked: s.answers.asked,
                answers_missed: s.answers.missed,
                answer_ms_lowest: s.answers.lowest_ms,
                answer_ms_middle: s.answers.middle_ms,
                answer_ms_highest: s.answers.highest_ms,
                trueplay_tuning: s.tuning.map(|t| t.key()),
            }
        })
        .collect();
    let verdict = r.verdict();
    let errors_on = verdict.errors_on(&r.speakers).iter().map(|l| text(l)).collect();
    line(Nerds { sonostune: env!("CARGO_PKG_VERSION").to_string(), verdict: verdict.key(), errors_on, rooms_not_read: r.unread_rooms, rooms_partly_tuned: r.partly_tuned().iter().map(|(room, _)| scrub(room)).collect(), not_checked: r.not_checked().iter().map(|l| text(l)).collect(), seconds: r.seconds, speakers, text: r.text() })
}

#[derive(Serialize)]
struct Version {
    /// The version of this program.
    sonostune: String,
    /// Whether GitHub was asked (`version --check`). The fields below are null when it was not.
    checked: bool,
    latest: Option<String>,
    /// "newer", "same" or "ahead".
    standing: Option<&'static str>,
    newer: Option<bool>,
    /// The page to download from.
    page: Option<String>,
    /// The notes of the newest release, tidied; null when it has none or was not asked.
    notes: Option<String>,
    text: String,
}

/// `version` and `version --check`.
pub fn version(current: &str, found: Option<&crate::app::version::Found>) -> String {
    match found {
        None => line(Version { sonostune: current.into(), checked: false, latest: None, standing: None, newer: None, page: None, notes: None, text: crate::app::version::current_text(current) }),
        Some(f) => line(Version { sonostune: f.current.clone(), checked: true, latest: Some(f.latest.clone()), standing: Some(f.standing.word()), newer: Some(f.is_newer()), page: Some(f.page.clone()), notes: some(&f.notes), text: f.text() }),
    }
}

fn known_link(link: Link) -> Option<&'static str> {
    (link != Link::Unknown).then(|| link.key())
}

// ------------------------------------------------------------------ errors and changes

#[derive(Serialize)]
struct Failure {
    error: Problem,
}

#[derive(Serialize)]
struct Problem {
    message: String,
    what_to_do: String,
    /// One of a small closed set (see `Code`), for a script to switch on.
    code: &'static str,
}

/// A failure, with what to do about it and a stable code.
pub fn error(code: Code, message: &str, what_to_do: &str) -> String {
    let body = Out { version: VERSION, body: Failure { error: Problem { message: message.into(), what_to_do: what_to_do.into(), code: code.word() } } };
    // three strings always serialize; the fallback only keeps this function total
    serde_json::to_string(&body).unwrap_or_else(|_| r#"{"version":1,"error":{"message":"Something went wrong.","what_to_do":"Run the command again without --json.","code":"failed"}}"#.into())
}

/// A failure from a use case. Our messages say what went wrong and then what to do, so the first
/// sentence is the message and the rest is what to do. A message of one sentence says it for both.
pub fn error_from(code: Code, text: &str) -> String {
    let (message, what_to_do) = split_advice(text);
    error(code, &message, &what_to_do)
}

/// The error object of a failed command; `text` is what the error says. An error that keeps its two halves apart gives them as they are.
pub fn error_of(e: &(dyn std::error::Error + 'static), text: &str) -> String {
    match e.downcast_ref::<Unasked>() {
        Some(u) => error(Code::NeedsYes, &u.notice, &u.advice),
        None => error_from(code_of(e), text),
    }
}

/// Where the first sentence ends, in any language: a closing mark, then a space or a line break and then
/// anything but a lower case letter. A language without capitals goes on with its own letters, so only a
/// lower case letter (an abbreviation like "e.g. this") says the sentence is not over. A mark of the
/// languages that write no space between sentences ends it where it stands. "192.168.1.20" has no space
/// after its dots, and "3.5" none either. The marks are the ones `i18n::sentence` knows. A mark between double quotes is part of a
/// name (track "Mr. Blue Sky") and ends nothing, unless that leaves no end at all: a name can hold a quote of its own.
///
/// This is the one place that reads translated text, and only to cut a message from its advice for
/// `--json`. Nothing decides what to do from it.
fn split_advice(text: &str) -> (String, String) {
    let text = text.trim();
    match sentence_end(text, true).or_else(|| sentence_end(text, false)) {
        Some(end) => (text[..end].trim().to_string(), text[end..].trim().to_string()),
        None => (text.to_string(), text.to_string()),
    }
}

/// The place right after the first sentence of `text`, None when there is only one.
fn sentence_end(text: &str, skip_quoted: bool) -> Option<usize> {
    use crate::i18n::{SPACED_ENDS as SPACED, UNSPACED_ENDS as UNSPACED};
    let mut quoted = false;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (n, &(i, c)) in chars.iter().enumerate() {
        quoted ^= c == '"';
        if quoted && skip_quoted {
            continue;
        }
        let end = i + c.len_utf8();
        let next = chars.get(n + 1).map(|&(_, c)| c);
        let ends = if UNSPACED.contains(&c) {
            next.is_some()
        } else {
            SPACED.contains(&c) && next.is_some_and(char::is_whitespace) && {
                // the program's own name is written in lower case and still starts a sentence ("sonostune profiles lists ...")
                let rest = text[end..].trim_start();
                rest.chars().next().is_some_and(|c| !c.is_lowercase()) || rest.starts_with("sonostune ")
            }
        };
        if ends {
            return Some(end);
        }
    }
    None
}

/// What clap says when it can't read the command line: its first line is the problem.
pub fn usage_error(clap_message: &str) -> String {
    usage_error_with(clap_message, msg!("json-see-help"))
}

/// `usage_error` with its own advice for what to do next.
pub fn usage_error_with(clap_message: &str, advice: String) -> String {
    let first = clap_message.lines().next().unwrap_or("").trim();
    let first = first.strip_prefix("error:").unwrap_or(first).trim();
    let message = if first.is_empty() { msg!("json-cant-read-command") } else { first.to_string() };
    error(Code::Usage, &message, &advice)
}

/// The commands `--json` refuses, by the name `not_for_json` in the command line gives them. This is the one list:
/// the refusal below, docs/scripts.md and a test that checks both are made from or against it.
pub const REFUSED: &[&str] = &[
    "play", "restore", "watch", "check --watch", "ceiling watch", "serve", "paths", "recover", "history record", "tuning", "tuning send", "tuning remove", "measure", "sub-helper", "spectrum", "auto", "alarm soft", "window", "tray", "service", "completions", "--for",
];

/// `--json` on a command that keeps running or asks questions.
pub fn not_for_json(command: &str) -> String {
    error(
        Code::NotForJson,
        &msg!("json-refused", command = command),
        &msg!("json-refused-advice", command = command),
    )
}

/// `--json` on a command that ends at once but has no JSON form (it only prints a sentence): the same error code, and no word
/// about it keeping running.
pub fn not_for_json_once(command: &str) -> String {
    error(Code::NotForJson, &msg!("json-refused", command = command), &msg!("json-refused-once-advice", command = command))
}

/// `--json` on a command that would ask a question, and answers once with `--yes`: the same error code, and that advice.
pub fn not_for_json_without_yes(command: &str) -> String {
    error(Code::NotForJson, &msg!("json-refused-without-yes", command = command), &msg!("json-refused-without-yes-advice", command = command))
}

#[derive(Serialize)]
struct Done {
    ok: bool,
    message: String,
}

/// A change was made. The message is the same sentence the plain output prints.
pub fn ok(message: &str) -> String {
    line(Done { ok: true, message: message.trim().to_string() })
}

#[derive(Serialize)]
struct Put {
    ok: bool,
    message: String,
    /// The room the work went to: the room that leads the group when the room asked for follows another.
    room: String,
    /// What else was said besides the message (whose queue was used, where the songs are fetched from), or null.
    note: Option<String>,
    /// What was played, added or saved. Null when the command is about tracks of the queue.
    title: Option<String>,
    /// How many tracks went in, came out or were played. Null when it is not known.
    tracks: Option<i64>,
    /// The place in the queue of the track or the first track it is about. Null when it has none.
    position: Option<i64>,
}

/// Music was put on the speaker or the queue was changed: what was done, the room it went to and what else a person was told.
pub fn put(message: &str, room: &str, note: Option<&str>, title: Option<&str>, tracks: Option<usize>, position: Option<usize>) -> String {
    line(Put { ok: true, message: message.trim().to_string(), room: text(room), note: note.map(text).filter(|n| !n.is_empty()), title: title.map(text), tracks: tracks.map(|n| n as i64), position: position.map(|n| n as i64) })
}

#[derive(Serialize)]
struct PlayModes {
    ok: bool,
    message: String,
    /// null: a play mode sonostune does not know
    shuffle: Option<bool>,
    /// "off", "all" or "one"; null for a play mode sonostune does not know
    repeat: Option<&'static str>,
    crossfade: bool,
}

/// Shuffle, repeat and crossfade as the speaker has them now, after a change or a look.
pub fn playmode(done: &crate::app::playmode::Done) -> String {
    line(PlayModes {
        ok: true,
        message: done.said.trim().to_string(),
        shuffle: done.modes.mode.shuffle(),
        repeat: done.modes.mode.repeat().map(|r| r.word()),
        crossfade: done.modes.crossfade,
    })
}

#[derive(Serialize)]
struct LeftRoom {
    room: String,
    reason: &'static str,
}

#[derive(Serialize)]
struct Everywhere {
    ok: bool,
    message: String,
    paused: Vec<String>,
    resumed: Vec<String>,
    left: Vec<LeftRoom>,
    forgotten: Vec<String>,
    failed: Vec<String>,
}

#[derive(Serialize)]
struct Gathered {
    ok: bool,
    message: String,
    /// The room the others joined: the room that leads the group.
    lead: String,
    joined: Vec<String>,
    already: Vec<String>,
    left_out: Vec<LeftRoom>,
    failed: Vec<String>,
    unsure: Vec<String>,
    not_tried: Vec<String>,
    tv_off: Vec<String>,
    /// Who plays together afterwards (the lead first), from a fresh reading; null when it could not be read.
    group: Option<Vec<String>>,
}

#[derive(Serialize)]
struct Dissolved {
    ok: bool,
    message: String,
    lead: String,
    ungrouped: Vec<String>,
    busy: Vec<String>,
    /// Rooms that something cut short left changed: `sonostune recover` puts them back.
    cut_short: Vec<String>,
    failed: Vec<String>,
    unsure: Vec<String>,
    not_tried: Vec<String>,
    group: Option<Vec<String>>,
}

#[derive(Serialize)]
struct SceneRoomItem {
    room: String,
    unit: String,
    /// The volume the scene sets; null when the scene keeps none (a fixed volume).
    volume: Option<i64>,
}

#[derive(Serialize)]
struct SceneItem {
    name: String,
    /// The first room leads the group.
    rooms: Vec<SceneRoomItem>,
    profile: Option<String>,
    favourite: Option<String>,
}

#[derive(Serialize)]
struct Scenes {
    scenes: Vec<SceneItem>,
}

/// `scene list` and `scene show`: the scenes with their rooms.
pub fn scenes(list: &[crate::domain::scene::Scene]) -> String {
    let scenes = list
        .iter()
        .map(|s| SceneItem {
            name: text(&s.name),
            rooms: s.rooms.iter().map(|r| SceneRoomItem { room: text(&r.room), unit: text(&r.uuid), volume: r.volume }).collect(),
            profile: s.profile.as_deref().and_then(some),
            favourite: s.favourite.as_deref().and_then(some),
        })
        .collect();
    line(Scenes { scenes })
}

#[derive(Serialize)]
struct SceneRun {
    ok: bool,
    message: String,
    done: Vec<String>,
    left: Vec<String>,
    failed: Vec<String>,
    not_done: Vec<String>,
    /// The title of the favourite that started; null when none did.
    started: Option<String>,
    /// Said when a favourite waits for a yes because it would replace the queue.
    asks: Option<String>,
    /// True when `undo` puts back what the scene changed.
    undoable: bool,
}

/// `scene run`: the sentences the plain output prints, and what was done, left alone, failed and not tried.
pub fn scene_run(r: &crate::app::scene::Report) -> String {
    let all = |list: &[String]| list.iter().map(|s| text(s)).collect::<Vec<_>>();
    line(SceneRun {
        ok: r.ok(),
        message: r.text().trim().to_string(),
        done: all(&r.done),
        left: all(&r.left),
        failed: all(&r.failed),
        not_done: all(&r.not_done),
        started: r.started.as_deref().and_then(some),
        asks: r.asks.as_deref().and_then(some),
        undoable: r.undoable(),
    })
}

#[derive(Serialize)]
struct TuningSent {
    ok: bool,
    message: String,
    room: String,
    /// The number `tuning list` shows for it; `tuning send --number` sends it again.
    number: u32,
    name: String,
    /// The speakers of the room that got it, by the fixed word of their role: main, sub, left-rear, right-rear, left, right or other-N.
    speakers: Vec<String>,
    /// The channels it has filters for, for example "L", "R", "SUB".
    channels: Vec<String>,
    /// False when the speakers have it but the record of it could not be written, or when the record is not kept after the program ends (`--demo`).
    record_saved: bool,
    /// What it replaced: "ours" (a tuning sonostune sent, with `replaced_number`) or "other" (a Trueplay tuning from the Sonos app, or none).
    replaced: &'static str,
    replaced_number: Option<u32>,
}

/// `tuning send`: what was sent and where the record of it is.
pub fn tuning_sent(room: &str, r: &crate::app::own_tuning::Sent) -> String {
    use crate::app::own_tuning::Replaces;
    line(TuningSent {
        ok: true,
        message: r.text().trim().to_string(),
        room: text(room),
        number: r.number,
        name: text(&r.name),
        speakers: r.roles.clone(),
        channels: r.channels.iter().map(|c| crate::domain::own_tuning::channel_text(*c)).collect(),
        record_saved: r.record_saved && r.record_lasts,
        replaced: match r.replaced {
            Replaces::Ours { .. } => "ours",
            Replaces::Other => "other",
        },
        replaced_number: match r.replaced {
            Replaces::Ours { number, .. } => Some(number),
            Replaces::Other => None,
        },
    })
}

/// The settings to put by hand when the rear distances could not be put back: "left-rear far" for each.
fn rears_by_hand(rears: &crate::app::own_tuning::RearsBack) -> Vec<String> {
    match rears {
        crate::app::own_tuning::RearsBack::Lost(list) => list.iter().map(|(s, d)| format!("{} {}", s.name(), d.word())).collect(),
        _ => Vec::new(),
    }
}

fn rears_key(rears: &crate::app::own_tuning::RearsBack) -> &'static str {
    use crate::app::own_tuning::RearsBack;
    match rears {
        RearsBack::NotNeeded => "not_needed",
        RearsBack::Unchanged => "unchanged",
        RearsBack::Restored => "restored",
        RearsBack::Lost(_) => "lost",
    }
}

#[derive(Serialize)]
struct TuningSendFailed {
    ok: bool,
    message: String,
    /// Where the speakers are now: "unchanged" (nothing was written), "previous" (the tuning from before was sent again, with `left_number`), "nothing" (removed from every speaker) or "unsure" (some speaker may still hold a tuning, see `unconfirmed`).
    left: &'static str,
    left_number: Option<u32>,
    /// The roles of the speakers that did not confirm the removal, by their fixed words.
    unconfirmed: Vec<String>,
    /// What Trueplay is now, against before: "as_it_was", "may_be_off" (nothing was written; it was on and could not be switched on again), "unknown" (the speaker did not say whether it was on before and the send may have switched it off, or it could not be read after a clean-up), "on_now" (it ends on, and was off or not known before) or "off_now" (it ends off, and was on or not known before).
    trueplay: &'static str,
    /// The distance of the rear speakers: "not_needed", "unchanged", "restored" or "lost". With "lost", `rears_by_hand` holds the settings to put back.
    rears: &'static str,
    rears_by_hand: Vec<String>,
    record_saved: bool,
    number: u32,
}

/// `tuning send` that did not finish: why, and where the speakers are now. Carried as an error, so the exit code is not 0.
pub fn tuning_send_failed(r: &crate::app::own_tuning::SendFailed) -> String {
    use crate::app::own_tuning::Left;
    line(TuningSendFailed {
        ok: false,
        message: r.text().trim().to_string(),
        left: match r.left {
            Left::Unchanged => "unchanged",
            Left::Previous(_) => "previous",
            Left::Nothing => "nothing",
            Left::Unsure => "unsure",
        },
        left_number: match r.left {
            Left::Previous(n) => Some(n),
            _ => None,
        },
        unconfirmed: r.removal.as_ref().map(|x| x.unconfirmed_roles.clone()).unwrap_or_default(),
        trueplay: match r.trueplay {
            crate::app::own_tuning::Trueplay::AsItWas => "as_it_was",
            crate::app::own_tuning::Trueplay::MayBeOff => "may_be_off",
            crate::app::own_tuning::Trueplay::Unknown => "unknown",
            crate::app::own_tuning::Trueplay::NowOn { .. } => "on_now",
            crate::app::own_tuning::Trueplay::NowOff { .. } => "off_now",
        },
        rears: rears_key(&r.rears),
        rears_by_hand: rears_by_hand(&r.rears),
        record_saved: r.record_saved && r.record_lasts,
        number: r.number,
    })
}

#[derive(Serialize)]
struct TuningRemoved {
    ok: bool,
    message: String,
    /// True when every speaker said it took the tuning off and the room says it has none.
    confirmed: bool,
    cleared: usize,
    of: usize,
    unconfirmed: Vec<String>,
    rears: &'static str,
    rears_by_hand: Vec<String>,
    record_saved: bool,
    /// True when the record could not be read: the removal went on without it and the file was left as it was.
    record_unread: bool,
}

/// `tuning remove`.
pub fn tuning_removed(r: &crate::app::own_tuning::Removed) -> String {
    line(TuningRemoved {
        ok: r.ok(),
        message: r.text().trim().to_string(),
        confirmed: r.removal.confirmed(),
        cleared: r.removal.cleared,
        of: r.removal.of,
        unconfirmed: r.removal.unconfirmed_roles.clone(),
        rears: rears_key(&r.removal.rears),
        rears_by_hand: rears_by_hand(&r.removal.rears),
        record_saved: r.record_saved && r.record_lasts,
        record_unread: r.record_unread.is_some(),
    })
}

#[derive(Serialize)]
struct KeptTuning {
    number: u32,
    name: String,
    /// When it was first kept, as an ISO time.
    time: String,
    channels: Vec<String>,
    filters: usize,
}

#[derive(Serialize)]
struct OwnRoom {
    room: String,
    /// What the room holds, as far as we know: "ours" (see `on_number`), "nothing" or "unknown".
    on: &'static str,
    on_number: Option<u32>,
    /// "send" or "remove" when a run did not finish (a crash): the speakers may hold something else than `on` says. `pending_number` is the tuning being sent.
    pending: Option<&'static str>,
    pending_number: Option<u32>,
    tunings: Vec<KeptTuning>,
}

#[derive(Serialize)]
struct TuningList {
    rooms: Vec<OwnRoom>,
    /// A sentence for each record file that could not be read.
    warnings: Vec<String>,
}

/// `tuning list`.
pub fn tuning_list(l: &crate::app::own_tuning::Listed) -> String {
    use crate::domain::own_tuning_record::{Doing, On};
    let rooms = l
        .records
        .iter()
        .map(|r| OwnRoom {
            room: text(&r.room),
            on: match r.on {
                On::Ours { .. } => "ours",
                On::Nothing => "nothing",
                On::Unknown => "unknown",
            },
            on_number: match r.on {
                On::Ours { number, .. } => Some(number),
                _ => None,
            },
            pending: r.pending.map(|p| match p.doing {
                Doing::Sending(_) => "send",
                Doing::Removing => "remove",
            }),
            pending_number: match r.pending {
                Some(p) => match p.doing {
                    Doing::Sending(n) => Some(n),
                    Doing::Removing => None,
                },
                None => None,
            },
            tunings: r
                .kept
                .iter()
                .map(|k| KeptTuning {
                    number: k.number,
                    name: text(&k.tuning.name),
                    time: crate::domain::tuning::iso(k.at),
                    channels: k.tuning.channels().iter().map(|c| crate::domain::own_tuning::channel_text(*c)).collect(),
                    filters: k.tuning.filters.values().map(Vec::len).sum(),
                })
                .collect(),
        })
        .collect();
    line(TuningList { rooms, warnings: l.warnings.iter().map(|w| text(w)).collect() })
}

#[derive(Serialize)]
struct Announced {
    ok: bool,
    message: String,
    heard: Vec<String>,
    stopped: bool,
    failed: Vec<String>,
    problems: Vec<String>,
}

/// `say` and `announce`: the sentences the plain output prints, the rooms that heard it, and what did not play or
/// is not back (each a sentence that says what to do).
pub fn announce(r: &crate::app::announce::Report) -> String {
    let rooms = |list: &[String]| list.iter().map(|s| text(s)).collect::<Vec<_>>();
    line(Announced { ok: !r.any_failed(), message: r.text().trim().to_string(), heard: rooms(&r.heard), stopped: r.stopped, failed: rooms(&r.failed), problems: rooms(&r.problems) })
}

/// `pause --all` and `resume --all`: the sentences the plain output prints, and what happened to each room.
pub fn everywhere(r: &crate::app::pause_all::Report) -> String {
    let rooms = |list: &[String]| list.iter().map(|s| text(s)).collect::<Vec<_>>();
    let (paused, resumed) = if r.resuming { (Vec::new(), rooms(&r.done)) } else { (rooms(&r.done), Vec::new()) };
    let mut failed = rooms(&r.failed);
    failed.extend(r.warning.iter().map(|w| text(w)));
    line(Everywhere {
        ok: !r.any_failed(),
        message: r.text().trim().to_string(),
        paused,
        resumed,
        left: r.left.iter().map(|(room, why)| LeftRoom { room: text(room), reason: why.word() }).collect(),
        forgotten: rooms(&r.forgotten),
        failed,
    })
}

/// `group --here` and `group --all`: the sentences the plain output prints, and what happened to each room.
pub fn gathered(r: &crate::app::gather::Gathered) -> String {
    let rooms = |list: &[String]| list.iter().map(|s| text(s)).collect::<Vec<_>>();
    let named = |list: &[(String, String)]| list.iter().map(|(room, _)| text(room)).collect::<Vec<_>>();
    line(Gathered {
        ok: r.ok(),
        message: r.text().trim().to_string(),
        lead: text(&r.lead),
        joined: rooms(&r.joined),
        already: rooms(&r.already),
        left_out: r.left_out.iter().map(|(room, why)| LeftRoom { room: text(room), reason: why.word() }).collect(),
        failed: named(&r.failed),
        unsure: named(&r.unsure),
        not_tried: rooms(&r.not_tried),
        tv_off: rooms(&r.tv_off),
        group: r.group.as_deref().map(rooms),
    })
}

/// `ungroup --all`: the same.
pub fn dissolved(r: &crate::app::gather::Dissolved) -> String {
    let rooms = |list: &[String]| list.iter().map(|s| text(s)).collect::<Vec<_>>();
    let named = |list: &[(String, String)]| list.iter().map(|(room, _)| text(room)).collect::<Vec<_>>();
    line(Dissolved { ok: r.ok(), message: r.text().trim().to_string(), lead: text(&r.lead), ungrouped: rooms(&r.left), busy: rooms(&r.busy), cut_short: rooms(&r.cut_short), failed: named(&r.failed), unsure: named(&r.unsure), not_tried: rooms(&r.not_tried), group: r.group.as_deref().map(rooms) })
}

/// An answer that is already JSON, with the fields of what happened, carried as an error so the exit code is not 0.
#[derive(Debug)]
pub struct Structured(pub String);

impl std::fmt::Display for Structured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Structured {}

#[derive(Serialize)]
struct Clocked<'a> {
    result: &'a str,
    message: String,
}

/// What a clock rule did with the app closed (app/clock.rs): one word for the phone to act on, and the sentence for a person.
pub fn clock_result(result: &str, message: &str) -> String {
    line(Clocked { result, message: message.trim().to_string() })
}

#[derive(Serialize)]
struct Edges<'a> {
    edges: &'a [u16],
    retry: bool,
}

/// The minutes of the day (after midnight) when a clock rule starts or ends, and whether the phone should also try
/// again soon (a profile is held past its end and the speaker could not be reached).
pub fn clock_edges(edges: &[u16], retry: bool) -> String {
    line(Edges { edges, retry })
}

#[derive(Serialize)]
struct RoomLevel {
    room: String,
    uuid: String,
    volume: i64,
}

fn room_levels(l: &Levels) -> Vec<RoomLevel> {
    l.rooms.iter().map(|(p, v)| RoomLevel { room: text(&p.room), uuid: text(&p.uuid), volume: *v }).collect()
}

#[derive(Serialize)]
struct DoneInGroup {
    ok: bool,
    message: String,
    group_volume: i64,
    rooms: Vec<RoomLevel>,
}

/// A volume change in a group of rooms: the same answer, with how loud the group and each room are now.
pub fn ok_in_group(message: &str, l: &Levels) -> String {
    line(DoneInGroup { ok: true, message: message.trim().to_string(), group_volume: l.group, rooms: room_levels(l) })
}

#[derive(Serialize)]
struct VolumeInGroup {
    setting: &'static str,
    available: bool,
    value: i64,
    message: Option<String>,
    group_volume: i64,
    rooms: Vec<RoomLevel>,
}

/// `volume` without a value in a group of rooms: this room's own volume, then the group's and each room's.
pub fn volume_in_group(st: &State, l: &Levels) -> String {
    line(VolumeInGroup { setting: "volume", available: true, value: st.volume, message: None, group_volume: l.group, rooms: room_levels(l) })
}

// ------------------------------------------------------------------ rooms and status

/// The battery of a Move or a Roam. Only given for a speaker that can have one; `percent` and `charging` are null when
/// the speaker did not say (a Move that sleeps often does not answer, and that is not a fault).
#[derive(Serialize)]
struct BatteryItem {
    /// 0 to 100.
    percent: Option<u8>,
    /// true on its charging base or a USB cable, false on the battery, null when not known.
    charging: Option<bool>,
}

fn battery_item(r: Reading) -> Option<BatteryItem> {
    match r {
        Reading::Absent => None,
        Reading::Unreadable => Some(BatteryItem { percent: None, charging: None }),
        Reading::Level(b) => Some(BatteryItem { percent: Some(b.percent), charging: match b.power {
            Power::Charging => Some(true),
            Power::OnBattery => Some(false),
            Power::Unknown => None,
        } }),
    }
}

#[derive(Serialize)]
struct RoomItem {
    room: String,
    address: String,
    uuid: String,
    in_use: bool,
    pinned: bool,
    /// Left out for a speaker without a battery.
    #[serde(skip_serializing_if = "Option::is_none")]
    battery: Option<BatteryItem>,
}

#[derive(Serialize)]
struct Rooms {
    rooms: Vec<RoomItem>,
}

/// `rooms`: every room found, pinned ones first as they are listed; `in_use` marks the one sonostune
/// controls from now on, `pinned` the ones put at the top. `batteries` goes with `found`, one for each room (a missing one is no battery).
pub fn rooms(found: &[Listed], in_use_uuid: Option<&str>, batteries: &[Reading]) -> String {
    let rooms = found
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let p = &l.player;
            RoomItem { room: text(&p.room), address: text(&p.address), uuid: text(&p.uuid), in_use: in_use_uuid == Some(p.uuid.as_str()), pinned: l.pinned, battery: battery_item(batteries.get(i).copied().unwrap_or_default()) }
        })
        .collect();
    line(Rooms { rooms })
}

#[derive(Serialize)]
struct TvInput {
    code: i64,
    name: String,
    family: &'static str,
}

/// Why the TV is not sending Atmos: only on a speaker that plays Atmos, and only when a lesser format comes in.
#[derive(Serialize)]
struct AtmosWhy {
    summary: String,
    causes: Vec<String>,
}

#[derive(Serialize)]
struct Status {
    room: String,
    address: String,
    volume: i64,
    muted: bool,
    bass: i64,
    treble: i64,
    sub: Option<i64>,
    surround: Option<i64>,
    height: Option<i64>,
    loudness: bool,
    night_sound: Option<bool>,
    speech_enhancement: Option<&'static str>,
    surrounds_on: Option<bool>,
    music_surround_mode: Option<&'static str>,
    music_surround: Option<i64>,
    audio_delay: Option<i64>,
    left_rear_distance: Option<&'static str>,
    right_rear_distance: Option<&'static str>,
    sub_crossover_hz: Option<i64>,
    status_light: Option<bool>,
    touch_lock: Option<bool>,
    trueplay: &'static str,
    tv_input: Option<TvInput>,
    atmos_why: Option<AtmosWhy>,
    transport: Option<&'static str>,
    now_playing: Option<String>,
    /// Left out for a speaker without a battery.
    #[serde(skip_serializing_if = "Option::is_none")]
    battery: Option<BatteryItem>,
}

fn family_word(f: Family) -> &'static str {
    match f {
        Family::Atmos => "atmos",
        Family::Dolby => "dolby",
        Family::Pcm => "pcm",
        Family::Silent => "silent",
        Family::Other => "other",
    }
}

/// `status`: the sound settings. What this speaker doesn't have is null.
pub fn status(p: &Player, st: &State) -> String {
    let Capabilities { sub, surrounds, height, tv, .. } = st.caps;
    line(Status {
        room: text(&p.room),
        address: text(&p.address),
        volume: st.volume,
        muted: st.mute,
        bass: st.bass,
        treble: st.treble,
        sub: sub.then_some(st.sub),
        surround: surrounds.then_some(st.surround),
        height: height.then_some(st.height),
        loudness: st.loudness,
        night_sound: tv.then_some(st.night),
        speech_enhancement: tv.then(|| st.speech.word()),
        surrounds_on: st.surrounds_on.filter(|_| st.supports(Setting::SurroundsOn)),
        music_surround_mode: st.music_mode.filter(|_| st.supports(Setting::MusicMode)).map(|m| m.word()),
        music_surround: st.music_surround.filter(|_| st.supports(Setting::MusicSurround)),
        audio_delay: st.audio_delay.filter(|_| st.supports(Setting::AudioDelay)),
        left_rear_distance: st.left_rear.filter(|_| st.supports(Setting::LeftRearDistance)).map(|d| d.word()),
        right_rear_distance: st.right_rear.filter(|_| st.supports(Setting::RightRearDistance)).map(|d| d.word()),
        sub_crossover_hz: st.crossover.filter(|_| st.supports(Setting::Crossover)),
        status_light: st.light,
        touch_lock: st.lock,
        trueplay: match st.trueplay {
            Trueplay::On => "on",
            Trueplay::Off => "off",
            Trueplay::NotTuned => "not_tuned",
        },
        tv_input: tv.then(|| TvInput { code: st.format.code(), name: st.format.name(), family: family_word(st.format.family()) }),
        atmos_why: crate::app::atmos::why(st).map(|w| AtmosWhy { summary: w.summary, causes: w.causes }),
        transport: (!st.transport.is_empty()).then(|| Play::from_transport(&st.transport).word()),
        now_playing: some(&st.now),
        battery: battery_item(st.battery),
    })
}

/// The name a script uses for a setting.
pub fn setting_name(s: Setting) -> &'static str {
    match s {
        Setting::Volume => "volume",
        Setting::Bass => "bass",
        Setting::Treble => "treble",
        Setting::Loudness => "loudness",
        Setting::Sub => "sub",
        Setting::Surround => "surround",
        Setting::Height => "height",
        Setting::Night => "night_sound",
        Setting::Speech => "speech_enhancement",
        Setting::Light => "status_light",
        Setting::Lock => "touch_lock",
        Setting::Trueplay => "trueplay",
        Setting::TvVolume => "tv_volume",
        Setting::SurroundsOn => "surrounds_on",
        Setting::MusicMode => "music_surround_mode",
        Setting::MusicSurround => "music_surround",
        Setting::AudioDelay => "audio_delay",
        Setting::Crossover => "sub_crossover_hz",
        Setting::LeftRearDistance => "left_rear_distance",
        Setting::RightRearDistance => "right_rear_distance",
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum Shown {
    Number(i64),
    Switch(bool),
    Word(&'static str),
}

#[derive(Serialize)]
struct OneSetting {
    setting: &'static str,
    available: bool,
    value: Option<Shown>,
    message: Option<String>,
}

/// `volume`, `sub`, `speech` and the rest, without a value: that one setting. A setting the speaker
/// doesn't have is `available: false` with the reason; one it doesn't say is null.
pub fn setting(s: Setting, st: &State) -> String {
    let name = setting_name(s);
    if let Some(why) = st.missing(s) {
        return line(OneSetting { setting: name, available: false, value: None, message: Some(why) });
    }
    let value = st.value(s).and_then(|v| match v {
        Value::Level(n) => Some(Shown::Number(n)),
        Value::On(b) => Some(Shown::Switch(b)),
        Value::Speech(w) => Some(Shown::Word(w.word())),
        Value::TvVolume(n) => n.map(Shown::Number),
        Value::MusicMode(m) => Some(Shown::Word(m.word())),
        Value::Distance(d) => Some(Shown::Word(d.word())),
    });
    let message = value.is_none().then(|| msg!("json-speaker-no-say"));
    line(OneSetting { setting: name, available: true, value, message })
}

// ------------------------------------------------------------------ now playing

#[derive(Serialize)]
struct Buttons {
    pause: bool,
    next: bool,
    previous: bool,
    seek: bool,
}

#[derive(Serialize)]
struct Now {
    room: String,
    address: String,
    source: &'static str,
    state: &'static str,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    position_s: Option<u64>,
    duration_s: Option<u64>,
    controls: Buttons,
    /// For showing only: the picture's address without its query, so a script can't fetch it (the query can hold account details).
    art: Option<String>,
}

fn source_name(s: &Source) -> &'static str {
    match s {
        Source::Tv => "tv",
        Source::LineIn => "line_in",
        Source::Queue => "queue",
        Source::Spotify => "spotify",
        Source::Radio => "radio",
        Source::File => "file",
        Source::Stream => "stream",
        Source::Following(_) => "other_room",
        Source::Nothing => "nothing",
    }
}

/// `now`: what is playing. A thing the source doesn't give is null.
pub fn now(p: &Player, n: &NowPlaying) -> String {
    line(Now {
        room: text(&p.room),
        address: text(&p.address),
        source: source_name(&n.source),
        state: n.state.word(),
        title: some(&n.title),
        artist: some(&n.artist),
        album: some(&n.album),
        position_s: n.position.map(|d| d.as_secs()),
        duration_s: n.duration.map(|d| d.as_secs()),
        controls: Buttons { pause: n.controls.pause, next: n.controls.next, previous: n.controls.previous, seek: n.controls.seek },
        art: n.art.as_deref().map(crate::domain::now::art_for_show).as_deref().and_then(some),
    })
}

// ------------------------------------------------------------------ events

/// What changed. `event` names the kind; the other fields are that kind's own.
#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum What {
    Volume { volume: i64 },
    Mute { muted: bool },
    PlayState { state: &'static str },
    Track { title: Option<String>, artist: Option<String>, album: Option<String> },
    Source { source: &'static str },
    Group { with: Vec<String> },
    Format { code: i64, name: String, family: &'static str },
    Reachable { reachable: bool },
}

#[derive(Serialize)]
struct Event {
    #[serde(flatten)]
    what: What,
    room: String,
    /// When we saw it, in seconds since 1 January 1970 (UTC).
    at: u64,
    /// True on the lines `--initial` starts with: how things are, not a change.
    initial: bool,
}

/// `events`: one line for one change. Only the fields named here: nothing from the speaker's notices.
pub fn event(room: &str, at: u64, change: &Change, initial: bool) -> String {
    let what = match change {
        Change::Volume(v) => What::Volume { volume: *v },
        Change::Muted(m) => What::Mute { muted: *m },
        Change::State(p) => What::PlayState { state: p.word() },
        Change::Track { title, artist, album } => What::Track { title: some(title), artist: some(artist), album: some(album) },
        Change::Source(s) => What::Source { source: source_name(s) },
        Change::Group(rooms) => What::Group { with: rooms.iter().map(|r| text(r)).collect() },
        Change::Reachable(r) => What::Reachable { reachable: *r },
        Change::Format(f) => What::Format { code: f.code(), name: f.name(), family: family_word(f.family()) },
    };
    line(Event { what, room: text(room), at, initial })
}

// ------------------------------------------------------------------ lists

#[derive(Serialize)]
struct Item {
    number: usize,
    id: String,
    title: Option<String>,
    kind: &'static str,
    artist: Option<String>,
    album: Option<String>,
    service: Option<String>,
}

fn items(list: &[Entry]) -> Vec<Item> {
    list.iter()
        .enumerate()
        .map(|(i, e)| Item {
            number: i + 1,
            id: text(&e.id),
            title: some(&e.title),
            kind: e.kind.label(),
            artist: some(&e.artist),
            album: some(&e.album),
            service: some(&e.service),
        })
        .collect()
}

#[derive(Serialize)]
struct Favourites {
    favourites: Vec<Item>,
}

#[derive(Serialize)]
struct Playlists {
    playlists: Vec<Item>,
}

/// `favourites`: `number` is what `play --favourite` takes.
pub fn favourites(list: &[Entry]) -> String {
    line(Favourites { favourites: items(list) })
}

/// `playlists`: `number` is what `play --playlist` takes.
pub fn playlists(list: &[Entry]) -> String {
    line(Playlists { playlists: items(list) })
}

#[derive(Serialize)]
struct InsidePlaylist {
    number: usize,
    id: String,
    title: Option<String>,
}

#[derive(Serialize)]
struct InsideSong {
    number: usize,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
}

#[derive(Serialize)]
struct InsideAnswer {
    playlist: InsidePlaylist,
    songs: Vec<InsideSong>,
    /// Null when the speaker did not say how many there are and the read did not reach the end.
    total: Option<usize>,
    left_out: usize,
    more: bool,
}

/// `playlists PLAYLIST`: `number` is the playlist's place in `playlists`. `more` is true when only the first part of a long playlist is
/// there (`total` says how many it holds, and is null when the speaker did not say and the end was not reached); an empty playlist has an empty `songs`.
pub fn inside(number: usize, inside: &crate::app::inside::Inside) -> String {
    let songs = inside.songs.iter().map(|s| InsideSong { number: s.number, title: some(&s.title), artist: some(&s.artist), album: some(&s.album) }).collect();
    line(InsideAnswer { playlist: InsidePlaylist { number, id: text(&inside.id), title: some(&inside.title) }, songs, total: inside.total, left_out: inside.left_out, more: inside.more })
}

#[derive(Serialize)]
struct MusicServer {
    number: usize,
    name: Option<String>,
    address: String,
    id: String,
}

#[derive(Serialize)]
struct MusicServers {
    servers: Vec<MusicServer>,
    /// A sentence about the speaker's own library when it is not set up or still being read, else null.
    note: Option<String>,
}

/// `library`: the music servers found. `number` is what `library` takes. The speaker's own library, when it has one, is first
/// and its `id` starts with `sonos-library:`.
pub fn music_servers(list: &[Server], note: Option<&str>) -> String {
    let servers = list.iter().enumerate().map(|(i, s)| MusicServer { number: i + 1, name: some(&s.name), address: text(&s.address), id: text(&s.id) }).collect();
    line(MusicServers { servers, note: note.map(text) })
}

#[derive(Serialize)]
struct MusicItem {
    number: usize,
    id: String,
    title: Option<String>,
    /// album, artist, playlist, genre, folder or song
    kind: &'static str,
    artist: Option<String>,
    album: Option<String>,
    track_number: Option<u32>,
    duration_s: Option<u64>,
    /// How many things a folder holds, when the server says.
    count: Option<usize>,
}

#[derive(Serialize)]
struct MusicFolder {
    id: String,
    title: Option<String>,
}

#[derive(Serialize)]
struct MusicListing {
    server: MusicServerName,
    /// The folder that was listed. null when the path led to one song, which is then the only item.
    folder: Option<MusicFolder>,
    items: Vec<MusicItem>,
    /// How many things the server says the folder holds.
    total: usize,
    /// Things left out because they aren't songs the speaker can play (video, pictures).
    skipped: usize,
    /// Songs left out because the server gave their addresses on another machine than its own.
    elsewhere: usize,
    /// The server holds more than was read.
    truncated: bool,
    /// The words searched for, when the list is the result of a search, else null.
    search: Option<String>,
}

#[derive(Serialize)]
struct MusicServerName {
    name: Option<String>,
    address: String,
}

fn music_item(i: usize, n: &Node) -> MusicItem {
    let blank = |number| MusicItem { number, id: String::new(), title: None, kind: "", artist: None, album: None, track_number: None, duration_s: None, count: None };
    match n {
        Node::Folder(f) => MusicItem { id: text(&f.id), title: some(&f.title), kind: f.kind.label(), count: f.count, ..blank(i + 1) },
        Node::Track(t) => MusicItem {
            id: text(&t.id),
            title: some(&t.title),
            kind: "song",
            artist: some(&t.artist),
            album: some(&t.album),
            track_number: t.number,
            duration_s: t.duration.map(|d| d.as_secs()).filter(|s| *s > 0),
            ..blank(i + 1)
        },
    }
}

/// `library SERVER [PATH]`: what is in a folder of a music server, in the server's order. `id` is what `--id` takes.
pub fn music_listing(server: &Server, view: &View, search: Option<&str>) -> String {
    let who = MusicServerName { name: some(&server.name), address: text(&server.address) };
    line(match view {
        View::Folder { id, title, children } => MusicListing {
            server: who,
            folder: Some(MusicFolder { id: text(id), title: some(title) }),
            items: children.nodes.iter().enumerate().map(|(i, n)| music_item(i, n)).collect(),
            total: children.total,
            skipped: children.skipped,
            elsewhere: children.elsewhere,
            truncated: children.truncated,
            search: search.map(text),
        },
        View::Song(t) => MusicListing { server: who, folder: None, items: vec![music_item(0, &Node::Track(t.clone()))], total: 1, skipped: 0, elsewhere: 0, truncated: false, search: None },
    })
}

#[derive(Serialize)]
struct QueueTrack {
    number: usize,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_s: Option<u64>,
}

#[derive(Serialize)]
struct Queue {
    room: String,
    update_id: u64,
    current: Option<usize>,
    tracks: Vec<QueueTrack>,
}

/// `queue`: the speaker's queue. `room` is the room that holds it (the leader when grouped). `update_id` is the
/// speaker's number for this state of the queue, `current` the number of the track playing from it (null when
/// something else plays), and `number` is what `queue play` takes.
pub fn queue(s: &Snapshot) -> String {
    let tracks = s
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| QueueTrack {
            number: i + 1,
            title: some(&t.title),
            artist: some(&t.artist),
            album: some(&t.album),
            duration_s: t.duration.map(|d| d.as_secs()).filter(|s| *s > 0),
        })
        .collect();
    line(Queue { room: text(&s.room), update_id: s.update_id, current: s.current, tracks })
}

#[derive(Serialize)]
struct Profile {
    name: String,
    saved: bool,
    /// What the profile is for. Null for a profile you saved and for one of the four that has your own sound.
    about: Option<String>,
    /// true for one of the four built-in profiles that has your own version. Always false for a profile you saved.
    changed: bool,
}

#[derive(Serialize)]
struct Profiles {
    profiles: Vec<Profile>,
}

/// `profiles`: the built-in ones and the ones you saved. `changed` names the built-in ones that have your own version.
pub fn profiles(list: &[(String, bool)], changed: &[String]) -> String {
    let profiles = list
        .iter()
        .map(|(name, saved)| Profile { name: name.clone(), saved: *saved, about: if *saved || changed.contains(name) { None } else { crate::domain::profile::about(name) }, changed: !*saved && changed.contains(name) })
        .collect();
    line(Profiles { profiles })
}

#[derive(Serialize)]
struct HistoryItem {
    /// Seconds since 1970 (UTC).
    at: u64,
    /// The same moment as text, UTC, like 2026-12-08T20:14:00Z.
    time: String,
    room: String,
    /// queue, spotify, radio, file or stream.
    source: String,
    title: String,
    artist: String,
    /// For a radio station, the station's name.
    album: String,
}

#[derive(Serialize)]
struct History {
    enabled: bool,
    /// How many entries are kept, and how many of them match the words asked for.
    kept: usize,
    matching: usize,
    /// Newest first.
    entries: Vec<HistoryItem>,
}

/// `history`: what played, newest first.
pub fn history(f: &crate::app::history::Found) -> String {
    let entries = f
        .entries
        .iter()
        .map(|e| HistoryItem { at: e.at, time: crate::domain::tuning::iso(e.at), room: e.room.clone(), source: e.source.clone(), title: e.title.clone(), artist: e.artist.clone(), album: e.album.clone() })
        .collect();
    line(History { enabled: f.enabled, kept: f.kept, matching: f.matching, entries })
}

#[derive(Serialize)]
struct AlarmItem {
    id: String,
    enabled: bool,
    time: String,
    days: String,
    /// `days` as a fixed word: once, daily, weekdays, weekends, days or own.
    recurrence: &'static str,
    /// The days it rings on, `mon` to `sun`, Monday first; empty for once and own.
    on_days: Vec<&'static str>,
    volume: Option<u8>,
    plays: String,
    /// `plays` as a fixed word: chime, named, unnamed or chosen.
    source: &'static str,
    room: String,
    this_room: bool,
    /// The speaker's switch "include grouped rooms": the alarm rings in the rooms grouped with its room when it starts.
    include_grouped: bool,
    /// The rooms that sonostune's rules group with this alarm's room for it, by name. Empty when there are none.
    also_in: Vec<String>,
}

#[derive(Serialize)]
struct Alarms {
    alarms: Vec<AlarmItem>,
    unreadable: usize,
}

/// `alarm` and `alarm list`: every alarm in the house. `time` is the speaker's own clock. `days` and `plays` are for a
/// person and follow the language; `recurrence`, `on_days` and `source` are fixed words for a script.
pub fn alarms(l: &Listing, me: &Player) -> String {
    let alarms = l
        .rows
        .iter()
        .map(|r| AlarmItem {
            id: text(&r.alarm.id),
            enabled: r.alarm.enabled,
            time: r.alarm.time_words(),
            days: r.alarm.days().words(),
            recurrence: r.alarm.days().key(),
            on_days: r.alarm.days().day_keys(),
            volume: r.alarm.volume_percent(),
            plays: r.alarm.plays(),
            source: r.alarm.source_key(),
            room: r.room.clone().unwrap_or_else(|| text(&me.room)),
            this_room: r.room.is_none(),
            include_grouped: r.alarm.linked(),
            also_in: r.with.iter().map(|n| text(n)).collect(),
        })
        .collect();
    line(Alarms { alarms, unreadable: l.unreadable })
}

#[derive(Serialize)]
struct RuleItem {
    number: usize,
    when: &'static str,
    between: Option<String>,
    /// What the rule does: profile, join, lead or nothing.
    action: &'static str,
    /// The profile; null for a rule that groups rooms.
    profile: Option<String>,
    /// The rooms a join or lead rule names.
    rooms: Vec<String>,
    /// A TV rule that puts the room back in its group when it ends.
    regroup: bool,
    /// The status light while the rule is in charge: true for on, false for off, null to leave it.
    light: Option<bool>,
    /// The button lock while the rule is in charge: true for locked, false for unlocked, null to leave it.
    lock: Option<bool>,
    description: String,
    never_fires: Option<String>,
}

#[derive(Serialize)]
struct Rules {
    rules: Vec<RuleItem>,
    unreadable_lines: Vec<String>,
}

/// `auto list`: the rules, first to last. `never_fires` says why when this speaker can't use one (null when it can, or when the speaker wasn't asked).
pub fn auto_rules(file: &AutoFile, caps: Option<&Capabilities>) -> String {
    let rules = file
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| RuleItem {
            number: i + 1,
            when: r.trigger.word(),
            between: r.window.map(|w| w.text()),
            action: match r.action {
                Action::Profile(_) => "profile",
                Action::Join(_) => "join",
                Action::Lead(_) => "lead",
                Action::Nothing => "nothing",
            },
            profile: r.profile().map(text),
            rooms: match &r.action {
                Action::Join(room) => vec![text(room)],
                Action::Lead(rooms) => rooms.iter().map(|r| text(r)).collect(),
                _ => Vec::new(),
            },
            regroup: r.regroup,
            light: r.light,
            lock: r.lock,
            description: r.says(),
            never_fires: caps.and_then(|c| r.not_applicable(c)),
        })
        .collect();
    line(Rules { rules, unreadable_lines: file.unread.iter().map(|l| text(l)).collect() })
}

#[derive(Serialize)]
struct CeilingRoom {
    room: String,
    /// The highest volume the room may have, 1 to 100.
    volume: i64,
}

#[derive(Serialize)]
struct Ceilings {
    ceilings: Vec<CeilingRoom>,
}

/// `ceiling` without a value: the rooms that have a ceiling.
pub fn ceilings(list: &[crate::domain::ceiling::Ceiling]) -> String {
    line(Ceilings { ceilings: list.iter().map(|c| CeilingRoom { room: text(&c.room), volume: c.level }).collect() })
}

#[derive(Serialize)]
struct Sleep {
    active: bool,
    seconds_left: Option<u64>,
}

/// `sleep` without a time: whether a timer is set and how long is left.
pub fn sleep(left: Option<Duration>) -> String {
    line(Sleep { active: left.is_some(), seconds_left: left.map(|d| d.as_secs()) })
}

// ------------------------------------------------------------------ blind

/// A value as a script reads it: on or off is true or false, a level is its number. A test only holds switches and
/// levels (`Change::problem` refuses the rest), so anything else is null, never a translated word.
fn plain(v: Value) -> serde_json::Value {
    match v {
        Value::On(b) => serde_json::Value::Bool(b),
        Value::Level(n) => n.into(),
        _ => serde_json::Value::Null,
    }
}

#[derive(Serialize)]
struct BlindRound {
    round: usize,
    a: serde_json::Value,
    b: serde_json::Value,
    /// "a", "b" or "same"
    answer: &'static str,
    /// The value behind the answer; null for "same"
    preferred: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct BlindTally {
    first: usize,
    second: usize,
    same: usize,
}

#[derive(Serialize)]
struct Blind {
    setting: &'static str,
    first: serde_json::Value,
    second: serde_json::Value,
    was: serde_json::Value,
    rounds: Vec<BlindRound>,
    tally: BlindTally,
    /// Null when the votes could be luck, even with a lead: see `leading` and `could_be_luck`.
    winner: Option<serde_json::Value>,
    /// The value with more votes, whether or not that could be luck. Null for a tie or a test that was stopped.
    leading: Option<serde_json::Value>,
    /// True when a lead like this happens by chance alone (3 of 5 does, 5 of 5 hardly), so no preference is named.
    could_be_luck: bool,
    stopped: bool,
    kept: bool,
}

/// `blind`: what every round was, the votes and whether the winner was kept. The values are named only here, at the end.
pub fn blind(out: &crate::app::blind::Outcome) -> String {
    use crate::domain::blind::{Answer, Label};
    let rounds = out
        .rounds
        .iter()
        .enumerate()
        .map(|(i, r)| BlindRound {
            round: i + 1,
            a: plain(r.a),
            b: plain(r.b),
            answer: match r.answer {
                Answer::Prefer(Label::A) => "a",
                Answer::Prefer(Label::B) => "b",
                Answer::Same => "same",
            },
            preferred: r.preferred().map(plain),
        })
        .collect();
    line(Blind {
        setting: out.change.setting.key(),
        first: plain(out.change.first),
        second: plain(out.change.second),
        was: plain(out.was),
        rounds,
        tally: BlindTally { first: out.tally.first, second: out.tally.second, same: out.tally.same },
        winner: out.winner.map(plain),
        leading: out.leading.map(plain),
        could_be_luck: out.could_be_luck,
        stopped: out.stopped,
        kept: out.kept,
    })
}

// ------------------------------------------------------------------ compare

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct BandItem {
    hz: f64,
    before_db: f64,
    after_db: f64,
    diff_db: f64,
    wobble_db: Option<f64>,
    changed: bool,
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct Compare {
    compared: &'static str,
    before: String,
    after: String,
    before_volume: i64,
    after_volume: i64,
    summary: String,
    note: Option<String>,
    before_software: Option<String>,
    after_software: Option<String>,
    software_note: Option<String>,
    overall_db: Option<f64>,
    level_corrected: bool,
    bands_judged: usize,
    bands_too_quiet: usize,
    bands_without_wobble: usize,
    bands_in_one_file: usize,
    /// True when a few bands changed, but too few to rule out chance.
    changes_within_chance: bool,
    bands: Vec<BandItem>,
    skipped_files: Vec<String>,
}

/// `compare`: what changed between two measurements. `changed` is true only for a difference bigger
/// than the measurements' own wobble. `wobble_db` is null when a file has none to judge by.
#[cfg(feature = "measure")]
pub fn compare(c: &crate::app::compare::Compared) -> String {
    use crate::domain::compare::Which;
    let name = |c: &crate::domain::measurement::Curve| match &c.file {
        Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        None => format!("measurement {}", c.when),
    };
    let r = &c.result;
    line(Compare {
        compared: match r.which {
            Which::TrueplayOn => "trueplay_on",
            Which::RoomOnly => "room_only",
        },
        before: text(&name(&c.before)),
        after: text(&name(&c.after)),
        before_volume: c.before.vol,
        after_volume: c.after.vol,
        summary: r.summary(),
        note: r.overall_note(),
        before_software: Some(text(&c.before.software)).filter(|s| !s.is_empty()),
        after_software: Some(text(&c.after.software)).filter(|s| !s.is_empty()),
        software_note: c.software_note.clone(),
        overall_db: Some(r.overall_db).filter(|x| x.is_finite()).map(r2),
        level_corrected: r.level_corrected,
        bands_judged: r.judged,
        bands_too_quiet: r.too_quiet,
        bands_without_wobble: r.no_wobble,
        bands_in_one_file: r.only_in_one,
        changes_within_chance: r.changes_within_chance(),
        bands: r
            .bands
            .iter()
            .map(|b| BandItem {
                hz: r2(b.hz),
                before_db: r2(b.before_db),
                after_db: r2(b.after_db),
                diff_db: r2(b.diff_db),
                wobble_db: Some(b.wobble_db).filter(|w| w.is_finite()).map(r2),
                changed: b.counts,
            })
            .collect(),
        skipped_files: c.skipped.iter().map(|s| text(s)).collect(),
    })
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct SeatItem {
    name: String,
    volume: i64,
    /// The measurement file's name; null when it has none.
    file: Option<String>,
    measured_at: u64,
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct SeatRow {
    hz: f64,
    /// The level of each seat, in the order of `seats`, all on the first seat's scale (dB).
    levels_db: Vec<f64>,
    /// Some pair of seats differs here by more than the measurements' own wobble.
    differs: bool,
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct SeatWidest {
    from_hz: f64,
    to_hz: f64,
    db: f64,
    louder: String,
    quieter: String,
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct SeatsOut {
    compared: &'static str,
    seats: Vec<SeatItem>,
    /// A fixed word: differ, none_differ, cannot_judge or nothing_in_common.
    result: &'static str,
    /// The sentence a person reads; follows the language.
    summary: String,
    notes: Vec<String>,
    widest: Option<SeatWidest>,
    bands_too_quiet: usize,
    different_microphones: bool,
    different_software: bool,
    /// Seats left out because they were measured in another room.
    seats_in_other_room: usize,
    bands: Vec<SeatRow>,
    skipped_files: Vec<String>,
}

/// `seats`: the newest measurement of every seat, side by side. `widest` is null when no pair of seats differs by more
/// than the measurements' own wobble. `result` is the fixed word for the verdict; `summary` and `notes` are for a person.
#[cfg(feature = "measure")]
pub fn seats(found: &crate::app::seats::Seats) -> String {
    use crate::domain::compare::Which;
    let map = &found.map;
    let said = crate::app::seats::said(map);
    line(SeatsOut {
        compared: match map.which {
            Which::TrueplayOn => "trueplay_on",
            Which::RoomOnly => "room_only",
        },
        seats: map
            .seats
            .iter()
            .map(|c| SeatItem { name: text(&c.seat), volume: c.vol, file: c.file.as_ref().and_then(|p| p.file_name()).map(|n| text(&n.to_string_lossy())), measured_at: c.when })
            .collect(),
        result: if map.nothing_in_common {
            "nothing_in_common"
        } else if map.cannot_judge {
            "cannot_judge"
        } else if map.widest.is_some() {
            "differ"
        } else {
            "none_differ"
        },
        summary: said.verdict,
        notes: said.notes,
        widest: map.widest.as_ref().map(|w| SeatWidest { from_hz: r2(w.from_hz), to_hz: r2(w.to_hz), db: r2(w.db), louder: text(&w.louder), quieter: text(&w.quieter) }),
        bands_too_quiet: map.too_quiet,
        different_microphones: map.mixed_mics,
        different_software: map.mixed_software,
        seats_in_other_room: found.other_room,
        bands: map.rows.iter().map(|r| SeatRow { hz: r2(r.hz), levels_db: r.levels.iter().map(|l| r2(*l)).collect(), differs: r.differs }).collect(),
        skipped_files: found.skipped.iter().map(|s| text(s)).collect(),
    })
}

#[cfg(feature = "measure")]
#[derive(Serialize)]
struct Suggest {
    /// A fixed word: try, flat, noisy, no_setting, at_limit, changed, old_file, room_dip, room_peak, rolloff, bright or low_rolloff.
    result: &'static str,
    message: String,
    measured_at: u64,
    /// Whole days since the measurement; null for a file with no date.
    age_days: Option<u64>,
    /// Said when the measurement is 30 days old or more: how old it is, and to measure again.
    note: Option<String>,
    setting: Option<&'static str>,
    from: Option<i64>,
    to: Option<i64>,
    hz: Option<f64>,
    from_hz: Option<f64>,
    to_hz: Option<f64>,
    db: Option<f64>,
    wobble_db: Option<f64>,
    tried: bool,
    tried_message: Option<String>,
}

/// `suggest`: what stands out in the newest measurement and one step to try. The fields about the step are null
/// when there is none. `tried` is true only when `--try` was given and the step was taken.
#[cfg(feature = "measure")]
pub fn suggest(o: &crate::app::suggest::Outcome) -> String {
    use crate::domain::suggest::Verdict;
    let v = &o.suggested.verdict;
    let s = match v {
        Verdict::Try(s) => Some(s),
        _ => None,
    };
    line(Suggest {
        result: v.code(),
        message: text(&v.say()),
        measured_at: o.suggested.when,
        age_days: o.suggested.age_days,
        note: o.suggested.age_days.and_then(|d| crate::domain::suggest::age_note_for(v, d, crate::domain::suggest::Surface::Command)).map(|n| text(&n)),
        setting: s.map(|s| s.setting.key()),
        from: s.map(|s| s.from),
        to: s.map(|s| s.to),
        hz: s.map(|s| r2(s.hz)),
        from_hz: s.map(|s| r2(s.from_hz)),
        to_hz: s.map(|s| r2(s.to_hz)),
        db: s.map(|s| r2(s.db)),
        wobble_db: s.map(|s| r2(s.wobble_db)),
        tried: o.tried.is_some(),
        tried_message: o.tried.as_deref().map(|done| text(&crate::app::suggest::tried_text(done))),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_line_in_messages_split_after_their_first_sentence() {
        use crate::i18n::msg;
        for text in [
            msg!("line-in-refused", room = "Den", why = "The speaker said no to that source right now."),
            msg!("line-in-not-started-playing", room = "Den", why = "no"),
            msg!("line-in-not-started-stuck", room = "Den", why = "no"),
        ] {
            let (first, advice) = super::split_advice(&text);
            assert!(first.starts_with("Den ") && first.ends_with('.') && !first.contains("Try again") && !first.contains("The speaker said"), "{first}");
            assert!(advice.contains("The speaker said:"), "{advice}");
        }
    }

    use super::*;
    use crate::app::fakes::{FakeNet, FakeSpeaker, MemStore};
    use crate::app::ports::{Speaker, Store};
    use crate::app::{alarms, auto, connect, control, favourites, grouping, playback, sleep};
    use crate::domain::alarm::{Alarm, Recurrence, TimeOfDay};
    use crate::domain::library::Kind;

    #[cfg(feature = "measure")]
    fn seat_curve(name: &str, when: u64, bump_db: f64) -> crate::domain::measurement::Curve {
        use crate::domain::measurement::{Band, Curve};
        let band = |hz: f64, level: f64| {
            let raw = level - 10.0 * (hz / 1000.0).log10();
            Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.4, snr_db: 20.0 }
        };
        let bands = [(63.0, 0.0), (100.0, 0.0), (200.0, bump_db), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
        Curve { bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(), offset_db: 0.0, pairs: 3, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), software: String::new(), room: "R".into(), seat: name.into(), dials: Vec::new(), file: None }
    }

    #[cfg(feature = "measure")]
    #[test]
    fn the_seats_have_their_fixed_words_and_numbers() {
        use crate::app::ports::CurveStore;
        use crate::domain::compare::Which;
        let store = MemStore::default();
        store.save_curve(&seat_curve("Desk", 1, 0.0)).unwrap();
        store.save_curve(&seat_curve("Sofa", 2, 6.0)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&seats(&crate::app::seats::seats(&store, Which::TrueplayOn).unwrap())).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!((v["compared"].as_str(), v["result"].as_str()), (Some("trueplay_on"), Some("differ")));
        assert_eq!(v["seats"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Desk", "Sofa"]);
        assert_eq!(v["seats"][1]["volume"], 12);
        assert_eq!((v["widest"]["louder"].as_str(), v["widest"]["quieter"].as_str()), (Some("Sofa"), Some("Desk")));
        assert!(v["widest"]["db"].as_f64().unwrap() > 1.0);
        assert_eq!(v["bands"].as_array().unwrap().len(), 6);
        assert_eq!(v["bands"][0]["levels_db"].as_array().unwrap().len(), 2);
        assert!(v["bands"].as_array().unwrap().iter().any(|b| b["differs"] == true));
        assert_eq!((v["different_microphones"].as_bool(), v["seats_in_other_room"].as_u64()), (Some(false), Some(0)));
        // seats that match say so, with no widest gap
        let same = MemStore::default();
        same.save_curve(&seat_curve("Desk", 1, 0.0)).unwrap();
        same.save_curve(&seat_curve("Sofa", 2, 0.0)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&seats(&crate::app::seats::seats(&same, Which::RoomOnly).unwrap())).unwrap();
        assert_eq!((v["compared"].as_str(), v["result"].as_str()), (Some("room_only"), Some("none_differ")));
        assert!(v["widest"].is_null());
    }

    #[cfg(feature = "measure")]
    #[test]
    fn a_suggestion_has_its_fields_and_the_others_have_nulls() {
        use crate::app::suggest::{run, Outcome};
        use crate::domain::measurement::{band_centres, Band, Curve};
        use crate::app::ports::CurveStore;
        let store = MemStore::default();
        let sp = FakeSpeaker::new();
        sp.edit(|s| {
            s.trueplay = crate::domain::Trueplay::On;
            s.sub = 2;
        });
        let save = |bass_db: f64, when: u64| {
            let bands = band_centres(48_000)
                .into_iter()
                .map(|hz| {
                    let raw = (if hz < 90.0 { bass_db } else { 0.0 }) - 10.0 * (hz / 1000.0).log10();
                    Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.2, ci_db: 0.5, snr_db: 20.0 }
                })
                .collect();
            store.save_curve(&Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), dials: crate::domain::measurement::dials_of(&sp.read().unwrap()), software: String::new(), room: "RINCON_FAKE01400".into(), seat: String::new(), file: None }).unwrap();
        };
        save(6.0, 5);
        let v: serde_json::Value = serde_json::from_str(&suggest(&run(&sp, &store, false).unwrap())).unwrap();
        assert_eq!(v["result"], "try");
        assert_eq!((v["setting"].as_str(), v["from"].as_i64(), v["to"].as_i64(), v["measured_at"].as_u64(), v["tried"].as_bool()), (Some("sub"), Some(2), Some(0), Some(5), Some(false)));
        assert!(v["message"].as_str().unwrap().contains("only a suggestion") && v["tried_message"].is_null());
        // the made-up measurement is dated 5 seconds after 1970: very old, and it says so
        assert!(v["age_days"].as_u64().unwrap() > 30 && v["note"].as_str().unwrap().contains("days old"), "{v}");
        assert!(v["hz"].is_number() && v["from_hz"].is_number() && v["to_hz"].is_number() && v["db"].is_number() && v["wobble_db"].is_number());
        assert_eq!(sp.read().unwrap().sub, 2, "asking changed nothing");
        // with --try: tried, and the line says how to undo
        let v: serde_json::Value = serde_json::from_str(&suggest(&run(&sp, &store, true).unwrap())).unwrap();
        assert_eq!(v["tried"], true);
        assert!(v["tried_message"].as_str().unwrap().contains("sonostune undo"));
        assert_eq!(sp.read().unwrap().sub, 0);
        // a flat measurement: no step, nulls, and --try changes nothing
        sp.edit(|s| s.sub = 2);
        let flat = MemStore::default();
        flat.save_curve(&Curve { bands: band_centres(48_000).into_iter().map(|hz| Band { hz, on_db: -10.0 * (hz / 1000.0).log10(), off_db: 0.0, diff_db: 0.0, null_db: 0.2, ci_db: 0.5, snr_db: 20.0 }).collect(), offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: String::new(), mic_sr: 48_000, when: 1, change: crate::domain::Change::trueplay(), dials: crate::domain::measurement::dials_of(&sp.read().unwrap()), software: String::new(), room: "RINCON_FAKE01400".into(), seat: String::new(), file: None }).unwrap();
        let o: Outcome = run(&sp, &flat, true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&suggest(&o)).unwrap();
        assert_eq!(v["result"], "flat");
        assert!(v["setting"].is_null() && v["to"].is_null() && v["db"].is_null());
        assert_eq!(v["tried"], false);
        assert_eq!(sp.read().unwrap().sub, 2);
    }

    /// Every kind of change, the line it gives, and the fields docs/scripts.md documents for it: no more, no less.
    #[test]
    fn each_kind_of_change_gives_one_line_with_the_documented_fields() {
        use crate::app::events::Change;
        use crate::domain::AudioFormat;
        let readme = include_str!("../../docs/scripts.md");
        let all: Vec<(Change, &str, &[&str])> = vec![
            (Change::Volume(34), "volume", &["volume"]),
            (Change::Muted(true), "mute", &["muted"]),
            (Change::State(Play::Paused), "play_state", &["state"]),
            (Change::Track { title: "Song".into(), artist: "".into(), album: "A".into() }, "track", &["title", "artist", "album"]),
            (Change::Source(Source::LineIn), "source", &["source"]),
            (Change::Group(vec!["Den".into()]), "group", &["with"]),
            (Change::Format(AudioFormat(59)), "format", &["code", "name", "family"]),
            (Change::Reachable(false), "reachable", &["reachable"]),
        ];
        for (change, kind, fields) in all {
            let line = event("Living", 1_796_718_000, &change, false);
            assert!(!line.contains('\n'), "one line: {line}");
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
            keys.sort();
            let mut want: Vec<&str> = ["version", "event", "room", "at", "initial"].iter().chain(fields.iter()).copied().collect();
            want.sort();
            assert_eq!(keys, want, "{line}");
            assert_eq!((v["version"].as_i64(), v["event"].as_str(), v["room"].as_str(), v["at"].as_u64(), v["initial"].as_bool()), (Some(1), Some(kind), Some("Living"), Some(1_796_718_000), Some(false)));
            // the docs/scripts.md row for this kind names exactly these fields
            let row = readme.lines().find(|l| l.starts_with(&format!("| `{kind}` |"))).unwrap_or_else(|| panic!("docs/scripts.md has no row for {kind}"));
            for f in fields {
                assert!(row.contains(&format!("`{f}`")), "docs/scripts.md row for {kind} doesn't name {f}: {row}");
            }
        }
    }

    #[test]
    fn an_initial_line_says_so_and_a_change_does_not() {
        use crate::app::events::Change;
        let v = |initial| -> serde_json::Value { serde_json::from_str(&event("Living", 1, &Change::Volume(3), initial)).unwrap() };
        assert_eq!(v(true)["initial"], true);
        assert_eq!(v(false)["initial"], false);
    }

    #[test]
    fn a_change_line_has_the_values_and_cleans_text() {
        use crate::app::events::Change;
        let v = |c: Change| -> serde_json::Value { serde_json::from_str(&event("Li\u{202e}ving", 5, &c, false)).unwrap() };
        let t = v(Change::Track { title: "So\u{1b}ng".into(), artist: "".into(), album: "".into() });
        assert_eq!((t["title"].as_str(), t["artist"].is_null(), t["album"].is_null(), t["room"].as_str()), (Some("Song"), true, true, Some("Living")));
        assert_eq!(v(Change::State(Play::Busy))["state"], "starting");
        assert_eq!(v(Change::Group(vec![]))["with"], serde_json::json!([]));
        let f = v(Change::Format(crate::domain::AudioFormat(61)));
        assert_eq!((f["code"].as_i64(), f["family"].as_str()), (Some(61), Some("atmos")));
        assert_eq!(v(Change::Source(Source::Following("RINCON_1".into())))["source"], "other_room");
        assert!(!event("Living", 1, &Change::Source(Source::Following("RINCON_SECRET".into())), false).contains("RINCON"), "no room id in the line");
    }

    /// The shape every failure has, whatever went wrong: these three fields, all with words in them, and a code from the closed set.
    fn assert_error_object(line: &str) -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"));
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["error", "version"], "{line}");
        assert_eq!(v["version"], 1);
        let e = v["error"].as_object().unwrap();
        assert_eq!(e.keys().collect::<Vec<_>>(), ["code", "message", "what_to_do"], "{line}");
        assert!(Code::ALL.iter().any(|c| c.word() == e["code"].as_str().unwrap()), "unknown code: {line}");
        for k in ["code", "message", "what_to_do"] {
            assert!(!e[k].as_str().unwrap().trim().is_empty(), "{k} is empty: {line}");
        }
        v
    }

    #[test]
    fn a_speaker_with_upnp_off_is_its_own_error_code_with_the_way_to_fix_it() {
        let net = FakeNet::with_upnp_off(vec![crate::domain::Player::new("192.0.2.49", "RINCON_FAKE", "Living Room")]);
        let store = MemStore::default();
        let sp = FakeSpeaker::new();
        sp.upnp_off(true);
        let errors: Vec<Box<dyn std::error::Error + Send + Sync>> =
            vec![connect::connect(&net, &store, None).unwrap_err(), connect::connect(&net, &store, Some("192.0.2.49")).unwrap_err(), sp.read().unwrap_err()];
        for e in errors {
            let v = assert_error_object(&error_from(crate::app::coded::code_of(&*e), &e.to_string()));
            assert_eq!(v["error"]["code"], "upnp_off");
            assert!(v["error"]["message"].as_str().unwrap().contains("found") && v["error"]["message"].as_str().unwrap().contains("UPnP"), "{v}");
            assert!(v["error"]["what_to_do"].as_str().unwrap().contains("Sonos app"), "{v}");
            assert_ne!(v["error"]["code"], "no_speaker");
        }
    }

    #[test]
    fn a_failure_is_an_object_with_a_message_and_what_to_do() {
        assert_eq!(
            error(Code::Failed, "The speaker is asleep.", "Wake it up."),
            r#"{"version":1,"error":{"message":"The speaker is asleep.","what_to_do":"Wake it up.","code":"failed"}}"#
        );
    }

    #[test]
    fn a_message_is_split_after_its_first_sentence() {
        assert_eq!(
            error_from(Code::Failed, r#"Couldn't read "x" as a time. Use seconds (83) or minutes and seconds (1:23)."#),
            r#"{"version":1,"error":{"message":"Couldn't read \"x\" as a time.","what_to_do":"Use seconds (83) or minutes and seconds (1:23).","code":"failed"}}"#
        );
        // one sentence says it for both
        assert_eq!(
            error_from(Code::Failed, "--secs takes 3 to 60 seconds"),
            r#"{"version":1,"error":{"message":"--secs takes 3 to 60 seconds","what_to_do":"--secs takes 3 to 60 seconds","code":"failed"}}"#
        );
        // an address is not the end of a sentence
        assert_eq!(
            error_from(Code::Failed, "Type 192.168.1.20 and try again"),
            r#"{"version":1,"error":{"message":"Type 192.168.1.20 and try again","what_to_do":"Type 192.168.1.20 and try again","code":"failed"}}"#
        );
        // a list after the first sentence is what to do
        let v: serde_json::Value = serde_json::from_str(&error_from(Code::NoSpeaker, &connect::not_found_text())).unwrap();
        assert_eq!(v["error"]["message"], "We could not find a Sonos speaker on this network.");
        assert!(v["error"]["what_to_do"].as_str().unwrap().starts_with("* Is the speaker plugged in and on?"));
    }

    #[test]
    fn a_full_stop_in_a_quoted_name_does_not_end_the_message() {
        let (first, rest) = split_advice(r#"Track 2 is "Mr. Blue Sky", not "St. Elmo", so nothing was changed. Run sonostune queue to look again."#);
        assert_eq!((first.as_str(), rest.as_str()), (r#"Track 2 is "Mr. Blue Sky", not "St. Elmo", so nothing was changed."#, "Run sonostune queue to look again."));
        // a name with one quote of its own still leaves a message and an advice
        let (first, rest) = split_advice(r#"Track 2 is "12" Mix", so nothing was changed. Look again."#);
        assert_eq!((first.as_str(), rest.as_str()), (r#"Track 2 is "12" Mix", so nothing was changed."#, "Look again."));
    }

    #[test]
    fn a_second_sentence_that_starts_with_the_program_name_is_still_the_advice() {
        let v: serde_json::Value = serde_json::from_str(&error_from(Code::NoSuchProfile, "There is no saved profile called 'nothing', so nothing was removed. sonostune profiles lists the ones you saved.")).unwrap();
        assert_eq!(v["error"]["message"], "There is no saved profile called 'nothing', so nothing was removed.");
        assert_eq!(v["error"]["what_to_do"], "sonostune profiles lists the ones you saved.");
        // Dutch: the same cut, at the first full stop followed by a capital
        let (first, rest) = split_advice("Er is geen profiel met die naam. Kies een andere naam, bijvoorbeeld: film.");
        assert_eq!((first.as_str(), rest.as_str()), ("Er is geen profiel met die naam.", "Kies een andere naam, bijvoorbeeld: film."));
        let (first, rest) = split_advice("Dat lukt niet, bv. nu niet.");
        assert_eq!((first.as_str(), rest.as_str()), ("Dat lukt niet, bv. nu niet.", "Dat lukt niet, bv. nu niet."), "an abbreviation does not end the sentence");
        // a lower case word that is not the program's name is still no start of a sentence
        let (first, rest) = split_advice("Use a time, e.g. this one or that one.");
        assert_eq!((first.as_str(), rest.as_str()), ("Use a time, e.g. this one or that one.", "Use a time, e.g. this one or that one."));
    }

    #[test]
    fn every_error_a_command_can_give_comes_out_as_the_error_object() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let mut said: Vec<String> = Vec::new();
        let mut fail = |e: Box<dyn std::error::Error + Send + Sync>| said.push(error_from(crate::app::coded::code_of(&*e), &e.to_string()));

        // no speaker, and a room that isn't there
        fail(connect::connect(&FakeNet::new(vec![]), &store, None).unwrap_err());
        fail(connect::connect(&FakeNet::new(vec![sp.player().clone()]), &store, Some("Nowhere")).unwrap_err());
        // the speaker says no, or can't be reached
        sp.refuse_sleep(true);
        fail(sleep::remaining(&sp).unwrap_err());
        fail(sleep::set(&sp, None).unwrap_err());
        sp.refuse_sleep(false);
        sp.refuse_alarms(true);
        fail(alarms::list(&sp, sp.player()).unwrap_err());
        sp.refuse_alarms(false);
        sp.refuse_library(true);
        fail(favourites::favourites(&sp).unwrap_err());
        fail(favourites::playlists(&sp).unwrap_err());
        sp.refuse_library(false);
        sp.fail_buttons(true);
        fail(playback::act_with(&sp, None, &|| Vec::new(), playback::Action::Pause).unwrap_err());
        sp.fail_buttons(false);
        sp.fail_all_writes(true);
        fail(control::change(&sp, &store, Setting::Volume, Value::Level(20), true).unwrap_err());
        sp.fail_all_writes(false);
        // what was typed
        fail(Setting::Volume.parse("loud").unwrap_err().into());
        fail(control::apply_profile(&sp, &store, "nope").unwrap_err());
        fail(auto::remove(&store, "9").unwrap_err());
        fail(auto::add(&store, &["radio", "late"]).unwrap_err());
        fail(grouping::group(&sp, &[], "Kitchen").unwrap_err());
        sp.fail_queue_size(true);
        fail(crate::app::queue_edit::read(&sp).unwrap_err());
        sp.fail_queue_size(false);
        fail(crate::domain::sleep::parse("soon").unwrap_err().into());
        fail(TimeOfDay::parse_typed("25:00").unwrap_err().into());

        assert_eq!(said.len(), 17, "one error per call above");
        for line in &said {
            assert_error_object(line);
        }
    }

    #[test]
    fn a_command_line_clap_cannot_read_is_an_error_object_too() {
        use clap::Parser;
        for args in [&["sonostune", "--json", "bogus"][..], &["sonostune", "--json", "volume", "1", "2"], &["sonostune", "--json", "--room"]] {
            let e = crate::ui::cli::Cli::try_parse_from(args).err().unwrap();
            let v = assert_error_object(&usage_error(&e.to_string()));
            assert!(!v["error"]["message"].as_str().unwrap().starts_with("error:"), "{v}");
        }
        assert_eq!(
            usage_error("error: unrecognized subcommand 'bogus'\n\nUsage: sonostune [OPTIONS] [COMMAND]"),
            r#"{"version":1,"error":{"message":"unrecognized subcommand 'bogus'","what_to_do":"Run sonostune --help to see the commands, or sonostune COMMAND --help for one of them.","code":"usage"}}"#
        );
    }

    #[test]
    fn commands_that_keep_running_are_refused_by_name() {
        let v = assert_error_object(&not_for_json("play"));
        assert_eq!(v["error"]["message"], "--json doesn't work with play.");
        assert!(v["error"]["what_to_do"].as_str().unwrap().starts_with("play keeps running or asks questions, so run it without --json."));
    }

    #[test]
    fn a_change_says_ok_with_the_same_sentence_as_the_plain_output() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        let said = control::change(&sp, &store, Setting::Volume, Value::Level(20), true).unwrap();
        assert_eq!(ok(&said), format!(r#"{{"version":1,"ok":true,"message":{}}}"#, serde_json::to_string(&said).unwrap()));
        assert_eq!(ok("sleep timer off on Fake Room"), r#"{"version":1,"ok":true,"message":"sleep timer off on Fake Room"}"#);
    }

    #[test]
    fn a_volume_change_in_a_group_lists_the_group_and_each_room() {
        let (kitchen, den) = (Player { address: "192.0.2.7".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() }, Player { address: "192.0.2.8".into(), uuid: "RINCON_D".into(), room: "Den".into() });
        let l = Levels { group: 25, rooms: vec![(kitchen, 20), (den, 30)], fixed: Vec::new() };
        assert_eq!(
            ok_in_group("volume -> 25 for the whole group", &l),
            r#"{"version":1,"ok":true,"message":"volume -> 25 for the whole group","group_volume":25,"rooms":[{"room":"Kitchen","uuid":"RINCON_K","volume":20},{"room":"Den","uuid":"RINCON_D","volume":30}]}"#
        );
        let st = State { volume: 20, ..Default::default() };
        assert_eq!(
            volume_in_group(&st, &l),
            r#"{"version":1,"setting":"volume","available":true,"value":20,"message":null,"group_volume":25,"rooms":[{"room":"Kitchen","uuid":"RINCON_K","volume":20},{"room":"Den","uuid":"RINCON_D","volume":30}]}"#
        );
    }

    #[test]
    fn group_here_lists_who_joined_who_was_left_out_and_who_failed() {
        use crate::app::gather::{Gathered, Why};
        let r = Gathered {
            lead: "Den".into(),
            joined: vec!["Kitchen".into()],
            already: vec!["Hall".into()],
            left_out: vec![("Bath".into(), Why::Playing), ("Shed".into(), Why::LeadsOthers), ("Loft".into(), Why::Session)],
            failed: vec![("Garage".into(), "no".into())],
            tv_off: vec!["Kitchen".into()],
            group: Some(vec!["Den".into(), "Hall".into(), "Kitchen".into()]),
            ..Gathered::default()
        };
        let v: serde_json::Value = serde_json::from_str(&gathered(&r)).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["lead"], "Den");
        assert_eq!(v["joined"], serde_json::json!(["Kitchen"]));
        assert_eq!(v["already"], serde_json::json!(["Hall"]));
        assert_eq!(v["left_out"], serde_json::json!([{"room": "Bath", "reason": "playing"}, {"room": "Shed", "reason": "leads_others"}, {"room": "Loft", "reason": "app_session"}]));
        assert_eq!(v["failed"], serde_json::json!(["Garage"]));
        assert_eq!(v["unsure"], serde_json::json!([]));
        assert_eq!(v["not_tried"], serde_json::json!([]));
        assert_eq!(v["tv_off"], serde_json::json!(["Kitchen"]));
        assert_eq!(v["group"], serde_json::json!(["Den", "Hall", "Kitchen"]));
        assert!(v["message"].as_str().unwrap().contains("Kitchen joined Den."));
        // a group that could not be read is null, not a short list
        let v: serde_json::Value = serde_json::from_str(&gathered(&Gathered { lead: "Den".into(), ..Gathered::default() })).unwrap();
        assert!(v["group"].is_null() && v["ok"] == true);
    }

    #[test]
    fn ungroup_all_lists_who_left_and_who_stays() {
        use crate::app::gather::Dissolved;
        let r = Dissolved { lead: "Den".into(), left: vec!["Kitchen".into()], busy: vec!["Bath".into()], cut_short: vec!["Loft".into()], not_tried: vec!["Hall".into()], group: Some(vec!["Den".into(), "Bath".into()]), ..Dissolved::default() };
        let v: serde_json::Value = serde_json::from_str(&dissolved(&r)).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["ungrouped"], serde_json::json!(["Kitchen"]));
        assert_eq!(v["busy"], serde_json::json!(["Bath"]));
        assert_eq!(v["cut_short"], serde_json::json!(["Loft"]));
        assert_eq!(v["not_tried"], serde_json::json!(["Hall"]));
        assert_eq!(v["group"], serde_json::json!(["Den", "Bath"]));
        assert_eq!(v["lead"], "Den");
    }

    #[test]
    fn pause_everywhere_lists_what_happened_to_each_room() {
        use crate::app::pause_all::{Report, Why};
        let r = Report {
            done: vec!["Kitchen".into()],
            left: vec![("Den".into(), Why::Tv), ("Shed".into(), Why::NoPause)],
            failed: vec!["Hall: nope".into()],
            ..Report::default()
        };
        let v: serde_json::Value = serde_json::from_str(&everywhere(&r)).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["ok"], false, "a failed room makes it not ok");
        assert_eq!(v["paused"], serde_json::json!(["Kitchen"]));
        assert_eq!(v["resumed"], serde_json::json!([]));
        assert_eq!(v["left"], serde_json::json!([{"room": "Den", "reason": "tv"}, {"room": "Shed", "reason": "no_pause"}]));
        assert_eq!(v["forgotten"], serde_json::json!([]));
        assert_eq!(v["failed"], serde_json::json!(["Hall: nope"]));
        assert!(v["message"].as_str().unwrap().contains("Kitchen"));
    }

    #[test]
    fn resume_everywhere_lists_resumed_and_forgotten_rooms_and_rooms_left_alone_are_ok() {
        use crate::app::pause_all::Report;
        let r = Report { done: vec!["Kitchen".into()], forgotten: vec!["Den".into()], resuming: true, ..Report::default() };
        let v: serde_json::Value = serde_json::from_str(&everywhere(&r)).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["resumed"], serde_json::json!(["Kitchen"]));
        assert_eq!(v["paused"], serde_json::json!([]));
        assert_eq!(v["forgotten"], serde_json::json!(["Den"]));
    }

    #[test]
    fn rooms_mark_the_one_in_use_and_the_pinned_ones_in_the_order_given() {
        let kitchen = Player { address: "192.0.2.7".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() };
        let den = Player { address: "192.0.2.8".into(), uuid: "RINCON_D".into(), room: "Den\x1b[2J".into() };
        assert_eq!(
            rooms(&[Listed { player: kitchen.clone(), pinned: true }, Listed { player: den.clone(), pinned: false }], Some("RINCON_D"), &[]),
            r#"{"version":1,"rooms":[{"room":"Kitchen","address":"192.0.2.7","uuid":"RINCON_K","in_use":false,"pinned":true},{"room":"Den[2J","address":"192.0.2.8","uuid":"RINCON_D","in_use":true,"pinned":false}]}"#
        );
        assert_eq!(rooms(&[Listed { player: kitchen, pinned: false }], None, &[]), r#"{"version":1,"rooms":[{"room":"Kitchen","address":"192.0.2.7","uuid":"RINCON_K","in_use":false,"pinned":false}]}"#);
    }

    #[test]
    fn status_has_every_field_and_null_for_what_the_speaker_lacks() {
        let sp = FakeSpeaker::new();
        assert_eq!(
            status(sp.player(), &sp.read().unwrap()),
            r#"{"version":1,"room":"Fake Room","address":"192.0.2.49","volume":12,"muted":false,"bass":1,"treble":0,"sub":4,"surround":0,"height":2,"loudness":true,"night_sound":false,"speech_enhancement":"off","surrounds_on":true,"music_surround_mode":"ambient","music_surround":0,"audio_delay":0,"left_rear_distance":null,"right_rear_distance":null,"sub_crossover_hz":null,"status_light":false,"touch_lock":false,"trueplay":"on","tv_input":{"code":0,"name":"No input connected","family":"silent"},"atmos_why":null,"transport":"playing","now_playing":"TV"}"#
        );
        sp.edit(|s| {
            s.caps = Capabilities { sub: false, surrounds: false, height: false, tv: false, line_in: true, fixed_volume: false };
            s.mute = true;
            s.light = None;
            s.lock = None;
            s.trueplay = Trueplay::NotTuned;
            s.transport = String::new();
            s.now = String::new();
            s.volume = 0;
        });
        assert_eq!(
            status(sp.player(), &sp.read().unwrap()),
            r#"{"version":1,"room":"Fake Room","address":"192.0.2.49","volume":0,"muted":true,"bass":1,"treble":0,"sub":null,"surround":null,"height":null,"loudness":true,"night_sound":null,"speech_enhancement":null,"surrounds_on":null,"music_surround_mode":null,"music_surround":null,"audio_delay":null,"left_rear_distance":null,"right_rear_distance":null,"sub_crossover_hz":null,"status_light":null,"touch_lock":null,"trueplay":"not_tuned","tv_input":null,"atmos_why":null,"transport":null,"now_playing":null}"#
        );
    }

    #[test]
    fn the_battery_is_in_status_and_rooms_only_for_a_speaker_that_can_have_one() {
        use crate::domain::battery::{Battery, Power, Reading};
        let sp = FakeSpeaker::new();
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
        assert!(v.get("battery").is_none(), "no battery, no field");
        for (reading, want) in [
            (Reading::Level(Battery { percent: 64, power: Power::OnBattery }), serde_json::json!({"percent": 64, "charging": false})),
            (Reading::Level(Battery { percent: 100, power: Power::Charging }), serde_json::json!({"percent": 100, "charging": true})),
            (Reading::Level(Battery { percent: 0, power: Power::Unknown }), serde_json::json!({"percent": 0, "charging": null})),
            (Reading::Unreadable, serde_json::json!({"percent": null, "charging": null})),
        ] {
            let sp = FakeSpeaker::new().with_battery(reading);
            let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
            assert_eq!(v["battery"], want);
        }
        let kitchen = Player { address: "192.0.2.7".into(), uuid: "RINCON_K".into(), room: "Kitchen".into() };
        let den = Player { address: "192.0.2.8".into(), uuid: "RINCON_D".into(), room: "Den".into() };
        let listed = [Listed { player: kitchen, pinned: false }, Listed { player: den, pinned: false }];
        let v: serde_json::Value = serde_json::from_str(&rooms(&listed, None, &[Reading::Absent, Reading::Level(Battery { percent: 5, power: Power::OnBattery })])).unwrap();
        assert!(v["rooms"][0].get("battery").is_none());
        assert_eq!(v["rooms"][1]["battery"], serde_json::json!({"percent": 5, "charging": false}));
    }

    #[test]
    fn the_tv_format_has_a_family_a_script_can_test() {
        let sp = FakeSpeaker::new();
        for (code, family) in [(59, "atmos"), (84934714, "dolby"), (33554434, "pcm"), (21, "silent"), (999, "other")] {
            sp.edit(|s| s.format = crate::domain::AudioFormat(code));
            let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
            assert_eq!(v["tv_input"]["family"], family);
            assert_eq!(v["tv_input"]["code"], code);
        }
    }

    #[test]
    fn atmos_why_is_there_only_for_a_lesser_format_on_a_speaker_that_plays_atmos() {
        let sp = FakeSpeaker::new();
        let why = |code: i64| {
            sp.edit(|s| s.format = crate::domain::AudioFormat(code));
            let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
            v["atmos_why"].clone()
        };
        for code in [2, 33554434, 84934658, 7, 84934714, 84934721] {
            let w = why(code);
            assert!(w["summary"].as_str().is_some_and(|s| !s.is_empty()), "{code}");
            assert!(w["causes"].as_array().is_some_and(|c| c.len() >= 3 && c.iter().all(|x| x.is_string())), "{code}");
        }
        for code in [59, 61, 63, 0, 21, 22, 999] {
            assert!(why(code).is_null(), "{code}");
        }
        // a speaker without height speakers never gets one, whatever the TV sends
        let plain = FakeSpeaker::new().without_height();
        plain.edit(|s| s.format = crate::domain::AudioFormat(2));
        let v: serde_json::Value = serde_json::from_str(&status(plain.player(), &plain.read().unwrap())).unwrap();
        assert!(v["atmos_why"].is_null());
        // nor when we can't tell, nor when the speaker plays something other than the TV
        let unsure = FakeSpeaker::new().without_height().with_model("");
        unsure.edit(|s| s.format = crate::domain::AudioFormat(2));
        let v: serde_json::Value = serde_json::from_str(&status(unsure.player(), &unsure.read().unwrap())).unwrap();
        assert!(v["atmos_why"].is_null());
        sp.edit(|s| (s.format, s.now, s.now_is_tv) = (crate::domain::AudioFormat(2), "Artist · Song".into(), false));
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
        assert!(v["atmos_why"].is_null());
    }

    #[test]
    fn speech_that_is_off_says_off_without_the_level_the_speaker_keeps() {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.speech = crate::domain::Speech::OffAt(4));
        let st = sp.read().unwrap();
        assert!(setting(Setting::Speech, &st).contains(r#""value":"off""#), "{}", setting(Setting::Speech, &st));
        let said = status(sp.player(), &st);
        assert!(said.contains(r#""speech_enhancement":"off""#) && !said.contains("off:"), "{said}");
    }

    #[test]
    fn one_setting_is_a_value_or_a_reason() {
        let sp = FakeSpeaker::new();
        let st = sp.read().unwrap();
        assert_eq!(setting(Setting::Volume, &st), r#"{"version":1,"setting":"volume","available":true,"value":12,"message":null}"#);
        assert_eq!(setting(Setting::Sub, &st), r#"{"version":1,"setting":"sub","available":true,"value":4,"message":null}"#);
        assert_eq!(setting(Setting::Loudness, &st), r#"{"version":1,"setting":"loudness","available":true,"value":true,"message":null}"#);
        assert_eq!(setting(Setting::Trueplay, &st), r#"{"version":1,"setting":"trueplay","available":true,"value":true,"message":null}"#);
        assert_eq!(setting(Setting::Speech, &st), r#"{"version":1,"setting":"speech_enhancement","available":true,"value":"off","message":null}"#);
        sp.edit(|s| {
            s.caps.sub = false;
            s.light = None;
        });
        let st = sp.read().unwrap();
        let no_sub = serde_json::to_string(&st.missing(Setting::Sub).unwrap()).unwrap();
        assert_eq!(setting(Setting::Sub, &st), format!(r#"{{"version":1,"setting":"sub","available":false,"value":null,"message":{no_sub}}}"#));
        assert_eq!(setting(Setting::Light, &st), r#"{"version":1,"setting":"status_light","available":true,"value":null,"message":"The speaker doesn't say."}"#);
    }

    #[test]
    fn the_home_theatre_settings_are_in_the_status_and_answer_one_by_one() {
        let sp = FakeSpeaker::new().amp();
        sp.edit(|s| (s.music_mode, s.audio_delay) = (Some(crate::domain::setting::MusicMode::Full), Some(3)));
        let st = sp.read().unwrap();
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &st)).unwrap();
        assert_eq!((&v["surrounds_on"], &v["music_surround_mode"], &v["music_surround"], &v["audio_delay"], &v["sub_crossover_hz"]), (&true.into(), &"full".into(), &0.into(), &3.into(), &80.into()));
        assert_eq!(setting(Setting::MusicMode, &st), r#"{"version":1,"setting":"music_surround_mode","available":true,"value":"full","message":null}"#);
        assert_eq!(setting(Setting::Crossover, &st), r#"{"version":1,"setting":"sub_crossover_hz","available":true,"value":80,"message":null}"#);
        // a speaker that is not an Amp has no crossover, and a script is told why
        let plain = FakeSpeaker::new().without_surrounds_or_sub();
        let st = plain.read().unwrap();
        let out: serde_json::Value = serde_json::from_str(&setting(Setting::Crossover, &st)).unwrap();
        assert_eq!(out["available"], false);
        assert!(out["message"].as_str().unwrap().contains("Sonos Amp"));
        let out: serde_json::Value = serde_json::from_str(&setting(Setting::MusicSurround, &st)).unwrap();
        assert_eq!(out["available"], false);
        assert!(out["message"].as_str().unwrap().contains("no surround speakers"));
        let v: serde_json::Value = serde_json::from_str(&status(plain.player(), &st)).unwrap();
        assert!(v["surrounds_on"].is_null() && v["music_surround"].is_null() && v["sub_crossover_hz"].is_null());
        assert_eq!(v["audio_delay"], 0, "it is still a soundbar with a TV input");
    }

    #[test]
    fn the_rear_distances_are_words_and_null_when_the_bar_did_not_say() {
        let sp = FakeSpeaker::new();
        let st = sp.read().unwrap();
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &st)).unwrap();
        assert!(v["left_rear_distance"].is_null() && v["right_rear_distance"].is_null());
        let out: serde_json::Value = serde_json::from_str(&setting(Setting::LeftRearDistance, &st)).unwrap();
        assert_eq!((&out["setting"], &out["available"], &out["value"]), (&"left_rear_distance".into(), &false.into(), &serde_json::Value::Null));
        assert!(out["message"].as_str().unwrap().contains("did not give a usable value"), "{out}");
        let sp = FakeSpeaker::new().with_rear_distances(crate::domain::setting::Distance::Far, crate::domain::setting::Distance::Near);
        let st = sp.read().unwrap();
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &st)).unwrap();
        assert_eq!((&v["left_rear_distance"], &v["right_rear_distance"]), (&"far".into(), &"near".into()));
        assert_eq!(setting(Setting::RightRearDistance, &st), r#"{"version":1,"setting":"right_rear_distance","available":true,"value":"near","message":null}"#);
        // a bar without rear speakers shows neither, even if a value is left in the state
        sp.edit(|s| s.caps.surrounds = false);
        let v: serde_json::Value = serde_json::from_str(&status(sp.player(), &sp.read().unwrap())).unwrap();
        assert!(v["left_rear_distance"].is_null() && v["right_rear_distance"].is_null());
    }

    #[test]
    fn every_setting_has_its_own_name() {
        let mut names: Vec<&str> = Setting::ALL.iter().map(|s| setting_name(*s)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Setting::ALL.len());
        assert!(names.iter().all(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '_')));
    }

    #[test]
    fn now_gives_seconds_and_null_for_what_the_source_lacks() {
        let sp = FakeSpeaker::new();
        assert_eq!(
            now(sp.player(), &playback::now(&sp, None).unwrap()),
            r#"{"version":1,"room":"Fake Room","address":"192.0.2.49","source":"tv","state":"playing","title":null,"artist":null,"album":null,"position_s":null,"duration_s":null,"controls":{"pause":false,"next":false,"previous":false,"seek":false},"art":null}"#
        );
        sp.set_now(NowPlaying {
            title: "Song".into(),
            artist: "Band".into(),
            album: "Record".into(),
            art: Some("/getaa?u=1".into()),
            state: Play::Paused,
            position: Some(Duration::from_millis(83_900)),
            duration: Some(Duration::from_secs(200)),
            ..Default::default()
        }
        .with_source(Source::Queue));
        assert_eq!(
            now(sp.player(), &playback::now(&sp, None).unwrap()),
            r#"{"version":1,"room":"Fake Room","address":"192.0.2.49","source":"queue","state":"paused","title":"Song","artist":"Band","album":"Record","position_s":83,"duration_s":200,"controls":{"pause":true,"next":true,"previous":true,"seek":true},"art":"/getaa"}"#
        );
    }

    #[test]
    fn now_never_shows_the_account_serial_in_the_art() {
        let sp = FakeSpeaker::new();
        for q in ["sn=SECRET1", "u=x%3Fsid%3D9%26sn%3DSECRET1", "u=x%253Fsn%253DSECRET1", "u=x%3Bsn%3DSECRET1", "u=x%26%73n%3DSECRET1"] {
            sp.set_now(NowPlaying { art: Some(format!("http://192.0.2.49:1400/getaa?s=1&{q}")), ..Default::default() }.with_source(Source::Spotify));
            let out = now(sp.player(), &playback::now(&sp, None).unwrap());
            assert!(!out.contains("SECRET1"), "{q}: {out}");
            assert!(out.contains(r#""art":"http://192.0.2.49:1400/getaa""#), "{out}");
        }
    }

    #[test]
    fn every_source_has_a_name_a_script_can_test() {
        let all = [
            (Source::Tv, "tv"),
            (Source::LineIn, "line_in"),
            (Source::Queue, "queue"),
            (Source::Spotify, "spotify"),
            (Source::Radio, "radio"),
            (Source::File, "file"),
            (Source::Stream, "stream"),
            (Source::Following("RINCON_X".into()), "other_room"),
            (Source::Nothing, "nothing"),
        ];
        for (source, name) in all {
            assert_eq!(source_name(&source), name);
        }
        let stopped = NowPlaying::default();
        assert!(now(&Player { address: "192.0.2.1".into(), uuid: "RINCON_X".into(), room: "Den".into() }, &stopped).contains(r#""source":"nothing","state":"stopped""#));
    }

    fn entry(n: usize, title: &str, kind: Kind, service: &str) -> Entry {
        Entry { id: format!("FV:2/{n}"), title: title.into(), kind, service: service.into(), ..Default::default() }
    }

    #[test]
    fn favourites_and_playlists_are_numbered_the_way_play_takes_them() {
        let sp = FakeSpeaker::new();
        sp.put_library(favourites::FAVOURITES, vec![entry(1, "Jazz FM", Kind::Radio, "TuneIn Radio"), Entry { artist: "Band".into(), album: "Record".into(), ..entry(2, "Song", Kind::Song, "") }]);
        sp.put_library(favourites::PLAYLISTS, vec![entry(9, "Friday", Kind::Playlist, "")]);
        assert_eq!(
            super::favourites(&favourites::favourites(&sp).unwrap()),
            r#"{"version":1,"favourites":[{"number":1,"id":"FV:2/1","title":"Jazz FM","kind":"radio","artist":null,"album":null,"service":"TuneIn Radio"},{"number":2,"id":"FV:2/2","title":"Song","kind":"song","artist":"Band","album":"Record","service":null}]}"#
        );
        assert_eq!(
            super::playlists(&favourites::playlists(&sp).unwrap()),
            r#"{"version":1,"playlists":[{"number":1,"id":"FV:2/9","title":"Friday","kind":"playlist","artist":null,"album":null,"service":null}]}"#
        );
        assert_eq!(super::favourites(&[]), r#"{"version":1,"favourites":[]}"#);
        assert_eq!(super::playlists(&[]), r#"{"version":1,"playlists":[]}"#);
    }

    #[test]
    fn the_songs_in_a_playlist_have_numbers_and_say_when_it_is_only_the_first_part() {
        use crate::app::inside::{Cut, Inside, Song};
        let song = |n: usize, title: &str, artist: &str| Song { number: n, title: title.into(), artist: artist.into(), album: String::new() };
        let mut i = Inside { id: "SQ:5".into(), title: "Friday".into(), songs: vec![song(1, "Blue Monday", "New Order"), song(2, "Heroes", "")], total: Some(2), left_out: 0, more: false, cut: Cut::Limit };
        assert_eq!(
            super::inside(3, &i),
            r#"{"version":1,"playlist":{"number":3,"id":"SQ:5","title":"Friday"},"songs":[{"number":1,"title":"Blue Monday","artist":"New Order","album":null},{"number":2,"title":"Heroes","artist":null,"album":null}],"total":2,"left_out":0,"more":false}"#
        );
        i.songs.clear();
        assert!(super::inside(3, &i).contains(r#""songs":[]"#));
        i.more = true;
        assert!(super::inside(3, &i).ends_with(r#""more":true}"#));
    }

    #[test]
    fn a_total_that_is_not_known_is_null_in_json_and_a_total_that_is_known_is_a_number() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::inside::{look, MOST, WITHIN};
        use crate::domain::library::{Entry, Kind};
        let song = |n: usize| Entry { id: format!("S:{n}"), title: format!("Song {n}"), uri: format!("x-file-cifs://nas/{n}.mp3"), kind: Kind::Song, ..Default::default() };
        let pl = Entry { id: "SQ:1".into(), title: "Friday".into(), kind: Kind::Playlist, ..Default::default() };
        for (songs, with_total, want_total, want_more) in [(MOST, false, "500", "false"), (MOST + 1, false, "null", "true"), (MOST + 1, true, "501", "true"), (100, false, "100", "false"), (200, false, "200", "false")] {
            let sp = FakeSpeaker::new();
            sp.put_library("SQ:1", (1..=songs).map(song).collect());
            sp.list_at_most(100);
            sp.list_without_total(!with_total);
            let line = super::inside(1, &look(&sp, &pl, WITHIN, &|| false).unwrap());
            assert!(line.contains(&format!(r#""total":{want_total},"#)) && line.ends_with(&format!(r#""more":{want_more}}}"#)), "{songs} {with_total}: {}", &line[line.len() - 60..]);
        }
    }

    #[test]
    fn a_playlist_cut_short_by_a_later_failure_or_an_early_end_says_more_in_json() {
        use crate::app::fakes::FakeSpeaker;
        use crate::app::inside::{look, WITHIN};
        use crate::domain::library::{Entry, Kind};
        for says_no in [true, false] {
            let sp = FakeSpeaker::new();
            let song = |n: usize| Entry { id: format!("S:{n}"), title: format!("Song {n}"), uri: format!("x-file-cifs://nas/{n}.mp3"), kind: Kind::Song, ..Default::default() };
            sp.put_library("SQ:1", (1..=250).map(song).collect());
            sp.list_at_most(100);
            sp.cut_list("SQ:1", 100, says_no);
            let pl = Entry { id: "SQ:1".into(), title: "Friday".into(), kind: Kind::Playlist, ..Default::default() };
            let i = look(&sp, &pl, WITHIN, &|| false).unwrap();
            let line = super::inside(1, &i);
            assert!(line.contains(r#""total":250"#) && line.ends_with(r#""more":true}"#), "{line}");
        }
    }

    #[test]
    fn music_servers_and_their_folders_have_numbers_ids_and_the_version() {
        use crate::app::fakes::FakeMediaServer;
        use crate::app::library as music;
        use crate::domain::musicserver::{Folder, FolderKind, Track};
        let s = FakeMediaServer::new("Synology");
        s.put("0", vec![
            Node::Folder(Folder { id: "c1".into(), title: "Abbey Road".into(), kind: FolderKind::Album, count: Some(17), art: None }),
            Node::Track(Track { id: "t1".into(), title: "Come Together".into(), artist: "Beatles".into(), number: Some(1), duration: Some(Duration::from_secs(259)), ..Default::default() }),
        ]);
        assert_eq!(music_servers(&[s.info()], None), r#"{"version":1,"servers":[{"number":1,"name":"Synology","address":"192.0.2.50:8200","id":"uuid:Synology"}],"note":null}"#);
        assert_eq!(music_servers(&[], None), r#"{"version":1,"servers":[],"note":null}"#);
        let view = music::look(&s, None, None).unwrap();
        assert_eq!(
            music_listing(&s.info(), &view, None),
            r#"{"version":1,"server":{"name":"Synology","address":"192.0.2.50:8200"},"folder":{"id":"0","title":"Synology"},"items":[{"number":1,"id":"c1","title":"Abbey Road","kind":"album","artist":null,"album":null,"track_number":null,"duration_s":null,"count":17},{"number":2,"id":"t1","title":"Come Together","kind":"song","artist":"Beatles","album":null,"track_number":1,"duration_s":259,"count":null}],"total":2,"skipped":0,"elsewhere":0,"truncated":false,"search":null}"#
        );
        // a path that leads to one song: no folder, that song is the only item
        let view = music::look(&s, Some("2"), None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&music_listing(&s.info(), &view, None)).unwrap();
        assert!(v["folder"].is_null());
        assert_eq!((v["items"].as_array().unwrap().len(), v["items"][0]["title"].as_str()), (1, Some("Come Together")));
    }

    #[test]
    fn the_speakers_own_library_has_its_note_its_search_and_the_composer_kind() {
        use crate::app::library as music;
        use crate::domain::musicserver::{Folder, FolderKind};
        let server = Server { name: "Sonos library on Den".into(), address: "192.0.2.10:1400".into(), id: "sonos-library:RINCON_1".into(), control: "/c".into(), service: "s".into() };
        let v: serde_json::Value = serde_json::from_str(&music_servers(std::slice::from_ref(&server), Some("Still reading."))).unwrap();
        assert_eq!((v["servers"][0]["id"].as_str(), v["note"].as_str()), (Some("sonos-library:RINCON_1"), Some("Still reading.")));
        let view = music::View::Folder { id: "A:COMPOSER:bach".into(), title: "Composers".into(), children: music::Children { nodes: vec![Node::Folder(Folder { id: "A:COMPOSER/Bach".into(), title: "Bach".into(), kind: FolderKind::Composer, count: None, art: None })], total: 1, ..Default::default() } };
        let v: serde_json::Value = serde_json::from_str(&music_listing(&server, &view, Some("bach"))).unwrap();
        assert_eq!((v["search"].as_str(), v["items"][0]["kind"].as_str(), v["items"][0]["id"].as_str()), (Some("bach"), Some("composer"), Some("A:COMPOSER/Bach")));
    }

    #[test]
    fn the_queue_has_numbers_the_room_and_the_version() {
        let sp = FakeSpeaker::new();
        assert_eq!(queue(&crate::app::queue_edit::read(&sp).unwrap()), format!(r#"{{"version":1,"room":"Fake Room","update_id":{},"current":null,"tracks":[]}}"#, sp.queue_update_id()));
        sp.fill_queue(2);
        sp.set_queue_update_id(7);
        sp.play_from_queue_at(2);
        assert_eq!(
            queue(&crate::app::queue_edit::read(&sp).unwrap()),
            r#"{"version":1,"room":"Fake Room","update_id":7,"current":2,"tracks":[{"number":1,"title":"Old 0","artist":null,"album":null,"duration_s":null},{"number":2,"title":"Old 1","artist":null,"album":null,"duration_s":null}]}"#
        );
        let snap = Snapshot {
            room: "Kit\x1b[2Jchen".into(),
            tracks: vec![crate::domain::tracklist::TrackInfo { title: "Song".into(), artist: "Band".into(), album: "Record".into(), duration: Some(Duration::from_millis(215_700)) }, crate::domain::tracklist::TrackInfo { title: "Zero".into(), duration: Some(Duration::ZERO), ..Default::default() }],
            update_id: 3,
            current: None,
        };
        assert_eq!(
            queue(&snap),
            r#"{"version":1,"room":"Kit[2Jchen","update_id":3,"current":null,"tracks":[{"number":1,"title":"Song","artist":"Band","album":"Record","duration_s":215},{"number":2,"title":"Zero","artist":null,"album":null,"duration_s":null}]}"#
        );
    }

    #[test]
    fn an_empty_title_is_null_everywhere_never_an_empty_string() {
        let no_title = crate::domain::tracklist::TrackInfo::default();
        let snap = Snapshot { room: "Den".into(), tracks: vec![no_title], update_id: 1, current: None };
        assert_eq!(queue(&snap), r#"{"version":1,"room":"Den","update_id":1,"current":null,"tracks":[{"number":1,"title":null,"artist":null,"album":null,"duration_s":null}]}"#);
        assert!(queue(&Snapshot { tracks: vec![crate::domain::tracklist::TrackInfo { title: " \x1b ".into(), ..Default::default() }], ..snap }).contains(r#""title":null"#), "a title of only control characters is empty too");
        assert!(super::favourites(&[entry(1, "", Kind::Radio, "")]).contains(r#""title":null"#));
        assert!(super::playlists(&[entry(1, "", Kind::Playlist, "")]).contains(r#""title":null"#));
        let silent = Player { address: "192.0.2.1".into(), uuid: "RINCON_X".into(), room: "Den".into() };
        assert!(now(&silent, &NowPlaying::default()).contains(r#""title":null"#));
        assert!(now(&silent, &NowPlaying { title: "  ".into(), ..Default::default() }).contains(r#""title":null"#));
    }

    #[test]
    fn profiles_say_which_are_yours() {
        let sp = FakeSpeaker::new();
        let store = MemStore::default();
        control::save_profile(&sp, &store, "mine").unwrap();
        let v: serde_json::Value = serde_json::from_str(&profiles(&control::profiles(&store), &[])).unwrap();
        let list = v["profiles"].as_array().unwrap();
        assert_eq!(v["version"], 1);
        assert!(list.iter().any(|p| p["name"] == "film" && p["saved"] == false && p["about"] == "more sub and height for films"));
        assert!(list.iter().any(|p| p["name"] == "mine" && p["saved"] == true && p["about"].is_null()));
        // one of the four with your own sound has no description: the original's would say what it is no longer
        let v: serde_json::Value = serde_json::from_str(&profiles(&control::profiles(&store), &["film".to_string()])).unwrap();
        let list = v["profiles"].as_array().unwrap();
        assert!(list.iter().any(|p| p["name"] == "film" && p["changed"] == true && p["about"].is_null()));
        assert!(list.iter().any(|p| p["name"] == "music" && p["changed"] == false && p["about"].is_string()));
        assert_eq!(profiles(&[("mine".into(), true)], &[]), r#"{"version":1,"profiles":[{"name":"mine","saved":true,"about":null,"changed":false}]}"#);
    }

    #[test]
    fn an_alarm_that_rings_in_other_rooms_says_so_in_two_fields() {
        let sp = FakeSpeaker::new();
        let mut l = alarms::list(&sp, sp.player()).unwrap();
        let a = Alarm::new(TimeOfDay { hour: 7, minute: 0 }, &Recurrence::Weekdays, &sp.player().uuid, 20).with_linked(true);
        l.rows.push(alarms::Row { alarm: a, room: None, with: vec!["Kitchen".into(), "Office".into()], soft: None });
        let out = alarms(&l, sp.player());
        assert!(out.contains(r#""include_grouped":true,"also_in":["Kitchen","Office"]"#), "{out}");
    }

    #[test]
    fn alarms_name_the_room_and_the_time_is_the_speakers_own_clock() {
        let sp = FakeSpeaker::new();
        assert_eq!(alarms(&alarms::list(&sp, sp.player()).unwrap(), sp.player()), r#"{"version":1,"alarms":[],"unreadable":0}"#);
        alarms::add(&sp, sp.player(), TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Weekdays, 20, None).unwrap();
        sp.set_rooms(&[("RINCON_K", "Kitchen")]);
        sp.put_alarm(Alarm { id: "5".into(), enabled: false, ..Alarm::new(TimeOfDay { hour: 6, minute: 0 }, &Recurrence::Daily, "RINCON_K", 30) });
        sp.set_unreadable(2);
        assert_eq!(
            alarms(&alarms::list(&sp, sp.player()).unwrap(), sp.player()),
            concat!(
                r#"{"version":1,"alarms":["#,
                r#"{"id":"1","enabled":true,"time":"07:30","days":"Mon to Fri","recurrence":"weekdays","on_days":["mon","tue","wed","thu","fri"],"volume":20,"plays":"the Sonos chime","source":"chime","room":"Fake Room","this_room":true,"include_grouped":false,"also_in":[]},"#,
                r#"{"id":"5","enabled":false,"time":"06:00","days":"Every day","recurrence":"daily","on_days":["mon","tue","wed","thu","fri","sat","sun"],"volume":30,"plays":"the Sonos chime","source":"chime","room":"Kitchen","this_room":false,"include_grouped":false,"also_in":[]}"#,
                r#"],"unreadable":2}"#
            )
        );
    }

    #[test]
    fn alarm_days_and_sources_are_fixed_words_in_any_language() {
        let sp = FakeSpeaker::new();
        alarms::add(&sp, sp.player(), TimeOfDay { hour: 7, minute: 30 }, &Recurrence::parse_typed("mon,wed,fri").unwrap(), 20, None).unwrap();
        sp.put_alarm(Alarm { id: "9".into(), ..Alarm::new(TimeOfDay { hour: 8, minute: 0 }, &Recurrence::from_speaker("EVERY_OTHER"), "RINCON_K", 30) });
        let listing = alarms::list(&sp, sp.player()).unwrap();
        let read = |text: String| serde_json::from_str::<serde_json::Value>(&text).unwrap();
        let (english, other) = (read(alarms(&listing, sp.player())), crate::i18n::tests::in_language("xx", || read(alarms(&listing, sp.player()))));
        assert_eq!(english["alarms"][0]["days"], "Mon, Wed and Fri");
        assert!(other["alarms"][0]["days"].as_str().unwrap().starts_with("xx"), "the text for a person follows the language: {other}");
        for json in [&english, &other] {
            assert_eq!(json["alarms"][0]["recurrence"], "days");
            assert_eq!(json["alarms"][0]["on_days"], serde_json::json!(["mon", "wed", "fri"]));
            assert_eq!(json["alarms"][0]["source"], "chime");
            assert_eq!(json["alarms"][1]["recurrence"], "own");
            assert_eq!(json["alarms"][1]["on_days"], serde_json::json!([]));
        }
    }

    #[test]
    fn an_alarm_with_music_shows_its_name_and_nothing_the_speaker_keeps_with_it() {
        let sp = FakeSpeaker::new();
        let secret = "SA_RINCON9999_X_#Svc9999-0-Token";
        let p = crate::domain::alarm::Program::from_entry(&crate::domain::library::Entry {
            title: "Morning radio".into(),
            uri: format!("x-sonosapi-stream:s1?sid=254&sn={secret}"),
            meta: format!("<DIDL-Lite><item><dc:title>Morning radio</dc:title><desc id=\"cdudn\">{secret}</desc></item></DIDL-Lite>"),
            ..Default::default()
        });
        let said = alarms::add(&sp, sp.player(), TimeOfDay { hour: 7, minute: 30 }, &Recurrence::Daily, 20, Some(&p)).unwrap();
        let out = alarms(&alarms::list(&sp, sp.player()).unwrap(), sp.player());
        assert!(out.contains(r#""plays":"Morning radio""#), "{out}");
        for text in [out, said] {
            assert!(!text.contains(secret) && !text.contains("cdudn") && !text.contains("sid=254"), "{text}");
        }
    }

    #[test]
    fn auto_list_names_the_format_in_when() {
        let store = MemStore::default();
        for w in ["atmos", "surround", "stereo"] {
            auto::add(&store, &[w, "film"]).unwrap();
        }
        let file = store.load_auto().unwrap();
        let v: serde_json::Value = serde_json::from_str(&auto_rules(&file, None)).unwrap();
        let when: Vec<&str> = v["rules"].as_array().unwrap().iter().map(|r| r["when"].as_str().unwrap()).collect();
        assert_eq!(when, ["atmos", "surround", "stereo"]);
        assert!(v["rules"][0]["description"].as_str().unwrap().contains("Atmos"));
        let no_tv = Capabilities { tv: false, ..Capabilities::default() };
        let v: serde_json::Value = serde_json::from_str(&auto_rules(&file, Some(&no_tv))).unwrap();
        assert!(v["rules"].as_array().unwrap().iter().all(|r| r["never_fires"].is_string()));
    }

    #[test]
    fn auto_rules_say_which_ones_this_speaker_can_never_use() {
        let store = MemStore::default();
        assert_eq!(auto_rules(&store.load_auto().unwrap(), None), r#"{"version":1,"rules":[],"unreadable_lines":[]}"#);
        auto::add(&store, &["tv", "22:00-07:00", "Late"]).unwrap();
        auto::add(&store, &["music", "film"]).unwrap();
        let file = store.load_auto().unwrap();
        let said = |r: &crate::domain::auto::Rule| serde_json::to_string(&r.says()).unwrap();
        let (first, second) = (said(&file.rules[0]), said(&file.rules[1]));
        assert_eq!(
            auto_rules(&file, None),
            format!(
                r#"{{"version":1,"rules":[{{"number":1,"when":"tv","between":"22:00-07:00","action":"profile","profile":"Late","rooms":[],"regroup":false,"light":null,"lock":null,"description":{first},"never_fires":null}},{{"number":2,"when":"music","between":null,"action":"profile","profile":"film","rooms":[],"regroup":false,"light":null,"lock":null,"description":{second},"never_fires":null}}],"unreadable_lines":[]}}"#
            )
        );
        let no_tv = Capabilities { tv: false, ..Capabilities::default() };
        let v: serde_json::Value = serde_json::from_str(&auto_rules(&file, Some(&no_tv))).unwrap();
        assert!(v["rules"][0]["never_fires"].is_string());
        assert!(v["rules"][1]["never_fires"].is_null());
        let mut with_junk = file;
        with_junk.unread.push("tv whenever Late".into());
        assert!(auto_rules(&with_junk, None).ends_with(r#""unreadable_lines":["tv whenever Late"]}"#));
    }

    #[test]
    fn sleep_is_the_seconds_left_or_not_active() {
        let sp = FakeSpeaker::new();
        assert_eq!(super::sleep(sleep::remaining(&sp).unwrap()), r#"{"version":1,"active":false,"seconds_left":null}"#);
        sleep::set(&sp, Some(Duration::from_secs(90 * 60))).unwrap();
        assert_eq!(super::sleep(sleep::remaining(&sp).unwrap()), r#"{"version":1,"active":true,"seconds_left":5400}"#);
    }

    #[cfg(feature = "measure")]
    mod compare_json {
        use super::*;
        use crate::app::compare::compare_curves;
        use crate::domain::compare::Which;
        use crate::domain::measurement::{Band, Curve};

        fn curve(when: u64, vol: i64, bass_db: f64, file: Option<&str>) -> Curve {
            let band = |hz: f64, level: f64| {
                let raw = level - 10.0 * (hz / 1000.0).log10();
                Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 }
            };
            let bands = [(63.0, bass_db), (100.0, 0.0), (200.0, 0.0), (400.0, 0.0), (800.0, 0.0), (1600.0, 0.0)];
            Curve { bands: bands.iter().map(|&(hz, l)| band(hz, l)).collect(), offset_db: 0.0, pairs: 3, secs: 10.0, vol, mic: "Fake Mic".into(), mic_sr: 48_000, when, change: crate::domain::Change::trueplay(), software: String::new(), room: String::new(), dials: Vec::new(), seat: String::new(), file: file.map(Into::into) }
        }

        #[test]
        fn a_compare_has_the_summary_the_bands_and_the_counts() {
            let c = compare_curves(curve(1, 12, 0.0, Some("/m/trueplay-1.csv")), curve(2, 14, 4.0, None), Which::TrueplayOn);
            let said = compare(&c);
            let v: serde_json::Value = serde_json::from_str(&said).unwrap();
            assert_eq!(v["version"], 1);
            assert_eq!(v["compared"], "trueplay_on");
            assert_eq!(v["before"], "trueplay-1.csv");
            assert_eq!(v["after"], "measurement 2");
            assert_eq!((v["before_volume"].as_i64(), v["after_volume"].as_i64()), (Some(12), Some(14)));
            assert_eq!(v["summary"], "Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.");
            assert_eq!(v["bands_judged"], 6);
            assert_eq!(v["changes_within_chance"], false, "4 dB with a wobble of 0.71 is far beyond the noise");
            assert_eq!(v["bands"].as_array().unwrap().len(), 6);
            assert!(said.contains(r#""bands":[{"hz":63.0,"before_db":0.0,"after_db":4.0,"diff_db":4.0,"wobble_db":0.71,"changed":true},{"hz":100.0,"#), "{said}");
            assert_eq!(v["bands"][1]["changed"], false);
            // the whole line is one object with a fixed start
            assert!(said.starts_with(r#"{"version":1,"compared":"trueplay_on","before":"trueplay-1.csv","after":"measurement 2","before_volume":12,"after_volume":14,"summary":"#), "{said}");
            assert!(said.ends_with(r#""skipped_files":[]}"#), "{said}");
            // no version known in either file: nothing is claimed
            assert!(v["before_software"].is_null() && v["after_software"].is_null() && v["software_note"].is_null(), "{said}");
        }

        #[test]
        fn a_compare_says_which_software_versions_the_files_came_from() {
            let (mut a, mut b) = (curve(1, 12, 0.0, None), curve(2, 12, 0.0, None));
            (a.software, b.software) = ("98.1".into(), "99.9".into());
            let v: serde_json::Value = serde_json::from_str(&compare(&compare_curves(a.clone(), b.clone(), Which::TrueplayOn))).unwrap();
            assert_eq!((v["before_software"].as_str(), v["after_software"].as_str()), (Some("98.1"), Some("99.9")));
            assert!(v["software_note"].as_str().is_some_and(|n| n.contains("98.1") && n.contains("99.9")));
            b.software = "98.1".into();
            let v: serde_json::Value = serde_json::from_str(&compare(&compare_curves(a, b, Which::TrueplayOn))).unwrap();
            assert!(v["software_note"].is_null(), "the same version says nothing");
        }

        #[test]
        fn the_room_only_choice_and_a_band_with_no_wobble_are_said() {
            let mut a = curve(1, 12, 0.0, None);
            let b = curve(2, 12, 4.0, None);
            a.bands[0].ci_db = f64::NAN;
            let v: serde_json::Value = serde_json::from_str(&compare(&compare_curves(a, b, Which::RoomOnly))).unwrap();
            assert_eq!(v["compared"], "room_only");
            assert!(v["bands"][0]["wobble_db"].is_null());
            assert_eq!(v["bands"][0]["changed"], false);
            assert_eq!(v["bands_without_wobble"], 1);
        }

        #[test]
        fn an_overall_level_that_is_not_a_number_is_null() {
            let mut c = compare_curves(curve(1, 12, 0.0, None), curve(2, 12, 0.0, None), Which::TrueplayOn);
            assert!(compare(&c).contains(r#""overall_db":0.0,"#));
            for bad in [f64::NAN, f64::INFINITY] {
                c.result.overall_db = bad;
                assert!(compare(&c).contains(r#""overall_db":null,"#), "{bad}");
            }
        }

        #[test]
        fn skipped_files_are_listed() {
            let mut c = compare_curves(curve(1, 12, 0.0, None), curve(2, 12, 0.0, None), Which::TrueplayOn);
            c.skipped.push("Skipped trueplay-9.csv: broken.".into());
            assert!(compare(&c).ends_with(r#""skipped_files":["Skipped trueplay-9.csv: broken."]}"#));
        }
    }

    #[test]
    fn the_scene_answers_keep_their_field_names() {
        use crate::app::scene::Report;
        use crate::domain::scene::{Scene, SceneRoom};
        let dinner = Scene {
            name: "Dinner".into(),
            rooms: vec![SceneRoom { uuid: "RINCON_K".into(), room: "Kitchen".into(), volume: Some(20) }, SceneRoom { uuid: "RINCON_L".into(), room: "Living Room".into(), volume: None }],
            profile: Some("Music".into()),
            favourite: None,
        };
        let v: serde_json::Value = serde_json::from_str(&scenes(&[dinner])).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"version": 1, "scenes": [{"name": "Dinner", "rooms": [{"room": "Kitchen", "unit": "RINCON_K", "volume": 20}, {"room": "Living Room", "unit": "RINCON_L", "volume": null}], "profile": "Music", "favourite": null}]})
        );
        let empty: serde_json::Value = serde_json::from_str(&scenes(&[])).unwrap();
        assert_eq!(empty, serde_json::json!({"version": 1, "scenes": []}));

        let ok = Report { name: "Dinner".into(), done: vec!["Kitchen is now at volume 20.".into()], left: vec!["Den has a fixed volume.".into()], started: Some("Jazz".into()), undo_command: Some("sonostune undo".into()), ..Report::default() };
        let v: serde_json::Value = serde_json::from_str(&scene_run(&ok)).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        for key in ["version", "ok", "message", "done", "left", "failed", "not_done", "started", "asks", "undoable"] {
            assert!(keys.contains(&key), "{key} is missing: {v}");
        }
        assert_eq!(keys.len(), 10, "{v}");
        assert_eq!((v["ok"].clone(), v["started"].clone(), v["asks"].clone(), v["undoable"].clone()), (true.into(), "Jazz".into(), serde_json::Value::Null, true.into()));
        assert_eq!(v["done"], serde_json::json!(["Kitchen is now at volume 20."]));
        assert_eq!(v["left"], serde_json::json!(["Den has a fixed volume."]));

        let asking = Report { name: "Dinner".into(), asks: Some("Jazz was not started.".into()), ..Report::default() };
        let v: serde_json::Value = serde_json::from_str(&scene_run(&asking)).unwrap();
        assert_eq!((v["ok"].clone(), v["asks"].clone(), v["started"].clone()), (false.into(), "Jazz was not started.".into(), serde_json::Value::Null));

        let failed = Report { name: "Dinner".into(), failed: vec!["Kitchen: no.".into()], not_done: vec!["Not done: the music.".into()], ..Report::default() };
        let v: serde_json::Value = serde_json::from_str(&scene_run(&failed)).unwrap();
        assert_eq!((v["ok"].clone(), v["failed"].clone(), v["not_done"].clone(), v["undoable"].clone()), (false.into(), serde_json::json!(["Kitchen: no."]), serde_json::json!(["Not done: the music."]), false.into()));
    }

    mod nerds_answer {
        use crate::domain::nerds::{Answers, Counted, Counters, Losses, Mode, Radio, Report, Stats, Traffic, Tuned};
        use crate::domain::tuning::Role;
        use serde_json::{json, Value};

        const BAR: &str = "Living Room: Main speaker (Sonos Arc Ultra)";
        const SUB: &str = "Living Room: Sub (Sonos Sub 4)";

        fn bar(errors: u64, dropped: u64, missed: u32) -> Stats {
            let answers = Answers { asked: 5, missed, lowest_ms: Some(4), middle_ms: Some(6), highest_ms: Some(12) };
            Stats {
                room: "Living Room".into(),
                role: Role::Main,
                model: "Sonos Arc Ultra".into(),
                radio: Some(Radio { mode: Some(Mode::Station), channel: Some(36), own_channel: Some(136), noise_dbm: Some(-95), phy_errors: Some(70) }),
                traffic: Counted::Value(Traffic { in_mbit: 0.123456, out_mbit: 7.896543, in_packets: 50.4, out_packets: 1060.126 }),
                losses: Counted::Value(Losses { errors, dropped }),
                totals: Some(Counters { rx_bytes: 2_000_000_000, tx_bytes: 284_000_000_000, rx_packets: 9, tx_packets: 9, errors: 11, dropped: 700, bridge_only: false }),
                phy_errors: Counted::Value(63),
                answers,
                tuning: Some(Tuned::On),
            }
        }

        /// The sub gave one page of numbers and then started counting again: nothing to count with.
        fn sub_restarted() -> Stats {
            let answers = Answers { asked: 5, missed: 0, lowest_ms: Some(9), middle_ms: Some(10), highest_ms: Some(11) };
            Stats { room: "Living Room".into(), role: Role::Sub, model: "Sonos Sub 4".into(), radio: None, traffic: Counted::Restarted, losses: Counted::Restarted, totals: None, phy_errors: Counted::Restarted, answers, tuning: None }
        }

        fn sub_silent() -> Stats {
            Stats { room: "Living Room".into(), role: Role::Sub, model: "Sonos Sub 4".into(), radio: None, traffic: Counted::Unknown, losses: Counted::Unknown, totals: None, phy_errors: Counted::Unknown, answers: Answers::of(5, &[None; 5]), tuning: None }
        }

        fn json(speakers: Vec<Stats>, stopped: bool, unread_rooms: usize) -> Value {
            let r = Report { speakers, seconds: 10, stopped, unread_rooms };
            serde_json::from_str(&super::nerds(&r)).unwrap()
        }

        fn names(v: &Value) -> Vec<&str> {
            v.as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect()
        }

        #[test]
        fn every_field_of_a_speaker_is_the_one_it_is_named_for() {
            let v = json(vec![bar(3, 2, 1), sub_restarted()], false, 0);
            assert_eq!(v["sonostune"], env!("CARGO_PKG_VERSION"));
            assert_eq!(v["seconds"], 10);
            assert_eq!(v["rooms_not_read"], 0);
            assert_eq!(v["speakers"][0], json!({
                "number": 1, "room": "Living Room", "role": "main", "model": "Sonos Arc Ultra",
                "wifi_mode": "station", "channel": 36, "own_link_channel": 136, "noise_floor_dbm": -95,
                "in_mbit_s": 0.12, "out_mbit_s": 7.9, "in_packets_s": 50.4, "out_packets_s": 1060.13,
                "errors": 3, "dropped": 2, "phy_errors": 63,
                "total_in_bytes": 2_000_000_000u64, "total_out_bytes": 284_000_000_000u64, "total_errors": 11, "total_dropped": 700,
                "counting_restarted": false,
                "answers_asked": 5, "answers_missed": 1, "answer_ms_lowest": 4, "answer_ms_middle": 6, "answer_ms_highest": 12,
                "trueplay_tuning": "on"
            }));
            // the speaker that started counting again: every figure is null, and it says why
            assert_eq!(v["speakers"][1], json!({
                "number": 2, "room": "Living Room", "role": "sub", "model": "Sonos Sub 4",
                "wifi_mode": null, "channel": null, "own_link_channel": null, "noise_floor_dbm": null,
                "in_mbit_s": null, "out_mbit_s": null, "in_packets_s": null, "out_packets_s": null,
                "errors": null, "dropped": null, "phy_errors": null,
                "total_in_bytes": null, "total_out_bytes": null, "total_errors": null, "total_dropped": null,
                "counting_restarted": true,
                "answers_asked": 5, "answers_missed": 0, "answer_ms_lowest": 9, "answer_ms_middle": 10, "answer_ms_highest": 11,
                "trueplay_tuning": null
            }));
            assert_eq!(v["text"].as_str().unwrap(), Report { speakers: vec![bar(3, 2, 1), sub_restarted()], seconds: 10, stopped: false, unread_rooms: 0 }.text());
        }

        #[test]
        fn the_tuning_of_each_speaker_is_a_fixed_word_or_null_and_a_mixed_set_is_named() {
            let with = |t: Option<Tuned>, role: Role| Stats { role, tuning: t, ..bar(0, 0, 0) };
            for (t, word) in [(Some(Tuned::On), json!("on")), (Some(Tuned::Off), json!("off")), (Some(Tuned::Unavailable), json!("unavailable")), (None, Value::Null)] {
                assert_eq!(json(vec![with(t, Role::Main)], false, 0)["speakers"][0]["trueplay_tuning"], word);
            }
            let v = json(vec![with(Some(Tuned::On), Role::Main), with(Some(Tuned::Unavailable), Role::Sub)], false, 0);
            assert_eq!(v["rooms_partly_tuned"], json!(["Living Room"]));
            assert!(v["text"].as_str().unwrap().contains("Living Room: Sub (Sonos Arc Ultra) says it has no Trueplay tuning it can use"), "{}", v["text"]);
            // every speaker tuned, none tuned, or the others did not say: no room is named
            for set in [vec![Some(Tuned::On), Some(Tuned::Off)], vec![Some(Tuned::Unavailable), Some(Tuned::Unavailable)], vec![Some(Tuned::Unavailable), None], vec![None, None]] {
                let speakers = set.into_iter().zip([Role::Main, Role::Sub]).map(|(t, r)| with(t, r)).collect();
                assert_eq!(json(speakers, false, 0)["rooms_partly_tuned"], json!([]));
            }
        }

        #[test]
        fn the_other_wifi_modes_and_roles_and_a_speaker_with_no_model_are_named_as_documented() {
            for (mode, key) in [(Mode::Satellite, "satellite"), (Mode::Other, "other")] {
                let mut s = bar(0, 0, 0);
                s.radio.as_mut().unwrap().mode = Some(mode);
                assert_eq!(json(vec![s], false, 0)["speakers"][0]["wifi_mode"], key);
            }
            let mut s = bar(0, 0, 0);
            s.radio.as_mut().unwrap().mode = None;
            s.model = String::new();
            let v = json(vec![s], false, 0);
            assert!(v["speakers"][0]["wifi_mode"].is_null() && v["speakers"][0]["model"].is_null(), "{v}");
            for (role, key) in [(Role::LeftRear, "left-rear"), (Role::RightRear, "right-rear"), (Role::Left, "left"), (Role::Right, "right"), (Role::Other(3), "other-3")] {
                let mut s = bar(0, 0, 0);
                s.role = role;
                assert_eq!(json(vec![s], false, 0)["speakers"][0]["role"], key);
            }
        }

        #[test]
        fn only_the_figure_that_restarted_is_null() {
            // the errors counter went back, the traffic did not
            let mut s = bar(0, 0, 0);
            s.losses = Counted::Restarted;
            let v = json(vec![s], false, 0);
            let j = &v["speakers"][0];
            assert!(j["errors"].is_null() && j["dropped"].is_null() && j["counting_restarted"] == true, "{j}");
            assert_eq!((j["in_mbit_s"].as_f64(), j["phy_errors"].as_u64()), (Some(0.12), Some(63)), "{j}");
            let mut s = bar(0, 0, 0);
            s.traffic = Counted::Restarted;
            let j = json(vec![s], false, 0)["speakers"][0].clone();
            assert!(j["in_mbit_s"].is_null() && j["out_packets_s"].is_null() && j["counting_restarted"] == true, "{j}");
            assert_eq!((j["errors"].as_u64(), j["phy_errors"].as_u64()), (Some(0), Some(63)), "{j}");
            let mut s = bar(0, 0, 0);
            s.phy_errors = Counted::Restarted;
            let j = json(vec![s], false, 0)["speakers"][0].clone();
            assert!(j["phy_errors"].is_null() && j["counting_restarted"] == true && j["errors"] == 0 && j["in_mbit_s"] == 0.12, "{j}");
        }

        #[test]
        fn errors_say_on_which_speakers_and_not_checked_says_which_gave_no_count() {
            let v = json(vec![bar(3, 2, 0), sub_restarted()], false, 0);
            assert_eq!((v["verdict"].as_str(), names(&v["errors_on"]), names(&v["not_checked"])), (Some("errors"), vec![BAR], vec![SUB]));
            // drops alone count, errors alone count
            assert_eq!(names(&json(vec![bar(0, 1, 0)], false, 0)["errors_on"]), [BAR]);
            assert_eq!(names(&json(vec![bar(1, 0, 0)], false, 0)["errors_on"]), [BAR]);
            // answers that did not come count, and the speaker is named once, in the order of the report
            let v = json(vec![bar(0, 0, 0), sub_restarted(), Stats { answers: Answers::of(5, &[None; 5]), ..bar(0, 0, 0) }], false, 0);
            assert_eq!((v["verdict"].as_str(), names(&v["errors_on"])), (Some("errors"), vec![BAR]));
            let v = json(vec![bar(3, 2, 2), Stats { role: Role::Sub, model: "Sonos Sub 4".into(), answers: Answers::of(5, &[None; 5]), ..bar(0, 0, 0) }], false, 0);
            assert_eq!(names(&v["errors_on"]), [BAR, SUB]);
            // a speaker that gave nothing and did not answer is named
            let v = json(vec![bar(0, 0, 0), sub_silent()], false, 0);
            assert_eq!((v["verdict"].as_str(), names(&v["errors_on"]), names(&v["not_checked"])), (Some("errors"), vec![SUB], vec![SUB]));
        }

        #[test]
        fn clean_partly_no_numbers_and_stopped_have_their_own_lists() {
            let v = json(vec![bar(0, 0, 0)], false, 0);
            assert_eq!((v["verdict"].as_str(), v["errors_on"].clone(), v["not_checked"].clone()), (Some("clean"), json!([]), json!([])));
            // old totals and garbled signals are not errors seen now
            let v = json(vec![bar(0, 0, 0), bar(0, 0, 0)], false, 0);
            assert_eq!(v["verdict"], "clean");
            let v = json(vec![bar(0, 0, 0), sub_restarted()], false, 0);
            assert_eq!((v["verdict"].as_str(), v["errors_on"].clone(), names(&v["not_checked"])), (Some("partly"), json!([]), vec![SUB]));
            let mut radio_only = sub_restarted();
            radio_only.traffic = Counted::Unknown;
            radio_only.losses = Counted::Unknown;
            radio_only.phy_errors = Counted::Unknown;
            radio_only.radio = Some(Radio::default());
            let v = json(vec![radio_only], false, 0);
            assert_eq!((v["verdict"].as_str(), names(&v["not_checked"])), (Some("partly"), vec![SUB]));
            let v = json(vec![sub_silent()], false, 0);
            assert_eq!((v["verdict"].as_str(), v["errors_on"].clone(), names(&v["not_checked"])), (Some("no_numbers"), json!([]), vec![SUB]));
            let v = json(Vec::new(), true, 0);
            assert_eq!((v["verdict"].as_str(), v["errors_on"].clone(), v["not_checked"].clone(), v["speakers"].clone()), (Some("stopped"), json!([]), json!([]), json!([])));
        }

        #[test]
        fn a_room_that_could_not_be_read_is_counted_and_is_never_clean() {
            let v = json(vec![bar(0, 0, 0)], false, 2);
            assert_eq!((v["verdict"].as_str(), v["rooms_not_read"].clone(), v["not_checked"].clone()), (Some("partly"), json!(2), json!([])));
            assert!(v["text"].as_str().unwrap().contains("2 rooms could not be read"), "{v}");
            let v = json(vec![bar(3, 0, 0)], false, 1);
            assert_eq!((v["verdict"].as_str(), v["rooms_not_read"].clone()), (Some("errors"), json!(1)));
        }

        #[test]
        fn nothing_the_json_says_holds_an_address() {
            let mut s = bar(0, 0, 0);
            s.model = "Sonos Arc 192.168.1.77 00:00:5E:00:53:01".into();
            let all = json(vec![s], false, 0).to_string();
            assert!(!all.contains("192.168.1.77") && !all.contains("00:00:5E"), "{all}");
        }
    }
}
