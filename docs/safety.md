# Safety, backups and your files

## What sonostune puts back

Anything sonostune changes on the speaker to do its job goes back when it is done, however it ends: finished, stopped, failed, or killed.

- **A measurement** puts the volume, the measured setting (Trueplay or another), the source and the group back. The noise never plays louder than volume 40. See [Measuring](measuring.md).
- **A fade,** an announcement and a profile for a while (`--for`) put the volume, the music and the sound back. A volume that goes back never goes above the room's ceiling as it is then, also when you set or lowered the ceiling while the job ran. See [Playing music](music.md) and [Rules, timers and alarms](rules-and-timers.md).
- **Moving music** and **switching to a line-in** put the rooms back if they fail half way. See [Rooms, groups and sources](rooms.md).
- **After a kill or a power cut,** a note on disk lets the next start put back what still looks like ours. It leaves what you changed yourself. `sonostune recover` does it by hand, and `sonostune recover --forget` throws the note away.
- **The background service** puts every rule's sound back when it ends. On Windows a forced stop (the task is ended, or the computer is switched off) cannot run anything, so the sound stays as it was until the service starts again, or until `sonostune recover`. On a Mac and on Linux the system first asks the service to end and waits a minute.
- **Undo** puts back the sound from before your last change, for each room.
- **UPnP.** sonostune never changes the speaker's UPnP switch. See [Troubleshooting](troubleshooting.md).

What it does not do: it never reads, logs or stores account tokens from the speaker, and it never writes a raw notice from the speaker to disk. A favourite or an alarm can carry details of your music account. Those go back to the speaker as they came and are never shown, logged or saved. A check report leaves out account tokens, serial numbers, hardware addresses and unit ids. It makes no noise on the speaker without you starting it.

## Music from the Spotify app or AirPlay

`say`, `announce`, `line-in`, `move` and `measure` (and `sub-helper`) put your music back by loading its address again. That works for the queue, a radio station and the TV. Music you started from the Spotify app or from AirPlay is a link to that app, and sonostune can't start it again. So before anything changes, sonostune looks at what plays. If it is one of those, it says so and asks, for example "Spotify is playing in Den, and sonostune can't put it back. If it is interrupted, you start it again in the app. If it does not start, choose the speaker again in that app. Go on?" Answer no and nothing changes. `move` asks in its own words: moving may stop the music, and then you start it again in the app. The window asks the same way (a dialog, or a tick box in the measure box).

In a script there is nobody to ask: without `--anyway` the command stops, changes nothing and gives the error code `cant_put_back`. If several rooms play such a session (`announce --all`), the message names all of them. Add `--anyway` to go on. If something does not come back, the message names the source, for example "did not go back to Spotify". Only the start of the address is read to tell these apart, never the whole address. `measure` has no `--json`, so it has no code there.

After a kill (a power cut, a closed terminal) only the TV, the line-in and the queue are selected again, and they may stay stopped, because the note may not keep an address with account details in it. The message says so and tells you to start the rest again in the Sonos app. If music from an app like Spotify does not start, choose the speaker again in that app: Spotify only plays on the speaker once the app picks it again. A measurement that stops your music for the quiet room says so before it does, and again at the end when it saw the music stop, and a run that was cut short says it at the next start. If the TV input was stopped for the quiet room and nothing else has taken the speaker since, the next start plays the TV input again, as a finished run does.

## Back up and put back

Updates and factory resets can wipe your setup. One file keeps what sonostune can read of it, and one command puts it back.

```bash
sonostune backup                 writes sonostune-backup.txt in this folder
sonostune backup house.txt       or a name you choose
sonostune restore house.txt      shows what would change, asks, then writes it
sonostune restore house.txt --yes   for scripts: no question
```

