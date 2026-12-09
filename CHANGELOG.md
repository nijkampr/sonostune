# Changelog

What changed in each version of sonostune, in plain words. The newest version is first.

## Unreleased

### New

- **Say something from the window.** A new section has a text box with **say it**, a **play a sound** button for a file, a choice between this room and every room, and an **own volume** for the announcement. It runs while you watch, with a **stop** button. Stopping, or closing the window in the middle of it, puts the music and the volume back, the same as `say` and `announce`. It asks first when a room plays music from another app, like Spotify, because that can't be put back. The phone doesn't have it yet.
- **A profile as a QR code, for your phone.** `sonostune export evening --qr` draws a code in the terminal, and **share a profile** in the window shows the same code under the text. Scan it with your phone's camera, and the Android test build opens, asks **Save this profile?** and saves it only when you say yes. Nothing is played and nothing on the speaker changes. `import` also takes the link the code holds.
- **A rule can start music.** `sonostune auto add any 07:00-09:00 +play "Morning radio" +volume 15` starts that Sonos favourite when the time begins, and pauses it when the time ends, but only if it is still that music. A room that already plays is left alone, and the volume never goes above its ceiling. It works with `+lead`, so one rule can group rooms and start the radio. Only stations and single songs start, not playlists. The window's rule form has boxes for it. Not tried on a real speaker yet.
- **Tab completion.** `sonostune completions bash` (also `zsh`, `fish` and `powershell`) prints a script for your shell. Once it is loaded, Tab finishes commands and options, and room names and profile names too. It reads only the settings folder, never the speaker. The command line page in the docs says where to put the script.
- **A question before music from the Spotify app or AirPlay is interrupted.** `say`, `announce`, `line-in`, `move` and `measure` used to put your music back by loading it again, which does not work for music you started in the Spotify app or over AirPlay. You heard the announcement and then silence. Now sonostune looks first, says that it can't put that back, and asks "Go on?". Answer no and nothing changes. The window asks too. Scripts add `--anyway` to go on, and get the error code `cant_put_back` without it. A message about something that did not come back now names the source, and the note after a kill says that only the TV, the line-in and the queue come back by themselves.
- **`check` says how each speaker is connected, and whether your setup changed.** Each speaker shows Wi-Fi or network cable. Two speakers of a stereo pair on different kinds of connection get a line of their own. `check` also keeps a note of your rooms, pairs, surround speakers and subs, and the next check and the window say what is different and when it was last as before. It only reads: nothing is repaired. `--json` has both (`connection` and `setup`). The Wi-Fi signal is not shown yet, because we have not found where a speaker reports it.

### Better

- **A fixed volume is noticed.** A Port, an Amp or a Connect can have its volume set to fixed in the Sonos app, and then it ignores volume commands. sonostune now reads that. The window shows no volume slider for such a room, with one line that says why. A volume change, a profile or rule with a volume, `fade`, `ceiling` and an announcement with `--volume` leave the volume alone, change nothing else by mistake, and say to set the volume to variable in the Sonos app. In a group, a fixed room has no slider of its own. Tested only against a test speaker: I haven't seen how a real Port or Amp answers yet.
- **The README is shorter and has pictures.** It now covers installing (including how to open the Mac app the first time), the first run, the window with screenshots, the command line, rules and timers, measuring, what sonostune puts back and troubleshooting. The long parts moved to their own pages in the `docs` folder, and every one of them is linked from the README. The commands are listed by task.
- **One card for what plays.** The window used to show the song in one box and a "TV input, idle" box below it, even while music played. Now there is one card. Music shows the track, where it comes from, Trueplay on or off and whether the room is muted. While the TV input plays, the same card shows the TV's sound format (Atmos, Dolby and so on) in big letters. A card with nothing playing still shows the old box.
- **The sound quality, when the speaker says.** Under the track the card shows what the speaker told us about the file, for example "FLAC, 16-bit, 44.1 kHz" or "MP3, 320 kbps". If the speaker doesn't say (most radio and streaming services), nothing is shown.

### Fixed

