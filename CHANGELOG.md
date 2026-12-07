# Changelog

What changed in each version of sonostune, in plain words. The newest version is first.

## Unreleased

### New

- **Switch profiles by themselves.** `sonostune auto add tv 22:00-07:00 Late` makes a rule: when the TV is on between those times, use the Late profile. Sources are `tv`, `music`, `line-in` and `any`. The first rule that fits wins. `sonostune auto` follows the rules and prints each switch, `auto list` shows them and `auto remove 2` removes one. When the source goes away for 90 seconds, when you remove the rule or turn the switch off (at once), and when you press Ctrl-C, close the terminal or the window, or switch room, the sound is put back as it was before the first switch. A hard kill or a power cut can't do that. Only what the profile changed comes back, so your volume stays. If you change a setting by hand, the rule leaves it alone and never puts it back over your change. Rules for a TV or a line-in your speaker doesn't have never fire. The normal undo works on each switch.
- **One loop per room.** If another sonostune is already running automatic profiles for a room, a second one says so and doesn't start. In the window its switch shows as off and the saved switch is left alone. A setting you changed by hand is kept even when other rules switch profiles after it. A switch the speaker didn't take leaves nothing to put back.
- **Measurements and automatic profiles never overlap.** Before a measurement starts, the window stops its own automatic loop and waits until the sound is back. The loop starts again when the measurement ends. If another sonostune runs the rules for the room, the measurement says so and doesn't start. If something can't be put back when you quit, we say what to set by hand.
- **Automatic profiles in the window.** A new section lists the rules, adds and removes them, and has an on/off switch. It starts off, and while it is off nothing runs. It works while the window is open.
- **Keep a copy of the room tuning (experimental).** `sonostune tuning save` asks the speaker for the room tuning it reports (what Trueplay made) and saves it, exactly as it came, in a dated file in your settings folder, with the room, model, software version and time. `sonostune tuning show FILE` prints a saved file. Nothing on the speaker changes, and there is no command to send a file back. If the speaker sends no notice within 5 seconds, nothing is saved and we tell you to allow incoming connections for sonostune. `sonostune paths` shows the tuning folder.
- **The window updates at once.** When the track, the volume or a setting changes, also from the Sonos app, the speaker tells sonostune and the window reads it right away. It still checks every 10 seconds to be safe. Your Mac may ask once whether sonostune may accept incoming connections. Saying no is fine: the window then checks every 2 seconds like before, and picks live updates up again by itself within a minute once you allow it.
- **Play a folder or a playlist.** `sonostune play` now takes a folder (its songs and the folders inside it, in the order a person would sort them: "2 song" before "10 song") or a `.m3u` / `.m3u8` playlist file. It plays one track after another. Add `--shuffle` to mix the order once. On the command line, type `n` and Enter for the next track, `p` for the previous one (or the start of this one if it is more than 3 seconds in) and `q` to stop. Ctrl-C still stops it. If you pick something else in the Sonos app, the list stops and says so. Playlist lines that point to missing files, other file types or web addresses are left out, and we tell you how many.
- **The window plays folders and playlists too.** Use "play a folder", or drop a folder or playlist on the window. While a list plays, "previous track" and "next track" buttons show.
- **Compare two measurements.** `sonostune compare` shows what changed between your two newest measurements, for example before and after you moved the sofa. Give it two files to pick which ones, or add `--room-only` to compare the room itself (Trueplay off). It says in one sentence what got louder or quieter, and only counts a difference that is bigger than the measurements' own wobble (how much a measurement differs from itself when nothing changes). Measure from the same seat, with the microphone at the same spot, both times. Bands too quiet to judge are counted and said. It only reads saved files, so it never plays a sound. Measurements from 0.1.1 work too.
- **Compare in the window.** In the measure section, pick an older run and it is drawn next to the newest one, with the bands that really differ marked.
- **Group and ungroup rooms.** `sonostune group Kitchen` makes the room you control play together with Kitchen, and `sonostune ungroup` takes it out of its group. Each command says what the group looks like afterwards. We refuse, and say why, when you name the room itself, a room that isn't there or a room you already play with. If a change fails, we say we aren't sure and tell you how the room is grouped now. Joining from the TV says the TV sound is off and how to get it back.
- **Measuring a grouped room** now tells you to run `sonostune ungroup` or press **leave group**, instead of sending you to the Sonos app.
- **Groups in the window.** The window shows who the room plays together with, has a **leave group** button, and a **join...** menu with the other rooms. The menu is hidden when there are no other rooms.
- **A sleep timer.** `sonostune sleep 30m` stops the music after 30 minutes. Use `1h`, `1h30m` or `90` (minutes) for other lengths, `sonostune sleep` to see how much time is left and `sonostune sleep off` to cancel it. The longest is 23 hours and 59 minutes. In the window, the new sleep button under the track has a menu of 15, 30, 45, 60 and 90 minutes and Off, with the time left beside it. If the speaker can't set a timer for what is playing, we say so and point you to the Sonos app.
- **Alarms.** `sonostune alarm` lists the speaker's alarms, in every room. `alarm add 07:30 --days weekdays --volume 20` adds one in this room that plays the Sonos chime and rings for up to an hour (`sonostune pause` stops it). `--days` takes once (the default), daily, weekdays, weekends or days like `mon,wed,fri`. `alarm on 14`, `alarm off 14` and `alarm remove 14` change one by its number. These are the speaker's own alarms, so the Sonos app shows the same ones, and an alarm made in the app keeps its music and settings when you turn it on or off here. Times are the speaker's own clock. The window has an **alarms** section with an on/off button for each alarm, **remove** (it asks once more) and a row to add one.
- **Put a folder or playlist in the speaker's own queue.** `sonostune play Music/Jazz --queue` empties the queue, puts every song in and plays from track 1. `--add` puts them at the end instead and leaves what plays alone. The Sonos app shows every song with its title, artist and length, and next, previous and shuffle work from the app and the speaker. Replacing can't be undone, so we ask first ("This replaces the queue in Kitchen (12 tracks). Go on? [y/N]"); `--yes` skips the question and an empty queue isn't asked about. Your songs stay on your computer, so keep sonostune running while the queue plays. It stops sharing when you type `q` and Enter, press Ctrl-C, or the speaker moves on to something else.
- **Queue a folder in the window.** "queue a folder" and "add a folder to the queue" sit next to "play a folder". Replacing asks in a dialog, and the window says while it is sharing your songs.
- **Sonos favourites and playlists.** `sonostune favourites` lists your Sonos favourites with a number and what each is (radio, playlist, album, song). `sonostune play --favourite 2` or `--favourite "Radio 2"` plays one. `sonostune playlists` and `play --playlist Friday` do the same for the playlists made in the Sonos app. The speaker keeps these lists itself, so no Sonos account is needed, and a favourite from a music service plays the way the speaker plays it. A radio station or a song starts at once. A playlist or an album goes into the speaker's queue and replaces it: if the queue holds songs, we say how many and ask first, as `play --queue` does (`--yes` skips the question). The window has a favourites section with a play button for each one.

### Better

- **Playing to a room in a group.** If the room you pick plays together with others, `play` (a file, a folder, a favourite, a playlist, `--queue` and `--add`) and `say` now go to the room that leads the group, so the whole group plays it and nobody is taken out of the group. That includes `say`: it now speaks in every room of the group, not just the one you picked. We say what plays and where: "Playing song.flac in Living Room and Kitchen." `--queue` uses the leader's queue instead of refusing, says so ("Using Kitchen's queue, because Living Room plays together with Kitchen.") and the question names the leader's room. `now`, `pause`, `resume`, `next`, `previous` and `seek` also work from a room that plays together with another: they show and press what the leader plays, instead of sending you to `--room`, and `now` says "plays together with" and the leader's name. The window does the same, including the now playing strip and its buttons.
- **Clearer messages for a measurement file that can't be read.** They now name the file and say what to do next. A file with something that isn't a number in it, or that is far too big, is refused instead of read.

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
