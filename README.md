<p align="center"><img src="assets/icon/icon.svg" alt="The sonostune icon: five level bars on a near black square, the middle one light blue" width="96"></p>

<p align="center"><img src="docs/hero.svg" alt="sonostune: tune a Sonos speaker from your computer, and see what Trueplay changed in your room" width="880"></p>

sonostune is a small Sonos client for your computer. It talks to the speaker directly on your own network, with no account, no cloud and no app store. You get one program with a window and a command line.

**What you can do with it:**

- **Change every sound setting** the speaker has, and undo any change. Settings for hardware you don't have stay hidden.
- **Save the sound as a profile** (film, music, late, party, or your own), and let sonostune switch profiles by itself by time of day or by source.
- **Play files from this computer,** web radio, Sonos favourites and music from a NAS, and control rooms, groups, alarms and a sleep timer.
- **See what Trueplay changed.** Sonos never shows the correction it applies. We measure it with your computer's microphone and draw it (in the window, turn on **Expert settings** under More first).
- **See the TV audio format** (Dolby Atmos, Dolby or PCM) live, which the Sonos app doesn't show.

The full list of settings is in [What sonostune can do](docs/sound.md).

sonostune is not made by or affiliated with Sonos. Sonos and Trueplay are trademarks of Sonos, Inc.

## Contents