- **An announcement now stays under a room's volume ceiling.** `say` and `announce` with `--volume` could play louder than the ceiling you set for a room, and so could a room that was already above its ceiling. Now they play at the ceiling at most, and say so. If the ceilings can't be read, nothing plays and the message says what to check.
- **The volume buttons line up on a phone.** The plus button sat a few pixels lower than the minus button on a narrow screen. Both are now the same size and on the same line. On the desktop the row also uses its width better: the slider is longer, because the row now counts the real size of the buttons.
- **Spotify shows its album art in the window, and says it is Spotify.** When you played from the Spotify app, the art was a plain square and the source read "an internet stream". The window now asks the speaker for its own copy of the art, and the source reads Spotify. Not tried on a real speaker yet. If the square is still there, open an issue on GitHub. `now` and `now --json` show the art address without its query, so your account number never shows. The `art` field in `--json` is for display only: with no query, a script can't fetch the picture from it.

### Behind the scenes

- **The test speaker can be in more states.** It now plays Spotify from the Spotify app and through Sonos, AirPlay, a radio station with and without a track title, music while the TV input is idle, and the TV on. It can refuse to load a source again or to seek in it, hand out album art, and send its notices twice, late, or all at once when the subscription starts. Each state has a test that follows it from the speaker's answer to what the window shows and to what is put back after an announcement. The demo has the same states, for tests and screenshots.

## 0.4.0 (2026-12-08)

This is a big one: fades, announcements, a volume ceiling, backups, measurement helpers, more rules and a calmer window. There is still **no phone app to install**. The Android build is a test build (see the end).

### Before you upgrade

