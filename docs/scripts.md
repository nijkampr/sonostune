# Scripts and home automation

Add **--json** to a command that shows something and sonostune prints one line of JSON, with nothing else on the screen. Every answer has `"version": 1` first. **Field names won't change within version 1.** New fields can appear, so ignore the ones you don't know. A rename or a removal means version 2.

```sh
sonostune --room Living --json now | jq -r .title
sonostune --json volume | jq .value
```

**Changes** (`volume 20`, `film`, `pause`, `group Kitchen`, `auto add ...` and the rest) answer with `ok` and the same sentence the plain output prints:

```json
{"version":1,"ok":true,"message":"volume -> 20"}
```

With `--demo` every answer also has `"demo": true`, right after the version, so a script can never take it for a real speaker.

**Scenes.** `scene` and `scene show` answer with `scenes`, a list of `{"name", "rooms": [{"room", "unit", "volume"}], "profile", "favourite"}` (the first room leads; `volume` is null for a fixed volume). `scene run` answers with `ok`, `message`, `done`, `left`, `failed`, `not_done` (a sentence each), `started` (the favourite that started, or null), `asks` (a sentence when a favourite waits for `--yes`) and `undoable`; `ok` is false and the exit code 1 when anything was not done (`partly_done`). `--dry-run` answers with `ok` and the plan as `message`. `scene remove` needs `--yes` with `--json`. See [Scenes](scenes.md).

`group --here ROOMS` and `group --all` answer with `ok`, `message`, `lead` (the room the others joined), `joined`, `already` (already in the group), `left_out` (a list of `{"room": ..., "reason": ...}`), `failed` (room names), `unsure` (room names we could not confirm), `not_tried` (rooms not reached because of Ctrl-C), `tv_off` (rooms that lost their TV sound) and `group` (the rooms of the group, read again afterwards, or null when that could not be read). The reasons are fixed words that are never translated: `busy`, `cut_short` (`sonostune recover` puts the room back), `unreadable`, `tv`, `line_in`, `playing`, `app_session` (a session from another app, whether it plays or is paused; before it was `playing` when it played), `in_group`, `leads_others`. `ok` is false and the exit code is 1 when a named room did not join, or `failed`, `unsure` or `not_tried` is not empty. With `--all` a room that is left out is no failure while another room joined, but when no room joined and not every room was in the group already, `ok` is false too (for example when every other room plays something). `ungroup --all` answers with `ok`, `message`, `lead`, `ungrouped`, `busy` (rooms that stayed), `cut_short` (rooms that stayed because something cut short left them changed), `failed`, `unsure`, `not_tried` and `group`, and fails when `busy`, `cut_short`, `failed`, `unsure` or `not_tried` is not empty.

`pause --all` and `resume --all` answer with `ok`, `message` and one list per outcome: `paused`, `resumed`, `left` (each `{"room": ..., "reason": "tv"}` or `"no_pause"`), `forgotten` (rooms someone changed since, so they were not started) and `failed` (a sentence each). `ok` is false and the exit code is 1 when `failed` is not empty. Rooms in `left` are not failures:

```json
{"version":1,"ok":true,"message":"Paused Kitchen.\nLeft alone, because a TV can't be paused: Den.","paused":["Kitchen"],"resumed":[],"left":[{"room":"Den","reason":"tv"}],"forgotten":[],"failed":[]}
```

`say` and `announce` answer with `ok`, `message`, `heard` (the rooms that heard it), `stopped` (Ctrl-C or a stop came before it ended), `failed` (a sentence for each room where it did not play) and `problems` (a sentence for each thing that is not back). `ok` is false and the exit code is 1 when either list has something in it.

`alarm` answers with `alarms` (each with `id`, `enabled`, `time`, `days`, `volume`, `plays`, `room`, `this_room`, `include_grouped` and `also_in`) and `unreadable`. `include_grouped` is the speaker's switch for ringing in the rooms grouped with the alarm's room, and `also_in` names the rooms sonostune's rules group with it (an empty list when there are none). `days` and `plays` are words for a person and follow the language, so don't test them in a script. Use the fixed words next to them: `recurrence` is `once`, `daily`, `weekdays`, `weekends`, `days` (some days) or `own` (a schedule only the Sonos app makes), `on_days` lists the days as `mon` to `sun` (empty for `once` and `own`), and `source` is `chime`, `named`, `unnamed` or `chosen`.

**A doorbell.** Any script that runs when the bell is pressed can call `announce`. This one rings in every room at volume 45, and writes a line when something did not come back:

```bash
#!/bin/sh
# doorbell.sh: run it from your home automation when the bell is pressed
out=$(sonostune announce /home/me/doorbell.mp3 --all --volume 45 --json) || echo "doorbell: $out" >&2
```

The music, the TV and the volumes are back when the script ends. Leave out `--all` to ring only in the room you picked with `use`. If `sonostune auto`, `ceiling watch` or the window runs on the same computer, the script asks it for the room: it pauses for the length of the announcement, carries on after, and keeps what it switched (the profile of a rule stays on). The script waits up to 8 seconds for that. A measurement or a profile held for a while does not pause, and the script then says the room is busy and plays nothing: the `|| echo` line above is how you find out, and the script can try again.

