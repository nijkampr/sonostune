# The command line

Everything in the window also works from a terminal. Leave out the number and a setting shows its current value. Add `--json` for output a script can read ([more](scripts.md)). `sonostune --help` lists every command under a heading (Sound, Profiles, Measure, Play, Rooms, Rules and timers, Help), and `sonostune <command> --help` explains the rest.

## Running commands

The examples below say `sonostune`. That works once the command is somewhere your terminal looks for programs, which is already so after `cargo install`. From a download:

- **Windows:** open the unzipped folder, click the address bar, type `powershell` and press Enter. Then run commands as `.\sonostune.exe status`. To type just `sonostune` from any folder, add the folder to your Path (search for "environment variables" in the Start menu).
- **Linux:** in the folder you unpacked it in, run `./sonostune status`. To type just `sonostune`, move the file to `~/.local/bin` (create that folder if it isn't there).
- **Mac:** with the app from the release, the command lives inside the app. Make it available as `sonostune` in Terminal with the two lines below. The first makes the folder, which newer Macs don't have yet; it is harmless if it exists.

```bash
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/sonostune.app/Contents/MacOS/sonostune /usr/local/bin/sonostune
```

## Rooms and finding speakers

```text
sonostune                     open the window
sonostune status              everything at once (a Move or a Roam also shows its battery)
sonostune rooms               the rooms we can see, pinned ones first (with the battery of a Move or a Roam)
sonostune pin Kitchen         put a room at the top of the list (unpin takes it off)
sonostune use Kitchen         control this room from now on (a name or an address)
sonostune check               what we can see on your network, as a report you can copy
sonostune check --backup house.txt   also compare which speaker does which job with that backup (only reads)
sonostune check --watch       write down when a speaker stops answering and when it is back (Ctrl-C stops it)
sonostune --room Kitchen ...  one command for another room
```

## Sound

```text
sonostune volume 20           0 to 100 (rooms that play together: the whole group)
sonostune volume 20 --room-only   just this room, not the group
sonostune volume 20 --level-all   every room of the group at 20
sonostune mute                turn the sound off, the volume is kept (a group: every room)
sonostune unmute              turn the sound back on, at the volume it has (a group: every room)
sonostune unmute --room-only  just this room, not the group (also for mute)
sonostune bass -2             -10 to 10, the same for treble and height
sonostune sub 4               -15 to 15, the same for surround
sonostune surrounds off      on or off: the surround speakers
sonostune music-mode full     ambient or full: how loud the surround speakers play music (the window calls it "music at the back")
sonostune music-surround -3   -15 to 15: the surround level for music (`surround` is the level for TV)
sonostune delay 2             0 to 5 (Sonos gives no unit): holds the sound back so it lines up with the picture, also called dialog sync (needs a soundbar)
sonostune left-rear far       far, middle or near: how far the left rear speaker is from where you sit (more than 3 m, 0.6 to 3 m, less than 0.6 m). The same for right-rear. Only a bar with rear speakers that says it has them; it is a step, not a time, and it is not part of a profile
sonostune crossover 80        50 to 110 Hz: sounds below this pitch go to the sub (a Sonos Amp only)
sonostune loudness on         on or off, the same for night, light and lock
sonostune speech high         off, low, med, high or max
sonostune trueplay off        switch Trueplay off and on to hear what it does
sonostune tv-volume 30        the volume when the TV turns on, or off
sonostune tv                  switch back to the TV
```

## Sources

```text
sonostune line-in             play the line-in (a cable plugged into the speaker)
sonostune line-in --from Shed play the line-in of the Shed in this room
```

## Profiles, undo and backups

See [Safety, backups and your files](safety.md) for `backup` and `restore`, and [Rules, timers and alarms](rules-and-timers.md) for `--for`.

```text
sonostune film                a profile; also music, late and party
sonostune late --for 2h       a profile for a while, then back (also profile evening --for 30m)
sonostune save evening        save the current sound as a profile, without the volume (`save music` gives Music your own sound)
sonostune profile evening     apply it
sonostune profiles            list them
sonostune remove evening      remove a profile you saved (asks first; --yes for scripts). `remove music` puts the original Music back after you changed it. The four always stay
sonostune export evening      the profile as a short text to send to someone (--qr also draws a code for a phone)
sonostune import <text>       save a profile from that text (--name to call it something else)
sonostune undo                put back the sound from before the last change (or the last scene)
sonostune backup              save every room, profile, alarm, pin, rule and scene in one file (see Safety)
sonostune restore             put that file back, after showing what would change
```

## Playing

See [Playing music](music.md) and [Rooms, groups and sources](rooms.md).

```text
sonostune now                what's playing: track, source, time, album art address
sonostune pause               also resume, next, previous and seek 1:23
sonostune pause --all         pause every room that plays; resume --all starts those again
sonostune shuffle on          shuffle, repeat and crossfade of the speaker's own queue; on its own each one shows how it is
sonostune repeat all          repeat off, all or one (one plays the same track again)
sonostune crossfade on        fade one track into the next; each one changes only itself
```

```text
sonostune play song.flac      play a file from this computer (in a group, the whole group plays it)
sonostune play Music/Jazz     play a folder or an .m3u playlist, track after track
sonostune play http://radio.example/live   play a web radio stream or an audio link
sonostune favourites          your Sonos favourites, numbered; playlists lists the Sonos playlists, and playlists Friday the songs in one
sonostune play --favourite 2  play a favourite by number or name (also --playlist); --add puts it at the end of the queue, --next right after the track that plays now (with shuffle on, the speaker may put it elsewhere)
sonostune play Music/Jazz --queue   put it in the speaker's own queue, replacing what is there (--add puts it at the end instead and leaves what plays alone)
sonostune library             the music library set up in the Sonos app (first, when the room has one) and music servers on your network (a NAS, a storage box); library 1 Albums --search abbey, library 2 Music/Jazz --play
sonostune queue               the speaker's queue, numbered; queue play|remove|move|clear|save
sonostune say dinner is ready say it through the speaker, then put the music back; --all for every room
sonostune announce bell.mp3   play a sound file the same way (a doorbell, say)
```

## Watching what the speaker does

```text
sonostune status --why        on a speaker that plays Atmos: why the TV is not sending it
sonostune watch               print each change of the TV audio format
sonostune events              print a line for each change (--initial: how things are now first): volume, mute, play state, track, source, group, TV format
```

```text
sonostune history             what played, newest first (off until you run history on; search words, export and more in Playing music)
```

## Rooms together

```text
sonostune group Kitchen       this room plays together with Kitchen
sonostune ungroup             this room plays on its own again
sonostune group --here Kitchen Bath   Kitchen and Bath join this room (--anyway: also rooms that play something)
sonostune group --all         every room that can be joined joins this room
sonostune ungroup --all       every room of the group plays on its own, the lead keeps the music
sonostune move Kitchen        what plays here goes on in Kitchen and stops here
sonostune scene save Dinner   keep the group and the volumes as a scene (--profile, --sound, --favourite); scene run, show, remove (see Scenes)
```

See [Scenes](scenes.md).

## Timers, rules and alarms

See [Rules, timers and alarms](rules-and-timers.md).

```text
sonostune sleep 30m           stop the music after 30 minutes (also 1h, 1h30m, 90, off); add --fade 5m to lower the volume first
sonostune fade out 20m        lower the volume over 20 minutes, then pause; fade in 10m starts quiet and gets louder
sonostune ceiling 40          a highest volume for this room, turned down to it while sonostune runs (off, or watch to keep it)
sonostune auto                switch profiles by themselves, following your rules (see Rules and timers)
sonostune auto on             switch the rules on (the window's switch); auto off switches them off
sonostune service install     start sonostune at every sign-in with no window (also: remove, status, pause, resume, run)
sonostune tray                a small icon in the menu bar or the tray: what plays, play and pause, volume, profiles (see The small remote)
sonostune tray login on       start that icon at every sign-in (also: off, and no word to see what is set)
sonostune tray keys on        let the keyboard's media keys control the room through that icon (also: off, and no word to see what is set)
sonostune alarm               list the alarms; alarm add 07:30, alarm edit 14 07:45, alarm snooze, alarm on|off|remove 14
```

## Measuring

See [Measuring](measuring.md).

```text
sonostune measure             measure what Trueplay changed; --setting loudness or --setting sub --values 0,4 for another setting (see Measuring)
sonostune measure --show last --picture room.png   save your newest measurement as a picture to share (see Measuring)
sonostune sub-helper          try the sub at a few levels and say which is flattest (see Measuring)
sonostune compare             what changed between your two newest measurements (see Measuring)
sonostune suggest             what stands out in your newest measurement, and one small thing to try (see Measuring)
sonostune blind loudness      listen blind to two values of a setting and pick the better one (see Measuring)
sonostune seats               your measured seats side by side (see Measuring)
```

## Room tuning

```text
sonostune tuning save         keep a copy of the room tuning the speaker reports (experimental)
sonostune tuning show FILE    read a saved copy
sonostune tuning watch        listen while you run Trueplay in the Sonos app and keep what the speakers announce (--for 30m to stop by itself; speakers that do not let us listen are asked for their status)
sonostune tuning send FILE   send a tuning of your own to the speakers of the room (experimental, asks first; --number N sends one again, --yes skips the question)
sonostune tuning remove       take the tuning off every speaker of the room (experimental, asks first)
sonostune tuning list         the tunings you sent, by room
```

See [Your own room tuning](own-tuning.md) for the file format and the risks: the Trueplay tuning that is there is lost and can't be read back.

## Putting the speaker back

```text
sonostune recover             look for a note that a killed measurement or automatic loop left, and put the speaker back
sonostune recover --forget    throw the note away and put nothing back
```

## Other

```text
sonostune window              open the window (the same as running sonostune on its own)
sonostune serve song.flac     share an audio file on the network without playing it
sonostune completions zsh     a script that completes commands, room names and profile names when you press Tab
```

## Where the files are

```text
sonostune paths               where sonostune keeps its files
sonostune version             which version you have
sonostune version --check     ask GitHub once if a newer version is out, and show what is new and where to get it
```

## Tab completion

`sonostune completions <shell>` prints a script for bash, zsh, fish or powershell. After you load it, Tab finishes commands and options. It also finishes room names (after `--room`, `--from`, `use`, `pin` and `unpin`) and profile names (after `profile` and `export`, and only the ones you saved after `remove`).

The names come from sonostune's own settings folder, the rooms it saw last time and the profiles you saved. Pressing Tab never asks a speaker, so it is instant. A room that sonostune has not seen yet is not offered: run `sonostune rooms` once.

- **bash:** add `source <(sonostune completions bash)` to `~/.bashrc`. It works with bash 3.2 and newer.
- **zsh:** run `mkdir -p ~/.zfunc && sonostune completions zsh > ~/.zfunc/_sonostune`. Then put `fpath=(~/.zfunc $fpath)` in `~/.zshrc` before the line with `compinit`, and start a new terminal. If the completion doesn't appear, delete `~/.zcompdump*` and start a new terminal again.
- **fish:** run `sonostune completions fish > ~/.config/fish/completions/sonostune.fish`.
- **powershell:** add `sonostune completions powershell | Out-String | Invoke-Expression` to your profile (`$PROFILE` shows where it is).

A backslash or a quote typed inside a name is not matched yet: type the start of the name before it, or use Tab from the start.

The script only asks the program what to offer, so a new version of sonostune completes its new commands without loading a new script. Sonos favourites are not completed: sonostune does not keep them, and finding them would mean asking the speaker.

## Only on the command line

The window does not have these yet. They work in a terminal, and `--json` works with the ones that answer once.
- **`say` and `announce`:** speak or play a sound through the speaker and put the music back.
- **`alarm soft`:** the soft start of an alarm, which only works while sonostune is open or the background service runs.
- **`sleep 45m --fade 5m`:** the fade before the sleep timer ends. The fade rows on the window's Sleep tab are `fade`, not this.
- **`spectrum`:** a scrolling spectrum of a file in the terminal. It is only in a build with the `spectrum` feature.
- **`tuning`:** keeps a copy of the room tuning the speaker reports. `tuning watch` keeps running until Ctrl-C or `--for`. `tuning send` and `tuning remove` have a JSON answer with `--yes`, and `tuning list` always has.
