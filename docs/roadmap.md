# Roadmap and known limitations

**Done**

- **Grouped rooms.** We won't measure a room that is grouped with other rooms unless you add `--ungroup` (or tick the box in the window), and say so ([#1](https://github.com/nijkampr/sonostune/issues/1)). The room leaves its group for the measurement and the group is put back afterwards ([#29](https://github.com/nijkampr/sonostune/issues/29)).
- **Folders and playlists.** `play` takes a folder or an `.m3u` / `.m3u8` file, with `--shuffle`, in the command line and the window ([#2](https://github.com/nijkampr/sonostune/issues/2)).
- **Pause everywhere.** `pause --all` and `resume --all`, and a button in the window ([#136](https://github.com/nijkampr/sonostune/issues/136)).
- **Now playing and controls.** The command line and the window both show what plays and have the buttons: `now`, `pause`, `resume`, `next`, `previous` and `seek` ([#4](https://github.com/nijkampr/sonostune/issues/4)).
- **Compare two measurements.** `sonostune compare` and a picker in the window show what changed between two saved measurements, for example before and after you move the sofa ([#20](https://github.com/nijkampr/sonostune/issues/20)).
- **Group and ungroup rooms.** `group` and `ungroup` on the command line and in the window ([#21](https://github.com/nijkampr/sonostune/issues/21)).
- **The speaker's own queue.** `play --queue` and `--add` put a folder or playlist in the speaker's queue, so the Sonos app shows it and skipping works from anywhere ([#3](https://github.com/nijkampr/sonostune/issues/3)).
- **Edit the speaker's queue.** See it, play a track, remove, move, empty it and save it as a Sonos playlist, from the command line and the window ([#45](https://github.com/nijkampr/sonostune/issues/45)).
- **Shuffle, repeat and crossfade of the queue.** `shuffle`, `repeat` and `crossfade` on the command line, buttons in the player and a switch above the queue in the window, and a mute button next to the volume. Not tried on a real speaker yet.
- **Sleep timer.** Stop the music by itself after a set time, from the command line and the window ([#19](https://github.com/nijkampr/sonostune/issues/19)).
- **Live updates.** The window changes the moment the speaker does, instead of checking every 2 seconds ([#23](https://github.com/nijkampr/sonostune/issues/23)).
- **Switch profiles by themselves.** Rules by source and time of day, in the window and with `sonostune auto` ([#22](https://github.com/nijkampr/sonostune/issues/22)).
- **Sonos favourites and playlists.** List them and play one from the command line and the window, with no Sonos account ([#53](https://github.com/nijkampr/sonostune/issues/53)).
- **Group volume.** `volume` sets the whole group and keeps the balance; `--room-only` and `--level-all` change one room or put every room at the same level; the window has a slider for the group, one for each room and a **same level for every room** button; undo puts every room back ([#83](https://github.com/nijkampr/sonostune/issues/83)).
- **Playing in a group.** A file, a folder, a favourite or a queue sent to a room that plays together with others goes to the room that leads the group, so nobody is taken out of the group. We say what plays and where: "Playing song.flac in Living Room and Kitchen." The pause, next and seek buttons, and the track shown, also work from a room that plays together with another: they go to the room that leads ([#59](https://github.com/nijkampr/sonostune/issues/59)).
- **Alarms.** List, add, turn on or off and remove the speaker's alarms, from the command line and the window ([#44](https://github.com/nijkampr/sonostune/issues/44)). New alarms play the Sonos chime, or a Sonos favourite you pick ([#133](https://github.com/nijkampr/sonostune/issues/133)). An alarm can be changed (`alarm edit`: time, days, volume, music, length, rooms) and snoozed (`alarm snooze`), also in the window. Not tried on a real speaker yet: a room change through `UpdateAlarm`, and what the speaker answers to the snooze calls.
- **Save the room tuning.** `tuning save` keeps a read-only copy of what the speaker reports, and `tuning show` reads it back ([#52](https://github.com/nijkampr/sonostune/issues/52)). Sending a copy back is not built into the commands yet.
- **Web radio and audio links.** `play` takes an `http://` or `https://` link to a radio stream, a playlist (`.m3u`, `.m3u8`, `.pls`) or an audio file, in the command line and the window ([#48](https://github.com/nijkampr/sonostune/issues/48)).
- **A stream of changes for scripts.** `sonostune events --json` prints a line for each change of volume, mute, play state, track, source, group and TV audio format, from the same live updates the window uses ([#143](https://github.com/nijkampr/sonostune/issues/143)). See [A stream of changes](scripts.md#a-stream-of-changes).
- **Output for scripts.** `--json` on the commands that show or change something once, with documented field names and errors in JSON too ([#47](https://github.com/nijkampr/sonostune/issues/47)). See [For scripts and home automation](scripts.md).
- **Music from a NAS or media server.** Browse a music server on your network and put an album or a song on the speaker, from the command line and the window, with nothing to sign in to ([#46](https://github.com/nijkampr/sonostune/issues/46)).
- **The library you set up in Sonos.** Browse, search and play it with `library`, next to the media servers on your network, and in the same page of the window. Not tried on a real speaker yet ([Music](music.md#the-music-library-you-set-up-in-sonos)).
- **Pin rooms.** `sonostune pin Kitchen` puts a room at the top of the list, in the order you pinned them; the rest follow from A to Z. `unpin` takes it off. The window's room picker has a **pin** button next to each room, and `--json rooms` has a `pinned` field ([#49](https://github.com/nijkampr/sonostune/issues/49)). A pinned room that is switched off stays pinned and shows up again when it is back.
- **Put the speaker back after a kill.** A measurement or an automatic switch keeps a note of what the speaker had. If sonostune is killed or the power goes, the next start puts back what still looks like ours, leaves what you changed since, and says what it found ([#80](https://github.com/nijkampr/sonostune/issues/80)). The phone app gets the same rules later.
- **Measure what any setting changes.** `sonostune measure --setting loudness`, or `--setting sub --values 0,4` for two levels of a setting, and a setting picker in the window ([#85](https://github.com/nijkampr/sonostune/issues/85)). The setting goes back in every case, also after a kill.
- **Safer on the network.** The file server only answers the speaker, with one time limit for each request. Searching uses every network connection and only trusts addresses on your own network. Album art only comes from the speaker. An answer that is cut off is an error, and the "can't find a speaker" message has Mac, Windows and Linux steps ([#72](https://github.com/nijkampr/sonostune/issues/72)).
- **Say so when UPnP is switched off.** A speaker that is found but has the UPnP switch off gets its own message in the window and on the command line, with its own `upnp_off` code in `--json`. [Troubleshooting](troubleshooting.md) explains the switch and what Sonos advises ([#81](https://github.com/nijkampr/sonostune/issues/81)).
- **Volume ceiling.** `ceiling 40` sets the highest volume of a room, and sonostune turns the volume down to it while it runs ([#124](https://github.com/nijkampr/sonostune/issues/124)).
- **A history of what played.** A list you can search, export and clear, off until you turn it on ([#138](https://github.com/nijkampr/sonostune/issues/138)).
- **Say and announce.** Speak or play a sound through the speaker, then put the music back ([#126](https://github.com/nijkampr/sonostune/issues/126)).
- **Line-in.** Play a room's line-in, or another room's ([#84](https://github.com/nijkampr/sonostune/issues/84)).
- **Fades.** `fade in` and `fade out` to wake up and wind down ([#132](https://github.com/nijkampr/sonostune/issues/132)), and fades for the sleep timer and for alarms ([#169](https://github.com/nijkampr/sonostune/issues/169)).
- **A profile for a while.** `--for 2h` puts the sound back when the time is up ([#134](https://github.com/nijkampr/sonostune/issues/134)).
- **A blind listening test.** Switch a setting at random and pick the better one ([#130](https://github.com/nijkampr/sonostune/issues/130)).
- **A sub helper.** Tries the sub at a few levels and says which is flattest ([#127](https://github.com/nijkampr/sonostune/issues/127)).
- **A suggestion from a measurement.** One small thing to try, and `undo` takes it back ([#129](https://github.com/nijkampr/sonostune/issues/129)).
- **A seat map.** Measure more than one seat and compare them ([#128](https://github.com/nijkampr/sonostune/issues/128)).
- **A measurement as a picture.** Save the chart to share ([#131](https://github.com/nijkampr/sonostune/issues/131)).
- **Tell me when an update changed the sound.** The speaker's software version is kept with each measurement ([#125](https://github.com/nijkampr/sonostune/issues/125)).
- **Back up the whole system and put it back.** `backup` and `restore` ([#122](https://github.com/nijkampr/sonostune/issues/122)), also on the phone's Backup page with its own file picker ([#280](https://github.com/nijkampr/sonostune/issues/280)).
- **Share a profile.** `export` and `import` turn a profile into a short text ([#146](https://github.com/nijkampr/sonostune/issues/146)).
- **Rules.** Rules can group rooms ([#91](https://github.com/nijkampr/sonostune/issues/91)), follow the sound format of the TV ([#123](https://github.com/nijkampr/sonostune/issues/123)) and switch the status light and the button lock ([#137](https://github.com/nijkampr/sonostune/issues/137)).
- **Battery level for Move and Roam.** In `status`, `rooms`, the window and `check` ([#139](https://github.com/nijkampr/sonostune/issues/139)). Built from what SoCo and Home Assistant read, tested with a fake speaker only, and not tried on a real Move or Roam yet (see [Rooms](rooms.md#the-battery-of-a-move-or-a-roam)).
- **Move the music to another room.** `move Kitchen` ([#135](https://github.com/nijkampr/sonostune/issues/135)).
- **Check my system.** A report you can copy, and `check --watch` for speakers that drop off ([#86](https://github.com/nijkampr/sonostune/issues/86), [#140](https://github.com/nijkampr/sonostune/issues/140)).
- **Try it without a speaker.** `--demo` and a button in the window ([#142](https://github.com/nijkampr/sonostune/issues/142)).
- **More home theatre settings.** Surround speakers, music at the back, delay and crossover ([#87](https://github.com/nijkampr/sonostune/issues/87)).
- **Why is there no Atmos?** The window and `status --why` say what to check ([#141](https://github.com/nijkampr/sonostune/issues/141)).
- **Group rooms and fast volume.** The window remembers every room ([#36](https://github.com/nijkampr/sonostune/issues/36)), keeps up with a fast drag ([#37](https://github.com/nijkampr/sonostune/issues/37)) and has a layout for a phone ([#34](https://github.com/nijkampr/sonostune/issues/34)).
- **Messages that can be translated.** Every text comes from one language file ([#96](https://github.com/nijkampr/sonostune/issues/96)). Dutch is the first translation ([#210](https://github.com/nijkampr/sonostune/issues/210)).
- **Safer files and links.** Files are private and capped, and a web link can't lead to your own network ([#74](https://github.com/nijkampr/sonostune/issues/74)).
- **A start that fits on Windows.** More stack for the program at start ([#155](https://github.com/nijkampr/sonostune/issues/155)).
- **Old Shoutcast stations.** Radio stations that answer in the old Shoutcast way play ([#65](https://github.com/nijkampr/sonostune/issues/65)).
- **A background service.** Not tried on a real computer yet. `service install` keeps the rules, the volume ceilings, the soft alarms and the history going without a window. See [The background service](service.md).
- **Tab completion.** `completions` prints a script for bash, zsh, fish and PowerShell.
- **A profile as a QR code.** `export --qr` and the window's **share a profile** show a code a phone can scan.
- **More in rules and alarms.** A rule can start music (`+play`) and run on some days (`+days`), and an alarm can ring in more rooms (`alarm add --with`).
- **Remove a saved profile.** On the command line and in the window, with a question first ([#260](https://github.com/nijkampr/sonostune/issues/260)).
- **Listen while Trueplay runs.** `tuning watch` shows when the speaker's tuning changes. It only listens and changes nothing.
- **Turn the sound back on.** The word **muted** in the window is a button, and `mute` and `unmute` do it from the command line ([#316](https://github.com/nijkampr/sonostune/issues/316)).
- **Check for a new version.** `version --check` and a button in the window ask GitHub once, when you ask.
- **A fixed volume, one card for what plays and the sound quality.** The window knows a room whose volume is fixed, shows one card for what plays and says what the speaker told us about the file. Spotify shows its art and says Spotify.
- **The window caught up with the command line.** Say and announce, the blind test, the sub helper, the seat map, the soft alarm, the sleep fade and the rule ceiling are all in the window now.
- **An Android test build.** It finds speakers, shows a lock screen player, has a widget and a tile, runs clock rules, has screens for favourites, the sleep timer, alarms and the queue, applies profiles from the app icon and from NFC tags, takes shared audio and measures with the phone's microphone ([#35](https://github.com/nijkampr/sonostune/issues/35), [#38](https://github.com/nijkampr/sonostune/issues/38), [#39](https://github.com/nijkampr/sonostune/issues/39), [#40](https://github.com/nijkampr/sonostune/issues/40), [#41](https://github.com/nijkampr/sonostune/issues/41), [#43](https://github.com/nijkampr/sonostune/issues/43), [#88](https://github.com/nijkampr/sonostune/issues/88), [#89](https://github.com/nijkampr/sonostune/issues/89), [#145](https://github.com/nijkampr/sonostune/issues/145)). There is no phone app to install yet.
- **Several rooms with one command.** `group --here Kitchen Bath`, `group --all` and `ungroup --all`, and **Bring rooms here...** in the window. Not tried on a real speaker yet.
- **Your own sound in Film, Music, Late and Party.** `save music` makes it yours, `remove music` brings the original back.
- **Sonos playlists.** Put a favourite or a playlist at the end of the queue or next (`play --favourite 2 --add|--next`), look inside a playlist and delete it (`playlists`), and a filter box on the Favourites page. Not tried on a real speaker yet.
- **`--json` for more commands.** The commands that play a favourite, playlist or web link, and those that change the queue, answer in JSON and never ask (see [For scripts](scripts.md)).
- **A window with tabs and Expert settings.** The player stays in view and the rest sits under tabs. The rare parts of More are behind the **Expert settings** switch ([The window](window.md#expert-settings)).
- **A small remote in the tray or menu bar, and the media keys.** `tray`, starting it at sign-in (`tray login`) and `tray keys` ([#144](https://github.com/nijkampr/sonostune/issues/144)). Not tried on Windows and Linux yet, and nobody has tried a real key press on any system yet. See [The small remote](tray.md).
- **Stats for nerds.** `check --nerds` and a button in the window and on the phone show what each speaker counts about its own network link.
- **Surround distance.** `left-rear` and `right-rear` say how far each rear speaker is from where you sit, also in the window and on the phone ([#274](https://github.com/nijkampr/sonostune/issues/274)).
- **Scenes.** One name for rooms that play together, their volumes, a sound profile and a favourite: `scene save`, `run`, `show`, `remove`, and `undo` puts the groups, volumes and sound back. A backup holds them too. Not tried on a real speaker yet. See [Scenes](scenes.md).

**Next**

- **Phase two: our own room tuning, favourites and streaming search** ([#51](https://github.com/nijkampr/sonostune/issues/51)). `tuning save` only reads and keeps what the speaker reports today. The next step is to learn from real files what they hold.
- **An Android app you can install** ([#5](https://github.com/nijkampr/sonostune/issues/5)). The test build does a lot already (see Done), including the screens for favourites, the sleep timer, alarms and the queue, but there is still no phone app to install: it is for trying things out, and it has been used on one real phone so far (see [The phone](phone.md)). No iPhone version: Apple charges a yearly fee for that.
- **Check on a real speaker** ([#197](https://github.com/nijkampr/sonostune/issues/197)). Much of 0.5.0 to 0.6.0 is tested against a fake speaker only: scenes, `group --here`, the Sonos playlists, the Sonos library, `alarm edit` and `alarm snooze`, shuffle, repeat and crossfade, the battery of a Move or Roam, the **muted** button, `mute` and `unmute`, the check for rooms with the same name, the background service, rules that start music, the soft alarm, the sleep fade, the blind test, the sub helper in the window, a fixed volume, Spotify art and putting a backup back from the phone. The release notes of each version say more. The small remote and the media keys also still need a try on Windows and Linux.
- **Homebrew and winget packages** ([#211](https://github.com/nijkampr/sonostune/issues/211)). This waits for a go-ahead.
- **Front left and right speakers** ([#92](https://github.com/nijkampr/sonostune/issues/92)). Research first, to see what the speaker lets us read and set. See [the research](fronts-research.md).
- **A signed Android release file** on GitHub Releases ([#42](https://github.com/nijkampr/sonostune/issues/42)), and a spike on a GameActivity build and TalkBack ([#33](https://github.com/nijkampr/sonostune/issues/33)).

**Known limitations**

- **The Mac app isn't signed by Apple**, so the first time you open it you need **Open Anyway** (see [Install](../README.md#install)).

Ideas and bug reports are welcome as [issues](https://github.com/nijkampr/sonostune/issues).
