<p align="center"><img src="docs/hero.svg" alt="sonostune: tune a Sonos speaker from your computer, and see what Trueplay changed in your room" width="880"></p>

sonostune is a small Sonos client for your computer. It talks to the speaker directly on your own network, with no account, no cloud and no app store. You get one program with a window and a command line.

What it does:

- **Every sound setting** the speaker has. Settings for hardware you don't have stay hidden: if there is no sub, we hide the sub slider. The full list:
  - volume, bass, treble and loudness
  - sub level, surround level, and height level (the up-firing speakers for Dolby Atmos)
  - night sound and speech enhancement
  - home theatre extras: surround speakers on or off, ambient or full surround for music, the surround level for music, the TV delay (dialog sync), and the sub crossover on a Sonos Amp. Each one shows only when the speaker has it and gives a value Sonos allows. Sub polarity and the rear delays are not here: we looked in the SoCo project, which lists the Sonos settings, and found no names or ranges for them, and a wrong guess could leave a speaker sounding wrong
  - the status light and the button lock
  - Trueplay on or off
  - the volume the speaker jumps to when the TV turns on
- **Undo.** Every change keeps the sound from before it, so one click or `sonostune undo` puts it back. Each room has its own undo step. A volume change to a group of rooms keeps how loud every room was, and undo puts them all back.
- **Profiles.** Four starting points (`film`, `music`, `late`, `party`) and your own, saved from whatever the speaker sounds like right now.
- **The TV audio format, live.** Dolby Atmos, Dolby or PCM (plain uncompressed sound), straight from the speaker. The Sonos app doesn't show this.
- **What Trueplay changed.** Sonos never shows the correction Trueplay applies. We measure it with your computer's microphone, draw it, and show which parts are real and which are measurement noise.
- **Play a file from this computer** on the speaker. It starts quickly because we serve it the way Sonos likes it.

sonostune is not made by or affiliated with Sonos. Sonos and Trueplay are trademarks of Sonos, Inc.

---

## Getting it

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

**Firewall.** Playing a file from your computer, live updates and some other things need the speaker to reach back to your computer. If your firewall asks, allow sonostune on your home (private) network. On Windows the question pops up the first time, in a Windows Defender Firewall window: tick **Private networks** and click **Allow access**. On a Mac, open **System Settings > Network > Firewall**, click **Options**, and make sure sonostune is on the list with **Allow incoming connections**. On Linux with `ufw` or another firewall, allow incoming connections from your home network. If a file starts and then the speaker stays quiet, the firewall is the first thing to check.

### Checking your download

**Why the downloads are safe to run.** Every file on a release page is built by GitHub from the released code, not on someone's computer. GitHub signs a proof of that for each file, and the release lists a fingerprint for each one. The two checks below let you confirm that what you downloaded is that file, whole and untouched. The Mac app is only signed ad hoc, which is why the first start asks you to confirm it.