**What is in it:** for every room, all the settings it has (including the home theatre ones), its group, the profiles you saved (and your own sound for Film, Music, Late or Party, if you changed one), your alarms, your pinned rooms, your automatic rules and your scenes (each with its rooms, volumes, profile and favourite). A backup never replaces a file that is already there: pick another name or delete the old one. If the scenes list can't be read (it is damaged, or from a newer sonostune), the backup is still made without scenes, and the answer says so. It never says there were none. A scene that can't be kept whole (a favourite title longer than 120 characters, say) is left out and named. More in [Scenes](scenes.md#your-files).

**What is not in it:**

- **Temporary values of an automatic rule.** If a rule is in force while you back up, the backup keeps the sound from before the rule (sonostune holds it to put back), for each setting still at the value the rule left. If you changed a setting yourself since, your value is kept. A room that is being measured at that moment is named: back up again afterwards.
- **Trueplay tuning.** It can't be written back, so it is not saved. The Trueplay switch is, for a room that is tuned. If a room needs a tuning again, run Trueplay in the Sonos app. A tuning you made yourself and sent with `tuning send` is kept in a record of its own (see [Your own room tuning](own-tuning.md)), but that is not part of the backup.
- **Alarm music.** An alarm keeps its time, days, volume and room. What it played is not kept, because that can hold details of your music account. Such an alarm is put back with the Sonos chime, and the preview says which ones, so you set the music again in the Sonos app.
- **Anything from your account:** no tokens, no service details.

**Removing a saved profile** changes nothing on a speaker. `sonostune remove <name>` (and **Remove** on a profile's row on the Sound tab, in the window) asks first and can't be undone. A profile an automatic rule or clock rule uses is not removed: the message names the rules, and you change or remove them first, so a rule never finds its profile gone. A profile held for a while, an undo step and a note a killed run left keep the sound itself, not the profile's name, so they still work. A tag or launch shortcut that names the profile is outside sonostune: when it is used after the removal it says the profile is gone and changes nothing.

**An older sonostune reads such a backup too, but it leaves your own sound for the four out and says nothing about it. The four stay as the originals there. The same goes for the folder: an older version never looks in `own-profiles`, so it does not see them.**

**A restore never changes how your speakers are set up** (which one is the left rear, which is the Sub, a stereo pair). If the layout is different from the backup, the preview and the answer say so for the room, with one line for every difference (a speaker that is not part of the room, a new one, two that traded jobs), in the same words as the system check, and the restore goes on with everything else. Change the layout in the Sonos app.

**Restore shows first and changes nothing until you say yes.** It lists, room by room, each setting that would change, then the alarms, groups, profiles, pinned rooms, rules and scenes. For each scene that is added or replaced it says what the scene does (its rooms with their volumes, its sound profile and its favourite), and for a replaced one what you have now, so a file from somebody else can't change a scene without your seeing it. A room is named as it is here, because the scene finds it by its id. Scenes that stay are only named. Settings that are already right are not listed. In the window, **back up** asks for a folder and **restore a backup** asks for the file, then shows the same list with **put back** and **cancel**.

**On the phone** (Android test build) **Backup** under More does the same with the phone's own file picker: **Save a backup** and **Put a backup back**. The file is the same as the computer's and the plan, the list and the restore are the same code, so everything below holds there too. What the phone adds:

- **The picked file is not trusted.** It is read up to 1 MiB (more is refused, and the rest is never read), has to be text, and goes through the same strict parser. The app never learns a path or a file name from the picker, and the text of a backup is never logged.
- **"Saved" means saved. Save under a new name each time.** The phone writes the file, reads it back and compares it. The picker can return a file that already exists. Before writing, the phone always reads what it holds (whatever size the other app says): if it holds something, it keeps those bytes in memory (up to 1 MiB) and puts them back if the write fails. If it holds something the phone cannot read, or more than 1 MiB, nothing is written and the page says to pick another name. A file that held something is never deleted. A file that was already empty before you picked it (one you made yourself, say) is treated like a new one, so it can be deleted if the save to it fails. That still is not a guarantee for an older file: the old bytes are only in memory, so if the app is killed, the battery dies or the write hangs in the middle of a save over an existing file, that file can be left empty or half written. A new name for each backup avoids all of that. The page says which of these happened: nothing was saved and nothing is left behind, your earlier file is as it was, or your earlier file may be damaged. If the write takes more than 30 seconds the page says it is not saved, and one decision settles it: a write that comes back late undoes itself and never says saved, and a file that was written whole just in time is not called late. If the new file could not be checked (no size, no stream), nothing is written and the page says an empty file may be there.
- **Leaving the app.** The list is only good for that stay in the app and on that page: leave the page, or leave the app and come back, and it is dropped without changing anything. A restore that is writing stops when the app leaves the screen, puts back what it wrote (the same way as Cancel while writing on the computer) and says so. The put-back runs under the same wake lock as `say`, so it can go on for a moment after the window is gone. If Android ends the app anyway, nothing is put back by itself at the next start. What is left is the one step each room kept before the restore first wrote to it (a room that could not be read has none). The Undo at the top right of Sound uses it, also after a restart: switch to each room and press Undo there. That reverts only that room's sound settings, and only while nothing else changed in that room since. Alarms, profiles, pinned rooms, automatic rules and groups are not rolled back, so check them after a restore that was cut short. An answer from a picker that was open when the app was ended has no request to belong to: it does nothing, and a document it created is deleted again only if it is certainly empty.
- **Restore never runs with a measurement, an announcement or automatic profiles.** Same refusals as the computer, with the reason under the button.

- **A room that is gone** (not on the network now) is skipped and named. So are its alarms.
- **A room that is another model now**, or a different speaker with the same name, is skipped and named. Rooms are matched by the id the speaker keeps through a factory reset, never by name.
- **A room that lost its sub** (or its surrounds) gets everything it has. The settings it doesn't have are named as left out.
- **Alarms that are already there** are left alone, so putting a backup back twice never rings twice. Restore never deletes an alarm you have now that the backup doesn't. If a restore is cut short after it added an alarm and the speaker did not say the alarm's number, the alarm is removed again only when it is the one new alarm in the list that matches exactly what was written, and both lists could be read whole. Otherwise it stays, and the answer names it (time and room) so you can remove it in the Sonos app or with `sonostune alarm remove <number>`.
- **Some things are replaced, not added to.** Your pinned rooms and your automatic rules become the ones in the backup, and a saved profile with the same name as one in the backup is overwritten. The preview lists them first: every rule line and every value of a profile, and every setting with its old and new value, so a changed volume shows before you say yes.
- **Scenes are added to, like profiles.** A scene with a new name is added, one with the same name is replaced, and one you have that the backup doesn't stays. Restore never removes a scene. A backup from before scenes were kept leaves your scenes alone, and so does one that says there were none. A scene that names a room you don't have is put back as it is. A scene that was in the preview and that you deleted before you said yes is not brought back, and one you saved or changed since is not replaced: the scenes are looked at once more before anything is written, and the restore stops with a message and nothing written. If a scene changes while the restore runs (after that look), the scenes step catches it under the list's lock, and what was written before it (settings, alarms, profiles, pinned rooms and rules) is put back as for any stop; the groups come after the scenes and are not tried.
- **The automatic switch is never touched:** a restore writes the rules and leaves the switch where it is. If the backup had automatic profiles on, the preview and the answer say so, and you turn them on yourself.
- **Automatic profiles in force:** a restore does not start while a room of the backup still holds a value from an automatic rule (sonostune sees this from the note it keeps, and looks again right before the first write), and the window does not start one while its automatic profiles switch is on or the sound is still being put back. While a restore preview is open or a restore runs, the switch can't be changed. Both say so: turn automatic profiles off, wait until the sound is back, then put the backup back. A rule that writes at the same time would undo the restore, or the restore would undo the rule.
- **All rooms of the backup gone or another model:** nothing is put back, not even profiles and rules. `restore` says so, names each room and ends with a failing exit code (`nothing_restored` in `--json`).
- **A room is not joined to a room that is playing** when you say yes, because joining would start sound there. It is skipped, and the answer names it with the command to join it yourself.
- **A backup of a house that was grouped** puts the groups back too: rooms join the room that led them, and a room that played alone leaves its group.

**If it stops before the first step** (you press Ctrl-C at once, a measurement started, a room is in use, or a scene changed since the preview), it says "Stopped before anything was changed" with the reason, and there is nothing to put back.

**If it stops halfway** (a speaker says no, or can't be reached, you press Ctrl-C, or sonostune itself crashes), nothing after that step is tried and what was written is put back as it was: settings, alarms, pinned rooms, rules and scenes. The scenes are only put back while the list is still as the restore left it: a scene you saved or removed since stays, and the answer lists the scenes step as one that could not be put back. A setting that failed halfway is put back too, to what it was just before. If sonostune is killed outright, nothing can run: each room's sound from before is kept, so `sonostune undo --room "<room>"` puts it back. The answer lists what was written and put back, what could not be put back (a new profile you saved stays, and `remove` takes it away when you want, while your own sound for Film, Music, Late or Party that the restore made new is taken away again, so the original is back; groups are left as they are, because joining or leaving can start sound) and what was not tried. When it stops before the first write (a room is in use, a scene changed since the preview), the answer says that nothing was changed. Run `restore` again once the problem is fixed: what is already right is left alone. Each room's sound from before is also kept, so `sonostune undo` works for it too.

**The file** is plain text, so you can read it. The first line is `sonostune-backup 1` (the version) and the last line is `end`: a file that was cut short is noticed, and a file from a newer sonostune says to update. A damaged line is named by its number. Sections start with `[room]`, `[profile]`, `[changed]` (your own sound for one of the four), `[alarm]`, `[pins]`, `[scenes]` and `[rules]`, with one `key = value` per line, and settings are `set vol = 33`. A key this version doesn't know is ignored. `[scenes]` has one `scene = <name>` line for each scene, followed by its `room = <unit id> <volume or -> <room name>` lines and an optional `profile = ` and `favourite = ` line. It is there when the scenes could be read, also with nothing under it (a house with no scenes), and left out when they could not be read, so a file without it knows nothing about scenes and a restore leaves your scenes alone. The version stays 1: an older sonostune (0.5.1 and before) skips a section it does not know, so it reads such a backup and ignores the scenes without saying so. Every line of the section is kept short enough for it, and a room name inside a scene is cut to 40 characters. It holds each room's id and name, and one `seat = <unit id> <job>` line for each speaker of the room (a speaker on its own has one, with the job `front`; a room whose layout could not be read when the backup was made has none, and the backup says so) (the job is `front`, `front-left`, `front-right`, `left-rear`, `right-rear`, `rears` (one unit that plays both rears), `sub`, `pair-left`, `pair-right` or `unknown`). That is how `sonostune check --backup` and `restore` tell later whether a speaker is gone or left and right are swapped. An older sonostune skips those lines, and this version reads a backup that has none.

**What a unit id holds.** A backup now keeps the unit id of every speaker in a room, not only the main one: the sub, the rear speakers and the other half of a pair too. A unit id is `RINCON_` followed by twelve hex digits and `01400`, and those twelve digits are the speaker's hardware (MAC) address. So the id points at that one physical speaker. That is why a check report never shows a unit id, and why a backup file is for you only: don't share it or put it somewhere public.

```text
sonostune-backup 1
created = 1765187000

[room]
id = RINCON_000E58FE3AEA01400
name = Living room
model = Sonos Arc
has = sub height tv
group = alone
set vol = 33
set sub = 2

[alarm]
room = RINCON_000E58FE3AEA01400
start = 07:30:00
recurrence = WEEKDAYS
volume = 25
chime = yes

[scenes]
scene = Dinner
room = RINCON_000E58FE3AEA01400 25 Living room
room = RINCON_000E58FE3AEB01400 - Kitchen
profile = music
favourite = Jazz
...
end
```

`restore` asks a question, so `--json` refuses it unless you add `--yes` (`backup` answers). With `--json --yes` nothing is shown first: you have already said yes. A backup covers every room, so neither works with `--room`.

## Where your settings live

One folder holds everything we keep: the undo step, the short-lived notes about a run that is changing your speaker (`notes`, removed when it ends), your profiles, your measurements, saved room tunings and what `tuning watch` heard (the `tuning` folder), the room you picked and the rooms you pinned (`pinned.txt`, one name per line), the language you picked in the window (`language.txt`), whether the window's Expert settings switch is on (`expert.txt`, there only while it is on), the note `check` keeps about your rooms, pairs and subs (`setup.txt`), your scenes and the undo step of the last scene (`scenes.txt`, `scene-undo.txt`, see [Scenes](scenes.md)), what the background service could not put back (`service-left`) and its lock files (the `locks` folder, so two copies don't work on one room), the rooms that `pause --all` paused and has not started again (`paused.txt`: the room, the time and a number for what played, never the music's address), and the history of what played if you turned it on (`history.txt`, and `history-on` is its switch).

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/sonostune` |
| Windows | `%APPDATA%\sonostune` |
| Linux | `~/.config/sonostune` |

Only you can read these files on Mac and Linux. A file in the folder that is far bigger than anything sonostune writes (over 64 KB for a profile, an undo step or the last room, over 1 MB for `auto.txt`) is not read: sonostune names the file and says to move it or delete it. Delete the folder to start over. The `SONOSTUNE_CONFIG` environment variable points it somewhere else. If your computer has no home folder (some servers and containers), sonostune says so and saves nothing until you set `SONOSTUNE_CONFIG`. Files you edit by hand, like profiles and `auto.txt`, can be saved in Notepad: the invisible mark it adds at the start is ignored.
