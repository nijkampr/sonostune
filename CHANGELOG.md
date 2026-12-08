# Changelog

What changed in each version of sonostune, in plain words. The newest version is first.

## Unreleased

### New

- **A media notification and lock screen player on Android.** The Android test build now shows what is playing as a media notification, on the lock screen too: the song and the artist, with previous, play or pause and next. The buttons work with the screen off. While the speaker plays, the phone's volume keys move the speaker, also with the screen off and outside the app, a few steps at a time, and they keep to the volume limit. When it is paused or idle the keys are the phone's own again. A button the speaker does not have (the TV input has no next) is not shown. A Play key from a headset, a car or a Bluetooth connect only resumes the speaker if you used the app or a notification button in the last 5 minutes, so a connecting car stereo does not start your music. The buttons and keys only act on the speaker you picked: if another speaker answers at its address, nothing is sent and the notification says to open sonostune. A volume limit file that can't be read stops the keys instead of lifting the limit. The notification asks the speaker now and then: every 15 seconds while it plays and the screen is on, every minute when nothing plays, and only every 5 minutes with the screen off. **Hide player** removes it, and it goes by itself when the speaker has not played for 15 minutes (paused, stopped, or not reachable). On Android 13 and newer the app asks for notifications when you first pick a speaker, and says why: the lock screen player and the volume keys need it. If you say "not now", or no in Android's own box, it asks once more the next time you open the app. **Hide player** hides it until you open the app again. The volume keys check that the speaker still plays before they move it. The buttons only act once you have picked the speaker in the app, also after an update. No album art yet.
- **Volume that keeps up.** The volume slider now sends the speaker one request at a time and only the last level counts, so a fast drag no longer queues up behind a slow speaker. The number changes at once, and if the speaker ends up at another level (a volume limit, or a change from the Sonos app) the slider moves to the real one. A drag is still one undo step. New **-** and **+** buttons next to the slider move the volume by 1 per tap, from where the speaker is now. In a group they move the whole group and keep the balance. On Android, while the window is open, the phone's volume keys move the speaker and not the phone. An optional limit (off by default) stops the keys and the buttons going up past a level you choose, so presses in a pocket do not get loud. Keys with the screen off come later.
- **Volume for a group of rooms.** When a room plays together with others, `sonostune volume 20` now sets the whole group and keeps the balance between the rooms, the way the Sonos app does. `--room-only` sets just the room you control, and `--level-all` puts every room of the group at the same level. `sonostune volume` with no number also shows the group's level and each room's. In the window, the big slider is the group, each room has its own slider under it, and a **same level for every room** button sets them all to the group's level. `undo` puts every room back. A room on its own works as before, and the window shows nothing extra for it. `--json` lists the group's level and each room's. If the speakers can't say whether the room is grouped, `volume` sets that room only, as before.
- **Check my system, and copy a report.** `sonostune check` (and **Check my system** in the window, on the problem page and in the room list) lists every speaker we can see: room, model, software version, how it is set up, whether it takes commands, whether its UPnP setting is off and whether it can reach your computer. When nothing is found it says what we tried and what to check next. The window shows the report first and copies it only when you click **Copy report**. It leaves out tokens, notices, serial numbers and hardware ids, and hides the last part of every network address. It only reads: nothing changes and nothing plays. `--json` gives the same report. The "no speaker found" message now points to it.
- **A clear message when the speaker's UPnP switch is off.** If the Sonos app has UPnP switched off (Account > Privacy & Security > UPnP), the speaker still shows up but turns away every command. Before, that ended as "GetVolume failed (HTTP 403)". Now the window and the command line say the speaker was found, that its UPnP setting is off, where to switch it on, and that Sonos advises leaving it off for security. Scripts get a new error code, `upnp_off`. The README has a section on what the switch is and what you give up.

- **Clock rules on the phone, with the app closed (Android test build).** A rule with a time and no source, like `any 21:00-23:00 Late`, now runs on the phone by itself: Android wakes sonostune at 21:00, it switches the profile, and at 23:00 it puts the sound back. The room screen has a **Clock rules** part to add and remove them. The first time you add one, the app explains why it asks for Android's "Alarms & reminders" access before it sends you there. If you say no, rules still run, but up to an hour late, and the screen says so. This works while the phone is at home on your Wi-Fi. A computer running `sonostune auto` is the other way. If the phone could not reach the speaker at 21:00 (or another sonostune had the room), nothing is applied late by itself. The next time you open the app it lists what was missed, and you choose **Apply now** or **Skip**. A profile that could not be put back at the end of its time (the speaker was out of reach) is tried again every quarter of an hour for four hours, and is put back when you open the app. Taking a rule out while it is on puts the sound back at once. Rules for the TV or for music still need the app open or a computer.

### Better

- **A window for a phone.** A window narrower than 600 points (a phone held upright, or a narrow window on a computer) now shows one room at a time: what plays, the volume, your profiles and **undo**, with the rooms one tap away and **sound** (bass, treble and the rest) one tap from there. Buttons and sliders are at least 48 points tall, and on Android the text follows the phone's text size setting. Turning the phone keeps the screen you were on. While automatic profiles are on, the room screen has a button to switch them off. The window on a computer opens at 640 points wide instead of 480, so it keeps the whole column as before.
- **The window remembers every room, not only the one you used last.** Type one speaker's address once and the whole house is kept. Next time the rooms are asked first, before any search, and while a search runs the window shows the rooms from last time so you can tap one and start right away. A search that finds the house keeps it too. Typing an address that doesn't answer still says what to try, and keeps nothing.
- **The Android test build can find speakers.** It takes Android's multicast lock for a search only and lets it go when the search ends, fails, or the window closes. When the search finds nothing, it also listens for the speakers' own announcements on the home network. If that finds nothing too, the message says the likeliest reason: Wi-Fi is switched off, the phone is not on Wi-Fi, a VPN is on, or (a guess, worded as one) a guest network or a router that keeps devices apart. A phone still can't be used for much yet: this is the test build.
- **Live updates say why they don't work** when UPnP is off, instead of blaming the firewall. The window keeps reading every few seconds and asks again once a minute.