From 0.2.0 on, every release has a `SHA256SUMS.txt` next to the files. It lists a fingerprint for each download, so you can check that yours arrived whole. Each file also comes with a signed proof that GitHub built it from the released code. This check needs the [GitHub command line](https://cli.github.com) (`gh`), installed and signed in (run `gh auth login` once). Use your own file's name in this command:

`gh attestation verify sonostune-linux-x86_64.tar.gz --repo nijkampr/sonostune`

To check the fingerprint yourself, run this in the folder with the download, and compare the result with that file's line in `SHA256SUMS.txt`. The two must be the same.

- **Mac and Linux:** `shasum -a 256 sonostune-linux-x86_64.tar.gz`
- **Windows** (PowerShell): `Get-FileHash sonostune-windows.zip`

What changed in each version is in [CHANGELOG.md](CHANGELOG.md), and the release page shows the same notes for that version.

### Building it yourself

If you'd rather build it, or your computer isn't covered above, you need a terminal and about ten minutes for the first build.

1. Install Rust from [rustup.rs](https://rustup.rs). It explains each step as it goes. On Windows it also asks for the Visual Studio C++ build tools; say yes. Close and reopen the terminal afterwards.
2. On this page, choose **Code > Download ZIP**, unzip it, and open a terminal in the unzipped folder.
3. Run this and wait until it finishes. Lots of scrolling text is normal.

```bash
cargo install --path .
```

That puts the `sonostune` command on your computer. Type `sonostune` and press Enter to open the window.

**On Linux** a few more system packages are needed first (these are the ones for building; the list for just running it is under [Getting it](#getting-it)). On Debian and Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libgtk-3-dev
```

---

## First run

Open sonostune. We look for Sonos speakers on your network, which takes a few seconds, and then:

- **one room found:** the window opens straight on that speaker.
- **several rooms found:** we ask which one, and remember it. **Switch room** at the top changes it later. Press **pin** next to a room to put it at the top of that list.
- **nothing found:** we say what to check, and you can type the speaker's address.

If nothing is found, check these:

1. **The speaker is on** and plugged in.
2. **Same network.** Your computer has to be on the same Wi-Fi as the speaker. A guest network or a VPN keeps them apart.
3. **Mac permission.** The first time, macOS asks whether sonostune may find devices on your local network. Click **Allow**. If you missed it: **System Settings > Privacy & Security > Local Network**, and switch on sonostune (or your terminal app).
4. **Type the address.** The Sonos app shows it under **Settings > System > About My System**, something like `192.168.1.20`. Type it in the window, or run `sonostune use 192.168.1.20`.

---

### If the speaker is found but sonostune says UPnP is off

**What it is.** UPnP is how programs on your home network talk to a Sonos speaker. sonostune uses it for everything: volume, sound settings, playing files, live updates. The Sonos app has a switch for it: **Account > Privacy & Security > UPnP**.

**What Sonos advises.** Sonos security advisory [SSA-2025-0002](https://www.sonos.com/en-us/security-advisory-2025-0002) (25 August 2025) tells owners to switch UPnP off, because anything on your network can then send the speaker commands. Switching it off is the safer choice. It also means apps that control the speaker over your own network, like sonostune, stop working.

**What happens with it off.** The speaker still shows up and still says who it is, but it turns away every command and every request for live updates (HTTP 403, with nothing in it). sonostune says so in those words: the speaker was found, its UPnP setting is off, and where to switch it on. It never says "no speaker found" for this. In scripts the error `code` is `upnp_off`. In the window, live updates fall back to reading every few seconds and say why, and ask again once a minute.

**What to do.** Switch UPnP on in the Sonos app, use sonostune, and switch it off again afterwards if you prefer. That choice is yours. sonostune never changes the switch, and can't: it has no way in while it is off.

### Check my system, and copy a report

Not sure what is wrong? Run `sonostune check`, or choose **Check my system** in the window (the problem page and the room list have it). It looks at your network and lists every speaker it sees:

- the room name, model and software version
- how it is set up: a stereo pair, a sub, surround speakers, the rooms it plays together with (only what applies is shown)
- whether it takes commands, and whether its UPnP setting is off
- whether it can reach this computer. We ask the speaker to send us one notice, wait a few seconds and say goodbye. That is how live updates work too, so a firewall on this computer shows up here.

Room names and model names appear as the speaker gives them, so look the report over before you post it.

When nothing is found, the report says what we tried: how many network connections we searched from, whether a VPN may be on, and what to check next.

**Nothing changes and nothing plays.** The check only reads. It does not try playing a file from this computer, because that makes a sound on the speaker. The report says so.

**What the report leaves out.** Account tokens, the speaker's own notices, serial numbers, hardware addresses and unit ids never go in. A network address loses its last part (`192.168.1.x`). A name or version that looks like an address, a unit id or a hardware address (with colons, dashes, dots or none) is hidden too, even when it is stuck to other text. That means a dotted version number with five or more parts, or twelve hex digits in a row, is hidden as well. In the window the report is shown first, and it is copied only when you click **Copy report**. On the command line it is printed, so you can copy it yourself, or send it to a file: `sonostune check > report.txt`.

`sonostune --json check` gives the same report as JSON, masked in the same way (see [scripts](#for-scripts-and-home-automation)).

### If sonostune can't find your speaker

- Run [`sonostune check`](#check-my-system-and-copy-a-report). It shows what we tried and what to look at next.
- Check the speaker is on, and that this computer is on the same Wi-Fi or cable network. A guest network or a VPN keeps them apart.
- On a Mac, check the privacy permission: System Settings > Privacy & Security > Local Network must allow sonostune (or the terminal app you started it from).
- Check your firewall. On Windows, choose **Allow** when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall.
- Give the address yourself: `sonostune --room 192.168.1.20 status`. The Sonos app shows it under Settings > System > About My System. If you named a room and the search misses it, sonostune also tries the address it used last time.
- sonostune searches on every network connection of this computer, so a VPN or a virtual network doesn't hide the speaker. It only talks to addresses on your own network.
- If you play a file and the speaker doesn't ask for it within 6 seconds, sonostune says so and points to the firewall. The speaker fetches the file from this computer, so the firewall has to let it in.

## The command line

Everything in the window also works from a terminal. Leave out the number and a setting shows its current value. Add `--json` for output a script can read ([more](#for-scripts-and-home-automation)).

**Running commands.** The examples below say `sonostune`. That works once the command is somewhere your terminal looks for programs, which is already so after `cargo install`. From a download:

- **Windows:** open the unzipped folder, click the address bar, type `powershell` and press Enter. Then run commands as `.\sonostune.exe status`. To type just `sonostune` from any folder, add the folder to your Path (search for "environment variables" in the Start menu).
- **Linux:** in the folder you unpacked it in, run `./sonostune status`. To type just `sonostune`, move the file to `~/.local/bin` (create that folder if it isn't there).
- **Mac:** with the app from the release, the command lives inside the app. Make it available as `sonostune` in Terminal with the two lines below. The first makes the folder, which newer Macs don't have yet; it is harmless if it exists.

```bash
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/sonostune.app/Contents/MacOS/sonostune /usr/local/bin/sonostune
```

```text
sonostune                     open the window
sonostune status              everything at once
sonostune rooms               the rooms we can see, pinned ones first
sonostune pin Kitchen         put a room at the top of the list (unpin takes it off)
sonostune use Kitchen         control this room from now on (a name or an address)
sonostune check               what we can see on your network, as a report you can copy
sonostune --room Kitchen ...  one command for another room

sonostune volume 20           0 to 100 (rooms that play together: the whole group)
sonostune volume 20 --room-only   just this room, not the group
sonostune volume 20 --level-all   every room of the group at 20
sonostune bass -2             -10 to 10, the same for treble and height
sonostune sub 4               -15 to 15, the same for surround
sonostune surrounds off      on or off: the surround speakers
sonostune music-mode full     ambient or full: how loud the surround speakers play music (the window calls it "music at the back")
sonostune music-surround -3   -15 to 15: the surround level for music (`surround` is the level for TV)
sonostune delay 2             0 to 5 (Sonos gives no unit): holds the sound back so it lines up with the picture, also called dialog sync (needs a soundbar)
sonostune crossover 80        50 to 110 Hz: sounds below this pitch go to the sub (a Sonos Amp only)
sonostune loudness on         on or off, the same for night, light and lock
sonostune speech high         off, low, med, high or max
sonostune trueplay off        switch Trueplay off and on to hear what it does
sonostune tv-volume 30        the volume when the TV turns on, or off
sonostune tv                  switch back to the TV

sonostune film                a profile; also music, late and party
sonostune save evening        save the current sound as a profile
sonostune profile evening     apply it
sonostune profiles            list them
sonostune undo                put back the sound from before the last change

sonostune watch               print each change of the TV audio format
sonostune now                what's playing: track, source, time, album art address
sonostune pause               also resume, next, previous and seek 1:23
sonostune group Kitchen       this room plays together with Kitchen
sonostune ungroup             this room plays on its own again
sonostune sleep 30m           stop the music after 30 minutes (also 1h, 1h30m, 90, off)
sonostune auto                switch profiles by themselves, following your rules (see below)
sonostune alarm               list the alarms; alarm add 07:30, alarm on|off|remove 14
sonostune tuning save         keep a copy of the room tuning the speaker reports (experimental)
sonostune tuning show FILE    read a saved copy
sonostune play song.flac      play a file from this computer (in a group, the whole group plays it)
sonostune play Music/Jazz     play a folder or an .m3u playlist, track after track
sonostune play http://radio.example/live   play a web radio stream or an audio link
sonostune favourites          your Sonos favourites, numbered; playlists lists the Sonos playlists
sonostune play --favourite 2  play a favourite by number or name (also --playlist)
sonostune play Music/Jazz --queue   put it in the speaker's own queue (also --add)
sonostune library             music servers on your network (a NAS, a storage box); library 1 Music/Jazz --play
sonostune queue               the speaker's queue, numbered; queue play|remove|move|clear|save
sonostune say dinner is ready speak through the speaker (needs a Mac)
sonostune measure             measure what Trueplay changed; --setting loudness or --setting sub --values 0,4 for another setting (see below)
sonostune compare             what changed between your two newest measurements (see below)
sonostune paths               where sonostune keeps its files
```

`sonostune --help` and `sonostune <command> --help` explain the rest.

---

## What did Trueplay change?

Trueplay writes a correction into the speaker, and Sonos gives you no way to read it back. So we measure the result instead. Start it from the measure section of the window, or with `sonostune measure`. It takes a few minutes. Keep the room quiet and put the computer where you normally sit. If the room is grouped with other rooms, we won't start unless you say so, because the noise would play in all of them. Add `--ungroup` (`sonostune measure --ungroup`) and the room leaves its group for the measurement and joins back at the end. The window asks first, with a tick box. The group goes back when the measurement finishes, when you stop it, when it fails and when something inside breaks. It comes back after the volume, the measured setting and the source are put back. If it was a member, it joins its old group again. If the room led the group, the other rooms join it again, but the music they played may not come back. If a room can't be put back, we say which one and give the exact command to run, for example `sonostune --room "Kitchen" group "Living Room"`, or you use the **join...** menu in the window. If we can't tell how the room is grouped, we don't touch anything and say so.

<p align="center"><img src="docs/measurement.svg" alt="The measurement: the quiet room first, then Trueplay switches on and off under steady noise, and the difference per frequency becomes the curve" width="880"></p>

1. We listen to the quiet room for a few seconds, so we know its background noise.
2. The speaker plays a steady soft hiss (pink noise).
3. Underneath it, Trueplay switches **on, off, on, off**, 10 seconds each, while the microphone listens.
4. Each pass is split into narrow frequency bands, from the deepest bass (50 Hz) to the highest treble (16.5 kHz), with the room's own noise taken out.
5. **On minus off**, band by band, is the curve. The microphone colours the sound the same way in both, so that cancels out, and a laptop microphone does the job.
6. **Real or noise.** Two passes with the same setting show how much the measurement wobbles by itself. A band only counts as a real change when it clearly beats that wobble, rises above the room noise, and is at least half a decibel. Those are drawn solid, the rest hollow. With around 50 bands, the odd band can still look real by chance, so trust the shape more than a single dot.

(The curve in the picture is an illustration, not a real room.)

**Measure another setting.** The same noise and the same passes work for any setting that changes how the room sounds, not only Trueplay. Name it with `--setting`:

```
sonostune measure --setting loudness            loudness off against on
sonostune measure --setting night               night sound off against on (needs a TV input)
sonostune measure --setting sub --values 0,4    the sub at 0 against the sub at +4
```

A switch (loudness, night sound) is measured off against on. A level (sub, surround, height, bass, treble, musicsurround, and crossover on an Amp) needs `--values` with exactly two numbers, inside the range of that setting, and the result shows the second value against the first. The window has a row of buttons for this in the measure box: it only lists the settings your speaker has (no sub, no sub button), and a level gets two number boxes. We refuse a setting the speaker doesn't have, a value outside the range and two equal values, before anything plays, and say what to type instead. The result has the same confidence band as before. Trueplay is not needed for the others, so a room that was never tuned can measure them. The setting goes back to what it was in every case the volume does: when the measurement finishes, when you stop it, when it fails, when something inside breaks, and after a kill (the note keeps the value it had, and the next start puts it back only while it still looks like ours). Measurements of another setting are saved like the others, with the setting and the two values in the file, and are shown on their own: `compare` only works on Trueplay measurements for now: with no files it takes the newest two Trueplay ones and skips the others.

**Safety first.** Before it starts, we check that nothing else is playing and say how long it takes. The noise never plays louder than volume 40. **When it ends, or when you stop it** (the stop button, closing the window, or Ctrl-C), we put the volume, Trueplay and whatever was playing back, and read them from the speaker to make sure. That also happens if something goes wrong halfway. If something could not be put back, the result says what it is and how to set it right by hand, and the window stays open so you can read it. Each pass takes 3 to 60 seconds.

**If sonostune is killed.** A hard kill or a power cut gives the program no chance to put anything back. So before a measurement or an automatic switch changes the speaker, sonostune writes a small note in your settings folder (`notes`, one file per room). It holds the volume, Trueplay, source and group the speaker had, the sound settings it is about to change, and what it set them to. When everything is back, the note is removed.

If a note is still there, the last run ended halfway. Then:

- **The next start puts the speaker back by itself.** That is any command that connects to the room (`status` too, so even a quick look does it), or opening the window. It happens before the command does its own work. The message goes to stderr, so `--json` output stays clean.
- **Only what still looks like ours goes back.** If the volume is still the measurement volume, it goes back. If someone changed it since, it stays as it is, and we say what we found. The same goes for Trueplay, the source, the group and the sound settings of automatic profiles.
- **A note older than a day is only reported.** We say what it held, put nothing back and remove it. For automatic profiles the age counts from the last time the loop wrote the note: at every switch, and at least once an hour while a profile is held. So a loop that held a profile for days and was killed is still put back.
- **A group is only put back from a note less than an hour old,** because rooms get regrouped all the time. Before a room joins, we also check that the device at its old address is still that room. If it isn't, or doesn't answer, nobody joins, and we say which command to run by hand.
- **A note that can't be used is reported and removed,** and nothing is changed. That is a note that can't be read, is too big, is for another room, holds a volume outside 0 to 100 or names a room that isn't on your network.
- **The note stays when we can't finish.** That is when it can't be read right now, the speaker can't be reached or something can't be put back. The message starts with "The speaker is not back yet" (the window shows it as a problem), and we try again at the next start. Nothing new starts for that room until the old note is dealt with.
- **If another sonostune is using the room,** its note is left alone, and `sonostune recover` says so.

**To skip the put-back,** delete the file the message names (`notes/<room id>.json` in your settings folder). That works even when the speaker is off. Or run `sonostune recover --forget --room "Living Room"`, which removes the note, says what it held and leaves the speaker as it is. On Mac and Linux the room name in these commands is in single quotes, so a name with a `!`, a `<p align="center"><img src="docs/hero.svg" alt="sonostune: tune a Sonos speaker from your computer, and see what Trueplay changed in your room" width="880"></p>

sonostune is a small Sonos client for your computer. It talks to the speaker directly on your own network, with no account, no cloud and no app store. You get one program with a window and a command line.

What it does:

- **Every sound setting** the speaker has. Settings for hardware you don't have stay hidden: if there is no sub, we hide the sub slider. The full list:
  - volume, bass, treble and loudness
  - sub level, surround level, and height level (the up-firing speakers for Dolby Atmos)
  - night sound and speech enhancement
  - home theatre extras: surround speakers on or off, ambient or full surround for music, the surround level for music, the TV delay (dialog sync), and the sub crossover on a Sonos Amp. Each one shows only when the speaker has it and gives a value Sonos allows. Sub polarity and the rear delays are not here: we looked in the SoCo project, which lists the Sonos settings, and found no names or ranges for them, and a wrong guess could leave a speaker sounding wrong
  - the status light and the button lock
  - Trueplay on or off
  - the volume the speaker jumps to when the TV turns on
- **Undo.** Every change keeps the sound from before it, so one click or `sonostune undo` puts it back. Each room has its own undo step. A volume change to a group of rooms keeps how loud every room was, and undo puts them all back.
- **Profiles.** Four starting points (`film`, `music`, `late`, `party`) and your own, saved from whatever the speaker sounds like right now.
- **The TV audio format, live.** Dolby Atmos, Dolby or PCM (plain uncompressed sound), straight from the speaker. The Sonos app doesn't show this.
- **What Trueplay changed.** Sonos never shows the correction Trueplay applies. We measure it with your computer's microphone, draw it, and show which parts are real and which are measurement noise.
- **Play a file from this computer** on the speaker. It starts quickly because we serve it the way Sonos likes it.

sonostune is not made by or affiliated with Sonos. Sonos and Trueplay are trademarks of Sonos, Inc.

---

## Getting it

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

**Firewall.** Playing a file from your computer, live updates and some other things need the speaker to reach back to your computer. If your firewall asks, allow sonostune on your home (private) network. On Windows the question pops up the first time, in a Windows Defender Firewall window: tick **Private networks** and click **Allow access**. On a Mac, open **System Settings > Network > Firewall**, click **Options**, and make sure sonostune is on the list with **Allow incoming connections**. On Linux with `ufw` or another firewall, allow incoming connections from your home network. If a file starts and then the speaker stays quiet, the firewall is the first thing to check.

### Checking your download

**Why the downloads are safe to run.** Every file on a release page is built by GitHub from the released code, not on someone's computer. GitHub signs a proof of that for each file, and the release lists a fingerprint for each one. The two checks below let you confirm that what you downloaded is that file, whole and untouched. The Mac app is only signed ad hoc, which is why the first start asks you to confirm it.

From 0.2.0 on, every release has a `SHA256SUMS.txt` next to the files. It lists a fingerprint for each download, so you can check that yours arrived whole. Each file also comes with a signed proof that GitHub built it from the released code. This check needs the [GitHub command line](https://cli.github.com) (`gh`), installed and signed in (run `gh auth login` once). Use your own file's name in this command:

`gh attestation verify sonostune-linux-x86_64.tar.gz --repo nijkampr/sonostune`

To check the fingerprint yourself, run this in the folder with the download, and compare the result with that file's line in `SHA256SUMS.txt`. The two must be the same.

- **Mac and Linux:** `shasum -a 256 sonostune-linux-x86_64.tar.gz`
- **Windows** (PowerShell): `Get-FileHash sonostune-windows.zip`

What changed in each version is in [CHANGELOG.md](CHANGELOG.md), and the release page shows the same notes for that version.

### Building it yourself

If you'd rather build it, or your computer isn't covered above, you need a terminal and about ten minutes for the first build.

1. Install Rust from [rustup.rs](https://rustup.rs). It explains each step as it goes. On Windows it also asks for the Visual Studio C++ build tools; say yes. Close and reopen the terminal afterwards.
2. On this page, choose **Code > Download ZIP**, unzip it, and open a terminal in the unzipped folder.
3. Run this and wait until it finishes. Lots of scrolling text is normal.

```bash
cargo install --path .
```

That puts the `sonostune` command on your computer. Type `sonostune` and press Enter to open the window.

**On Linux** a few more system packages are needed first (these are the ones for building; the list for just running it is under [Getting it](#getting-it)). On Debian and Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libgtk-3-dev
```

---

## First run

Open sonostune. We look for Sonos speakers on your network, which takes a few seconds, and then:

- **one room found:** the window opens straight on that speaker.
- **several rooms found:** we ask which one, and remember it. **Switch room** at the top changes it later. Press **pin** next to a room to put it at the top of that list.
- **nothing found:** we say what to check, and you can type the speaker's address.

If nothing is found, check these:

1. **The speaker is on** and plugged in.
2. **Same network.** Your computer has to be on the same Wi-Fi as the speaker. A guest network or a VPN keeps them apart.
3. **Mac permission.** The first time, macOS asks whether sonostune may find devices on your local network. Click **Allow**. If you missed it: **System Settings > Privacy & Security > Local Network**, and switch on sonostune (or your terminal app).
4. **Type the address.** The Sonos app shows it under **Settings > System > About My System**, something like `192.168.1.20`. Type it in the window, or run `sonostune use 192.168.1.20`.

---

### If the speaker is found but sonostune says UPnP is off

**What it is.** UPnP is how programs on your home network talk to a Sonos speaker. sonostune uses it for everything: volume, sound settings, playing files, live updates. The Sonos app has a switch for it: **Account > Privacy & Security > UPnP**.

**What Sonos advises.** Sonos security advisory [SSA-2025-0002](https://www.sonos.com/en-us/security-advisory-2025-0002) (25 August 2025) tells owners to switch UPnP off, because anything on your network can then send the speaker commands. Switching it off is the safer choice. It also means apps that control the speaker over your own network, like sonostune, stop working.

**What happens with it off.** The speaker still shows up and still says who it is, but it turns away every command and every request for live updates (HTTP 403, with nothing in it). sonostune says so in those words: the speaker was found, its UPnP setting is off, and where to switch it on. It never says "no speaker found" for this. In scripts the error `code` is `upnp_off`. In the window, live updates fall back to reading every few seconds and say why, and ask again once a minute.

**What to do.** Switch UPnP on in the Sonos app, use sonostune, and switch it off again afterwards if you prefer. That choice is yours. sonostune never changes the switch, and can't: it has no way in while it is off.

### Check my system, and copy a report

Not sure what is wrong? Run `sonostune check`, or choose **Check my system** in the window (the problem page and the room list have it). It looks at your network and lists every speaker it sees:

- the room name, model and software version
- how it is set up: a stereo pair, a sub, surround speakers, the rooms it plays together with (only what applies is shown)
- whether it takes commands, and whether its UPnP setting is off
- whether it can reach this computer. We ask the speaker to send us one notice, wait a few seconds and say goodbye. That is how live updates work too, so a firewall on this computer shows up here.

Room names and model names appear as the speaker gives them, so look the report over before you post it.

When nothing is found, the report says what we tried: how many network connections we searched from, whether a VPN may be on, and what to check next.

**Nothing changes and nothing plays.** The check only reads. It does not try playing a file from this computer, because that makes a sound on the speaker. The report says so.

**What the report leaves out.** Account tokens, the speaker's own notices, serial numbers, hardware addresses and unit ids never go in. A network address loses its last part (`192.168.1.x`). A name or version that looks like an address, a unit id or a hardware address (with colons, dashes, dots or none) is hidden too, even when it is stuck to other text. That means a dotted version number with five or more parts, or twelve hex digits in a row, is hidden as well. In the window the report is shown first, and it is copied only when you click **Copy report**. On the command line it is printed, so you can copy it yourself, or send it to a file: `sonostune check > report.txt`.

`sonostune --json check` gives the same report as JSON, masked in the same way (see [scripts](#for-scripts-and-home-automation)).

### If sonostune can't find your speaker

- Run [`sonostune check`](#check-my-system-and-copy-a-report). It shows what we tried and what to look at next.
- Check the speaker is on, and that this computer is on the same Wi-Fi or cable network. A guest network or a VPN keeps them apart.
- On a Mac, check the privacy permission: System Settings > Privacy & Security > Local Network must allow sonostune (or the terminal app you started it from).
- Check your firewall. On Windows, choose **Allow** when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall.
- Give the address yourself: `sonostune --room 192.168.1.20 status`. The Sonos app shows it under Settings > System > About My System. If you named a room and the search misses it, sonostune also tries the address it used last time.
- sonostune searches on every network connection of this computer, so a VPN or a virtual network doesn't hide the speaker. It only talks to addresses on your own network.
- If you play a file and the speaker doesn't ask for it within 6 seconds, sonostune says so and points to the firewall. The speaker fetches the file from this computer, so the firewall has to let it in.

## The command line

Everything in the window also works from a terminal. Leave out the number and a setting shows its current value. Add `--json` for output a script can read ([more](#for-scripts-and-home-automation)).

**Running commands.** The examples below say `sonostune`. That works once the command is somewhere your terminal looks for programs, which is already so after `cargo install`. From a download:

- **Windows:** open the unzipped folder, click the address bar, type `powershell` and press Enter. Then run commands as `.\sonostune.exe status`. To type just `sonostune` from any folder, add the folder to your Path (search for "environment variables" in the Start menu).
- **Linux:** in the folder you unpacked it in, run `./sonostune status`. To type just `sonostune`, move the file to `~/.local/bin` (create that folder if it isn't there).
- **Mac:** with the app from the release, the command lives inside the app. Make it available as `sonostune` in Terminal with the two lines below. The first makes the folder, which newer Macs don't have yet; it is harmless if it exists.

```bash
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/sonostune.app/Contents/MacOS/sonostune /usr/local/bin/sonostune
```

```text
sonostune                     open the window
sonostune status              everything at once
sonostune rooms               the rooms we can see, pinned ones first
sonostune pin Kitchen         put a room at the top of the list (unpin takes it off)
sonostune use Kitchen         control this room from now on (a name or an address)
sonostune check               what we can see on your network, as a report you can copy
sonostune --room Kitchen ...  one command for another room

sonostune volume 20           0 to 100 (rooms that play together: the whole group)
sonostune volume 20 --room-only   just this room, not the group
sonostune volume 20 --level-all   every room of the group at 20
sonostune bass -2             -10 to 10, the same for treble and height
sonostune sub 4               -15 to 15, the same for surround
sonostune surrounds off      on or off: the surround speakers
sonostune music-mode full     ambient or full: how loud the surround speakers play music (the window calls it "music at the back")
sonostune music-surround -3   -15 to 15: the surround level for music (`surround` is the level for TV)
sonostune delay 2             0 to 5 (Sonos gives no unit): holds the sound back so it lines up with the picture, also called dialog sync (needs a soundbar)
sonostune crossover 80        50 to 110 Hz: sounds below this pitch go to the sub (a Sonos Amp only)
sonostune loudness on         on or off, the same for night, light and lock
sonostune speech high         off, low, med, high or max
sonostune trueplay off        switch Trueplay off and on to hear what it does
sonostune tv-volume 30        the volume when the TV turns on, or off
sonostune tv                  switch back to the TV

sonostune film                a profile; also music, late and party
sonostune save evening        save the current sound as a profile
sonostune profile evening     apply it
sonostune profiles            list them
sonostune undo                put back the sound from before the last change

sonostune watch               print each change of the TV audio format
sonostune now                what's playing: track, source, time, album art address
sonostune pause               also resume, next, previous and seek 1:23
sonostune group Kitchen       this room plays together with Kitchen
sonostune ungroup             this room plays on its own again
sonostune sleep 30m           stop the music after 30 minutes (also 1h, 1h30m, 90, off)
sonostune auto                switch profiles by themselves, following your rules (see below)
sonostune alarm               list the alarms; alarm add 07:30, alarm on|off|remove 14
sonostune tuning save         keep a copy of the room tuning the speaker reports (experimental)
sonostune tuning show FILE    read a saved copy
sonostune play song.flac      play a file from this computer (in a group, the whole group plays it)
sonostune play Music/Jazz     play a folder or an .m3u playlist, track after track
sonostune play http://radio.example/live   play a web radio stream or an audio link
sonostune favourites          your Sonos favourites, numbered; playlists lists the Sonos playlists
sonostune play --favourite 2  play a favourite by number or name (also --playlist)
sonostune play Music/Jazz --queue   put it in the speaker's own queue (also --add)
sonostune library             music servers on your network (a NAS, a storage box); library 1 Music/Jazz --play
sonostune queue               the speaker's queue, numbered; queue play|remove|move|clear|save
sonostune say dinner is ready speak through the speaker (needs a Mac)
sonostune measure             measure what Trueplay changed; --setting loudness or --setting sub --values 0,4 for another setting (see below)
sonostune compare             what changed between your two newest measurements (see below)
sonostune paths               where sonostune keeps its files
```

`sonostune --help` and `sonostune <command> --help` explain the rest.

---

## What did Trueplay change?

Trueplay writes a correction into the speaker, and Sonos gives you no way to read it back. So we measure the result instead. Start it from the measure section of the window, or with `sonostune measure`. It takes a few minutes. Keep the room quiet and put the computer where you normally sit. If the room is grouped with other rooms, we won't start unless you say so, because the noise would play in all of them. Add `--ungroup` (`sonostune measure --ungroup`) and the room leaves its group for the measurement and joins back at the end. The window asks first, with a tick box. The group goes back when the measurement finishes, when you stop it, when it fails and when something inside breaks. It comes back after the volume, the measured setting and the source are put back. If it was a member, it joins its old group again. If the room led the group, the other rooms join it again, but the music they played may not come back. If a room can't be put back, we say which one and give the exact command to run, for example `sonostune --room "Kitchen" group "Living Room"`, or you use the **join...** menu in the window. If we can't tell how the room is grouped, we don't touch anything and say so.

<p align="center"><img src="docs/measurement.svg" alt="The measurement: the quiet room first, then Trueplay switches on and off under steady noise, and the difference per frequency becomes the curve" width="880"></p>

1. We listen to the quiet room for a few seconds, so we know its background noise.
2. The speaker plays a steady soft hiss (pink noise).
3. Underneath it, Trueplay switches **on, off, on, off**, 10 seconds each, while the microphone listens.
4. Each pass is split into narrow frequency bands, from the deepest bass (50 Hz) to the highest treble (16.5 kHz), with the room's own noise taken out.
5. **On minus off**, band by band, is the curve. The microphone colours the sound the same way in both, so that cancels out, and a laptop microphone does the job.
6. **Real or noise.** Two passes with the same setting show how much the measurement wobbles by itself. A band only counts as a real change when it clearly beats that wobble, rises above the room noise, and is at least half a decibel. Those are drawn solid, the rest hollow. With around 50 bands, the odd band can still look real by chance, so trust the shape more than a single dot.

(The curve in the picture is an illustration, not a real room.)

**Measure another setting.** The same noise and the same passes work for any setting that changes how the room sounds, not only Trueplay. Name it with `--setting`:

```
sonostune measure --setting loudness            loudness off against on
sonostune measure --setting night               night sound off against on (needs a TV input)
sonostune measure --setting sub --values 0,4    the sub at 0 against the sub at +4
```

A switch (loudness, night sound) is measured off against on. A level (sub, surround, height, bass, treble, musicsurround, and crossover on an Amp) needs `--values` with exactly two numbers, inside the range of that setting, and the result shows the second value against the first. The window has a row of buttons for this in the measure box: it only lists the settings your speaker has (no sub, no sub button), and a level gets two number boxes. We refuse a setting the speaker doesn't have, a value outside the range and two equal values, before anything plays, and say what to type instead. The result has the same confidence band as before. Trueplay is not needed for the others, so a room that was never tuned can measure them. The setting goes back to what it was in every case the volume does: when the measurement finishes, when you stop it, when it fails, when something inside breaks, and after a kill (the note keeps the value it had, and the next start puts it back only while it still looks like ours). Measurements of another setting are saved like the others, with the setting and the two values in the file, and are shown on their own: `compare` only works on Trueplay measurements for now: with no files it takes the newest two Trueplay ones and skips the others.

**Safety first.** Before it starts, we check that nothing else is playing and say how long it takes. The noise never plays louder than volume 40. **When it ends, or when you stop it** (the stop button, closing the window, or Ctrl-C), we put the volume, Trueplay and whatever was playing back, and read them from the speaker to make sure. That also happens if something goes wrong halfway. If something could not be put back, the result says what it is and how to set it right by hand, and the window stays open so you can read it. Each pass takes 3 to 60 seconds.

**If sonostune is killed.** A hard kill or a power cut gives the program no chance to put anything back. So before a measurement or an automatic switch changes the speaker, sonostune writes a small note in your settings folder (`notes`, one file per room). It holds the volume, Trueplay, source and group the speaker had, the sound settings it is about to change, and what it set them to. When everything is back, the note is removed.

If a note is still there, the last run ended halfway. Then:

- **The next start puts the speaker back by itself.** That is any command that connects to the room (`status` too, so even a quick look does it), or opening the window. It happens before the command does its own work. The message goes to stderr, so `--json` output stays clean.
- **Only what still looks like ours goes back.** If the volume is still the measurement volume, it goes back. If someone changed it since, it stays as it is, and we say what we found. The same goes for Trueplay, the source, the group and the sound settings of automatic profiles.
- **A note older than a day is only reported.** We say what it held, put nothing back and remove it. For automatic profiles the age counts from the last time the loop wrote the note: at every switch, and at least once an hour while a profile is held. So a loop that held a profile for days and was killed is still put back.
- **A group is only put back from a note less than an hour old,** because rooms get regrouped all the time. Before a room joins, we also check that the device at its old address is still that room. If it isn't, or doesn't answer, nobody joins, and we say which command to run by hand.
- **A note that can't be used is reported and removed,** and nothing is changed. That is a note that can't be read, is too big, is for another room, holds a volume outside 0 to 100 or names a room that isn't on your network.
- **The note stays when we can't finish.** That is when it can't be read right now, the speaker can't be reached or something can't be put back. The message starts with "The speaker is not back yet" (the window shows it as a problem), and we try again at the next start. Nothing new starts for that room until the old note is dealt with.
- **If another sonostune is using the room,** its note is left alone, and `sonostune recover` says so.

**To skip the put-back,** delete the file the message names (`notes/<room id>.json` in your settings folder). That works even when the speaker is off. Or run `sonostune recover --forget --room "Living Room"`,  or an apostrophe (`'Tom'\''s Den'`) pastes safely. On Windows it is in double quotes, with each `"` inside the name escaped; a name with a `<p align="center"><img src="docs/hero.svg" alt="sonostune: tune a Sonos speaker from your computer, and see what Trueplay changed in your room" width="880"></p>

sonostune is a small Sonos client for your computer. It talks to the speaker directly on your own network, with no account, no cloud and no app store. You get one program with a window and a command line.

What it does:

- **Every sound setting** the speaker has. Settings for hardware you don't have stay hidden: if there is no sub, we hide the sub slider. The full list:
  - volume, bass, treble and loudness
  - sub level, surround level, and height level (the up-firing speakers for Dolby Atmos)
  - night sound and speech enhancement
  - home theatre extras: surround speakers on or off, ambient or full surround for music, the surround level for music, the TV delay (dialog sync), and the sub crossover on a Sonos Amp. Each one shows only when the speaker has it and gives a value Sonos allows. Sub polarity and the rear delays are not here: we looked in the SoCo project, which lists the Sonos settings, and found no names or ranges for them, and a wrong guess could leave a speaker sounding wrong
  - the status light and the button lock
  - Trueplay on or off
  - the volume the speaker jumps to when the TV turns on
- **Undo.** Every change keeps the sound from before it, so one click or `sonostune undo` puts it back. Each room has its own undo step. A volume change to a group of rooms keeps how loud every room was, and undo puts them all back.
- **Profiles.** Four starting points (`film`, `music`, `late`, `party`) and your own, saved from whatever the speaker sounds like right now.
- **The TV audio format, live.** Dolby Atmos, Dolby or PCM (plain uncompressed sound), straight from the speaker. The Sonos app doesn't show this.
- **What Trueplay changed.** Sonos never shows the correction Trueplay applies. We measure it with your computer's microphone, draw it, and show which parts are real and which are measurement noise.
- **Play a file from this computer** on the speaker. It starts quickly because we serve it the way Sonos likes it.

sonostune is not made by or affiliated with Sonos. Sonos and Trueplay are trademarks of Sonos, Inc.

---

## Getting it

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

**Firewall.** Playing a file from your computer, live updates and some other things need the speaker to reach back to your computer. If your firewall asks, allow sonostune on your home (private) network. On Windows the question pops up the first time, in a Windows Defender Firewall window: tick **Private networks** and click **Allow access**. On a Mac, open **System Settings > Network > Firewall**, click **Options**, and make sure sonostune is on the list with **Allow incoming connections**. On Linux with `ufw` or another firewall, allow incoming connections from your home network. If a file starts and then the speaker stays quiet, the firewall is the first thing to check.

### Checking your download

**Why the downloads are safe to run.** Every file on a release page is built by GitHub from the released code, not on someone's computer. GitHub signs a proof of that for each file, and the release lists a fingerprint for each one. The two checks below let you confirm that what you downloaded is that file, whole and untouched. The Mac app is only signed ad hoc, which is why the first start asks you to confirm it.

From 0.2.0 on, every release has a `SHA256SUMS.txt` next to the files. It lists a fingerprint for each download, so you can check that yours arrived whole. Each file also comes with a signed proof that GitHub built it from the released code. This check needs the [GitHub command line](https://cli.github.com) (`gh`), installed and signed in (run `gh auth login` once). Use your own file's name in this command:

`gh attestation verify sonostune-linux-x86_64.tar.gz --repo nijkampr/sonostune`

To check the fingerprint yourself, run this in the folder with the download, and compare the result with that file's line in `SHA256SUMS.txt`. The two must be the same.

- **Mac and Linux:** `shasum -a 256 sonostune-linux-x86_64.tar.gz`
- **Windows** (PowerShell): `Get-FileHash sonostune-windows.zip`

What changed in each version is in [CHANGELOG.md](CHANGELOG.md), and the release page shows the same notes for that version.

### Building it yourself

If you'd rather build it, or your computer isn't covered above, you need a terminal and about ten minutes for the first build.

1. Install Rust from [rustup.rs](https://rustup.rs). It explains each step as it goes. On Windows it also asks for the Visual Studio C++ build tools; say yes. Close and reopen the terminal afterwards.
2. On this page, choose **Code > Download ZIP**, unzip it, and open a terminal in the unzipped folder.
3. Run this and wait until it finishes. Lots of scrolling text is normal.

```bash
cargo install --path .
```

That puts the `sonostune` command on your computer. Type `sonostune` and press Enter to open the window.

**On Linux** a few more system packages are needed first (these are the ones for building; the list for just running it is under [Getting it](#getting-it)). On Debian and Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libgtk-3-dev
```

---

## First run

Open sonostune. We look for Sonos speakers on your network, which takes a few seconds, and then:

- **one room found:** the window opens straight on that speaker.
- **several rooms found:** we ask which one, and remember it. **Switch room** at the top changes it later. Press **pin** next to a room to put it at the top of that list.
- **nothing found:** we say what to check, and you can type the speaker's address.

If nothing is found, check these:

1. **The speaker is on** and plugged in.
2. **Same network.** Your computer has to be on the same Wi-Fi as the speaker. A guest network or a VPN keeps them apart.
3. **Mac permission.** The first time, macOS asks whether sonostune may find devices on your local network. Click **Allow**. If you missed it: **System Settings > Privacy & Security > Local Network**, and switch on sonostune (or your terminal app).
4. **Type the address.** The Sonos app shows it under **Settings > System > About My System**, something like `192.168.1.20`. Type it in the window, or run `sonostune use 192.168.1.20`.

---

### If the speaker is found but sonostune says UPnP is off

**What it is.** UPnP is how programs on your home network talk to a Sonos speaker. sonostune uses it for everything: volume, sound settings, playing files, live updates. The Sonos app has a switch for it: **Account > Privacy & Security > UPnP**.

**What Sonos advises.** Sonos security advisory [SSA-2025-0002](https://www.sonos.com/en-us/security-advisory-2025-0002) (25 August 2025) tells owners to switch UPnP off, because anything on your network can then send the speaker commands. Switching it off is the safer choice. It also means apps that control the speaker over your own network, like sonostune, stop working.

**What happens with it off.** The speaker still shows up and still says who it is, but it turns away every command and every request for live updates (HTTP 403, with nothing in it). sonostune says so in those words: the speaker was found, its UPnP setting is off, and where to switch it on. It never says "no speaker found" for this. In scripts the error `code` is `upnp_off`. In the window, live updates fall back to reading every few seconds and say why, and ask again once a minute.

**What to do.** Switch UPnP on in the Sonos app, use sonostune, and switch it off again afterwards if you prefer. That choice is yours. sonostune never changes the switch, and can't: it has no way in while it is off.

### Check my system, and copy a report

Not sure what is wrong? Run `sonostune check`, or choose **Check my system** in the window (the problem page and the room list have it). It looks at your network and lists every speaker it sees:

- the room name, model and software version
- how it is set up: a stereo pair, a sub, surround speakers, the rooms it plays together with (only what applies is shown)
- whether it takes commands, and whether its UPnP setting is off
- whether it can reach this computer. We ask the speaker to send us one notice, wait a few seconds and say goodbye. That is how live updates work too, so a firewall on this computer shows up here.

Room names and model names appear as the speaker gives them, so look the report over before you post it.

When nothing is found, the report says what we tried: how many network connections we searched from, whether a VPN may be on, and what to check next.

**Nothing changes and nothing plays.** The check only reads. It does not try playing a file from this computer, because that makes a sound on the speaker. The report says so.

**What the report leaves out.** Account tokens, the speaker's own notices, serial numbers, hardware addresses and unit ids never go in. A network address loses its last part (`192.168.1.x`). A name or version that looks like an address, a unit id or a hardware address (with colons, dashes, dots or none) is hidden too, even when it is stuck to other text. That means a dotted version number with five or more parts, or twelve hex digits in a row, is hidden as well. In the window the report is shown first, and it is copied only when you click **Copy report**. On the command line it is printed, so you can copy it yourself, or send it to a file: `sonostune check > report.txt`.

`sonostune --json check` gives the same report as JSON, masked in the same way (see [scripts](#for-scripts-and-home-automation)).

### If sonostune can't find your speaker

- Run [`sonostune check`](#check-my-system-and-copy-a-report). It shows what we tried and what to look at next.
- Check the speaker is on, and that this computer is on the same Wi-Fi or cable network. A guest network or a VPN keeps them apart.
- On a Mac, check the privacy permission: System Settings > Privacy & Security > Local Network must allow sonostune (or the terminal app you started it from).
- Check your firewall. On Windows, choose **Allow** when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall.
- Give the address yourself: `sonostune --room 192.168.1.20 status`. The Sonos app shows it under Settings > System > About My System. If you named a room and the search misses it, sonostune also tries the address it used last time.
- sonostune searches on every network connection of this computer, so a VPN or a virtual network doesn't hide the speaker. It only talks to addresses on your own network.
- If you play a file and the speaker doesn't ask for it within 6 seconds, sonostune says so and points to the firewall. The speaker fetches the file from this computer, so the firewall has to let it in.

## The command line

Everything in the window also works from a terminal. Leave out the number and a setting shows its current value. Add `--json` for output a script can read ([more](#for-scripts-and-home-automation)).

**Running commands.** The examples below say `sonostune`. That works once the command is somewhere your terminal looks for programs, which is already so after `cargo install`. From a download:

- **Windows:** open the unzipped folder, click the address bar, type `powershell` and press Enter. Then run commands as `.\sonostune.exe status`. To type just `sonostune` from any folder, add the folder to your Path (search for "environment variables" in the Start menu).
- **Linux:** in the folder you unpacked it in, run `./sonostune status`. To type just `sonostune`, move the file to `~/.local/bin` (create that folder if it isn't there).
- **Mac:** with the app from the release, the command lives inside the app. Make it available as `sonostune` in Terminal with the two lines below. The first makes the folder, which newer Macs don't have yet; it is harmless if it exists.

```bash
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/sonostune.app/Contents/MacOS/sonostune /usr/local/bin/sonostune
```

```text
sonostune                     open the window
sonostune status              everything at once
sonostune rooms               the rooms we can see, pinned ones first
sonostune pin Kitchen         put a room at the top of the list (unpin takes it off)
sonostune use Kitchen         control this room from now on (a name or an address)
sonostune check               what we can see on your network, as a report you can copy
sonostune --room Kitchen ...  one command for another room

sonostune volume 20           0 to 100 (rooms that play together: the whole group)
sonostune volume 20 --room-only   just this room, not the group
sonostune volume 20 --level-all   every room of the group at 20
sonostune bass -2             -10 to 10, the same for treble and height
sonostune sub 4               -15 to 15, the same for surround
sonostune surrounds off      on or off: the surround speakers
sonostune music-mode full     ambient or full: how loud the surround speakers play music (the window calls it "music at the back")
sonostune music-surround -3   -15 to 15: the surround level for music (`surround` is the level for TV)
sonostune delay 2             0 to 5 (Sonos gives no unit): holds the sound back so it lines up with the picture, also called dialog sync (needs a soundbar)
sonostune crossover 80        50 to 110 Hz: sounds below this pitch go to the sub (a Sonos Amp only)
sonostune loudness on         on or off, the same for night, light and lock
sonostune speech high         off, low, med, high or max
sonostune trueplay off        switch Trueplay off and on to hear what it does
sonostune tv-volume 30        the volume when the TV turns on, or off
sonostune tv                  switch back to the TV

sonostune film                a profile; also music, late and party
sonostune save evening        save the current sound as a profile
sonostune profile evening     apply it
sonostune profiles            list them
sonostune undo                put back the sound from before the last change

sonostune watch               print each change of the TV audio format
sonostune now                what's playing: track, source, time, album art address
sonostune pause               also resume, next, previous and seek 1:23
sonostune group Kitchen       this room plays together with Kitchen
sonostune ungroup             this room plays on its own again
sonostune sleep 30m           stop the music after 30 minutes (also 1h, 1h30m, 90, off)
sonostune auto                switch profiles by themselves, following your rules (see below)
sonostune alarm               list the alarms; alarm add 07:30, alarm on|off|remove 14
sonostune tuning save         keep a copy of the room tuning the speaker reports (experimental)
sonostune tuning show FILE    read a saved copy
sonostune play song.flac      play a file from this computer (in a group, the whole group plays it)
sonostune play Music/Jazz     play a folder or an .m3u playlist, track after track
sonostune play http://radio.example/live   play a web radio stream or an audio link
sonostune favourites          your Sonos favourites, numbered; playlists lists the Sonos playlists
sonostune play --favourite 2  play a favourite by number or name (also --playlist)
sonostune play Music/Jazz --queue   put it in the speaker's own queue (also --add)
sonostune library             music servers on your network (a NAS, a storage box); library 1 Music/Jazz --play
sonostune queue               the speaker's queue, numbered; queue play|remove|move|clear|save
sonostune say dinner is ready speak through the speaker (needs a Mac)
sonostune measure             measure what Trueplay changed; --setting loudness or --setting sub --values 0,4 for another setting (see below)
sonostune compare             what changed between your two newest measurements (see below)
sonostune paths               where sonostune keeps its files
```

`sonostune --help` and `sonostune <command> --help` explain the rest.

---

## What did Trueplay change?

Trueplay writes a correction into the speaker, and Sonos gives you no way to read it back. So we measure the result instead. Start it from the measure section of the window, or with `sonostune measure`. It takes a few minutes. Keep the room quiet and put the computer where you normally sit. If the room is grouped with other rooms, we won't start unless you say so, because the noise would play in all of them. Add `--ungroup` (`sonostune measure --ungroup`) and the room leaves its group for the measurement and joins back at the end. The window asks first, with a tick box. The group goes back when the measurement finishes, when you stop it, when it fails and when something inside breaks. It comes back after the volume, the measured setting and the source are put back. If it was a member, it joins its old group again. If the room led the group, the other rooms join it again, but the music they played may not come back. If a room can't be put back, we say which one and give the exact command to run, for example `sonostune --room "Kitchen" group "Living Room"`, or you use the **join...** menu in the window. If we can't tell how the room is grouped, we don't touch anything and say so.

<p align="center"><img src="docs/measurement.svg" alt="The measurement: the quiet room first, then Trueplay switches on and off under steady noise, and the difference per frequency becomes the curve" width="880"></p>

1. We listen to the quiet room for a few seconds, so we know its background noise.
2. The speaker plays a steady soft hiss (pink noise).
3. Underneath it, Trueplay switches **on, off, on, off**, 10 seconds each, while the microphone listens.
4. Each pass is split into narrow frequency bands, from the deepest bass (50 Hz) to the highest treble (16.5 kHz), with the room's own noise taken out.
5. **On minus off**, band by band, is the curve. The microphone colours the sound the same way in both, so that cancels out, and a laptop microphone does the job.
6. **Real or noise.** Two passes with the same setting show how much the measurement wobbles by itself. A band only counts as a real change when it clearly beats that wobble, rises above the room noise, and is at least half a decibel. Those are drawn solid, the rest hollow. With around 50 bands, the odd band can still look real by chance, so trust the shape more than a single dot.

(The curve in the picture is an illustration, not a real room.)

**Measure another setting.** The same noise and the same passes work for any setting that changes how the room sounds, not only Trueplay. Name it with `--setting`:

```
sonostune measure --setting loudness            loudness off against on
sonostune measure --setting night               night sound off against on (needs a TV input)
sonostune measure --setting sub --values 0,4    the sub at 0 against the sub at +4
```

A switch (loudness, night sound) is measured off against on. A level (sub, surround, height, bass, treble, musicsurround, and crossover on an Amp) needs `--values` with exactly two numbers, inside the range of that setting, and the result shows the second value against the first. The window has a row of buttons for this in the measure box: it only lists the settings your speaker has (no sub, no sub button), and a level gets two number boxes. We refuse a setting the speaker doesn't have, a value outside the range and two equal values, before anything plays, and say what to type instead. The result has the same confidence band as before. Trueplay is not needed for the others, so a room that was never tuned can measure them. The setting goes back to what it was in every case the volume does: when the measurement finishes, when you stop it, when it fails, when something inside breaks, and after a kill (the note keeps the value it had, and the next start puts it back only while it still looks like ours). Measurements of another setting are saved like the others, with the setting and the two values in the file, and are shown on their own: `compare` only works on Trueplay measurements for now: with no files it takes the newest two Trueplay ones and skips the others.

**Safety first.** Before it starts, we check that nothing else is playing and say how long it takes. The noise never plays louder than volume 40. **When it ends, or when you stop it** (the stop button, closing the window, or Ctrl-C), we put the volume, Trueplay and whatever was playing back, and read them from the speaker to make sure. That also happens if something goes wrong halfway. If something could not be put back, the result says what it is and how to set it right by hand, and the window stays open so you can read it. Each pass takes 3 to 60 seconds.

**If sonostune is killed.** A hard kill or a power cut gives the program no chance to put anything back. So before a measurement or an automatic switch changes the speaker, sonostune writes a small note in your settings folder (`notes`, one file per room). It holds the volume, Trueplay, source and group the speaker had, the sound settings it is about to change, and what it set them to. When everything is back, the note is removed.

If a note is still there, the last run ended halfway. Then:

- **The next start puts the speaker back by itself.** That is any command that connects to the room (`status` too, so even a quick look does it), or opening the window. It happens before the command does its own work. The message goes to stderr, so `--json` output stays clean.
- **Only what still looks like ours goes back.** If the volume is still the measurement volume, it goes back. If someone changed it since, it stays as it is, and we say what we found. The same goes for Trueplay, the source, the group and the sound settings of automatic profiles.
- **A note older than a day is only reported.** We say what it held, put nothing back and remove it. For automatic profiles the age counts from the last time the loop wrote the note: at every switch, and at least once an hour while a profile is held. So a loop that held a profile for days and was killed is still put back.
- **A group is only put back from a note less than an hour old,** because rooms get regrouped all the time. Before a room joins, we also check that the device at its old address is still that room. If it isn't, or doesn't answer, nobody joins, and we say which command to run by hand.
- **A note that can't be used is reported and removed,** and nothing is changed. That is a note that can't be read, is too big, is for another room, holds a volume outside 0 to 100 or names a room that isn't on your network.
- **The note stays when we can't finish.** That is when it can't be read right now, the speaker can't be reached or something can't be put back. The message starts with "The speaker is not back yet" (the window shows it as a problem), and we try again at the next start. Nothing new starts for that room until the old note is dealt with.
- **If another sonostune is using the room,** its note is left alone, and `sonostune recover` says so.

**To skip the put-back,** delete the file the message names (`notes/<room id>.json` in your settings folder). That works even when the speaker is off. Or run `sonostune recover --forget --room "Living Room"`,  or a backtick needs typing by hand in PowerShell. `sonostune recover` alone looks for the note now and says where things stand. If your computer has no settings folder, no note is kept and we say so; everything is still put back when sonostune ends by itself.

**Closing the window.** The window does the same when you press Ctrl-C in the terminal it was started from, when that terminal is closed, and when you quit with Cmd-Q on a Mac. If you close the window while a measurement runs or automatic profiles have changed the sound, it stays open, says it is putting the sound back, and closes by itself. Switching room waits until then. Press close a second time and it asks "The speaker isn't back yet. Close anyway?", with what to check in the Sonos app if you do. Quitting with Cmd-Q can take up to 40 seconds while the sound goes back, and gives up after that. A hard kill (`kill -9`) or a power cut can't put anything back at that moment. Before it changes anything, sonostune writes a small note in your settings folder about what the speaker had and what it set it to, and the next start uses it (see **If sonostune is killed** above).

**From a script.** Measuring with no one at the keyboard needs `--yes` to say the noise is fine. Without it the command refuses and changes nothing.

The first measurement asks for microphone access: click **Allow**. If you missed it, the result says the microphone heard only silence. Then allow it in **System Settings > Privacy & Security > Microphone** on a Mac, or **Settings > Privacy & security > Microphone** on Windows (allow desktop apps).

The results are saved as CSV files, so you can open them in a spreadsheet. `sonostune paths` shows where. Each row is one band of pitches. `on_db` and `off_db` are the levels as measured. `room_on_db` and `room_off_db` are corrected so that a room with an even sound shows as a flat line: use those two to judge the room.

**Comparing two measurements.** Moved the sofa or the sub and want to know if it helped? Measure again, then run:

```
sonostune compare                      the newest measurement against the one before it
sonostune compare before.csv after.csv two files, the first one is "before"
sonostune compare --room-only          the room itself (Trueplay off) instead of what you hear now
sonostune compare --explain            also explain what the numbers mean (it does so by itself when a band is marked or couldn't be judged)
```

It prints a short sentence, like "Bass around 60 Hz is 4 dB louder, and no other band changed enough to count." A **band** is a slice of the sound, from low to high. **dB** says how loud: 6 dB is clearly audible. The **wobble** is how much a measurement differs from itself when nothing changes. A band is marked when the difference is bigger than the wobble of both measurements together (the same wobble that decides whether Trueplay changed a band). A smaller difference can still be real, we just can't tell. The summary also says how many bands were too quiet to judge, had no noise check, or were in only one of the two files. **With this many bands, one or two can be marked by chance: trust a change that shows up in neighbouring bands, or again in a new measurement.** **For a fair comparison, measure from the same seat, with the microphone at the same spot and height, both times.** Moving the microphone changes the result more than most things you would test. If one measurement was louder overall, because of the volume or where the microphone stood, that is left out so you see the room and not the knob. Comparing only reads saved files: it never plays a sound and never touches the speaker. Files from sonostune 0.1.1 work too. In the window, the measure section has a "compare newest with" row: pick an older run and it is drawn next to the newest one, with the bands that really differ marked.

---

## Where your settings live

One folder holds everything we keep: the undo step, the short-lived notes about a run that is changing your speaker (`notes`, removed when it ends), your profiles, your measurements, saved room tunings, the room you picked and the rooms you pinned (`pinned.txt`, one name per line).

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/sonostune` |
| Windows | `%APPDATA%\sonostune` |
| Linux | `~/.config/sonostune` |

Delete the folder to start over. The `SONOSTUNE_CONFIG` environment variable points it somewhere else. If your computer has no home folder (some servers and containers), sonostune says so and saves nothing until you set `SONOSTUNE_CONFIG`. Files you edit by hand, like profiles and `auto.txt`, can be saved in Notepad: the invisible mark it adds at the start is ignored.

---

## Playing files

Sonos plays a file by fetching it from your computer over the network. For the file you pick, we run a tiny web server built for what Sonos is picky about:

- **The size up front.** We always send the file's length, never in pieces, so the speaker starts sooner.
- **Seeking works.** Requests for part of the file get exactly that part.
- **The file as it is.** FLAC, MP3, WAV, AAC and AIFF go out untouched, nothing re-encoded.
- **Only that file, only on your network.** The server listens only on the network that leads to the speaker, behind a link nobody can guess, and it stops when playback is replaced or sonostune closes.

`sonostune play song.flac --timing` shows how many milliseconds the speaker took to start fetching.

### A web radio stream or an audio link

```
sonostune play http://radio.example:8000/jazz       a radio stream
sonostune play https://radio.example/jazz           an https radio stream
sonostune play https://radio.example/station.pls    a playlist (.m3u, .m3u8 or .pls): the first stream in it plays
sonostune play https://example.com/talk.mp3         an audio file on the internet
```

The speaker fetches the link itself, so sonostune doesn't need to keep running: the command starts it and ends. `sonostune pause` stops it. In a group, the room that leads plays it, like a file. The window has a box for the link and a **play link** button.

Before the speaker is asked anything, we check the link, for `https://` links too. Only `http://` and `https://` links work. We ask the server for its headers only, and the whole check (a playlist and the stream inside it together) ends after 8 seconds, so a link that doesn't answer gives "That link didn't answer in time" and nothing is sent. A link that opens a web page, a picture or a video is refused with a sentence that says what to look for instead (a link that ends in `.mp3`, `.aac` or `.m3u`, or the station's stream link). So is a playlist link that really gives a web page. In a playlist, a line that isn't a web link is skipped. A radio stream goes to the speaker as a radio station, with the name the station gives itself, or else the name of the site. A link that is only an HLS stream can't be played from a link, and we say so. Nothing on the speaker changes except what it plays. `--queue`, `--add`, `--shuffle`, `--timing` and `--yes` are for files and folders, and `--json` doesn't work with `play`.

An `https://` stream goes to the speaker as it is. This hasn't been tried on a real speaker yet, so if one won't play it, look for the station's `http://` stream link. Very old stations (Shoutcast version 1) answer in an older way than the web does. We read that too, over `http://` links, and only ever the headers. `https://` Shoutcast links, and a link that redirects to an old server, are still refused. None of this has been tried on a real speaker yet, so if a station won't play, look for another stream link.

### A folder or a playlist

```bash
sonostune play ~/Music/Jazz              every song in the folder and the folders inside it
sonostune play ~/Music/evening.m3u8      a playlist file (.m3u or .m3u8)
sonostune play ~/Music/Jazz --shuffle    mix the order once
```

A folder plays in the order a person would sort it, so "2 song" comes before "10 song". In a playlist, paths start from the playlist's own folder, `/` and `\` both work, and `file://` addresses are fine. Lines that point to a missing file, another file type or a web address are left out, and the count is printed. If nothing is left, we say what we looked for.

sonostune keeps the list on your computer and gives the speaker one file at a time. It asks the speaker once a second, and when the speaker has stopped (not paused) it starts the next track. While it runs, type `n` and Enter for the next track, `p` for the previous one (or the start of this one if it is more than 3 seconds in) and `q` to stop. Ctrl-C stops it too. If you pick something else in the Sonos app, the list stops and says so. Stopping in the Sonos app does not stop the list: the speaker counts that as the track ending, so the next track starts. Use `q` or Ctrl-C to stop the list, or pause to hold it. On the last track, `n` just says so and the track keeps playing. When the last track ends it says how many it played and exits.

The Sonos app only sees the current track, and skipping from the Sonos app does not move through the list. To get a list the Sonos app can see and skip through, use the speaker's own queue (next section). Keep the window open while it plays. The window has the same: "play a folder", or drop a folder or playlist on it, and "previous track" and "next track" buttons show while it plays. The window has no shuffle: use `--shuffle` on the command line. `--timing` only works with a single file.

### In the speaker's own queue

```bash
sonostune play ~/Music/Jazz --queue         replace the queue with the list and play it from track 1
sonostune play ~/Music/Jazz --add           add the list to the end of the queue; what plays carries on
sonostune play ~/Music/Jazz --queue -y      replace without asking (-y is --yes)
```

The speaker keeps the list, so the Sonos app shows every song with its title, artist and length (read from the file's tags, or the file name when there are none: a file without tags, and every WAV file, shows its file name). Next, previous, shuffle and repeat work from the Sonos app, the speaker's buttons and `sonostune next`. The speaker fetches each song itself, so there is no gap between tracks. `--shuffle` mixes the order once before it goes in. A single song works too.

`--queue` can't put the old queue back, so it first says how many tracks it replaces and asks: "This replaces the queue in Kitchen (12 tracks). Go on? [y/N]". An empty queue gets no question, and `--yes` skips it. `--add` never asks and never changes what plays. A room that plays together with another room has no queue of its own, so the queue of the room that leads the group is used. We say so ("Using Kitchen's queue, because Living Room plays together with Kitchen.") and the question names that room.

The songs stay on your computer, so sonostune has to keep running while the queue plays. It says "Keep sonostune running while the queue plays".

- **Ctrl-C** stops sharing your songs but leaves the track that is playing: it plays on until the speaker needs the next song, and then there is none.
- **`q` and Enter** stops sharing too, and with `--queue` it stops the music as well (only while the speaker is still on the queue). After `--add`, `q` never stops the music.
- **With `--add`,** sonostune keeps sharing until you type `q` (or Ctrl-C), even when what plays is not the queue yet. It lets go by itself once the speaker has played the queue and then moved on to something else (Spotify, the TV, a radio station).
- The end of the queue is not the end: you can start it again from the Sonos app while sonostune runs.

After sonostune stops, the songs stay in the queue but won't play until you run the command again.

The window has "queue a folder" and "add a folder to the queue" next to "play a folder". Replacing asks first in a dialog. While your songs are shared, the window says so and shows a "stop sharing" button (the music carries on); closing the window stops sharing too.

### Seeing and editing the queue

```bash
sonostune queue                    # the tracks, numbered, with the one that plays marked
sonostune queue play 4             # play the queue from track 4
sonostune queue remove 4           # take track 4 out (the numbers after it move down)
sonostune queue remove 4-6         # take out tracks 4 to 6
sonostune queue move 5 to 2        # put track 5 in place 2
sonostune queue clear              # empty the queue; asks first (--yes or -y skips the question)
sonostune queue save Friday night  # keep the queue as a Sonos playlist
```

`queue remove` and `queue move` show which tracks they will change and ask first (`--yes` or `-y` skips the question). In a script, add `--expect "Title"` to `--yes`: if the track at that number has another name, nothing changes. The speaker also checks that the queue is the one sonostune just read, so a change made in the Sonos app in that moment between reading and editing is turned down ("The queue changed in the Sonos app. Run sonostune queue to look again, then retry."). That check does not cover a queue that changed since you last ran `sonostune queue`: the numbers on your screen can be old, which is why the tracks are shown before anything is changed. Emptying and removing can't be undone, so they ask. Saving under the name of a playlist that already exists asks too, because it makes a second one with the same name. In the window, play only starts if the clicked track is still at that number. A room that plays together with another room has no queue of its own: the commands work on the queue of the room that leads the group, and say so.

The window has a **queue** section: play, up, down and remove for each track, **save as playlist**, and **empty the queue** (it asks once more).

---

## Favourites and playlists

The speaker keeps your Sonos favourites and Sonos playlists itself, so sonostune reads them straight from it. No Sonos account is needed here, and we never sign in to a music service. A favourite from Spotify or another service plays the way the speaker plays it.

```bash
sonostune favourites                    # a numbered list: radio, playlist, album, song
sonostune play --favourite 2            # by number
sonostune play --favourite "Radio 2"    # by name, or a part of it that fits only one
sonostune playlists                     # the playlists made in the Sonos app
sonostune play --playlist Friday
```

A radio station or a single song starts at once. A playlist or an album goes into the speaker's queue and replaces what was there. If the queue holds songs, sonostune says how many and asks first, the same way `play --queue` does, and a room that follows another room is refused. Add `--yes` to skip the question.

The window has a favourites section with a play button for each one. It shows the first few and has a **show all** button. If playing would replace the queue, it asks first there too.

If the speaker refuses (a music service that needs signing in again, say), open the Sonos app, sign in there and try again.

## Music from a NAS or media server

If you keep your music on a NAS (a storage box on your network) or on a computer that shares it with a media server app (Synology, minidlna, Plex, Jellyfin), sonostune can browse it and put an album on the speaker. There is nothing to sign in to: it uses the media sharing those servers already offer on your home network (often called DLNA or UPnP; look for "media server" in the settings). The speaker fetches the songs from the server itself, so you can close sonostune once the songs are in the queue.

```bash
sonostune library                          # the servers it finds, numbered
sonostune library 1                        # the top of the first one
sonostune library Synology Music/Beatles   # folders by name, or by the numbers in the list
sonostune library 1 Music/2/1 --play       # play that album: it replaces the queue (asks first if the queue holds songs)
sonostune library 1 Music/2/1 --add        # or put it at the end of the queue and leave what plays alone
sonostune library 1 --id 57              # a folder by its own id instead of a path (--json shows the ids)
```

A path is the folder names or numbers with a `/` between them. A name with a slash in it, like AC/DC, works too. An artist plays all its albums in the order the server lists them, up to 500 songs. A single song with `--play` is pointed at directly and leaves the queue alone; `--add` puts it at the end of the queue. `--yes` skips the question about replacing the queue, and a room that follows another room plays through the room that leads the group.

Video and pictures are left out, and we say how many. So are songs whose address is on another machine than the server: a server that writes its own name in song addresses is fine (we look the name up), but if it gives another machine's address we say so and what to check (its network or base address setting). A request to a server gives up after 10 seconds, finding servers after about 30 and collecting the songs of one folder after about 60; we say what to do then (pick a smaller folder, such as one album). If no server turns up, turn on media sharing in your NAS settings and check that this computer is on the same network. A server that asks for a password isn't supported.

The window has a **music server** section: **look for servers**, open one, browse with the **back** button, and **play** or **add** on every album and song.

## What's playing

`sonostune now` asks the speaker what it is playing, whatever the source: Spotify, radio, the TV, the speaker's queue or a file from this computer. It shows the title, artist and album when the speaker knows them, how far into the track it is, and the address of the album art.

```bash
sonostune now
sonostune pause          and sonostune resume
sonostune next           and sonostune previous (or prev)
sonostune seek 1:23      or seek 83, in seconds
```

A button a source doesn't have is refused with a sentence that says why. The TV input has no next track, and radio can't jump to a time. Everything comes from the speaker itself. No Spotify account or key is involved. The window shows the same at the top of the room: the album art, title, artist and album, where the source comes from, and a bar for how far along the track is. It has only the buttons that source supports, and clicking the bar jumps to that time. It updates at once when the speaker changes (see [Live updates](#live-updates)). Album art is only fetched from your own network, so art that lives on the internet (some Spotify art) shows as a plain square.

### Live updates

The window now updates at once. When the track, the volume or a setting changes, also from the Sonos app, the speaker tells sonostune and the window reads it again right away. It still checks every 10 seconds as a safety net. The first time, your Mac may ask whether sonostune may accept incoming connections. That is the speaker sending its news. Saying no is fine: the window then checks every 2 seconds like before, and may say so in the line under the controls. If you allow it later, sonostune picks live updates up again by itself within a minute. It does the same after a speaker restart, a change of Wi-Fi or when the computer wakes up. `sonostune now` always asks the speaker once and doesn't use this.

### Sleep timer

The speaker can stop the music by itself after a while.

```bash
sonostune sleep 30m      stop in 30 minutes (also 1h, 1h30m, or 90 for minutes)
sonostune sleep          how much time is left
sonostune sleep off      cancel it
```

The longest is 23 hours and 59 minutes. Setting a new time replaces the old one. If the speaker can't set a timer for what is playing, we say so and point you to the Sonos app. In the window, the **sleep** button under the track has a menu: 15, 30, 45, 60 or 90 minutes, or Off. The time left shows beside it.

### Alarms

The speaker keeps its own alarms, so the Sonos app shows the same ones.

```bash
sonostune alarm                                  list every alarm, in every room
sonostune alarm add 07:30                        a new alarm in this room, once
sonostune alarm add 07:30 --days weekdays        also daily, weekends, once, or days like mon,wed,fri
sonostune alarm add 6:45 --volume 15             volume 1 to 100 (20 if you leave it out)
sonostune alarm on 14                            turn alarm 14 on (the number is in the list)
sonostune alarm off 14
sonostune alarm remove 14
```

A new alarm plays **the Sonos chime** and rings for up to an hour. To stop it, pause the speaker or run `sonostune pause`. We don't pick music or streaming services: make an alarm with a playlist in the Sonos app, then turn it on and off here. Turning an alarm on or off changes nothing else about it, so its music, volume and schedule stay as the app set them. Alarms in other rooms are listed with the room's name.

Times are the speaker's own clock, in the 24-hour format (`07:30`). We never convert them with this computer's clock, so an alarm rings at the time you see even when the speaker is in another time zone. In the window, the **alarms** section lists them with an on/off button, **remove** (it asks once more) and a row to add one.

If we can't read an alarm (it has no number), the list says how many and points you to the Sonos app.

---

## A narrow window, and the phone

A window narrower than 600 points shows one screen at a time instead of the whole column. The window opens wider than that on a computer, so you only see it when you make the window narrow, and on a phone. Try it with `SONOSTUNE_SIZE=480x1200 sonostune`.

- **The room screen** has what plays, the volume (for a group: the group's slider and one for each room), your profiles and **undo**. The room's name is at the top, and **rooms** next to it takes you to the list of rooms.
- **Sound** is one tap from there. It has bass, treble and the rest, and **back** returns to the room. A speaker without a sub has no sub slider, and one without a TV input has no night mode or speech setting.
- Every button and slider is at least 48 points tall, so a thumb can hit it. On a phone the text follows the text size you set in the phone's settings.
- Turning the phone keeps you on the screen you were on.
- While automatic profiles are on, the room screen has a button to switch them off. The rules themselves are made on a computer for now.
- Playing a file or a folder from this computer, the queue and the rest are not on the phone screens yet.

## A widget and a quick settings tile (Android test build)

The Android test build has a home screen widget and a tile for the quick settings. Both are for your **favourite room**, which is the room you used last in the app. Pick a room in the app once and they follow it from then on.

- **The widget** shows the room's name and what plays, with **Play** or **Pause**, **Quieter** and **Louder** (one step a press, like the plus and minus in the window; **Louder** stops at the limit you set for the phone's volume keys). When the room plays the TV it also has **Night sound** and **Speech** switches, and they work like Play and Pause: a switch sends only the way its label says, and does nothing if the speaker is already that way. Rooms that don't play the TV don't show them. The button always does what its label says: if someone paused the room since the widget was drawn, **Pause** sends nothing, says so and shows how it is now. A room that plays together with another gets Play and Pause on the room that leads. Tap the text under the name to read the speaker again, and the name to open the app.
- **The tile** plays or pauses the room. It is greyed out when there is nothing to press, for example on the TV input, and says why. While a tap works it is greyed out and says so. When it can't read the room, tapping it either opens the app (no room picked yet, or another speaker has the old address) or tries again (the speaker doesn't answer).
- Both work after you closed the app. They read the speaker when you add the widget or open the quick settings, and when you tap. They never check on a timer.
- Before you have picked a room, or when the speaker has moved to another address (or another speaker has that address now), they say so, send nothing, and ask you to open sonostune once. Tapping the widget there opens the app. When the speaker just doesn't answer (it is off, or the Wi-Fi is), tapping the text under the name tries again.

## Pinning rooms

With several rooms, put the ones you use most at the top.

```bash
sonostune pin Kitchen          Kitchen goes to the top
sonostune pin "Living Room"   and this one comes after it
sonostune rooms               pinned rooms first, in that order, then the rest from A to Z
sonostune unpin Kitchen       back to its place among the others
```

`rooms` marks the pinned ones, and the window's room picker (first run, and **Switch room**) lists them in the same order, with a **pin** button next to each room. Names don't need the right capitals. A room that is switched off or gone is not listed, but stays pinned, so it is back at its place when it returns. `sonostune unpin` works for it too, without the speaker being on. The list is the plain text file `pinned.txt` in your settings folder. Lines with odd characters in it are dropped. If that file can't be read, we list the rooms from A to Z, say so, and tell you to delete the file.

## Grouping rooms

`sonostune group Kitchen` makes the room you control play together with Kitchen. If Kitchen is already in a group, you join that group. `sonostune ungroup` takes the room out of its group again. Each command says what the group looks like afterwards, for example "Living Room now plays together with Kitchen."

```
sonostune --room "Living Room" group Kitchen
sonostune ungroup
```

We refuse and say why when you name the room itself, a room that isn't on the network, or a room you already play with. `ungroup` on a room that is alone does nothing and says so. If a change fails, we say we aren't sure and tell you how the room is grouped now.

Joining makes a room play what the other room plays. A soundbar that was on the TV loses the TV sound while it is grouped. Run `sonostune ungroup`, then `sonostune tv`, to get it back.

In the window, a line under the room name shows who the room plays together with, with a **leave group** button. **join...** lists the other rooms. It is left out when there are no other rooms.

**Volume in a group.** When a room plays together with others, `sonostune volume 20` sets the whole group, and the rooms keep their balance: a room that was half as loud as another stays half as loud. The command goes to the room that leads the group, which is how Sonos wants it. The rooms are moved the way the Sonos app moves them, so the volume you type is the group's, not each room's. A room on its own works as it always did.

- `sonostune volume 20 --room-only` sets just the room you control. The others stay where they are.
- `sonostune volume 20 --level-all` puts every room of the group at 20, whatever it was. If one room doesn't answer, we name it, and the others are still set.
- `sonostune volume` with no number shows this room's volume, and for a group the group's volume and each room's.
- `sonostune undo` puts every room of the group back to what it was before the change. A room that left the group since is left alone, and we say so. If this room is no longer in that group, or the speakers can't say who plays with whom, undo changes nothing and says what to do. One change keeps one undo step: a change to the bass afterwards replaces it.

If we can't tell whether the room is grouped (the speaker doesn't answer the question), `volume` sets this room only, as it always did.

The window shows the group in the volume section: the big slider is the whole group, each room has a slider under it, and **same level for every room** puts all of them at the level of the big slider. A room on its own shows one slider, as before.

**Fast volume.** The volume slider follows your finger. The window sends the speaker one request at a time and only the last level counts, so a quick drag does not queue up behind a slow speaker. The number shows the new level at once. If the speaker ends up somewhere else (it has a volume limit, or someone used the Sonos app), the slider moves to where it really is. A drag is still one undo step.

Next to the slider are **-** and **+** buttons: one tap moves the volume by 1. The speaker does the adding, so a tap goes from where the volume is now, not from what the window last saw. In a group they move the whole group and keep the balance.

On Android, while the window is open, the phone's volume keys move the speaker instead of the phone. A **limit the volume keys** switch under the slider (off by default) sets the highest level the keys can reach, so presses in a pocket do not get loud. The **-** and **+** buttons keep to it too. The speaker's own level decides, not what the window shows: if it is already at or above the limit, a press up does nothing (it never makes the speaker quieter) and says so. In a group, no room goes above the limit: the group stops where its loudest room reaches it. Going down always works, and the slider ignores the limit. Keys with the screen off are not covered yet ([#39](https://github.com/nijkampr/sonostune/issues/39)).

## Switching profiles by itself

Rules say which profile to use when. For example: when the TV is on between 22:00 and 07:00, use Late. Night sound and speech enhancement are part of a profile, so a rule can switch those too.

```bash
sonostune auto add tv 22:00-07:00 Late    when the TV is on, late in the evening
sonostune auto add tv Film                the rest of the time the TV is on
sonostune auto add line-in Music          when the line-in plays
sonostune auto add any 23:00-06:00 late   at those hours, whatever plays
sonostune auto list                       the rules, in the order they are tried
sonostune auto remove 2                   remove rule 2
sonostune auto                            follow the rules; Ctrl-C ends it
```

A rule is a source (`tv`, `music`, `line-in` or `any`), an optional time window and a profile (built in, or one you saved), or one of the group actions below. Times are 24-hour on this computer's clock. The start counts and the end doesn't, and `22:00-07:00` runs past midnight. **The first rule that fits wins**, so put the narrow ones first.

**Rules that group rooms.** A rule can also put rooms together instead of switching a profile. `+join` makes this room join another room's group, and `+lead` makes this room the leader that other rooms join. Separate several rooms with commas.

```bash
sonostune auto add any 06:55-07:30 +lead Kitchen, Bedroom   at 06:55 group these rooms, so an alarm reaches all of them
sonostune auto add music +join Living Room                  when music plays, join the Living Room's group
sonostune auto add tv Film +regroup                         when the TV ends, put the room back in its group
sonostune auto add tv +regroup                              the same, without switching a profile
```

When the rule ends, what it grouped is put back, the way a profile is: rooms it moved go back to the group they came from, and this room goes back to the group it was in. A group you changed by hand since is left alone, and sonostune says so. `+join` is not allowed on a `tv` rule, because a room that joins a group loses the TV sound. A room that leads a group of its own can't be moved by `+lead`, and a room name with a comma in it can't be used.

**`+regroup` for the TV.** Sonos takes a soundbar out of its group when the TV starts, and nothing puts it back. A `tv` rule that ends in `+regroup` remembers the group from the last look before the TV started. When the TV has been off for 90 seconds, the room goes back into that group at the volume it had before, if it is still on its own. It does nothing when you stop sonostune with the TV on, because joining a group would take the TV sound away. If another rule takes over within those 90 seconds (music starts, say), the room is not put back either. Write `+regroup` last, like `tv Film +regroup`. If you grouped the room differently in the meantime, it stays as you left it. The room counts as taken out by Sonos when it is alone within 10 seconds of the TV starting, so ungrouping it by hand just before you turn the TV on can still be undone by `+regroup`.

The group is part of the note that is kept for a kill or a power cut. The next start takes apart what a rule grouped, but only while the rooms are still grouped the way the rule left them. The `+regroup` step is not in the note, because Sonos made that change, not sonostune.

Rules that group run on a computer or in the window. The phone's clock rules (below) only switch profiles for now.

**What it does.** It looks when the speaker says the source changed (see [Live updates](#live-updates)) and once a minute for the time windows. When the rule in charge changes, it applies that profile and keeps the sound from before the first switch. The switch can be undone with the normal undo. When the source goes away (the TV turns off, the music stops) and no rule fits for 90 seconds, it puts back what the switches changed. The wait is so a paused film doesn't flip the sound back and forth. If you turn the switch off or remove the rule that is on, the sound goes back at once. It leaves the rest alone: a volume you set with the remote stays, and so does any setting you changed by hand while a rule was on.

**The TV counts as on** when the speaker is on its TV input and the TV is sending sound. A soundbar stays on its TV input all day, so the input alone says nothing.

**It doesn't fight you.** If you change a setting a rule set, it won't set it again until the source or the rule changes. A setting you changed by hand stays as you left it when the sound goes back, unless a later rule sets the same thing.

**Only what the speaker has.** A `tv` rule on a speaker without a TV input, or a `line-in` rule on one without line-in, is shown as never firing and is skipped. The window only offers sources the speaker has.

**One at a time per room.** Only one sonostune on this computer runs the rules for a room. A second one says "Another sonostune is already running automatic profiles for <room>. Close it, then try again." and doesn't start. In the window that means its own switch shows as off and says why; the switch saved in `auto.txt` is left alone, so the sonostune that is running keeps going. Press the switch to try again. The operating system holds the lock while sonostune runs and lets go of it when sonostune ends, however it ends, so nothing is left behind. The lock may not work on a network drive, so keep the settings folder on this computer.

**While you measure,** automatic profiles stay out. When you press "play the noise", the window first stops its own loop, which puts the sound back, and only then does the measurement start. The window starts the loop again afterwards if the switch is on. `sonostune measure` and the window both take the room's lock, so a measurement won't start while another sonostune runs the rules for that room, and the rules can't start during it. If something can't be put back (the speaker doesn't answer), it is kept and tried again every few seconds, and a new switch keeps the same "before" sound.

**It only works while sonostune runs.** `sonostune auto` runs in the terminal and prints each switch. The sound is put back as it was before the first switch when you press Ctrl-C, when the terminal is closed (the stop signals SIGTERM and SIGHUP), when you close the window or switch room, when it hits an error, and when a bug makes it panic. When sonostune is killed hard (`kill -9`, a crash of the whole program) or the power goes, the sound can't be put back at that moment. The loop keeps a note of the sound from before the first switch, so the next start puts back what still has the value the loop left in it, before it switches anything new, and says what it did. A setting you changed by hand in the meantime is left alone. `sonostune undo` still works as before. In the window, the **automatic profiles** section lists the rules, adds and removes them, and has an on/off switch for the whole thing. The switch starts off, and while it is off nothing runs and nothing is said. Each switch shows in the line under the controls. The command line ignores that switch.

**Where the rules live.** In `auto.txt` in your settings folder, one rule per line, written the same way as on the command line. `switch on` or `switch off` is the window's switch, and `#` starts a comment. A line sonostune can't read is kept as it is, and `auto list` points it out.

```text
switch on
tv 22:00-07:00 Late
tv Film
```

### On an Android phone, with the app closed

A rule with a time and no source (`any 21:00-23:00 Late`) is a **clock rule**. On the Android test build it runs with the app closed: Android wakes sonostune at 21:00, the profile goes on, and at 23:00 the sound is put back, with the same note as above, so a phone that is switched off or killed in between is put right the next time the app opens. The room screen has a **Clock rules** part to add and remove them.

- **This works while the phone is at home.** The phone has to reach the speaker on your Wi-Fi. A computer running `sonostune auto` is the other way: it also follows the TV and music.
- **Only the speaker you used last.** The rules go to the room the app remembers.
- **Alarms & reminders.** The first clock rule asks for this access, and says why first. Without it the rules still run, but up to an hour late, and the screen says so.
- **A profile that could not be put back** (the speaker was out of reach when the rule ended) is tried again every quarter of an hour for four hours, and the window puts it back when you open it. Taking a rule out while its profile is on puts the sound back at once.
- **A rule that was missed is never applied late by itself.** If the speaker could not be reached at 21:00, or another sonostune had the room, the app keeps a note. The next time you open it, it lists what was missed, and you choose **Apply now** (only while that rule is still in charge) or **Skip**.
- **Rules for the TV or for music** need the app open, or a computer.

## Room tuning (experimental)

`sonostune tuning save` asks the speaker what room tuning it holds (what Trueplay made) and keeps a copy in a file in your settings folder, in a `tuning` folder, named with the date and time. `sonostune tuning show FILE` prints a saved file in a readable way. `sonostune paths` shows the folder.

**It changes nothing on the speaker.** It asks for the speaker's notices about the sound settings, waits up to 5 seconds for the first one, asks once for the Trueplay status, and writes the tuning values exactly as the speaker sent them. Nothing else from the notice is kept, only the names of what it held, because a notice can carry more than tuning. The room, the model, the software version and the time go in the file too. It says where the file went and one line about it: whether a calibration ID came, how many characters the coefficients have, and the mode.

```
sonostune tuning save
sonostune tuning show "$HOME/Library/Application Support/sonostune/tuning/tuning-20261207-182351.txt"
```

The values are kept in two forms, as read and exactly as the speaker wrote them, so a copy can go back to the speaker byte for byte later. If the speaker leaves out one of the ID, the coefficients or the mode, or sends something we can't read, the command says so and still saves what it got. "none reported" in the summary means the speaker didn't send that value. A notice bigger than 1 MiB, or one that isn't text, is refused with a request to report it on #51.

**Files from 0.3.0 and earlier** still hold the whole notice. Delete them (`sonostune paths` shows the folder) or save them again.

If no notice comes, nothing is saved. Allow incoming connections for sonostune (on a Mac: System Settings, Network, Firewall) and try again, the same as for [live updates](#live-updates).

**Why it exists.** It is a first step towards keeping a Trueplay tuning safe and moving it between rooms or speakers ([#51](https://github.com/nijkampr/sonostune/issues/51)). Nobody has published what these values look like, so this first version only reads and keeps them, and we learn from real files what they hold. There is no command to send a saved file back to the speaker, on purpose: a wrong tuning could leave a room sounding bad, and only the Sonos app can make a new one. We don't know yet whether every speaker reports its tuning this way. If a file has no tuning in it, the command says so.

## For scripts and home automation

Add **--json** to a command that shows something and sonostune prints one line of JSON, with nothing else on the screen. Every answer has `"version": 1` first. **Field names won't change within version 1.** New fields can appear, so ignore the ones you don't know. A rename or a removal means version 2.

```sh
sonostune --room Living --json now | jq -r .title
sonostune --json volume | jq .value
```

**Changes** (`volume 20`, `film`, `pause`, `group Kitchen`, `auto add ...` and the rest) answer with `ok` and the same sentence the plain output prints:

```json
{"version":1,"ok":true,"message":"volume -> 20"}
```

In a group of rooms, a volume change also lists how loud the group and each room are now (`group_volume`, and `rooms` with `room`, `uuid` and `volume`). `sonostune --json volume` without a number does the same for a group, next to `value` (this room's own volume). A room on its own gets the answers above, without these fields. `volume 20 --room-only` and `--level-all` answer the same way, and `--level-all` that misses a room is a `partly_done` error that names the room.

**Errors** come as JSON on the screen too, never on stderr, with a non-zero exit code (1 for a failed command, 2 for a command line sonostune can't read). `message` says what went wrong and `what_to_do` what to try. When a message is one sentence, both hold it. `code` is for your script: a short word that stays the same from one version to the next, so check it instead of reading the message.

```json
{"version":1,"error":{"message":"The speaker couldn't say what alarms it has.","what_to_do":"Check the Sonos app, then try again.","code":"speaker_said_no"}}
{"version":1,"error":{"message":"--secs takes 3 to 60 seconds. Pick a number in that range, then try again.","what_to_do":"--secs takes 3 to 60 seconds. Pick a number in that range, then try again.","code":"failed"}}
```

The codes are a small closed set, part of version 1. A new one would be a new feature, and a script that doesn't know a code should treat it like `failed`.

| `code` | When |
| --- | --- |
| `no_speaker` | No speaker answered on the network |
| `no_such_room` | The room asked for isn't there |
| `several_rooms` | More than one room, and none picked yet: use `--room` or `use` |
| `duplicate_room` | Two rooms have that name: use `--room` with the address or the id (`rooms` shows both) |
| `needs_yes` | A question needs a yes and no one is there to answer: add `--yes` |
| `partly_done` | A profile or an undo only partly worked. The message names what failed |
| `nothing_to_undo` | This room has no undo step |
| `undo_unreadable` | The undo file for this room can't be read |
| `speaker_said_no` | The speaker or a music server refused the request |
| `upnp_off` | The speaker was found, but its UPnP switch in the Sonos app is off. See [the UPnP switch](#if-the-speaker-is-found-but-sonostune-says-upnp-is-off) |
| `usage` | The command line can't be read (exit code 2), or `--json` was given no command |
| `not_for_json` | `--json` with a command that has no JSON answer |
| `bug` | sonostune stopped because of a bug |
| `failed` | Anything else |

`--json` works with the commands that answer once. It refuses `play`, `watch`, `say`, `serve`, `paths`, `recover`, `tuning`, `measure`, `spectrum`, `auto`, `window`, `library play`, `library add`, `queue play`, `queue remove`, `queue move`, `queue clear` and `queue save`, because they keep running, ask questions or change what plays. Those stay plain text, and the refusal comes in the same error shape (`code` is `not_for_json`). A test keeps this list and the refusal in the program the same.

**Commands that keep running.** `watch`, `serve`, `auto` on its own, the window, and `play` with a file, a folder, a playlist file or `--queue` / `--add` stay running while they serve the music (press Ctrl-C to stop). `measure`, `say` and `spectrum` run for a while and then end by themselves. `play` with a web link, `--favourite` or `--playlist` gives the speaker the job and returns at once. In a script, start the ones that keep running in the background.

**Questions and exit codes.** A command that asks (replacing the queue, removing tracks) needs a person at the keyboard. With no terminal, as in a script or cron, it stops with `needs_yes` and exit code 1 instead of waiting; add `--yes` (or `-y`) to go ahead without asking. sonostune doesn't read answers from a pipe, so `yes | sonostune ...` doesn't work. Answering no at a terminal is not an error: it says "Nothing changed." and exits 0. A profile or an undo that only partly worked exits 1 and says what failed.

**Rooms and the default speaker.** `--room` is for the one command: it doesn't change the speaker sonostune uses next time, unless none was chosen yet. `sonostune use` does change it. If two rooms have the same name, a name isn't enough: `--room` takes the address or the id instead (`rooms` shows both, as `address` and `uuid` in JSON). Undo is kept for each room on its own. Text from the speaker is cleaned of control characters, as in the plain output. An empty title or a thing the speaker doesn't have is `null`, never an empty string or a missing key.

| Command | What you get |
| --- | --- |
| `check` | `sonostune`, `system`, `speakers` (`number`, `room`, `model`, `software`, `address` masked, `control`: `answers`, `upnp_off` or `no_answer`, `reaches_us`: `yes`, `no`, `failed` or `not_checked`, `stereo_pair`, `sub`, `surrounds`, `grouped_with`), `tried` (only when no speaker was found: `searched_from`, `connections_known`, `vpn_may_be_on`, `search_failed`, `sonos_answered`) and `text` (the same report as plain text) |
| `rooms` | `rooms`: a list of `room`, `address`, `uuid`, `in_use`, `pinned`, pinned rooms first |
| `status` | `room`, `address`, `volume`, `muted`, `bass`, `treble`, `sub`, `surround`, `height`, `loudness`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_input`, `transport`, `now_playing` |
| `volume`, `sub`, `speech`, ... (no value) | `setting`, `available`, `value`, `message`. For `volume` in a group of rooms also `group_volume` and `rooms`: a list of `room`, `uuid`, `volume` |
| `now` | `room`, `address`, `source`, `state`, `title`, `artist`, `album`, `position_s`, `duration_s`, `controls`, `art` |
| `profiles` | `profiles`: a list of `name`, `saved`, `about` |
| `favourites`, `playlists` | a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `service` |
| `library` | `servers`: a list of `number`, `name`, `address`, `id` |
| `library SERVER [PATH]` | `server`, `folder` (`id`, `title`; null for one song), `items`: a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `track_number`, `duration_s`, `count`, and `total`, `skipped`, `truncated` |
| `queue` | `room` (the leader when grouped), `update_id`, `current`, and `tracks`: a list of `number`, `title`, `artist`, `album`, `duration_s` |
| `alarm`, `alarm list` | `alarms`: a list of `id`, `enabled`, `time`, `days`, `volume`, `plays`, `room`, `this_room`, and `unreadable` |
| `auto list` | `rules`: a list of `number`, `when`, `between`, `action` (`profile`, `join`, `lead` or `nothing`), `profile` (null for a rule that groups), `rooms`, `regroup`, `description`, `never_fires`, and `unreadable_lines`. It doesn't search for speakers. `never_fires` is filled in only when it can ask the speaker you used last (or the address you gave with `--room`) and that speaker answers; otherwise it is `null` |
| `sleep` (no time) | `active`, `seconds_left` |
| `compare` | `compared`, `before`, `after`, `before_volume`, `after_volume`, `summary`, `note`, `overall_db`, `level_corrected`, `bands_judged`, `bands_too_quiet`, `bands_without_wobble`, `bands_in_one_file`, `bands`, `skipped_files` |

**Examples**

```sh
$ sonostune --json rooms
{"version":1,"rooms":[{"room":"Living","address":"192.168.1.20","uuid":"RINCON_000E58AAAAAA01400","in_use":true,"pinned":false}]}

$ sonostune --json status
{"version":1,"room":"Living","address":"192.168.1.20","volume":33,"muted":false,"bass":0,"treble":0,"sub":2,"surround":null,"height":0,"loudness":true,"night_sound":false,"speech_enhancement":"off","status_light":false,"touch_lock":false,"trueplay":"on","tv_input":{"code":59,"name":"Dolby Atmos (DD+)","family":"atmos"},"transport":"playing","now_playing":"TV"}

$ sonostune --json sub
{"version":1,"setting":"sub","available":true,"value":2,"message":null}

$ sonostune --json now
{"version":1,"room":"Living","address":"192.168.1.20","source":"queue","state":"playing","title":"Song","artist":"Band","album":"Record","position_s":83,"duration_s":200,"controls":{"pause":true,"next":true,"previous":true,"seek":true},"art":null}

$ sonostune --json favourites
{"version":1,"favourites":[{"number":1,"id":"FV:2/1","title":"Jazz FM","kind":"radio","artist":null,"album":null,"service":"TuneIn Radio"}]}

$ sonostune --json queue
{"version":1,"room":"Living","update_id":7,"current":2,"tracks":[{"number":1,"title":"Song","artist":"Band","album":"Record","duration_s":215},{"number":2,"title":"Other song","artist":null,"album":null,"duration_s":null}]}

$ sonostune --json alarm
{"version":1,"alarms":[{"id":"1","enabled":true,"time":"07:30","days":"Mon to Fri","volume":20,"plays":"the Sonos chime","room":"Living","this_room":true}],"unreadable":0}

$ sonostune --json auto list
{"version":1,"rules":[{"number":1,"when":"tv","between":"22:00-07:00","profile":"Late","description":"when the TV is on, between 22:00 and 07:00, use Late","never_fires":null}],"unreadable_lines":[]}

$ sonostune --json sleep
{"version":1,"active":true,"seconds_left":5400}

$ sonostune --json compare
{"version":1,"compared":"trueplay_on","before":"trueplay-1.csv","after":"trueplay-2.csv","before_volume":12,"after_volume":12,"summary":"Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.","note":null,"overall_db":0.0,"level_corrected":true,"bands_judged":6,"bands_too_quiet":0,"bands_without_wobble":0,"bands_in_one_file":0,"bands":[{"hz":63.0,"before_db":0.0,"after_db":4.0,"diff_db":4.0,"wobble_db":0.71,"changed":true}],"skipped_files":[]}
```

**What the fields mean**

- **Units are in the name** where there is one: `position_s`, `duration_s`, `seconds_left` are whole seconds, `_db` is decibels (two decimals), `hz` is hertz. `volume` is 0 to 100. `bass`, `treble`, `sub`, `surround`, `height` are the same steps the commands take (`bass` and `treble` -10 to 10, `sub` and `surround` -15 to 15, `height` -10 to 10). `music_surround` is -15 to 15, `audio_delay` is 0 to 5 steps (not milliseconds) and `sub_crossover_hz` is 50 to 110.
- **`status`** has null for what this speaker doesn't have: no sub means `"sub": null`. The same goes for the home theatre extras (`surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `sub_crossover_hz`): null when the speaker doesn't have the hardware, and also when it gave a number Sonos doesn't allow. `trueplay` is `on`, `off` or `not_tuned`. `speech_enhancement` is `off`, `low`, `med`, `high` or `max`. `transport` is `playing`, `paused`, `stopped` or `starting`. `tv_input.family` is `atmos`, `dolby`, `pcm`, `silent` or `other`.
- **A single setting** is `available: false` with the reason in `message` when the speaker doesn't have it (no sub, no TV input). `value` is a number, `true` or `false`, or a word for speech enhancement. It is null when the speaker doesn't say. The names are `volume`, `bass`, `treble`, `loudness`, `sub`, `surround`, `height`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode` (`ambient` or `full`), `music_surround`, `audio_delay`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_volume`.
- **`now`**: `source` is `tv`, `line_in`, `queue`, `spotify`, `radio`, `file`, `stream`, `other_room` or `nothing`. `state` is `playing`, `paused`, `stopped` or `starting`. `controls` says which of `pause`, `next`, `previous`, `seek` this source allows. A radio station has no `duration_s`.
- **`queue`**: `number` is what `queue play` takes. `current` is the number of the track playing from the queue, null when something else plays. `update_id` is the speaker's number for this state of the queue. `duration_s` is null when the speaker doesn't say.
- **`library`**: `number` is what `library` takes for the server and for a step in a path. `kind` is `album`, `artist`, `playlist`, `genre`, `folder` or `song`; `id` is what `--id` takes. `skipped` counts video and pictures that were left out, `elsewhere` songs left out for an address on another machine, `truncated` is true when the folder holds more than the 2000 things we read. Playing (`--play`, `--add`) has no JSON answer. In scripts use the server's name, not its number: numbers follow the order of the list, which changes when a server is switched off.
- **Alarm times** are the speaker's own clock, as in the Sonos app. `number` in `favourites` and `playlists` is what `play --favourite` takes.
- **`compare`**: a band is `changed` only when its difference is bigger than the measurements' own wobble. `wobble_db` is null when a file has no wobble to judge by, and `overall_db` when the overall level couldn't be worked out. `compared` is `trueplay_on` or `room_only` (with `--room-only`). `compare` is only in builds with the measuring feature, like the plain command.

## Roadmap and known limitations

**Done**

- **Grouped rooms.** We won't measure a room that is grouped with other rooms unless you add `--ungroup` (or tick the box in the window), and say so ([#1](https://github.com/nijkampr/sonostune/issues/1)). The room leaves its group for the measurement and the group is put back afterwards ([#29](https://github.com/nijkampr/sonostune/issues/29)).
- **Folders and playlists.** `play` takes a folder or an `.m3u` / `.m3u8` file, with `--shuffle`, in the command line and the window ([#2](https://github.com/nijkampr/sonostune/issues/2)).
- **Now playing and controls.** The command line and the window both show what plays and have the buttons: `now`, `pause`, `resume`, `next`, `previous` and `seek` ([#4](https://github.com/nijkampr/sonostune/issues/4)).
- **Compare two measurements.** `sonostune compare` and a picker in the window show what changed between two saved measurements, for example before and after you move the sofa ([#20](https://github.com/nijkampr/sonostune/issues/20)).
- **Group and ungroup rooms.** `group` and `ungroup` on the command line and in the window ([#21](https://github.com/nijkampr/sonostune/issues/21)).
- **The speaker's own queue.** `play --queue` and `--add` put a folder or playlist in the speaker's queue, so the Sonos app shows it and skipping works from anywhere ([#3](https://github.com/nijkampr/sonostune/issues/3)).
- **Edit the speaker's queue.** See it, play a track, remove, move, empty it and save it as a Sonos playlist, from the command line and the window ([#45](https://github.com/nijkampr/sonostune/issues/45)).
- **Sleep timer.** Stop the music by itself after a set time, from the command line and the window ([#19](https://github.com/nijkampr/sonostune/issues/19)).
- **Live updates.** The window changes the moment the speaker does, instead of checking every 2 seconds ([#23](https://github.com/nijkampr/sonostune/issues/23)).
- **Switch profiles by themselves.** Rules by source and time of day, in the window and with `sonostune auto` ([#22](https://github.com/nijkampr/sonostune/issues/22)).
- **Sonos favourites and playlists.** List them and play one from the command line and the window, with no Sonos account ([#53](https://github.com/nijkampr/sonostune/issues/53)).
- **Group volume.** `volume` sets the whole group and keeps the balance; `--room-only` and `--level-all` change one room or put every room at the same level; the window has a slider for the group, one for each room and a **same level for every room** button; undo puts every room back ([#83](https://github.com/nijkampr/sonostune/issues/83)).
- **Playing in a group.** A file, a folder, a favourite or a queue sent to a room that plays together with others goes to the room that leads the group, so nobody is taken out of the group. We say what plays and where: "Playing song.flac in Living Room and Kitchen." The pause, next and seek buttons, and the track shown, also work from a room that plays together with another: they go to the room that leads ([#59](https://github.com/nijkampr/sonostune/issues/59)).
- **Alarms.** List, add, turn on or off and remove the speaker's alarms, from the command line and the window ([#44](https://github.com/nijkampr/sonostune/issues/44)). New alarms play the Sonos chime; choosing music stays in the Sonos app.
- **Save the room tuning.** `tuning save` keeps a read-only copy of what the speaker reports, and `tuning show` reads it back ([#52](https://github.com/nijkampr/sonostune/issues/52)). Sending a copy back is not built into the commands yet.
- **Web radio and audio links.** `play` takes an `http://` or `https://` link to a radio stream, a playlist (`.m3u`, `.m3u8`, `.pls`) or an audio file, in the command line and the window ([#48](https://github.com/nijkampr/sonostune/issues/48)).
- **Output for scripts.** `--json` on the commands that show or change something once, with documented field names and errors in JSON too ([#47](https://github.com/nijkampr/sonostune/issues/47)). See [For scripts and home automation](#for-scripts-and-home-automation).
- **Music from a NAS or media server.** Browse a music server on your network and put an album or a song on the speaker, from the command line and the window, with nothing to sign in to ([#46](https://github.com/nijkampr/sonostune/issues/46)).
- **Pin rooms.** `sonostune pin Kitchen` puts a room at the top of the list, in the order you pinned them; the rest follow from A to Z. `unpin` takes it off. The window's room picker has a **pin** button next to each room, and `--json rooms` has a `pinned` field ([#49](https://github.com/nijkampr/sonostune/issues/49)). A pinned room that is switched off stays pinned and shows up again when it is back.
- **Put the speaker back after a kill.** A measurement or an automatic switch keeps a note of what the speaker had. If sonostune is killed or the power goes, the next start puts back what still looks like ours, leaves what you changed since, and says what it found ([#80](https://github.com/nijkampr/sonostune/issues/80)). The phone app gets the same rules later.
- **Measure what any setting changes.** `sonostune measure --setting loudness`, or `--setting sub --values 0,4` for two levels of a setting, and a setting picker in the window ([#85](https://github.com/nijkampr/sonostune/issues/85)). The setting goes back in every case, also after a kill.
- **Safer on the network.** The file server only answers the speaker, with one time limit for each request. Searching uses every network connection and only trusts addresses on your own network. Album art only comes from the speaker. An answer that is cut off is an error, and the "can't find a speaker" message has Mac, Windows and Linux steps ([#72](https://github.com/nijkampr/sonostune/issues/72)).
- **Say so when UPnP is switched off.** A speaker that is found but has the UPnP switch off gets its own message in the window and on the command line, with its own `upnp_off` code in `--json`. The README explains the switch and what Sonos advises ([#81](https://github.com/nijkampr/sonostune/issues/81)).

**Next**

- **Phase two: our own room tuning, favourites and streaming search** ([#51](https://github.com/nijkampr/sonostune/issues/51)). `tuning save` only reads and keeps what the speaker reports today. The next step is to learn from real files what they hold.
- **An Android app** with the settings, the controls and measuring from your own seat with the phone's microphone ([#5](https://github.com/nijkampr/sonostune/issues/5)). A test build that only opens the window is there to try ([#33](https://github.com/nijkampr/sonostune/issues/33), see `android/README.md`). No iPhone version: Apple charges a yearly fee for that.

**Known limitations**

- **The Mac app isn't signed by Apple**, so the first time you open it you need **Open Anyway** (see [Getting it](#getting-it)).

Ideas and bug reports are welcome as [issues](https://github.com/nijkampr/sonostune/issues).

---

## For developers

### How it's built

<p align="center"><img src="docs/architecture.svg" alt="Ports and adapters: the window and command line call the use cases in app; the domain sits inside; the speaker, settings folder, file server and microphone plug into the app's ports" width="880"></p>

The code follows ports and adapters:

```text
src/
  domain/      the settings catalogue, profiles, a speaker's state and hardware,
               choosing a room, the measurement maths. No network, no files.
  app/         the use cases: connect, change, undo, profiles, play, measure.
               Written against the ports in app/ports.rs.
  adapters/    the real world behind those ports: UPnP to the speaker, the
               settings folder, the file server, the microphone.
  ui/          the command line and the window. Both call the same use cases.
```

We borrow the domain-driven design vocabulary where it fits: value objects for settings, values and states, and use cases as application services. We leave out what a device client doesn't need, such as aggregates, repositories and domain events.

The speaker side is plain `std`: SSDP to find speakers, SOAP over HTTP on port 1400 to talk to them, no async runtime and no XML library.

### Build options

| Feature | What it adds | On by default |
|---|---|---|
| `gui` | the window | yes |
| `measure` | `sonostune measure` and the measure section in the window | yes |
| `tags` | song titles, artists and lengths from the files, for the speaker's queue (without it the Sonos app shows file names) | yes |
| `spectrum` | `sonostune spectrum <file>`, a scrolling spectrum in the terminal (shows the first 13 seconds or so of the file) | no |

`cargo install --path . --no-default-features` gives a command-line-only build with no window or audio libraries.

### Releases

Push a tag like `v0.1.0` and `.github/workflows/release.yml` builds the Mac app, the Windows and Linux downloads, and attaches them to a GitHub release.

### Testing

```bash
cargo test --all-features
```

- **The use cases** run against in-memory stand-ins for the speaker, the microphone and the settings folder. That covers undo, profiles, hidden hardware, picking a room, and every way a measurement can end: finished, stopped halfway, failed halfway, a crash inside, a silent microphone. Each one has to leave the speaker the way it found it.
- **A fake Sonos speaker** (`tests/fake_device.rs`) runs on your own computer and speaks enough UPnP to stand in for a real one. It sends half its answers chunked and can be told to fail a single call, or to act like a speaker with its UPnP switch off (403 with nothing in it for every control call and subscription, while the description still answers). It checks that a missing setting is hidden, that a setting that fails to read fails the whole read (so undo never writes a value it never read), and that nonsense from the speaker is refused instead of read as 0.
- **The file server** (`tests/streamer.rs`) over real sockets: never chunked, exact byte ranges, the right errors for other paths and methods, and the port freed when it stops.

None of the tests touch a real speaker or your real settings folder.

The pictures in `docs/` are drawn with the bundled fonts turned into outlines, so they look the same everywhere.

---

## License

MIT, see [LICENSE](LICENSE). The fonts in `assets/fonts` are under the SIL Open Font License; their licences sit next to them.