- **`sonostune get` prints the setting's fixed name.** It said "volume is 20" and now says "vol is 20", the same word you type in `sonostune set`. It never changes with the language, so scripts can read it.
- **A settings file that is far bigger than anything sonostune wrote is not read.** That covers a profile, the rules, an undo step, a backup and a playlist. The message names the file and says to move it or delete it.
- **Measurements from before this version have no room and no software version.** The update notice and `suggest` skip them. Measure once more to start.
- **Not tried on a real speaker yet:** the fades (`fade`, `sleep --fade`, soft alarms), `say` and `announce`, `blind`, `backup` and `restore`, `suggest`, `sub-helper`, `--for`, the volume ceiling (also the window's), `line-in`, `move`, the update notice, and on the Android test build the share, the app icon shortcuts and the NFC tags. Everything here is tested against a fake speaker. Tell us what you find.

### New: sound and rooms

- **Fades.** `sonostune fade out 20m` lowers the volume over 20 minutes, pauses, and puts the volume back so the next song is not silent. `sonostune fade in 10m` starts quiet and climbs to the room's current volume (or `--to 25`), and starts the music if it is stopped. It never goes above the room's ceiling. The speaker has no fade we can count on, so sonostune sets the volume in small steps and has to stay open until it is done. If it is stopped, fails or is killed, the volume goes back, and a volume you turn yourself stops the fade and is left alone. The window's **Fade...** button has the same lengths, shows the time left and has a **Stop the fade** button. The demo has no fades.
- **Fades for the sleep timer and for alarms.** `sonostune sleep 45m --fade 5m` lowers the volume over the last 5 minutes, pauses, and puts the volume back. If sonostune is closed, the timer on the speaker still stops the music, only without a fade. `sonostune alarm add 7:00 --volume 30 --soft 10m` makes an alarm that starts at a third of the volume (at least 5) and climbs to 30 over 10 minutes while `sonostune alarm soft` is open. Without sonostune open that alarm still rings, only at the lower volume, and the answer says so. The climb starts only when the alarm rings by the speaker's own clock, and happens once a day. The window has neither yet.
- **Announce something, and the music comes back.** `sonostune say "Dinner is ready" --all` says it in every room, and `sonostune announce doorbell.mp3` plays a sound file. When it ends, every room goes back to what it did: queue music at the same track and place, a radio station, TV sound, a paused room still paused, and each room's own volume (`--volume` sets the announcement's own). A group hears it through its leader and is never taken apart. It puts things back on Ctrl-C, when the speaker says no, when it runs longer than 2 minutes and when sonostune itself breaks. `say` works on Mac, Windows (its built-in voice) and Linux (espeak-ng, espeak or flite). Both take `--json`, and the README has a doorbell recipe. Fades and announcements also work while `auto` or the window runs: those pause for the length of the fade and carry on after. The phone can't say a message yet.
- **A volume ceiling for a room.** `sonostune ceiling 40` sets the highest volume a room may have, `sonostune ceiling off` takes it away and `sonostune ceiling` lists them. When anyone goes above it, from any app or the buttons on the speaker, sonostune turns the volume down to it within a couple of seconds. It only ever turns a volume down, and in a group each room keeps its own ceiling. A rule can set one too (`sonostune auto add any 22:00-07:00 +ceiling 30`), and the lowest ceiling of every rule that fits holds. Profiles, the volume that comes back after a rule, moved music and new alarms all stay under it, and a measurement that would need more is refused before any noise. The window has a **volume ceiling** switch and slider. `ceiling --json` lists the rooms.
- **What the ceiling needs.** It only works while sonostune runs: the window open (also with automatic profiles off), `sonostune auto` running, or `sonostune ceiling watch`. A ceilings file that can't be read is never taken for "no ceiling": sonostune stops and says what to fix.
- **A profile for a while, then back.** `sonostune late --for 2h` switches to the Late profile and, when the time is up, puts the sound from before back. It works with film, music, late, party and any profile you saved. A setting you changed yourself in the meantime stays as you set it. Ctrl-C ends it early, and after a kill or a power cut the next start puts the sound back. It can't be longer than 12 hours, and `--json` refuses it. The window has a **for a while** row with the time left and an **end now** button.
- **Move the music to another room.** `sonostune move Kitchen` makes what plays here go on in Kitchen and stop here. The queue, the place in the track and the volume go along, and a radio station moves the same way. The window has **move music...** next to **join...**. The TV and a line-in can't move. A Kitchen that is in another group or already plays something is left alone. If it fails half way, both rooms are put back.
- **Play the line-in.** `sonostune line-in` switches a room to its line-in (the socket for a cable), and `sonostune line-in --from Shed` plays the line-in of the Shed in this room. The window has **line-in...** next to **move music...**. A speaker without a line-in says so and changes nothing. If the room switches but can't start, it goes back to what it played before, and a TV input is played again so the TV sound comes back.
- **Pause everywhere.** `sonostune pause --all` pauses every room that plays, a group once through its leader, and `sonostune resume --all` starts again only the rooms it paused. A room you started, changed or grouped since is left alone, and rooms playing the TV or a line-in are skipped. The window has **Pause everywhere** and **Resume what I paused**.
- **Volume for a group of rooms.** `sonostune volume 20` on a room in a group sets the whole group and keeps the balance, the way the Sonos app does. `--room-only` sets just one room, `--level-all` puts every room at the same level, and `volume` with no number shows the group's level and each room's. The window has a slider for the group, one for each room and a **same level for every room** button. `undo` puts every room back.
- **Alarms that play a favourite.** `sonostune alarm add 07:00 --play "Morning radio"` plays a Sonos favourite instead of the chime. The Sonos app shows the alarm with that favourite. A favourite that is gone, or that matches more than one name, is said before anything is made. For a playlist or a web radio link, make a favourite of it in the Sonos app first. The window's add row has a menu with the chime and your favourites. What the speaker keeps with a favourite can include details of your music account: it goes back to the speaker as it came and is never shown, logged or saved.
- **More home theatre settings.** `surrounds off` switches the surround speakers off and on. `music-mode` is ambient (quiet, at the back) or full for music, and `music-surround` is the surround level for music, -15 to 15. `delay` is the TV delay (dialog sync), 0 to 5. `crossover` is where the sub takes over, 50 to 110 Hz, and only a Sonos Amp has it. They show with the other sliders and toggles, and are hidden when the speaker doesn't have them. They are part of profiles, `undo`, `--json` and `status`.
- **Share a profile.** `sonostune export evening` turns a profile into one short line that starts with `sonostune1:`, and `sonostune import <text>` saves it on another computer or phone (`--name` calls it something else). The window has the same under **share a profile**. Importing never changes the speaker and never replaces a profile of yours with the same name. It carries only sound settings, never the volume, the light, the button lock or anything from your account.
- **Back up the whole system and put it back.** `sonostune backup` writes one text file with every room's settings, its group, your profiles, alarms, pinned rooms and automatic rules. `sonostune restore` shows what would change, room by room, and asks first (`--yes` for scripts). A room that is gone, or is another model now, is skipped and named. Alarms that are already there are not made twice, and none of yours is deleted. If it stops halfway, what was written is put back. A room is not joined to a room that is playing, because that would start sound. Trueplay tuning is not in a backup, because it can't be written back, and alarm music is not kept, so such an alarm comes back with the Sonos chime. A backup never replaces a file that is already there. The window has **Back up** and **Put back** buttons.

### New: rules