### Fixed

- **Plurals in the tuning and curve messages.** "1 characters", "1 bytes", "1 seconds" and "1 pairs" now read as singular. The warning about a tuning with a gap lists its parts as "the ID, the coefficients or the mode".
- **The tip about typing an address shows only when we searched and found nothing.** If you typed an address and nothing answered there, the message says that and no longer tells you to type an address.
- **`sonostune get` prints the setting's fixed name.** It said "volume is 20" and now says "vol is 20", the same word you type in `sonostune set`. It never changes with the language, so scripts can read it.
- **More wording slips.** Applying a profile that set one setting said "1 settings". A group put back after a measurement said "Den play with Kitchen" for one room. A list of three or more rooms read "A and B and C" and now reads "A, B and C". The built-in profile name message ends with a full stop. The line under the chart now reads as two sentences (it said "db"; it says "dB").
- **Small wording slips in the window.** With one hidden item the music list said "1 items are left out", and with one pair of passes the measurement line said "1 pairs". Both now read right. When a measurement had a biggest lift but no deepest cut, that sentence started with a small letter. It starts with a capital now.
- **`tuning save` no longer keeps the whole notice from the speaker.** It keeps the tuning values and the names of what else the notice held, not the other values. Files from earlier versions still open, and the old notice text in them is ignored, but it is still in the file: delete those files (`sonostune paths` shows the folder) or save them again.
- **The speaker is put back after a kill or a power cut.** Before a measurement (also with `--ungroup`) or an automatic profile switch changes your speaker, sonostune now writes a small note in the settings folder: what the speaker had, and what it set it to. When everything is back, the note is removed. If sonostune was killed halfway, the next start of any command or the window for that room reads the note and puts back only what still looks like ours. A volume you turned since, a source you started, a group you changed: left alone, and we say what we found. A note that is broken is reported and removed, and nothing is changed. A note older than a day is only reported (for automatic profiles the age counts from the loop's last write of the note, at least once an hour), and a group is only put back from a note less than an hour old, and only when the device at the room's old address is still that room. If the speaker can't be reached, the note stays and nothing new starts for that room until it is dealt with. `sonostune recover --forget` throws a stuck note away and leaves the speaker as it is.
- **Automatic profiles remember the real "before" sound after a kill.** Before, a restart took the switched sound as the new "before", so the original sound was lost. Now the first thing a new run does is put the old sound back.

### Behind the scenes

- **The Android test build stops when its window closes.** Before, the program kept running in a loop and logging errors after the system closed the window, which wastes battery. Now it puts the speaker back, ends, and the window opens fresh next time. The notification's service now runs in its own process so it stays. The emulator test checks for the loop. Nothing changes on the computer.
- **The messages from the commands and the window's actions can now be translated.** Alarms, groups, rooms, the sleep timer, the queue, automatic profiles and rules, setting changes, profiles, web links, the comparison text, and the "put the speaker back" and measurement messages come from the language file, as whole sentences with named values and real plurals. Lists ("Mon, Wed and Fri", "Left out: 2 not found, 1 web address") are joined by messages too, so a language can change the commas and the "and". Only English exists so far. The wording is the same except under Fixed. The `--json` output keeps its `error.code` values; `error.message` and the other texts for a person follow the language.
- **The rest of the messages can be translated too.** The measurement's log lines, the notes of `tuning`, the music library, playlist and playback messages, the errors from the speaker, the files and the network, the audio format names, and the command line's own sentences now come from the language file, as whole sentences with real plurals. The command-line help stays English. A reason that ends a longer message is now passed on whole. Splitting an error into "what happened" and "what to do" for `--json` works for any script, not just English. It now also cuts after a question mark or an exclamation mark, and before a number ("It failed! 3 tries are left." gives the message "It failed!"), where it used to wait for a capital letter. Only English exists so far.
- **A speaker's TV input is no longer read from the word "TV".** The measurement check that the TV is idle asks the speaker's source, not the text that describes it, so a translation can't change what it decides.
- **Each use case now has a test in a made-up language**, and a test checks that every message in that language is marked, so a message still written in the code can be found.
- **Every word in the window can now be translated.** Buttons, hints, headings, the chart labels and the month names all come from the language file, as whole sentences with named values and real plurals. The window also no longer reads words to know that the UPnP switch is off or that the queue changed: it asks the kind of error. Only English exists so far, and nothing you read changes except the wording slips under Fixed.
- **Messages can now be translated.** The "put the speaker back" messages live in one language file built into the program, chosen at start with `SONOSTUNE_LANGUAGE`, and the window no longer reads the words to know a speaker is not back. Only English exists so far, and nothing you read changes.
- **The Android test build opens again.** The emulator test found that the test build closed the moment it started, because its window had the wrong theme. Nothing changes on the computer.
- **The Android test build is tested on an emulator.** After each change on main, a check starts a fake speaker, runs the test build on an Android emulator, presses Pause through the notification's service and checks the fake speaker paused. It is not part of the required checks yet. Nothing changes for people who use sonostune.
- **Android test build: the core runs without the window.** The Android test build has a notification that shows what is playing and has a Pause button, run by a service that stays when you swipe the app away. It is a spike for the Android work (#5), not a feature: there is no search for speakers yet. The README in `android/` says what to check on a phone.
- **An Android test build exists.** It only opens the window on a phone for now, and is not an app you can use. Nothing changes on the computer.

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