[Install](#install) | [First run](#first-run) | [The window](#the-window) | [The command line](#the-command-line) | [Rules and timers](#rules-and-timers) | [Measuring](#measuring) | [What sonostune puts back](#what-sonostune-puts-back) | [Troubleshooting](#troubleshooting) | [More pages](#more-pages)

## Install

Download the file for your computer from the [latest release](https://github.com/nijkampr/sonostune/releases/latest).

**Mac** (`sonostune-macos.zip`, for both Apple Silicon and Intel Macs):

1. Open the zip and drag **sonostune** into your **Applications** folder.
2. Open it. We don't pay Apple to sign the app yet, so the first time macOS says it can't check it. Click **Done**, then go to **System Settings > Privacy & Security**, scroll down, and click **Open Anyway** next to sonostune. You only do this once.
3. macOS asks whether sonostune may find devices on your local network. Click **Allow**, or we can't find your speakers.

**Windows** (`sonostune-windows.zip`): unzip it and double-click `sonostune.exe`. If Windows SmartScreen warns about an unknown app, click **More info**, then **Run anyway**. A black console window opens next to the app; leave it open, it closes with the app.

**Linux** (`sonostune-linux-x86_64.tar.gz`): unpack it and run `./sonostune`. It needs a few system libraries that most desktops already have. If it won't start, install them. On Debian and Ubuntu:

```bash
sudo apt install libasound2 libgtk-3-0 libxkbcommon0
```

**Phone.** There is no phone app in the release yet. An Android test build exists, but you have to make it yourself, with tools for programmers. It has been used on one real phone so far. See [The phone](docs/phone.md).

**Firewall.** Playing a file from your computer and live updates need the speaker to reach back to your computer. If your firewall asks, allow sonostune on your home (private) network. [Troubleshooting](docs/troubleshooting.md#the-firewall) has the steps for each system.

To check that your download is whole, to build sonostune yourself, or to see if a newer version is out (the **check for a new version** button, or `sonostune version --check`), see [Install and build](docs/install.md). What changed in each version is in [CHANGELOG.md](CHANGELOG.md).

## First run

Open sonostune. We look for Sonos speakers on your network, which takes a few seconds, and then:

- **one room found:** the window opens straight on that speaker.
- **several rooms found:** we ask which one, and remember it. **Switch room**, in the menu under the room's name, changes it later. Press **pin** next to a room to put it at the top of that list.
- **nothing found:** we say what to check, and you can type the speaker's address.

If nothing is found, check these:

1. **The speaker is on** and plugged in.
2. **Same network.** Your computer has to be on the same Wi-Fi as the speaker. A guest network or a VPN keeps them apart.
3. **Mac permission.** The first time, macOS asks whether sonostune may find devices on your local network. Click **Allow**. If you missed it: **System Settings > Privacy & Security > Local Network**, and switch on sonostune (or your terminal app).
4. **Type the address.** The Sonos app shows it under **Settings > System > About My System**, something like `192.168.1.20`. Type it in the window, or run `sonostune use 192.168.1.20`.

**No speaker yet?** **try it without a speaker** on the "nothing found" screen, or `sonostune --demo`, opens the window on a made-up speaker. Nothing leaves your computer and nothing is saved. See [Try it without a speaker](docs/demo.md).

## The window

<p align="center"><img src="docs/images/window-sound.png" alt="The sonostune window on a demo speaker: the player in a column on the left, and the Sound tab with sliders for sub, bass, treble, height and the TV delay, and the modes" width="400"> <img src="docs/images/window-phone.png" alt="The phone layout, Playing: a large cover, previous, pause and next, a volume slider and four profile buttons, with a bar for Playing, Sound, Sleep and More at the bottom" width="190"> <img src="docs/images/window-phone-sound.png" alt="The phone layout, Sound: the four profiles and sliders for sub, bass, treble and height, each with a minus and a plus" width="190"></p>

The pictures are from the demo, a made-up speaker. The first one is the computer's window, on the Sound tab, and the other two are the phone's screens.

The window shows what your speaker has and hides the rest: no sub, no sub slider; no TV input, no TV settings. It changes the moment the speaker does, also when you use the Sonos app. On a computer the player stays in view (a column on the left, or a strip on top in a narrower window) with a row of tabs for the rest: Sound, Queue, Favourites, Alarms, Sleep, Automatic, Rooms and More. A window narrower than 600 points shows one screen at a time, with a bar at the bottom for Playing, Sound, Sleep and More. That is the phone layout, and [The phone](docs/phone.md) has pictures of the main screens. [The window](docs/window.md) goes through each part. sonostune speaks English and Dutch and starts in your computer's language: [Language](docs/window.md#language).

## The command line

Everything in the window also works from a terminal. Leave out the number and a setting shows its current value. Add `--json` for output a script can read.

```text
sonostune status              everything at once
sonostune volume 20           0 to 100
sonostune unmute              turn the sound back on (mute turns it off)
sonostune bass -2             also treble and height
sonostune sub 4               also surround
sonostune film                a profile; also music, late and party
sonostune undo                put back the sound from before the last change
sonostune play song.flac      play a file from this computer
sonostune sleep 30m           stop the music after 30 minutes
sonostune --room Kitchen ...  one command for another room
```

`sonostune --help` lists every command under a heading, and `sonostune <command> --help` explains the rest. [The command line](docs/commands.md) lists every command by task and says how to get `sonostune` into your terminal when you use the download.

## Rules and timers

- **Profiles by themselves.** `sonostune auto` (or the window) switches profiles by source and time of day, following your rules. A rule with a time can also start a favourite, like `+play "Morning radio" +volume 15`.
- **A profile for a while.** `sonostune late --for 2h` switches, and puts the sound from before back when the time is up.
- **Sleep timer, fades and alarms.** `sleep 45m --fade 5m`, `fade out 20m`, `alarm add 07:00 --soft 10m`, `alarm add 07:00 --days weekdays --with Kitchen, Bathroom`, `alarm edit 14 07:45`, `alarm snooze`. The window has all of them.
- **A volume ceiling.** `sonostune ceiling 40` turns any louder volume down while sonostune runs.
- **A small remote.** `sonostune tray` (or **More**, **Start the small remote**) puts an icon in the menu bar or the tray: what plays, play and pause, the volume and your profiles, with no window open. If you switch it on (`sonostune tray keys on`), the play, pause, next and previous keys on your keyboard control the room too. See [The small remote](docs/tray.md).
- **With nothing open.** `sonostune service install` starts sonostune at sign-in, with no window, to keep the rules, ceilings and soft alarms going. See [The background service](docs/service.md).

See [Rules, timers and alarms](docs/rules-and-timers.md).

## Measuring

Trueplay writes a correction into the speaker, and Sonos gives you no way to read it back. `sonostune measure` (or the measure part of the window, which shows once you turn on **Expert settings** under More) plays steady noise, switches Trueplay on and off under it, and listens with your computer's microphone. The difference per frequency is the curve, and the chart shows which parts are real and which are noise. The same works for loudness, night sound, the sub and other settings. It also has a sub helper, a seat map, a blind listening test and suggestions, in the window too. See [Measuring](docs/measuring.md).

## What sonostune puts back

Anything sonostune changes on the speaker to do its job goes back when it is done: finished, stopped, failed or killed. That covers measurements, fades, announcements, a profile for a while, moving music and switching to a line-in. You can also back up every room, profile, alarm, pin and rule in one file and put it back. See [Safety, backups and your files](docs/safety.md).

## Troubleshooting

- Run `sonostune check`, or **check my system** in the window. It shows what we can see on your network and what to look at next, and you can copy it into a report.
- **The speaker is found but UPnP is off.** Switch UPnP on in the Sonos app (**Account > Privacy & Security > UPnP**). [What that means](docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off).
- **A speaker keeps dropping off.** `sonostune check --watch` writes down when it stops answering.
- **A file starts and the speaker stays quiet.** The firewall is the first thing to check.

All of it is in [Troubleshooting](docs/troubleshooting.md).

## More pages

- [What sonostune can do](docs/sound.md): every setting and extra.
- [The window](docs/window.md) and [Try it without a speaker](docs/demo.md)
- [The command line](docs/commands.md)
- [Playing music](docs/music.md) and [Rooms, groups and sources](docs/rooms.md)
- [Scenes](docs/scenes.md): one name for rooms, volumes, a profile and a favourite
- [Rules, timers and alarms](docs/rules-and-timers.md) and [The background service](docs/service.md)
- [The small remote](docs/tray.md) in the menu bar or the tray
- [Measuring](docs/measuring.md) and [Your own room tuning](docs/own-tuning.md) (experimental)
- [Safety, backups and your files](docs/safety.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Scripts and home automation](docs/scripts.md) (`--json` and the stream of changes)
- [The phone (Android test build)](docs/phone.md). There is no phone app to install yet. The test build has been used on one real phone so far, and runs in an Android emulator after every push to main.
- [Roadmap and known limitations](docs/roadmap.md)
- Research notes: [how Trueplay stores a tuning](docs/trueplay-reverse-engineering.md)
- [For developers](docs/developers.md), and `AGENTS.md` for working on the code

Ideas and bug reports are welcome as [issues](https://github.com/nijkampr/sonostune/issues).

## License

MIT, see [LICENSE](LICENSE). The fonts in `assets/fonts` are under the SIL Open Font License; their licences sit next to them.