- **Rules can group rooms.** `sonostune auto add any 06:55-07:30 +lead Kitchen, Bedroom` groups those rooms with this one at 06:55. `+join Living Room` makes this room join the Living Room's group. When the rule ends, rooms go back to the group they came from, unless you changed it by hand. A TV rule that ends in `+regroup` puts a soundbar back in the group Sonos took it out of when the TV started, once the TV has been off for 90 seconds. The window's rule form has the same choices. On the phone, clock rules still only switch profiles.
- **Rules that follow the sound format.** `sonostune auto add atmos Film` for Dolby Atmos, `surround` for five channels or more without Atmos, `stereo` for two channels. A film that drops to stereo for a moment does not flip the profile: the rule stays until the format has been away for 90 seconds. They show only on a speaker with a TV input.
- **Rules for the status light and the button lock.** `sonostune auto add any 22:00-07:00 +light off`, or `+lock on`, alone or after a profile. When the rule ends they go back, and a light or lock you changed yourself is left alone. The window's rule form has the same choices, and its "only put the room back" choice is now called "no profile".
- `auto list --json` has new fields: `action`, `rooms`, `regroup`, `light` and `lock`, new words in `when`, and `profile` is null for a rule that groups.

### New: measuring

- **Measure what any setting changes, not only Trueplay.** `sonostune measure --setting loudness` plays the same noise but switches loudness off and on. `--setting night` does the same for night sound. For a level, give two values: `--setting sub --values 0,4` (sub, surround, height, bass, treble, music surround and an Amp's crossover work this way). The result shows the difference with the same confidence band. The window has a row of buttons in the measure box. A setting the speaker doesn't have, a value out of range and two equal values are refused before anything plays. The setting goes back when the measurement ends, is stopped, fails, or after a kill. `compare` still works only on Trueplay measurements and says so when you hand it another kind.
- **A suggestion from a measurement.** `sonostune suggest` reads your newest saved measurement and says what stands out and one small thing to try, for example "try sub 0, then measure again". `sonostune suggest --try` tries it and `sonostune undo` takes it back. The window shows it under the chart with a **try it** button. It only suggests dials your speaker has, and says nothing when the measurement is flat, too noisy, or the bump is smaller than the measurement's own wobble. A narrow dip or peak is put down to the room, and none of those gets a dial. It never plays a sound and never changes anything by itself, and it refuses when a dial has moved since the measurement.
- **A sub helper.** `sonostune sub-helper` tries the sub at a few levels either side of where it is now, measures each, and says which is flattest where the sub and the bar meet, 50 to 150 Hz, or "no clear winner" when the differences are inside the wobble. Without a sub it says so and plays nothing. The sub, the volume and the source go back after every step, and the sub only changes when you pick a result (answer y, or add `--apply`). `sonostune undo` brings the old level back. Polarity is not part of it yet.
- **A seat map.** `sonostune measure --seat sofa` keeps the name of the seat with the result. Measure another seat (`--seat desk`), and `sonostune seats` puts them side by side and says where they differ most. A difference only counts when it is bigger than the measurements' own wobble. Measure every seat with the same microphone. The window has no seat map yet.
- **A blind listening test.** `sonostune blind loudness` switches a setting between two values at random while your own music plays, and you say which you like better. 5 rounds by default (`--rounds 3` to `10`), then it tells you which was which. It works for switches and for two levels of a setting (`sonostune blind sub 0 4`). It plays nothing: if no music is playing it asks you to start some. The setting goes back when the test ends, when you stop it, when something fails, and after a kill. At the end you can keep the winner (`--keep`, and `undo` goes back). The window has no panel for it yet.
- **Save a measurement as a picture.** `sonostune measure --show last --picture room.png` saves your newest measurement as a picture: the chart, the date and time, what was compared and how many bands really changed. The window has a **save as picture** button. The picture has no room name, microphone name or file path, and a file that is already there is never replaced. Arabic, Hindi and Chinese show an empty box for now.
- **Tell me when an update changed the sound.** Measurements now keep the speaker's software version and the room. When the speaker's software is newer than in that room's last Trueplay measurement, the window shows one line with **measure again** and **ignore this update**. `sonostune measure` and `compare` say it too (`compare --json` has `before_software`, `after_software` and `software_note`).

### New: finding things out

- **A history of what played, that you can search.** `sonostune history on` starts a list of what each room played: time, room, title, artist and album, also the songs a radio station played. `history` shows the newest, `history search miles blue` finds entries with every word, `history export plays.csv` saves a file for a spreadsheet, `history off` stops and `history clear` empties it. The window has a history part. It is off until you turn it on, stays on this computer, and only sees what plays while the window is open or `history record` runs. The address of the music is never kept. About 1 MB at most, oldest lines go first.
- **A live stream of changes for scripts.** `sonostune events` stays running and prints a line each time volume, mute, play or pause, track, source, group or TV audio format changes. `--json` prints one JSON object per line (the README has the table). It only reads, uses the live updates the window uses, and prints nothing from the speaker's notices. If the notices can't reach your computer it checks every 2 seconds. `--initial` starts with how things are now.
- **Check my system, and copy a report.** `sonostune check` (and **Check my system** in the window) lists every speaker we can see: room, model, software version, whether it takes commands, whether its UPnP setting is off and whether it can reach your computer. When nothing is found it says what we tried and what to check next. The report leaves out tokens, notices and serial numbers, and hides the last part of every network address. It only reads.
- **Watch for speakers that drop off.** `sonostune check --watch` asks every speaker every 30 seconds (`--interval` 5 to 3600) and writes a line when one stops answering and one when it is back, with how long it was gone. Ctrl-C prints a summary you can copy. A computer that went to sleep does not blame the speakers, and if all speakers drop together, the summary says that points at this computer or the router.
- **A clear message when the speaker's UPnP switch is off.** If the Sonos app has UPnP switched off (Account > Privacy & Security > UPnP), the speaker shows up but turns away every command. The window and the command line now say so, where to switch it on, and that Sonos advises leaving it off for security. Scripts get the error code `upnp_off`. Live updates say it too instead of blaming the firewall.
- **Why is there no Atmos?** On a speaker that plays Atmos, when the TV sends something lesser, the window says so in one line with a **what to check** list: the TV's sound output setting, the HDMI port and cable (eARC or ARC), the app and the content. `sonostune status --why` prints the same, and `--json status` has an `atmos_why` field.
- **Try sonostune without a speaker.** `sonostune --demo` runs the commands on a made-up speaker, and the "nothing found" screen of the window has a **Try it without a speaker** button. Nothing is searched or sent, nothing is saved, and every screen and answer says it is a demo. `measure` shows a made-up result and uses no microphone.

### Window

- **Feedback always in view, and calmer.** The status line and **undo** sit at the bottom, outside the scroll. History, alarms, the queue, the music server, sharing a profile, writing a tag and automatic profiles are folded away until you open them. The room section is now called **measure**, and while it runs the window says "listening to the quiet room" and "playing noise, 2 of 6" instead of decibels and hertz. **Put back** in the footer is **restore a backup**, and the buttons are written in lowercase. When no speaker is found, the window shows one sentence and keeps the checklist behind **details**. A fade that can't read the volume afterwards says so and tells you to check it in the Sonos app.
- **Volume that keeps up.** The slider sends the speaker one request at a time and only the last level counts, so a fast drag no longer queues up. If the speaker ends up at another level, the slider moves to the real one. New **-** and **+** buttons move the volume by 1 per tap, and in a group they move the whole group. An optional limit (off by default) stops the buttons going up past a level you choose.
- **A layout for a phone.** A window narrower than 600 points shows one room at a time: what plays, the volume, your profiles and **undo**, with the rooms and **sound** one tap away. Buttons and sliders are at least 48 points tall. The window on a computer now opens at 640 points wide instead of 480.
- **The window remembers every room.** Type one speaker's address once and the whole house is kept. Next time the rooms are asked first, and while a search runs the window shows the rooms from last time.
- **Better help.** `sonostune --help` lists the commands under Sound, Profiles, Measure, Play, Rooms, Rules and timers and Help. The help stays English.
- **Alarms in `--json` have fixed words for scripts.** `days` and `plays` follow the language. New next to them: `recurrence`, `on_days` and `source`.

### Safer

- **Nothing starts without a way back.** A measurement, a fade or an announcement stops before it changes anything when sonostune can't save a small file that remembers what to put back, and says to check that the settings folder can be written to.
- **The speaker is put back after sonostune is stopped by force.** That means it was killed, or the computer lost power. Before a measurement (also with `--ungroup`) or an automatic profile switch changes your speaker, sonostune writes a small file that remembers what the speaker had and what it set it to. If sonostune was stopped by force halfway, the next start puts back only what still looks like ours. A volume you turned since, a source you started, a group you changed: left alone, and we say what we found. A file that is broken is reported and removed, and one older than a day is only reported. If the speaker can't be reached, the file stays. `sonostune recover --forget` throws a stuck file away and leaves the speaker as it is. Automatic profiles also remember the real "before" sound after that.
- **Putting things back is more careful.** A volume put back from that file never goes above the room's ceiling. A fade file older than 6 hours no longer pauses your music or writes a volume. A clock rule's profile that is on is no longer undone by a measurement, a blind test, a fade or an announcement: those say to wait until the rule's time is over.
- **Restoring a backup and moving music take the room's lock.** Both stop when a room is busy (also with automatic profiles on in the window), when a clock rule's profile is on, or when something that was cut short left that file behind, and say what to do. A restore never sets a volume above the room's ceiling.
- **Private settings files and a tighter folder.** The settings folder and the files in it can only be opened by you on Mac and Linux, and an older, more open folder is closed at the next start. Half-written copies from a crash are cleaned up. A saved tuning is never written over a file that is already there.
- **Web links can't send us to your own network.** The link check looks at where a name leads: `radio.example` pointing at your router or this computer is refused with a sentence that says what to do. A link on your own network (an address, `localhost`, `nas` or `nas.local`) still works. More kinds of addresses that are not on the internet (multicast, reserved, test ranges) are refused, and album art is only fetched from the speaker's own port.
- **`tuning save` no longer keeps the whole notice from the speaker.** It keeps the tuning values and the names of what else the notice held. Files from earlier versions still open, but the old notice text is still in them: delete them (`sonostune paths` shows the folder) or save them again.

### Android test build (not in this download)

There is still no phone app to install. The test build is for trying things out; `android/README.md` says how and what to check. It does not change the computer download. It targets Android 17 and asks before it reaches the speakers on your home network, with the reason in words. So far the build:

- finds speakers, and puts the speaker back when its window closes
- has a window for a phone, the phone's volume keys, a media notification and lock screen player, a widget and a quick settings tile for the room you used last
- runs clock rules with the app closed, and applies a profile from the app icon or from an NFC tag (a tag needs room for about 250 bytes for the longest link, a usual one about 90)
- takes audio or a link shared from another app, and plays it only when you say yes
- measures with the phone's microphone, after it says why it needs it
- keeps the ceiling working only while the app is open

Not tried yet on a real phone with Android 17.

### Fixed

- **A soft alarm that was stopped stays stopped.** If the alarm is stopped between the moment sonostune sees it ring and the start of the climb, the climb does not start the music again.
- **No panic when the output is cut off.** `sonostune status | head -1` printed an error about a broken pipe. It now ends quietly, and still puts back anything it had changed.
- **Wording slips.** Some messages had the wrong word form for one or many; they read right now.
- **The tip about typing an address shows only when we searched and found nothing.**
- **Windows no longer overflows the stack at start.** A debug build for Windows stopped at start (exit code 0xC00000FD) because Windows gives a program 1 MB of stack and Linux and Mac give 8 MB. The program now asks for 8 MB, and a test fails when building the command line needs more than half of the 1 MB. The 0.3.0 downloads were not affected ([#155](https://github.com/nijkampr/sonostune/issues/155)).

### Behind the scenes

- **Every message can be translated.** The window, the commands and the errors come from one language file built into the program, as whole sentences with real plurals. The language is chosen at start with `SONOSTUNE_LANGUAGE`. Only English exists so far, and nothing you read changes except the wording slips under Fixed. `--json` keeps its `error.code` values and `error.message` follows the language.
- **Tests can no longer reach a real speaker.** `SONOSTUNE_NO_NETWORK=1` makes every search and every call to a speaker, web link or album picture refuse at once.
- **A lighter command line.** The list of commands is built in a few groups and the code is split into smaller files. The commands, options and help text are the same.

## 0.3.0 (2026-12-08)

### Before you upgrade

- **`yes | sonostune ...` no longer works.** When a command asks a question and nobody can answer (a script, cron), it now stops with an error and exit code 1. Add `--yes` (or `-y`) to say go ahead.
- **`--room` no longer changes your default speaker.** It is for that one command. `sonostune use` changes the default.
- **Undo is kept for each room.** The old shared undo step is ignored.
- **A profile or an undo that only partly worked is an error.** It says what failed and exits 1, so a script no longer reads half a change as a success.
- **`measure` without a keyboard needs `--yes`.** From a script or a scheduled job it refuses to start the noise without it.
- **Building it yourself needs Rust 1.96 or newer.** The download needs nothing.

### New

- **Music from a NAS or media server.** A NAS is a storage box on your network, such as a Synology. `sonostune library` lists the music servers it finds. `sonostune library 1 Music/Beatles` looks inside one, and `--play` or `--add` puts an album or a song on the speaker. `--play` on an album replaces the queue (it asks first, `--yes` skips the question). `--add` puts it at the end and leaves what plays alone. Nothing to sign in to, and you can close sonostune afterwards. Video and pictures are left out. The window has a music server section with the same.
- **Web radio and audio links.** `sonostune play http://radio.example:8000/jazz` starts a stream. It takes `https://` links, audio files on the internet and playlists (`.m3u`, `.m3u8`, `.pls`). We check the link first, and refuse a web page, a picture or a video. Old Shoutcast stations work too. The window has a box for a link. `https://` streams and Shoutcast stations haven't been tried on a real speaker yet.
- **Play a folder or a playlist.** `sonostune play` takes a folder or a `.m3u` / `.m3u8` file and plays one track after another, with `--shuffle` to mix them. Type `n`, `p` or `q` and Enter for next, previous and stop. The window does the same.
- **Put a folder in the speaker's own queue.** `play --queue` replaces the queue and plays from track 1. `--add` puts the songs at the end. The Sonos app then shows them. Replacing asks first. Keep sonostune running while it plays, because your songs stay on your computer.
- **See and edit the queue.** `sonostune queue` lists it. `queue play 4`, `queue remove 4-6`, `queue move 5 to 2`, `queue clear` and `queue save Friday night` change it. If the queue changed in the Sonos app after you looked, we say so instead of removing the wrong track. The window has a queue section.
- **Favourites and playlists.** `sonostune favourites` and `sonostune playlists` list the ones from your Sonos app, and `play --favourite "Radio 2"` or `play --playlist Friday` plays one. No Sonos account needed. The window has a favourites section.
- **Alarms.** `sonostune alarm` lists the speaker's alarms. `alarm add 07:30 --days weekdays --volume 20` adds one with the Sonos chime. `alarm on 14`, `alarm off 14` and `alarm remove 14` change one. The Sonos app shows the same alarms. The window has an alarms section.
- **A sleep timer.** `sonostune sleep 30m` stops the music after 30 minutes. `sonostune sleep` shows the time left and `sleep off` cancels it. The window has a sleep button.
- **Group and ungroup rooms.** `sonostune group Kitchen` plays together with Kitchen, and `sonostune ungroup` leaves the group. The window shows the group, with a **leave group** button and a **join...** menu.
- **Measure a grouped room.** `sonostune measure --ungroup` takes the room out of its group for the measurement and puts the group back afterwards. The window asks first. If a room can't be put back, we say which one and what to run.
- **Compare two measurements.** `sonostune compare` shows what changed between your two newest measurements, for example before and after you moved the sofa. Give it two files to pick, or add `--room-only` to compare the room itself. A band only counts when the difference is bigger than the measurements' own wobble. Measure from the same seat both times. The window draws an older run next to the newest one.
- **Switch profiles by themselves.** `sonostune auto add tv 22:00-07:00 Late` means: when the TV is on between those times, use the Late profile. `sonostune auto` runs the rules, `auto list` shows them and `auto remove 2` removes one. When the source goes away, or you stop, the sound is put back as it was. A hard kill or a power cut can't do that. Only one loop runs for a room, and a measurement never overlaps with it. The window has a section for this, off at the start.
- **Pin your rooms.** `sonostune pin Kitchen` puts a room at the top of the list, and `unpin` takes it off. The window's room picker has a **pin** button.
- **Output for scripts.** Add `--json` to `rooms`, `status`, `now`, `queue`, `favourites`, `playlists`, `alarm`, `auto list`, `sleep`, `compare` or a setting like `sonostune --json sub`, and it prints one line of JSON. Errors have a `code`, `message` and `what_to_do`. The README lists every field, and they won't change within version 1.
- **Keep a copy of the room tuning (experimental).** `sonostune tuning save` saves what the speaker reports as its room tuning (what Trueplay made) in a dated file. `tuning show FILE` prints it, and `sonostune paths` shows the tuning folder. Nothing on the speaker changes, and nothing sends a file back. If the speaker sends no notice within 5 seconds, nothing is saved, and we say to allow incoming connections for sonostune (your firewall may be blocking them).

### Better

- **The window updates at once.** When the track, the volume or a setting changes, also from the Sonos app, the speaker tells sonostune. Your Mac may ask once whether sonostune may accept incoming connections. Saying no is fine: the window then checks every 2 seconds like before.
- **Playing to a room in a group.** `play`, `say` and the queue commands go to the room that leads the group, so the whole group plays it and nobody leaves the group. `now`, `pause`, `resume`, `next`, `previous` and `seek` work from any room in the group. The window does the same. `say` now speaks in every room of the group.
- **Safer on the network.** The file server only answers your speaker. Searching for speakers uses every network connection (a VPN no longer hides them), only trusts addresses on your own network and stops after about 10 seconds. Album art only comes from the speaker. Every request gives up after 10 seconds.
- **Clearer help when a speaker can't be found.** Steps for Mac, Windows and Linux, including the firewall.
- **Plainer messages with a next step.** Among them: a measurement file that can't be read, nothing to undo, a speaker with no TV input, a file that isn't there and a microphone format we can't read. `measure --secs` now says it takes 3 to 60 seconds.
- **The microphone works in more sound formats** (8, 24 and 32-bit).
- **The README** says which commands keep running and which return at once, and has Windows and Linux notes.

### Fixed

- **Two rooms with the same name.** `--room`, `use`, `pin` and `group` used to pick whichever answered first. Now they say there are two, list each one's address, and ask for one.
- **A profile or an undo that only partly worked is an error.** It says what failed and exits 1.
- **Undo problems are reported.** An undo file that can't be read is no longer shown as "nothing to undo".
- **Your time zone is read by sonostune itself.** It used to start a helper program, which froze the window on Windows. If the system won't say, we tell you once and use UTC.
- **Colours in the old Windows console** showed as odd codes. They are turned on properly now.
- **Files saved in Notepad.** The invisible mark Notepad adds at the start of a file hid the first line of a profile or `auto.txt`. It is ignored now.
- **No home folder.** Settings no longer land in the folder you were in. We say to set `SONOSTUNE_CONFIG`.
- **The window puts the speaker back when it is told to stop.** Ctrl-C, closing the terminal and a normal stop signal now stop a measurement or an automatic switch properly and the sound goes back. Cmd-Q does it as a last chance.
- **Closing the window waits as long as the speaker needs.** It used to give up after 4 seconds. If the speaker doesn't come back, close a second time and the window asks "The speaker isn't back yet. Close anyway?".
- **A measurement tells you when something is not back.** If the volume, Trueplay, the source or the group could not be put back, the result says which one and how to set it right. The measurement is still saved.
- **A crash in one part of the window no longer traps you.** The window says so and can be closed again.
- **Odd measuring values are refused** before the speaker is touched, in plain words.

## 0.2.0 (2026-12-07)

### New

- **See what's playing, and control it.** On the command line, `sonostune now` shows the track, the source and how far along it is. `pause`, `resume`, `next`, `previous` and `seek 1:23` work the speaker's buttons. A button the source doesn't have is refused with a sentence that says why.
- **A now playing strip in the window.** It sits at the top of the room: album art, title, artist and album, where the sound comes from, a progress bar and the buttons. Click the bar to jump to that time. It shows only the buttons the source supports.

### Better

- **The measurement file shows the room itself.** The measurement file (a spreadsheet file, CSV) gets two new columns, `room_on_db` and `room_off_db`. The test hiss is louder in the low notes on purpose, and these columns take that out so you see the room. The old columns are unchanged and older versions still load the file.
- **`spectrum` is lighter.** This is the command that draws a file's sound as a moving graph in the terminal. It reads at most 30 seconds of a file, so a four hour recording no longer eats gigabytes of memory.
- **Plainer messages** for sound coming in over a cable (line-in) and for internet radio. If you type a time that starts with a minus, like `seek -5`, we refuse and say to use a time from the start, like `1:23`.
- **Album art is only fetched from your own network.** Art that lives on the internet shows a plain square.

### Fixed

- **No measuring a grouped room.** The test noise would play in every room of the group, so we now refuse and tell you to ungroup the room in the Sonos app. If we can't tell whether it is grouped, we refuse and say to check the network.
- **Saved files are safe from crashes.** Profiles, the undo step and measurements are written whole or not at all, so a crash or a full disk can't leave an empty profile.

### Behind the scenes

- Releases come with `SHA256SUMS.txt` and a signed proof of where the downloads were built. The release notes now come from this file.
- Fewer automatic test runs, and every build option is checked on Linux first.
- The tools used to build sonostune are pinned to exact versions, so a build can be repeated.
- A newer version of the part that reads audio files.

## 0.1.1 (2026-12-07)

The first public release: the window and the command line for speaker settings, playing files from your computer and measuring what Trueplay changed, as a Mac app, a Windows zip and a Linux tarball.