`history` answers with `enabled`, `kept` (how many entries are kept), `matching` (how many match the words asked for) and `entries`, newest first, each with `at` (seconds since 1970), `time` (UTC text), `room`, `source` (`queue`, `spotify`, `radio`, `file` or `stream`), `title`, `artist` and `album` (the station's name for radio). `history on`, `off`, `clear` and `export` answer with `ok` and `message`.

`seats` answers with `compared` (`trueplay_on` or `room_only`), `seats` (each with `name`, `volume`, `file` and `measured_at`), `result` (`differ`, `none_differ`, `cannot_judge` or `nothing_in_common`), `summary` and `notes` (sentences for a person, in your language), `widest` (null, or `from_hz`, `to_hz`, `db`, `louder` and `quieter`), `bands_too_quiet`, `different_microphones`, `different_software`, `seats_in_other_room`, `bands` (each with `hz`, `levels_db`, one per seat, and `differs`) and `skipped_files`. It only reads saved files. With fewer than two seats it is an error that says how to measure the next.

`blind` answers with `setting` (the key, like `loudness`), `first` and `second` (the two values compared), `was` (what the setting was before, and is again unless `kept`), `rounds` (each with `round`, `a`, `b`, `answer` as `a`, `b` or `same`, and `preferred`, null for `same`), `tally` (`first`, `second` and `same` are counts), `winner` (the value you preferred, only when that is more than luck would give; null for a tie, for a lead that could be luck such as 3 of 5, and for a test that was stopped), `leading` (the value with more votes, luck or not; null for a tie or a stopped test), `could_be_luck` (true when a lead like that happens by chance alone), `stopped` and `kept`. A switch's values are `true` and `false`, a level's are numbers. The questions go to stderr and the answers are read from stdin, so only the result is on stdout. Pass `--keep` to keep a winner.

In a group of rooms, a volume change also lists how loud the group and each room are now (`group_volume`, and `rooms` with `room`, `uuid` and `volume`). `sonostune --json volume` without a number does the same for a group, next to `value` (this room's own volume). A room on its own gets the answers above, without these fields. `volume 20 --room-only` and `--level-all` answer the same way, and `--level-all` that misses a room is a `partly_done` error that names the room.

**Errors** come as JSON on the screen too, never on stderr, with a non-zero exit code (1 for a failed command, 2 for a command line sonostune can't read). `message` says what went wrong and `what_to_do` what to try. When a message is one sentence, both hold it. `code` is for your script: a short word that stays the same from one version to the next, so check it instead of reading the message.

```json
{"version":1,"error":{"message":"The speaker couldn't say what alarms it has.","what_to_do":"Check the Sonos app, then try again.","code":"speaker_said_no"}}
{"version":1,"error":{"message":"--secs takes 3 to 60 seconds.","what_to_do":"Pick a number in that range, then try again.","code":"failed"}}
```

The codes are a small closed set, part of version 1. A new one would be a new feature, and a script that doesn't know a code should treat it like `failed`.

| `code` | When |
| --- | --- |
| `no_speaker` | No speaker answered on the network |
| `no_such_room` | The room asked for isn't there |
| `several_rooms` | More than one room, and none picked yet: use `--room` or `use` |
| `duplicate_room` | Two rooms have that name: use `--room` with the address or the id (`rooms` shows both) |
| `needs_yes` | A question needs a yes and no one is there to answer: add `--yes` |
| `cant_put_back` | What plays came from another app (the Spotify app, AirPlay) and sonostune can't put it back, or a move may stop it. Nothing was changed. Add `--anyway` to go on |
| `partly_done` | A profile, an undo or a restore only partly worked. The message names what failed. A restore that stopped before it changed anything gives `failed` |
| `nothing_restored` | `restore` read the backup, but none of its rooms can be used, so nothing was put back. The message names each room and says what to do |
| `nothing_to_undo` | This room has no undo step |
| `no_such_profile` | `remove` found no profile you saved with that name |
| `profile_in_use` | `remove` was refused because an automatic rule uses the profile. The message names the rules. Nothing was removed |
| `nothing_playing` | `blind` needs your music to be playing, and nothing is |
| `undo_unreadable` | The undo file for this room can't be read |
| `speaker_said_no` | The speaker or a music server refused the request |
| `upnp_off` | The speaker was found, but its UPnP switch in the Sonos app is off. See [the UPnP switch](troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off) |
| `usage` | The command line can't be read (exit code 2), or `--json` was given no command (exit code 1, like any other failed command) |
| `not_for_json` | `--json` with a command that has no JSON answer |
| `bug` | sonostune stopped because of a bug. Whatever the command had changed and must put back (the sound of a speaker, the rear speakers, a moved queue) is put back first, and there is exactly one line: this error. A command that handles the bug itself (`tuning send` and `tuning remove`) answers with its own fields instead |
| `failed` | Anything else |

`--json` works with the commands that answer once. It refuses `play`, `restore`, `watch`, `check --watch`, `ceiling watch`, `serve`, `paths`, `recover`, `history record`, `tuning`, `tuning send`, `tuning remove`, `measure`, `sub-helper`, `spectrum`, `auto`, `alarm soft`, `window`, `tray`, `service`, `completions` and `--for`, because they keep running, ask questions or print a script or a report instead of one answer. `play` is refused with a file, a folder, a playlist file, `--queue` or `--add` with a file, because sonostune serves those files while they play. `play` with a web link, `--favourite` or `--playlist`, `queue play|remove|move|clear|save` and `library ... --play` or `--add` hand the job to the speaker and have a JSON answer (see [Putting music on, and changing the queue](#putting-music-on-and-changing-the-queue)). `restore` asks a question, so it is refused unless you add `--yes`. `tuning send` and `tuning remove` are the same, and `tuning` alone (`save`, `show`, `watch`) is refused. The refused commands stay plain text, and the refusal comes in the same error shape (`code` is `not_for_json`). A test keeps this list and the refusal in the program the same. `tray login` and `tray keys` (alone or with `on`, `off` or `status`) do their one job and end, so their refusal says they print its answer as text and have no JSON form, not that they keep running. The one command that keeps running and still takes `--json` is `events`, which prints a line for each change (see [A stream of changes](#a-stream-of-changes)).

**Commands that keep running.** `watch`, `check --watch`, `events`, `history record`, `serve`, `auto` on its own, the window, the tray icon (`tray`), and `play` with a file, a folder, a playlist file or `--queue` / `--add` (with a file or a folder) stay running while they serve the music (press Ctrl-C to stop). `measure`, `say` and `spectrum` run for a while and then end by themselves. `play` with a web link, `--favourite` or `--playlist` gives the speaker the job and returns at once, also with `--add` or `--next` (the favourite or playlist goes into the queue and the command ends), and these have a JSON answer. In a script, start the ones that keep running in the background.

### Putting music on, and changing the queue

These commands finish at once, and each answers with one line of JSON: `play --favourite`, `play --playlist` (also with `--add` or `--next`), `play` with a web link, `queue play`, `queue remove`, `queue move`, `queue clear`, `queue save`, `playlists PLAYLIST --delete`, and `library SERVER PATH` with `--play` or `--add`. The answer is the same shape for all of them:

| Field | What it holds |
| --- | --- |
| `ok`, `message` | `true`, and the sentence the plain command prints |
| `room` | The room the job went to. When the room you asked for plays together with another, that is the room that leads the group, because a member has no queue or music of its own |
| `note` | What else the plain command says: whose queue was used, where the songs are fetched from, how to stop a web stream. Null when there is nothing |
| `title` | What was played, added, saved or deleted. Null for `queue remove`, `move` and `clear` |
| `tracks` | How many tracks went in, came out or were played. Null when it isn't known (a favourite that plays at once, or a whole folder the speaker opens itself) |
| `position` | The place in the queue: the track that plays, the first track removed, the new place of a moved track, or the first track an added favourite got. Null when it has none, and for a favourite added with `--next` while shuffle is on: the speaker decides where those tracks go, so no place is named (`tracks` still says how many) |

```
$ sonostune --room Kitchen --json play --playlist Focus --yes
{"version":1,"ok":true,"message":"Playing Focus in Living Room and Kitchen.","room":"Living Room","note":"Using Living Room's queue, because Kitchen plays together with Living Room.","title":"Focus","tracks":null,"position":null}
```

**It never asks.** At a terminal too, `--json` asks no question, because a question on the screen would break the one line. Where the plain command would ask (replacing a queue that holds songs, `queue remove`, `queue move`, `queue clear`, `queue save` with a name a Sonos playlist already has, and `playlists PLAYLIST --delete`), nothing changes without `--yes` (or `-y`), and the answer is the error `needs_yes`. Its `message` says what would happen (and first whose queue is used, when that is another room's), and `what_to_do` says to add `--yes`:

```
$ sonostune --json queue clear
{"version":1,"error":{"message":"This empties the queue in Living Room (12 tracks). It can't be put back.","what_to_do":"sonostune doesn't ask questions with --json, so nothing was changed. To go on, add --yes (or -y).","code":"needs_yes"}}
```

A wrong mix of options (`play --favourite 1 --add --yes`, a web link with `--queue`) gives the same error as in plain text, and a track number that isn't in the queue is said before anything is asked.

### Our own room tuning

`tuning send` and `tuning remove` (with `--yes`) and `tuning list` answer once. See [Your own room tuning](own-tuning.md) for what they do and the risks.

- `tuning send FILE --yes` and `tuning send --number N --yes` answer with `ok`, `message`, `room`, `number` (the number `tuning list` shows), `name`, `speakers` (the roles that got it, as the fixed words `main`, `sub`, `left-rear`, `right-rear`, `left`, `right` or `other-1`, `other-2` and so on, never translated), `channels` (for example `["L","SUB"]`), `record_saved` (false when the speakers have it but the note of it could not be written, and always false with `--demo`, which keeps nothing), `replaced` (`"ours"` or `"other"`) and `replaced_number`.
- A send that did not finish is an error with the exit code 1 and the fields `ok: false`, `message`, `left` (where the speakers are now: `"unchanged"`, `"previous"` with `left_number`, `"nothing"` or `"unsure"`), `unconfirmed` (roles that did not confirm a removal, by the same fixed words; empty when every speaker took the clear and the room still did not say it has none), `trueplay` (`"as_it_was"`; `"may_be_off"` when nothing was written but Trueplay was on, was switched off and could not be switched on again; `"unknown"` when the speaker did not say whether it was on before and the send may have switched it off, or when something was written and what Trueplay is set to now could not be told; `"on_now"` or `"off_now"` when something was written and Trueplay ends on or off and that differs from before or the speaker did not say what it was before), `rears` (the distance of the rear speakers: `"not_needed"`, `"unchanged"`, `"restored"` or `"lost"`), `rears_by_hand` (the settings to put back when `rears` is `"lost"`), `record_saved` and `number`. Check `left` and `rears` before you start again. A bug inside sonostune in the middle of a send gives this same answer, after the speakers were put right (`left` says where they are). Only a bug after the last write, while the record is saved, gives the plain `bug` error: the speakers then hold what you asked for, and `tuning list` says the send did not finish. When the clean-up went wrong too, `left` is `"unsure"`, `trueplay` is `"unknown"`, `unconfirmed` is empty and `rears` is what became of the rear distances: `"lost"` (with `rears_by_hand`) when that could not be told.
- `tuning remove --yes` answers with `ok`, `message`, `confirmed` (every speaker said it cleared it and the room says it has none), `cleared`, `of`, `unconfirmed` (the same fixed words), `rears`, `rears_by_hand`, `record_saved` and `record_unread` (true when the record could not be read: the removal went on without it and the file was left as it was). When `confirmed` is false it is the same answer with the exit code 1 (`ok` is false). A bug inside sonostune in the middle of a removal is that answer too: `confirmed` is false, `cleared` is 0 (it is not known how many speakers took it), `unconfirmed` is empty, `rears` says what became of the rear distances, and the `message` says to run `tuning remove` again.
- `tuning list` answers with `rooms`, each `{"room", "on" (`"ours"`, `"nothing"` or `"unknown"`), "on_number", "pending" (`"send"`, `"remove"` or null: a run that did not finish), "pending_number", "tunings": [{"number", "name", "time", "channels", "filters"}]}`, and `warnings`. It asks no speaker.

Without `--yes`, `tuning send` and `tuning remove` are refused with `not_for_json`, because they ask a question first.

### A stream of changes

`sonostune events` stays running and prints one line for each change on the speaker, until you press Ctrl-C. With `--json` each line is one JSON object, for a status bar or home automation:

```
$ sonostune --room Living --json events
{"version":1,"event":"volume","volume":34,"room":"Living","at":1796718000,"initial":false}
{"version":1,"event":"track","title":"Song","artist":"Band","album":null,"room":"Living","at":1796718012,"initial":false}
```

Without `--json` you get one short sentence per change, with how long it has been since you started. It prints nothing for what is true when it starts, unless you add `--initial`: then it first prints the current value of every kind (one line each, `"initial": true`), and after that only changes. Without it, ask `status` or `now` for how things are. It only reads. Nothing on the speaker changes, and it opens no port beyond the one [live updates](window.md#live-updates) already use. When the speaker's notices can't reach this computer it checks every 2 seconds instead and says so on stderr, so the lines still come, a little later. Ctrl-C tells the speaker we are done and ends it (more under "How it ends" below).

The speaker's notices are only used as a nudge to read again. Their text is never printed or kept, so what an account or a service puts in a notice can't reach your script. Every line has `event`, `room`, `at`, `initial` and `version`. `at` is when sonostune saw the change, in whole seconds since 1 January 1970 (UTC), not when it happened on the speaker (a change can be seen up to 2 seconds late when live updates are blocked, and a quick run of changes can be one line each, read together). `initial` is `true` only on the lines `--initial` starts with. The rest depends on `event`:

| `event` | When | Other fields |
| --- | --- | --- |
| `volume` | The volume of this room changed | `volume`, 0 to 100 |
| `mute` | Muted or unmuted | `muted`, true or false |
| `play_state` | Play, pause or stop | `state`: `playing`, `paused`, `stopped` or `starting` |
| `track` | The title, artist or album changed | `title`, `artist`, `album`, each null when the source doesn't say |
| `source` | What the room plays from changed | `source`: `tv`, `line_in`, `queue`, `spotify`, `radio`, `file`, `stream`, `other_room` or `nothing` |
| `group` | The room joined or left a group, or the group changed | `with`: the names of the other rooms, sorted, empty when it plays alone |
| `format` | The TV audio format changed (only a speaker with a TV input) | `code`, `name`, `family` (`atmos`, `dolby`, `pcm`, `silent` or `other`) |
| `reachable` | The speaker stopped answering (after 3 failed reads in a row), or answers again | `reachable`, true or false |

Scripts should ignore `event` kinds they do not know: new kinds can be added within version 1.

**When lines come.**

- Notices make it read the speaker at most 4 times a second (every 250 ms), so a burst of changes becomes a few lines, not hundreds.
- A read that fails is tried again until it works, so a change is not lost. The tries slow down while the speaker keeps not answering: 250 ms, then 500 ms, 1 s, 2 s and so on up to every 10 seconds. They start over with the first answer.
- One reading can give several lines, always in this order: `group`, `source`, `play_state`, `track`, `volume`, `mute`, `format`. When the speaker answers again, its `reachable` line comes first.
- Every line is flushed as soon as it is written, so `sonostune --json events | while read line` sees it at once.

**What the lines say.**

- The volume is this room's own, not the group's.
- A file played from this computer shows as `file`. If sonostune can't tell which address belongs to this computer (for example when the computer has no usable network address), it shows as `stream`.
- The address of what plays is left out on purpose, because a stream address can carry an account key.
- Without `--json`, the `--initial` lines start with `now:` instead of the time.
- The `reachable` sentences: without `--json` they are the normal text line. With `--json` the line is JSON, and the sentence also goes once to stderr. Only the "stopped answering" one says what to check.

**How it ends.**

- When the program reading the output goes away (`| head -1`), or you press Ctrl-C once (or the terminal closes, or the process gets SIGTERM), it tells the speaker we are done and exits with code 0.
- A second Ctrl-C quits at once with code 130 and does not tell the speaker. The speaker then drops the subscription by itself, within about ten minutes.
- If the first read fails, the error comes as for any other command (as JSON with `--json`) and the exit code is 1.

**Questions and exit codes.** A command that asks (replacing the queue, removing tracks) needs a person at the keyboard. With no terminal, as in a script or cron, and always with `--json`, it stops with `needs_yes` and exit code 1 instead of waiting; add `--yes` (or `-y`) to go ahead without asking. sonostune doesn't read answers from a pipe, so `yes | sonostune ...` doesn't work. Answering no at a terminal is not an error: it says "Nothing changed." and exits 0. A profile or an undo that only partly worked exits 1 and says what failed.

**Removing a saved profile.** `sonostune remove evening --yes` takes the profile away and answers `ok` with a `message`. It needs no speaker and never changes one. Without `--yes` it asks at a terminal, and with no terminal or with `--json` it stops with `needs_yes`. `remove music` on one of the four that you changed puts the original back (it needs `--yes` too) and says so in `message`. On one you never changed it answers `ok` and says it is the original and that nothing was removed. A name that is not saved is `no_such_profile`, and a profile that an automatic rule uses stays and gives `profile_in_use`: change or remove the rule first (`sonostune auto list` shows the numbers, `auto remove 2` takes one away). A clock rule is such a rule too. A profile that is already gone when two programs remove it at once is `no_such_profile` for the second one.

**Rooms and the default speaker.** `--room` is for the one command: it doesn't change the speaker sonostune uses next time, unless none was chosen yet. `sonostune use` does change it. If two rooms have the same name, a name isn't enough: `--room` takes the address or the id instead (`rooms` shows both, as `address` and `uuid` in JSON). Undo is kept for each room on its own. Text from the speaker is cleaned of control characters, as in the plain output. An empty title or a thing the speaker doesn't have is `null`, never an empty string or a missing key. One title is a text in the language of the run: as long as the speaker holds the alarm chime as what plays (it does while an alarm rings or is snoozed), `title` (in `now`, in the `track` event and in a new `history` entry) is "The alarm (the Sonos chime)" or its translation, not something to compare with. `history` keeps the words of the day it was written.

| Command | What you get |
| --- | --- |
| `check` | `sonostune`, `system`, `speakers` (`number`, `room`, `model`, `software`, `address` masked, `control`: `answers`, `upnp_off` or `no_answer`, `reaches_us`: `yes`, `no`, `failed` or `not_checked`, `connection`: `wifi`, `cable` or null, `signal`: `good`, `fair`, `weak` or null, `pair_other_connection` (only for a pair whose other half is connected differently), `battery_low_percent` (only when the battery is low and not charging), `stereo_pair`, `sub`, `surrounds`, `grouped_with`, `backup_not_compared` (the same fields, only when other rooms were compared and this speaker was left out: `why` is `no_commands` when it takes no commands, `no_layout` when the backup does not say which speaker does which job in its room, or `not_in_backup` when its room is not in the backup at all), `layout`: null when the speaker gives no map of its room and there is no comparison with a backup, else `state` (`read`, also for a map with one speaker in it (one place), `no_map` when the speaker gives no map of its room, which counts as the speaker alone in its room and only shows when `compared_with` is there, `map_unreadable` when the speaker's map cannot be read, or `layout_not_read` when the room's layout could not be read from the network just now), `speakers` (empty unless `read`; each with `job`: `front`, `front-left`, `front-right`, `left-rear`, `right-rear`, `rears` (one unit that plays both rears), `sub`, `pair-left`, `pair-right` or `unknown`; `model`, or null; `status`: `answers`, `silent` when the room's layout lists it and it does not answer, or `not_listed` when the room's map names it and the layout does not list it) and `compared_with` (null, or with `backup_file`, the file's name without its folder or null, `backup_made`, the local date and time or null when the backup does not say, and `differences`, each with `change`: `gone`, `added`, `swapped` or `changed`, `job` and `other_job`, which is the other job for `swapped` and the job now for `changed`), only with a backup; a room with no map is compared as its main unit alone, so a Sub that was taken out is `gone` and the bar itself is not), `tried` (only when no speaker was found: `searched_from`, `connections_known`, `vpn_may_be_on`, `search_failed`, `sonos_answered`) `backup_not_compared` (only when a backup was given or found and nothing was compared: `why` is `unreadable` for a damaged or too new file, `no_answer` when no speaker was found or described, `no_commands` when speakers were found but none takes commands (for example their UPnP setting is off: the advice for each is above it in the report), `no_rooms` when none of the rooms we see is in it, or `no_layout` when it has no layout for them; `backup_file`, the file's name or null, and `backup_made`, the local date and time or null), `setup` (`state`: `first`, `same`, `changed` or `not_compared`; `last_whole`, the local date and time, only when it changed; `changes`, each with `part`, `room` and `change`, which is `gone` or `new`; `upnp_off_rooms`; `not_kept`) and `text` (the same report as plain text) |
| `check --nerds` | `sonostune`, `verdict` (`clean`, `errors`, `partly` when no errors were seen but not every speaker gave a count of them or a room could not be read, `no_numbers` when no speaker gave numbers, or `stopped`), `errors_on` (room, job and model of each speaker with errors, drops or answers that did not come, each once) and `not_checked` (the speakers that gave no count of errors, named the same way). Both are in the language of the run, so a script decides on the per-speaker fields (`errors`, `dropped`, `answers_missed`, `counting_restarted`) and uses these two only to show a person. The other fields: `rooms_not_read` (how many of the rooms asked for could not be read at all and are not in `speakers`; the verdict is never `clean` when it is above 0), `seconds` (between the two looks), `speakers` (`number`, `room`, `role` (`main`, `sub`, `left-rear`, `right-rear`, `left`, `right` or `other-N`), `model` (null when the speaker does not say it), `wifi_mode` (`station`, `satellite`, `other` or null), `channel`, `own_link_channel`, `noise_floor_dbm`, `in_mbit_s`, `out_mbit_s`, `in_packets_s`, `out_packets_s`, `errors`, `dropped`, `phy_errors` (signals the radio could not make out, not part of the verdict; these seven are null when the speaker gave no number. When any counter of a speaker went down between the two looks it started counting again: `counting_restarted` is true, and the traffic four, `errors`, `dropped` and `phy_errors` are all null, never a guess. The speaker sets its signal count to zero at every read, so `phy_errors` is the number of the second look. It is null when one of the looks did not give it. Over less than a second apart the traffic four are null, the errors and drops are not), `total_in_bytes`, `total_out_bytes`, `total_errors`, `total_dropped` (since the speaker started counting. Some speakers, a Sub Mini for one, count nothing on their own links: the traffic is then that of the bridge, and `errors`, `dropped`, `total_errors` and `total_dropped` are null unless a link did count one), `counting_restarted`, `answers_asked`, `answers_missed`, `answer_ms_lowest`, `answer_ms_middle`, `answer_ms_highest`, `trueplay_tuning`: `on` (a Trueplay tuning, and it is on), `off` (there is one, but it is off), `unavailable` (the speaker says there is none it can use: mostly it has no tuning, but on one set a soundbar that had taken one said this until every speaker had one) or null when the speaker did not say, which is never to be read as `unavailable`) and `text`. `rooms_partly_tuned` lists the names of the rooms where some speakers have a tuning and others say `unavailable`, and is empty otherwise: Trueplay may not switch on for such a set (this was seen on one set). The tuning is one read of the speaker's Trueplay status on its newer local connection, beside the first look. A speaker that stays silent there can make the run up to 2 seconds longer. It takes about 10 seconds, only reads, and holds no address. `--nerds` cannot go with `--watch` or `--backup` |
| `rooms` | `rooms`: a list of `room`, `address`, `uuid`, `in_use`, `pinned`, pinned rooms first, and `battery` (see the battery note below) |
| `status` | `room`, `address`, `volume`, `muted`, `bass`, `treble`, `sub`, `surround`, `height`, `loudness`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `left_rear_distance`, `right_rear_distance`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_input`, `atmos_why`, `transport`, `now_playing`, and `battery` (see the battery note below) |
| `volume`, `sub`, `speech`, ... (no value) | `setting`, `available`, `value`, `message`. For `volume` in a group of rooms also `group_volume` and `rooms`: a list of `room`, `uuid`, `volume` |
| `now` | `room`, `address`, `source`, `state`, `title`, `artist`, `album`, `position_s`, `duration_s`, `controls`, `art` |
| `profiles` | `profiles`: a list of `name`, `saved`, `about`, `changed` (true for one of the four that has your own sound). `about` says what a built-in profile is for, and is null for a profile you saved and for one of the four that has your own sound |
| `export` | `ok` and `message`: the profile as one line of text, starting with `sonostune1:`. `--qr` changes nothing here: a script gets the text |
| `import` | `ok` and `message`: what was saved, what it sets and what the room leaves out (or that the room couldn't be checked). Errors use the usual shape: a damaged text is `failed` with a message that says to copy it again |
| `favourites`, `playlists` | a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `service` |
| `playlists PLAYLIST --delete` | the same answer as the commands that put music on (see above): `message` says the playlist was deleted, `title` is its name, `room` the room asked. Without `--yes` it is `needs_yes` and nothing changes. A playlist that changed since the list was read, one that is still in the list after the speaker said yes, and one that is not a Sonos playlist are errors with a message that says what to do |
| `playlists PLAYLIST` | `playlist` (`number` in the list of playlists, `id`, `title`), `songs`: a list of `number`, `title`, `artist`, `album`, and `total` (how many it holds: what the speaker says, or the count when the read reached the end; `null` when the speaker gave no number and the read stopped before the end, in which case `more` is true), `left_out` (entries it listed without details, not shown) and `more` (true when fewer songs are here than `total`: a long playlist read up to 500 songs, a speaker that was slow or stopped giving songs, or a later part that could not be read). An empty playlist has an empty `songs`. A playlist that is gone, or a first part that can't be read or is slow, is an error with a message that says what to do |
| `library` | `servers`: a list of `number`, `name`, `address`, `id`, and `note` (text, or null) |
| `library SERVER [PATH]` | `server`, `folder` (`id`, `title`; null for one song), `items`: a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `track_number`, `duration_s`, `count`, and `total`, `skipped`, `truncated`, `search` (the words, or null) |
| `shuffle`, `repeat`, `crossfade` | `ok`, `message`, and the state as the speaker has it after the command: `shuffle` (true or false), `repeat` (`off`, `all` or `one`) and `crossfade` (true or false). `shuffle` and `repeat` are null when the speaker is in a play mode sonostune doesn't know; `crossfade` is never null. A source with no queue (radio, TV, line-in) is an error with a message and what to do |
| `queue` | `room` (the leader when grouped), `update_id`, `current`, and `tracks`: a list of `number`, `title`, `artist`, `album`, `duration_s` |
| `alarm`, `alarm list` | `alarms`: a list of `id`, `enabled`, `time`, `days`, `volume`, `plays`, `room`, `this_room`, `include_grouped`, `also_in`, and `unreadable` |
| `auto list` | `rules`: a list of `number`, `when` (`tv`, `atmos`, `surround`, `stereo`, `music`, `line-in` or `any`), `between`, `action` (`profile`, `join`, `lead` or `nothing`), `profile` (null for a rule that groups, or one that only sets the light or the lock), `rooms`, `regroup`, `light` and `lock` (true, false, or null when the rule leaves it alone), `description`, `never_fires`, and `unreadable_lines`. It doesn't search for speakers. `never_fires` is filled in only when it can ask the speaker you used last (or the address you gave with `--room`) and that speaker answers; otherwise it is `null` |
| `sleep` (no time) | `active`, `seconds_left` |
| `suggest` | `result`, `message`, `measured_at`, `age_days`, `note`, `setting`, `from`, `to`, `hz`, `from_hz`, `to_hz`, `db`, `wobble_db`, `tried`, `tried_message` |
| `version`, `version --check` | `sonostune` (the version you run), `checked` (false for plain `version`, which asks nobody), and, for `--check` only, `latest`, `standing` (`newer`, `same` or `ahead`), `newer` (true or false), `page` (where to download) and `notes` (what is new, null when there are none); all null without `--check`, and `text`, the same sentences the plain output shows. `version --check` asks GitHub once; with `SONOSTUNE_NO_NETWORK=1` it refuses at once |
| `compare` | `compared`, `before`, `after`, `before_volume`, `after_volume`, `summary`, `note`, `overall_db`, `level_corrected`, `bands_judged`, `bands_too_quiet`, `bands_without_wobble`, `bands_in_one_file`, `changes_within_chance` (true when a few bands changed, but too few to rule out chance), `bands`, `skipped_files`, and `before_software`, `after_software` and `software_note` (null when a file has no version, or both are the same) |

**Examples**

```sh
$ sonostune --json rooms
{"version":1,"rooms":[{"room":"Living","address":"192.168.1.20","uuid":"RINCON_000E58AAAAAA01400","in_use":true,"pinned":false}]}

$ sonostune --json status
{"version":1,"room":"Living","address":"192.168.1.20","volume":33,"muted":false,"bass":0,"treble":0,"sub":2,"surround":null,"height":0,"loudness":true,"night_sound":false,"speech_enhancement":"off","status_light":false,"touch_lock":false,"trueplay":"on","tv_input":{"code":59,"name":"Dolby Atmos (DD+)","family":"atmos"},"atmos_why":null,"transport":"playing","now_playing":"TV"}

$ sonostune --json sub
{"version":1,"setting":"sub","available":true,"value":2,"message":null}

$ sonostune --json now
{"version":1,"room":"Living","address":"192.168.1.20","source":"queue","state":"playing","title":"Song","artist":"Band","album":"Record","position_s":83,"duration_s":200,"controls":{"pause":true,"next":true,"previous":true,"seek":true},"art":null}

$ sonostune --json favourites
{"version":1,"favourites":[{"number":1,"id":"FV:2/1","title":"Jazz FM","kind":"radio","artist":null,"album":null,"service":"TuneIn Radio"}]}

$ sonostune --json queue
{"version":1,"room":"Living","update_id":7,"current":2,"tracks":[{"number":1,"title":"Song","artist":"Band","album":"Record","duration_s":215},{"number":2,"title":"Other song","artist":null,"album":null,"duration_s":null}]}

$ sonostune --json alarm
{"version":1,"alarms":[{"id":"1","enabled":true,"time":"07:30","days":"Mon to Fri","recurrence":"weekdays","on_days":["mon","tue","wed","thu","fri"],"volume":20,"plays":"the Sonos chime","source":"chime","room":"Living","this_room":true}],"unreadable":0}

$ sonostune --json auto list
{"version":1,"rules":[{"number":1,"when":"tv","between":"22:00-07:00","profile":"Late","description":"when the TV is on, between 22:00 and 07:00, use Late","never_fires":null}],"unreadable_lines":[]}

$ sonostune --json sleep
{"version":1,"active":true,"seconds_left":5400}

$ sonostune --json compare
{"version":1,"compared":"trueplay_on","before":"trueplay-1.csv","after":"trueplay-2.csv","before_volume":12,"after_volume":12,"summary":"Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.","note":null,"before_software":null,"after_software":null,"software_note":null,"overall_db":0.0,"level_corrected":true,"bands_judged":6,"bands_too_quiet":0,"bands_without_wobble":0,"bands_in_one_file":0,"changes_within_chance":false,"bands":[{"hz":63.0,"before_db":0.0,"after_db":4.0,"diff_db":4.0,"wobble_db":0.71,"changed":true}],"skipped_files":[]}
```

**What the fields mean**

- **Units are in the name** where there is one: `position_s`, `duration_s`, `seconds_left` are whole seconds, `_db` is decibels (two decimals), `hz` is hertz. `volume` is 0 to 100. `bass`, `treble`, `sub`, `surround`, `height` are the same steps the commands take (`bass` and `treble` -10 to 10, `sub` and `surround` -15 to 15, `height` -10 to 10). `music_surround` is -15 to 15, `audio_delay` is 0 to 5 steps (not milliseconds) and `sub_crossover_hz` is 50 to 110.
- **`battery`** is in `status` and in each room of `rooms` only for a speaker that can have one (a Move or a Roam). A speaker without a battery has no `battery` field at all. It holds `percent` (0 to 100) and `charging`: true on its charging base or a USB cable, false on the battery, null when the speaker did not say. When the speaker said which model it is and then did not answer about the battery, both are null. That is not a fault: a Move that sleeps often does not answer. A sleeping Move that did not even say its model has no `battery` field, like a speaker without a battery, so do not rely on the field being there. `check` has `battery_low_percent` only when the battery is under 20 percent and not charging.
- **`status`** has null for what this speaker doesn't have: no sub means `"sub": null`. The same goes for the home theatre extras (`surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `left_rear_distance`, `right_rear_distance`, `sub_crossover_hz`): null when the speaker doesn't have the hardware, and also when it gave a number Sonos doesn't allow. `left_rear_distance` and `right_rear_distance` are `far` (more than 3 m), `middle` (0.6 to 3 m) or `near` (less than 0.6 m): how far each rear speaker is from where you sit. They are steps, not times, and only those three are ever shown or written. `trueplay` is `on`, `off` or `not_tuned`. `speech_enhancement` is `off`, `low`, `med`, `high` or `max`. `transport` is `playing`, `paused`, `stopped` or `starting`. `tv_input.family` is `atmos`, `dolby`, `pcm`, `silent` or `other`. `atmos_why` is null unless the speaker plays Atmos and the TV sends a lesser format. Then it is `{"summary": "...", "causes": ["..."]}`: one sentence and the things to check, in the language of the program.
- **A single setting** is `available: false` with the reason in `message` when the speaker doesn't have it (no sub, no TV input). `value` is a number, `true` or `false`, or a word for speech enhancement. It is null when the speaker doesn't say. The names are `volume`, `bass`, `treble`, `loudness`, `sub`, `surround`, `height`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode` (`ambient` or `full`), `music_surround`, `audio_delay`, `left_rear_distance`, `right_rear_distance`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_volume`.
- **`now`**: `source` is `tv`, `line_in`, `queue`, `spotify`, `radio`, `file`, `stream`, `other_room` or `nothing`. `state` is `playing`, `paused`, `stopped` or `starting`. `controls` says which of `pause`, `next`, `previous`, `seek` this source allows. A radio station has no `duration_s`. `art` is the art address without its query (everything from the question mark on), so your account number never shows. It is for display only: a script can't fetch the picture from it.
- **`queue`**: `number` is what `queue play` takes. `current` is the number of the track playing from the queue, null when something else plays. `update_id` is the speaker's number for this state of the queue. `duration_s` is null when the speaker doesn't say.
- **`library`**: `number` is what `library` takes for the server and for a step in a path. `kind` is `album`, `artist`, `playlist`, `genre`, `folder` or `song`; `id` is what `--id` takes. `skipped` counts video and pictures that were left out, `elsewhere` songs left out for an address on another machine, `truncated` is true when the list was cut: the folder holds more than the 2000 things we read, reading it took longer than 30 seconds (only for the Sonos library), or the server stopped before its own count was reached. The Sonos library you set up in the Sonos app is a server too: its `id` starts with `sonos-library:`, and its `kind` can also be `composer`. `note` says the library is still being read, or that none is set up, and is null otherwise. With `--search WORDS` the listing is the search result, `search` holds the words, and each `id` opens or plays that result with `--id`. A song's `id` (it starts with `S://`) does the same: `--id ID` alone gives that one song (`folder` is null), `--id ID --play` plays it. The names of the groups in a path (`Songs`, `Albums`) are in the language of the program, so a path with one in it breaks in another language: numbers (`1/6`) and `--id` work in every language. Playing (`--play`, `--add`) has no JSON answer. In scripts use the server's name, not its number: numbers follow the order of the list, which changes when a server is switched off, and shifts by one when the room has a Sonos library (it is first).
- **`playlists` with a name** gives one playlist and its songs (see the table above), not the list of playlists, so the two have different fields.
- **Alarm times** are the speaker's own clock, as in the Sonos app. `number` in `favourites` and `playlists` is what `play --favourite` takes.
- **`suggest`**: `result` is one of `try`, `flat`, `noisy`, `no_setting`, `at_limit`, `changed`, `old_file`, `room_dip`, `room_peak`, `rolloff`, `bright` or `low_rolloff` (fixed words), and `message` is the sentence for a person. The fields about the step (`setting`, `from`, `to`, `hz`, `from_hz`, `to_hz`, `db`, `wobble_db`) are null unless `result` is `try`. `db` is positive when that part is louder than the rest. `tried` is true only when `--try` was given and the step was taken, and `tried_message` then says how to undo it. Only in builds with the measuring feature.
- **`compare`**: a band is `changed` only when its difference is bigger than the measurements' own wobble. `wobble_db` is null when a file has no wobble to judge by, and `overall_db` when the overall level couldn't be worked out. `compared` is `trueplay_on` or `room_only` (with `--room-only`). `before_software` and `after_software` are the software versions the two files were measured at, and `software_note` is a sentence when they differ; all three are null when a file has no version. `compare` is only in builds with the measuring feature, like the plain command.
