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
- **Profiles.** Four starting points (`film`, `music`, `late`, `party`) and your own, saved from whatever the speaker sounds like right now. A profile can be shared as a short text (see "Sharing a profile").
- **The TV audio format, live.** Dolby Atmos, Dolby or PCM (plain uncompressed sound), straight from the speaker. The Sonos app doesn't show this. On a speaker that plays Atmos, when the TV sends something lesser, the window says why in one line and lists what to check (the TV's sound output setting, the HDMI port and cable, the app, the content), and `sonostune status --why` prints the same. It shows only while the speaker plays the TV. A speaker counts as an Atmos speaker when it answers a height level or is a known Atmos model (Arc, Arc SL, Arc Ultra, Beam (Gen 2), Era 300). Nothing shows when the TV already sends Atmos, for a format we don't know, or on a speaker without Atmos. `status --why` says in one sentence when it can't tell whether the speaker plays Atmos, or when the TV is not the source.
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

### Try it without a speaker

No speaker yet, or you want a screenshot? **try it without a speaker** on the "nothing found" screen opens the window on a made-up one, and `sonostune --demo` does the same from the command line.

- **Nothing leaves your computer.** The demo never searches the network and never sends anything. A real speaker is never touched.
- **Nothing is saved.** Changes live in memory and are gone when you close the window or the command ends. Your settings folder stays as it is.
- **It says so.** The window shows a DEMO line on every screen, and every command prints one.
- **What is in it.** A soundbar called Demo room with a sub, playing a made-up song from a made-up queue of four (the position moves, and pause, resume, next, previous and seek work). It has no surround speakers, so nothing for them is shown. Volume, EQ, the switches, profiles, undo, `now` and `measure` work, and `sonostune --demo tv` switches to the TV input. In the window you can also play from the queue, take songs out and move them. `measure` shows a made-up result, marked as one: nothing plays and no microphone is used. Playing files, favourites, music servers, groups and the rest say they are not in the demo.
- **Each command starts fresh.** Every `sonostune --demo ...` run starts from the same made-up speaker, because nothing is kept between runs. A change, an undo step or a saved profile is gone when the command ends. To try anything that needs memory across steps (change, then `undo`, or save a profile, then use it), open the window with `sonostune --demo`: it keeps its changes until you close it.
- **One room.** `--room` is ignored in the demo, and it says so.

```sh
sonostune --demo status
sonostune --demo sub 5
sonostune --demo measure
```

To leave the demo, close the window. Start sonostune again without `--demo` for your own speaker.

---

### If the speaker is found but sonostune says UPnP is off

**What it is.** UPnP is how programs on your home network talk to a Sonos speaker. sonostune uses it for everything: volume, sound settings, playing files, live updates. The Sonos app has a switch for it: **Account > Privacy & Security > UPnP**.

**What Sonos advises.** Sonos security advisory [SSA-2025-0002](https://www.sonos.com/en-us/security-advisory-2025-0002) (25 August 2025) tells owners to switch UPnP off, because anything on your network can then send the speaker commands. Switching it off is the safer choice. It also means apps that control the speaker over your own network, like sonostune, stop working.

**What happens with it off.** The speaker still shows up and still says who it is, but it turns away every command and every request for live updates (HTTP 403, with nothing in it). sonostune says so in those words: the speaker was found, its UPnP setting is off, and where to switch it on. It never says "no speaker found" for this. In scripts the error `code` is `upnp_off`. In the window, live updates fall back to reading every few seconds and say why, and ask again once a minute.

**What to do.** Switch UPnP on in the Sonos app, use sonostune, and switch it off again afterwards if you prefer. That choice is yours. sonostune never changes the switch, and can't: it has no way in while it is off.

### Check my system, and copy a report

Not sure what is wrong? Run `sonostune check`, or choose **check my system** in the window (the problem page and the room list have it). It looks at your network and lists every speaker it sees:

- the room name, model and software version
- how it is set up: a stereo pair, a sub, surround speakers, the rooms it plays together with (only what applies is shown)
- how it is connected: Wi-Fi or network cable, and the Wi-Fi signal when the speaker reports one (only what the speaker says is shown). When the two speakers of a stereo pair are connected in different ways, the left one gets a line of its own, because a pair works best when both use the same kind
- whether it takes commands, and whether its UPnP setting is off
- whether it can reach this computer. We ask the speaker to send us one notice, wait a few seconds and say goodbye. That is how live updates work too, so a firewall on this computer shows up here.

- **whether your setup is still what you made.** The check keeps a short note of the rooms, stereo pairs, surround speakers and subs it saw, in `setup.txt` in your settings folder. It holds room names only: no addresses, no ids, no network names. The next check says what is different (a pair that came apart, a sub that is gone, a new room) and when the setup was last as before. It says it once, then the new setup is the one it keeps. A room that one check does not find is not reported, because a search can miss a speaker or a speaker can be off for a moment. It is reported when two checks in a row miss it. If a speaker is found but does not answer, the setup is not compared that time. The first check says it has started the note. Nothing is repaired: the report says what to look at.

Room names and model names appear as the speaker gives them, so look the report over before you post it.

When nothing is found, the report says what we tried: how many network connections we searched from, whether a VPN may be on, and what to check next.

**Nothing changes and nothing plays.** The check only reads. It does not try playing a file from this computer, because that makes a sound on the speaker. The report says so.

**What the report leaves out.** Account tokens, the speaker's own notices, serial numbers, hardware addresses and unit ids never go in. A network address loses its last part (`192.168.1.x`). A name or version that looks like an address, a unit id or a hardware address (with colons, dashes, dots or none) is hidden too, even when it is stuck to other text. That means a dotted version number with five or more parts, or twelve hex digits in a row, is hidden as well. In the window the report is shown first, and it is copied only when you click **copy report**. On the command line it is printed, so you can copy it yourself, or send it to a file: `sonostune check > report.txt`.

`sonostune --json check` gives the same report as JSON, masked in the same way (see [scripts](#for-scripts-and-home-automation)). Each speaker has `connection` (`"wifi"`, `"cable"` or null when the speaker does not say), `signal` (`"good"`, `"fair"`, `"weak"` or null) and `pair_other_connection` (only for a pair whose other half is connected differently). `setup` has `state` (`first`, `same`, `changed` or `not_compared`), `last_whole` (the local date and time, only when it changed), `changes` (each with `part`, `room` and `change`, which is `gone` or `new`) and `not_kept`.

**A known limit.** We have not found where a speaker reports its Wi-Fi signal, so for now `signal` is always null. The connection kind comes from the speaker's room layout, so it needs the speaker to take commands.

### Does a speaker keep dropping off?

Run `sonostune check --watch` and leave it for a day. It asks every speaker for its description every 30 seconds (`--interval 60` for slower, 5 seconds is the least) and writes one line when a speaker stops answering and one when it is back, with both times and how long it was gone:

```
Kitchen stopped answering at 2026-12-08 14:02:10.
Kitchen is back at 2026-12-08 14:05:40. It was gone from 2026-12-08 14:02:10, for 3 minutes 30 seconds.
```

A speaker counts as gone after it misses two answers in a row, so one lost answer is not a drop. When you press Ctrl-C you get a summary with every gap, which you can copy like the check report. Press Ctrl-C a second time to quit at once, without the summary. It has no network addresses, serial numbers or account details in it, and the times are the clock on this computer. To keep the lines in a file, run `sonostune check --watch > drops.txt`.

It only reads, so nothing changes and nothing plays. A sub or a surround speaker is watched too, under its room name and model. If this computer sleeps, the summary says so. A gap that was open when it went to sleep ends where we last looked and is marked, and answers missed in the minute or two after waking are not counted. A sleep shorter than one and a half times the interval plus 5 seconds (50 seconds with the 30 second default) may not be noticed, and then the speakers can look gone for that long, because the Wi-Fi may need that long to come back. Speakers that did not answer when the watch started are named in the first lines (with the last part of their address hidden), and are not watched.

**Reading the result.** One speaker dropping alone points at that speaker or its Wi-Fi spot. All your speakers dropping at the same moment (every one of them, not just two) points at this computer or the router, not at the speakers, and the summary says so when it sees it. `--interval` is 5 to 3600 seconds: less than 5 becomes 5 and more than 3600 becomes 3600. Two limits for now. We don't yet know whether a speaker is on Wi-Fi or a cable, so the lines don't say. And a speaker that the router gives a new address shows as gone until you start the watch again.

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
sonostune check --watch       write down when a speaker stops answering and when it is back (Ctrl-C stops it)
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
sonostune line-in             play the line-in (a cable plugged into the speaker)
sonostune line-in --from Shed play the line-in of the Shed in this room

sonostune film                a profile; also music, late and party
sonostune late --for 2h       a profile for a while, then back (also profile evening --for 30m)
sonostune save evening        save the current sound as a profile
sonostune profile evening     apply it
sonostune profiles            list them
sonostune export evening      the profile as a short text to send to someone
sonostune import <text>       save a profile from that text (--name to call it something else)
sonostune undo                put back the sound from before the last change
sonostune backup              save every room, profile, alarm, pin and rule in one file (see below)
sonostune restore             put that file back, after showing what would change

sonostune status --why        on a speaker that plays Atmos: why the TV is not sending it
sonostune watch               print each change of the TV audio format
sonostune events              print a line for each change (--initial: how things are now first): volume, mute, play state, track, source, group, TV format
sonostune now                what's playing: track, source, time, album art address
sonostune pause               also resume, next, previous and seek 1:23
sonostune pause --all         pause every room that plays; resume --all starts those again
sonostune history             what played, newest first (off until you run history on; search words, export and more below)
sonostune group Kitchen       this room plays together with Kitchen
sonostune ungroup             this room plays on its own again
sonostune move Kitchen        what plays here goes on in Kitchen and stops here
sonostune sleep 30m           stop the music after 30 minutes (also 1h, 1h30m, 90, off); add --fade 5m to lower the volume first
sonostune fade out 20m        lower the volume over 20 minutes, then pause; fade in 10m starts quiet and gets louder
sonostune ceiling 40          a highest volume for this room, turned down to it while sonostune runs (off, or watch to keep it)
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
sonostune say dinner is ready say it through the speaker, then put the music back; --all for every room
sonostune announce bell.mp3   play a sound file the same way (a doorbell, say)
sonostune measure             measure what Trueplay changed; --setting loudness or --setting sub --values 0,4 for another setting (see below)
sonostune measure --show last --picture room.png   save your newest measurement as a picture to share (see below)
sonostune sub-helper          try the sub at a few levels and say which is flattest (see below)
sonostune compare             what changed between your two newest measurements (see below)
sonostune suggest             what stands out in your newest measurement, and one small thing to try (see below)
sonostune blind loudness      listen blind to two values of a setting and pick the better one (see below)
sonostune seats               your measured seats side by side (see below)
sonostune paths               where sonostune keeps its files
```

`sonostune --help` lists every command under a heading (Sound, Profiles, Measure, Play, Rooms, Rules and timers, Help), and `sonostune <command> --help` explains the rest.

### Only on the command line

The window does not have these yet. They work in a terminal, and `--json` works with the ones that answer once.

- **`blind`:** a blind listening test of a setting ([more](#a-blind-listening-test)).
- **`sub-helper`:** finds the flattest sub level ([more](#what-did-trueplay-change)).
- **`seats`:** the measured seats side by side ([more](#measure-more-than-one-seat)).
- **`say` and `announce`:** speak or play a sound through the speaker and put the music back.
- **`alarm soft`:** the soft start of an alarm, which only works while sonostune is open.
- **`sleep 45m --fade 5m`:** the fade before the sleep timer ends. The window's **Fade...** button has `fade`, not this.
- **`spectrum`:** a scrolling spectrum of a file in the terminal. It is only in a build with the `spectrum` feature.
- **`tuning`:** keeps a copy of the room tuning the speaker reports.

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

**To skip the put-back,** delete the file the message names (`notes/<room id>.json` in your settings folder; a fade or an announcement that was killed while an automatic loop was paused for it leaves a second file, `notes/<room id>-job.json`, and the message names both when both are there). That works even when the speaker is off. Or run `sonostune recover --forget --room "Living Room"`, which removes the note (both files, when there are two), says what it held and leaves the speaker as it is. On Mac and Linux the room name in these commands is in single quotes, so a name with a `!`, a `$` or an apostrophe (`'Tom'\''s Den'`) pastes safely. On Windows it is in double quotes, with each `"` inside the name escaped; a name with a `$` or a backtick needs typing by hand in PowerShell. `sonostune recover` alone looks for the note now and says where things stand. If your computer has no settings folder, no note is kept and we say so; everything is still put back when sonostune ends by itself.

**Closing the window.** The window does the same when you press Ctrl-C in the terminal it was started from, when that terminal is closed, and when you quit with Cmd-Q on a Mac. If you close the window while a measurement runs or automatic profiles have changed the sound, it stays open, says it is putting the sound back, and closes by itself. Switching room waits until then. Press close a second time and it asks "The speaker isn't back yet. Close anyway?", with what to check in the Sonos app if you do. Quitting with Cmd-Q can take up to 40 seconds while the sound goes back, and gives up after that. A hard kill (`kill -9`) or a power cut can't put anything back at that moment. Before it changes anything, sonostune writes a small note in your settings folder about what the speaker had and what it set it to, and the next start uses it (see **If sonostune is killed** above).

**From a script.** Measuring with no one at the keyboard needs `--yes` to say the noise is fine. Without it the command refuses and changes nothing.

The first measurement asks for microphone access: click **Allow**. (On a phone, see "Measuring with the phone's microphone" below.) If you missed it, the result says the microphone heard only silence. Then allow it in **System Settings > Privacy & Security > Microphone** on a Mac, or **Settings > Privacy & security > Microphone** on Windows (allow desktop apps).

The results are saved as CSV files, so you can open them in a spreadsheet. `sonostune paths` shows where. Each row is one band of pitches. `on_db` and `off_db` are the levels as measured. `room_on_db` and `room_off_db` are corrected so that a room with an even sound shows as a flat line: use those two to judge the room.

**Finding the sub level that fits.** `sonostune sub-helper` is for a room with a Sonos Sub (no sub, no helper: it says so and plays nothing). It measures the sub at its current level against each of a few other levels, 2 and 4 steps either side by default (`--range 4 --step 2`; range 1 to 8, step 1 to 4), then prints the curves between 50 and 150 Hz side by side, each number with its confidence band, and a last row that says how uneven each level is. Lower is flatter. A level is called the flattest only when it beats every other by more than the wobble of both, and by at least half a dB. Otherwise it says "no clear winner" and leaves it to your ears. If too little of that range was heard, it says so and what to try (move the microphone closer to the sub, or measure louder). Each step is a normal measurement with the same safety: the sub, the volume and the source are put back after every step, when it finishes, when you stop it (Ctrl-C), when it fails, when something inside breaks, and after a kill (the next start puts the sub back before it reads what it was). A step that could not put everything back ends the helper before more noise plays. The sub is only set when you pick: answer `y` at the question, or add `--apply` to set a clear winner without asking. It takes `--volume`, `--secs`, `--pairs`, `--force`, `--ungroup` and `--yes` like `measure`, and it is refused with `--json`. With `--force`, music that was playing comes back between steps. Every step is saved as a measurement of the sub (see `measure --show last`). Polarity is not offered: we know of no speaker call that reads it. The window does not have it yet.

**Sharing a measurement as a picture.** `sonostune measure --show last --picture room.png` saves your newest saved measurement as a picture (name a saved .csv file instead of `last` for an older one). It shows the chart, the date and time of the measurement (in this computer's time zone), what was compared (Trueplay on against off, or the two values of another setting), how many bands really changed and how it was measured. The window has a **save as picture** button under the chart that makes the same picture. Nothing plays and no speaker is asked anything. The picture has no room name, no microphone name and no file path: a saved measurement does not keep the name of the room, so add it yourself if you want it said. The file has to end in `.png`, and a file that is already there is not replaced: pick another name or delete it first (the window's save box asks before it replaces one). The picture is drawn in the same language as the program, with the Inter font that the window carries, so accents and Greek and Cyrillic letters come out right. Scripts that need more than that (Arabic, Hindi, Chinese) show the font's empty box for now.

**Comparing two measurements.** Moved the sofa or the sub and want to know if it helped? Measure again, then run:

```
sonostune compare                      the newest measurement against the one before it
sonostune compare before.csv after.csv two files, the first one is "before"
sonostune compare --room-only          the room itself (Trueplay off) instead of what you hear now
sonostune compare --explain            also explain what the numbers mean (it does so by itself when a band is marked or couldn't be judged)
```

It prints a short sentence, like "Bass around 60 Hz is 4 dB louder, and no other band changed enough to count." A **band** is a slice of the sound, from low to high. **dB** says how loud: 6 dB is clearly audible. The **wobble** is how much a measurement differs from itself when nothing changes. A band is marked when the difference is bigger than the wobble of both measurements together (the same wobble that decides whether Trueplay changed a band). A smaller difference can still be real, we just can't tell. The summary also says how many bands were too quiet to judge, had no noise check, or were in only one of the two files. **With this many bands, one or two can be marked by chance: trust a change that shows up in neighbouring bands, or again in a new measurement.** **For a fair comparison, measure from the same seat, with the microphone at the same spot and height, both times.** Moving the microphone changes the result more than most things you would test. If one measurement was louder overall, because of the volume or where the microphone stood, that is left out so you see the room and not the knob. Comparing only reads saved files: it never plays a sound and never touches the speaker. Files from sonostune 0.1.1 work too. Every new measurement file also keeps the speaker's software version (a `# software=` line), and `compare` says so when the two files come from different versions, because the difference may come from the update and not from the room. Files saved before this have no version and open as before; nothing is said about them.

### After a software update

"Less bass after the update" is a regular complaint, so every new measurement file keeps the speaker's software version, and sonostune tells you when the speaker's software is not the one in your newest Trueplay measurement of that room.

- **In the window** one line shows: "The speaker's software changed from A to B since you last measured." **Measure again** only opens the measure box on Trueplay: nothing plays until you press play, and if you cancel the box the line is back. **Ignore this update** hides the line for that version in that room, and a newer update shows it again. If that choice can't be kept, the line stays and says why. Saving a measurement ends the line, because the new file carries the new version. The window looks again about every minute.
- **On the command line** `sonostune measure` says the same before it asks to start.
- **The version** is compared by its main part, so "98.1-83231" and "98.1-83231 (16.2)" are the same software.
- **Privacy:** reading the version is a read of the speaker's description: nothing changes, nothing plays, and only the version is kept. Each new measurement file also names the room it was measured in (its unit id, in a `# room=` line) and, on Mac and Linux, is readable by you only (mode 0600). It stays on this computer. The line only looks at measurements of the same room. Files saved before that have no room and are not used for it, so measure once more after updating sonostune to start it.
- Nothing is said when the speaker can't give its version.

### Measure more than one seat

Where you sit changes what you hear. Measure each seat on its own and give it a name:

```
sonostune measure --seat sofa     put the microphone at the sofa first
sonostune measure --seat desk     then move it and measure the next seat
sonostune seats                   the seats side by side
sonostune seats --room-only       the same, for the room itself (Trueplay off)
```

Each seat is one normal measurement, so the speaker is put back each time, and you have as long as you like to walk over: it starts when you press Enter. `seats` prints one line per seat, the sentence "The seats differ most between 125 and 200 Hz: Sofa is 5 dB louder than Desk there.", and a table of the bands where the seats differ. It uses the same wobble rule as `compare`: a difference smaller than the wobble of both measurements together is not called a difference, and the overall loudness of each seat (the volume, the distance to the speaker) is left out. Measure a seat again and the newest measurement of that name is used (capitals don't matter). A seat name is 1 to 40 characters. **Measure every seat with the same microphone**, in the same spot on the seat and at the same height. If the seats were measured with different microphones, or with different speaker software, `seats` says so, because the difference may be the microphone or an update and not the seat. **A known limit:** "differs most" is the biggest difference found over every pair of seats and every band. The more seats you add, the more chances one band has to stand out by luck, so the difference has to be a little bigger before it counts (about 1.3 times the wobble with three seats, 1.45 with four, 1 with two). It is still a pointer: measure the seat again before you move a sofa for it. Only Trueplay measurements count, seats from another room are left out, and `seats` only reads saved files: it plays nothing. The name is kept in the file as a `# seat=` line, which older versions skip. `seats` has no `--json` yet, and the window has no seat map yet.

In the window, the measure section has a "compare newest with" row: pick an older run and it is drawn next to the newest one, with the bands that really differ marked.

### A suggestion from a measurement

```
sonostune suggest          what stands out in your newest measurement and one small thing to try
sonostune suggest --try    the same, and try it now (undo takes it back)
```

**It is a suggestion, and the words say so.** It reads your newest saved measurement and the speaker's settings, then names the one part of the sound that stands out and one dial to move: "The bass is 6 dB louder than the rest of the sound around 63 Hz. This is only a suggestion: try sub 0, then measure again." It never plays a sound. It changes nothing unless you add `--try`, and then it moves that one setting by a few steps and keeps an undo step, so `sonostune undo` puts it back.

**Here's how sure it is.** The sound is read against the middle of the sound, and a part only counts when it is heard well above the room noise, stands out by more than the measurement's own wobble and by at least 3 dB, and it does so over at least half an octave (three bands in a row). A flat measurement, a noisy one, or a bump that is smaller than the wobble gives no suggestion, and the command says which. It only offers a dial your speaker has: no sub, no sub suggestion (the bass dial is used instead), and the middle of the sound has no dial, so it says so. A narrow dip or peak in the bass (under three quarters of an octave wide) is usually a room effect that is there at the seat you measured and gone a step away, so it names it and suggests moving the speaker or your seat, or measuring from another seat, instead of touching a dial. A broad dip in the low bass (below about 150 Hz) may be the microphone: laptop and phone microphones roll off there, so the sub and bass dials are left alone. A treble that falls away up to the top may be the microphone and not the room, so it leaves the dial alone. One step is about 3 dB of the difference, never more than three steps, and never past the end of the dial.

**It is a first try, not a correction, and it knows one seat.** The measurement was made at one spot, and the "wobble" it compares with is only how much two runs at that spot differ. The bass can be different a step away, so listen where you sit. Rooms are rarely flat, and a bump may be how you like it. A measurement 30 days old or more still works, but says how old it is and to measure again. Each measurement now keeps where the sub, bass and treble were. If any of them has moved since, the suggestion says so and asks you to measure again, so trying the same suggestion twice is refused and undo always reaches the original. It also only uses a measurement made in this room (the file keeps the room's unit id): one from another room, or from an earlier version that did not keep the room or the dials, is not used, and the message says to measure this room again. In the window, the suggestion shows under the chart with a **try it** button, which reads the dials again first and says "Tried it" only after the change went through. The **undo** button takes it back. When there is nothing to suggest, one quiet line says so.

---

## A blind listening test

Not sure whether loudness, Trueplay or a bit more sub really sounds better? Let the speaker decide without you knowing which is which.

```sh
sonostune blind loudness          # on against off
sonostune blind sub 0 4           # two levels of a setting: sub at 0 against +4
sonostune blind treble -2 3 --rounds 7
```

Start some music first. sonostune only changes the setting while your own music plays: it plays nothing itself, and if nothing is playing it says so and changes nothing. In each round you hear A, then B (press Enter after each), and type `a` or `b` for the one you like better, `s` if you heard no difference, `r` to hear both again or `q` to stop. Which value is A changes from round to round at random, and the names of the values stay hidden until the end. Then you see every round, the votes and the winner (a tie has none).

Trueplay, loudness, night sound and the other switches take no values. A level (bass, treble, sub, surround, height) takes two numbers. A setting your speaker doesn't have, like the sub on a bar without one, is refused before anything changes. `--rounds` takes 3 to 10 (5 by default).

**Your setting always goes back** to what it was when the test ends, when you stop it with `q` or Ctrl-C, when something fails, and after a kill or a power cut at the next start (the same note that automatic profiles keep, so `sonostune recover` says what it found). The one exception is the winner: when there is one, you are asked whether to keep it (`--keep` says yes up front), and `sonostune undo` goes back to what it was. Only one thing at a time works on a room, so this waits for a measurement or automatic profiles to finish.

`--json` works here too: the questions go to stderr and are answered on stdin, and the one line on stdout is the result (see [for scripts](#for-scripts-and-home-automation)). Use `--keep` there, because a script has no one to ask.

The window doesn't have a panel for this yet.

## Back up and put back

Updates and factory resets can wipe your setup. One file keeps what sonostune can read of it, and one command puts it back.

```bash
sonostune backup                 writes sonostune-backup.txt in this folder
sonostune backup house.txt       or a name you choose
sonostune restore house.txt      shows what would change, asks, then writes it
sonostune restore house.txt --yes   for scripts: no question
```

**What is in it:** for every room, all the settings it has (including the home theatre ones), its group, the profiles you saved, your alarms, your pinned rooms and your automatic rules. A backup never replaces a file that is already there: pick another name or delete the old one.

**What is not in it:**

- **Temporary values of an automatic rule.** If a rule is in force while you back up, the backup keeps the sound from before the rule (sonostune holds it to put back), for each setting still at the value the rule left. If you changed a setting yourself since, your value is kept. A room that is being measured at that moment is named: back up again afterwards.
- **Trueplay tuning.** It can't be written back, so it is not saved. The Trueplay switch is, for a room that is tuned. If a room needs a tuning again, run Trueplay in the Sonos app.
- **Alarm music.** An alarm keeps its time, days, volume and room. What it played is not kept, because that can hold details of your music account. Such an alarm is put back with the Sonos chime, and the preview says which ones, so you set the music again in the Sonos app.
- **Anything from your account:** no tokens, no service details.

**Restore shows first and changes nothing until you say yes.** It lists, room by room, each setting that would change, then the alarms, groups, profiles, pinned rooms and rules. Settings that are already right are not listed. In the window, **back up** asks for a folder and **restore a backup** asks for the file, then shows the same list with **put back** and **cancel**.

- **A room that is gone** (not on the network now) is skipped and named. So are its alarms.
- **A room that is another model now**, or a different speaker with the same name, is skipped and named. Rooms are matched by the id the speaker keeps through a factory reset, never by name.
- **A room that lost its sub** (or its surrounds) gets everything it has. The settings it doesn't have are named as left out.
- **Alarms that are already there** are left alone, so putting a backup back twice never rings twice. Restore never deletes an alarm you have now that the backup doesn't.
- **Some things are replaced, not added to.** Your pinned rooms and your automatic rules become the ones in the backup, and a saved profile with the same name as one in the backup is overwritten. The preview lists them first: every rule line and every value of a profile, and every setting with its old and new value, so a changed volume shows before you say yes.
- **The automatic switch is never touched:** a restore writes the rules and leaves the switch where it is. If the backup had automatic profiles on, the preview and the answer say so, and you turn them on yourself.
- **Automatic profiles in force:** a restore does not start while a room of the backup still holds a value from an automatic rule (sonostune sees this from the note it keeps, and looks again right before the first write), and the window does not start one while its automatic profiles switch is on or the sound is still being put back. While a restore preview is open or a restore runs, the switch can't be changed. Both say so: turn automatic profiles off, wait until the sound is back, then put the backup back. A rule that writes at the same time would undo the restore, or the restore would undo the rule.
- **All rooms of the backup gone or another model:** nothing is put back, not even profiles and rules. `restore` says so, names each room and ends with a failing exit code (`nothing_restored` in `--json`).
- **A room is not joined to a room that is playing** when you say yes, because joining would start sound there. It is skipped, and the answer names it with the command to join it yourself.
- **A backup of a house that was grouped** puts the groups back too: rooms join the room that led them, and a room that played alone leaves its group.

**If it stops halfway** (a speaker says no, or can't be reached, you press Ctrl-C, or sonostune itself crashes), nothing after that step is tried and what was written is put back as it was: settings, alarms, pinned rooms and rules. A setting that failed halfway is put back too, to what it was just before. If sonostune is killed outright, nothing can run: each room's sound from before is kept, so `sonostune undo --room "<room>"` puts it back. The answer lists what was written and put back, what could not be put back (a new profile can't be removed, and groups are left as they are, because joining or leaving can start sound) and what was not tried. Run `restore` again once the problem is fixed: what is already right is left alone. Each room's sound from before is also kept, so `sonostune undo` works for it too.

**The file** is plain text, so you can read it. The first line is `sonostune-backup 1` (the version) and the last line is `end`: a file that was cut short is noticed, and a file from a newer sonostune says to update. A damaged line is named by its number. Sections start with `[room]`, `[profile]`, `[alarm]`, `[pins]` and `[rules]`, with one `key = value` per line, and settings are `set vol = 33`. A key this version doesn't know is ignored. It holds each room's id and name. Don't share it or put it somewhere public.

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
...
end
```

`restore` asks a question, so `--json` refuses it unless you add `--yes` (`backup` answers). With `--json --yes` nothing is shown first: you have already said yes. A backup covers every room, so neither works with `--room`.

---

## Where your settings live

One folder holds everything we keep: the undo step, the short-lived notes about a run that is changing your speaker (`notes`, removed when it ends), your profiles, your measurements, saved room tunings, the room you picked and the rooms you pinned (`pinned.txt`, one name per line) and the rooms that `pause --all` paused and has not started again (`paused.txt`: the room, the time and a number for what played, never the music's address), and the history of what played if you turned it on (`history.txt`, and `history-on` is its switch).

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/sonostune` |
| Windows | `%APPDATA%\sonostune` |
| Linux | `~/.config/sonostune` |

Only you can read these files on Mac and Linux. A file in the folder that is far bigger than anything sonostune writes (over 64 KB for a profile, an undo step or the last room, over 1 MB for `auto.txt`) is not read: sonostune names the file and says to move it or delete it. Delete the folder to start over. The `SONOSTUNE_CONFIG` environment variable points it somewhere else. If your computer has no home folder (some servers and containers), sonostune says so and saves nothing until you set `SONOSTUNE_CONFIG`. Files you edit by hand, like profiles and `auto.txt`, can be saved in Notepad: the invisible mark it adds at the start is ignored.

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

Before the speaker is asked anything, we check the link, for `https://` links too. Only `http://` and `https://` links work. We ask the server for its headers only, and the whole check (a playlist and the stream inside it together) ends after 8 seconds, so a link that doesn't answer gives "That link didn't answer in time" and nothing is sent. A name on the internet that leads to a device on your own network or to this computer is refused, also after a redirect, because that is how a web page could make us knock on your router. Give the address or short network name of your own device directly (`http://192.168.1.20:8000/stream`, `http://nas.local/stream`) and it works. A link that opens a web page, a picture or a video is refused with a sentence that says what to look for instead (a link that ends in `.mp3`, `.aac` or `.m3u`, or the station's stream link). So is a playlist link that really gives a web page. In a playlist, a line that isn't a web link is skipped. A radio stream goes to the speaker as a radio station, with the name the station gives itself, or else the name of the site. A link that is only an HLS stream can't be played from a link, and we say so. Nothing on the speaker changes except what it plays. `--queue`, `--add`, `--shuffle`, `--timing` and `--yes` are for files and folders, and `--json` doesn't work with `play`.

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

A button a source doesn't have is refused with a sentence that says why. The TV input has no next track, and radio can't jump to a time. Everything comes from the speaker itself. No Spotify account or key is involved. The window shows the same at the top of the room: the album art, title, artist and album, where the source comes from, and a bar for how far along the track is. The card also says whether Trueplay is on, whether the room is muted and, when the speaker tells us, the sound quality of the file (for example "FLAC, 16-bit, 44.1 kHz"; nothing is shown when it doesn't say, which is common for radio and streaming services). On the TV input the same card shows the TV's sound format in big letters instead of a track, and a speaker that plays nothing shows a box with the same format and status. It has only the buttons that source supports, and clicking the bar jumps to that time. It updates at once when the speaker changes (see [Live updates](#live-updates)). Album art is only fetched from your own network, never from the internet. For Spotify the speaker has its own copy of the picture, so the window asks the speaker for it. `now` and `now --json` print the art address without its query (everything from the question mark on), so your account number never shows. The `art` field is for display only: a script can't fetch the picture from it. Art on the internet for any other source shows as a plain square.

### Pause everywhere

Leaving the house? One command pauses every room that plays, and another starts them again.

```bash
sonostune pause --all            every room that plays
sonostune resume --all           start again only what pause --all paused
```

A group is paused once, through the room that leads it. Rooms playing the TV are left alone, because a TV can't be paused. The same goes for a room that plays a line-in. They are said in the answer, and that is not a failure. `pause --all` remembers which rooms it paused, together with a number made from the source, title, artist and album, in `paused.txt` in your settings folder. That is how a later run, even from another terminal or after a restart, knows what to start. `resume --all` starts a room only when it is still paused with the same music. A room you started, changed or grouped since is left alone and forgotten, so nothing starts that you did not mean to. A room that could not be reached is kept for the next try. A pause older than a day is not resumed. If a room could not be reached or refused, the command says which and ends with a failing exit code, so a script notices. `--all` looks at every room of the house, so it can't be combined with `--room`. `--json` has fields for what happened to each room (see [For scripts](#for-scripts-and-home-automation)).

The window has **pause everywhere** at the top, next to **switch room** (on a phone, under the room's name). While some rooms wait, **resume what I paused** shows beside it, also when the rooms were paused from the command line.

### Announce something, and put the music back

Dinner is ready, or the doorbell rang. One command plays it and puts everything back.

```bash
sonostune say "Dinner is ready" --all     say it in every room
sonostune say "Dinner is ready"           say it in this room (and the group it plays with)
sonostune announce doorbell.mp3 --volume 45   play a sound file at volume 45
```

**What comes back.** Music from the queue goes back to the same track and the same place in it. A radio station starts again. TV sound comes back as TV sound. A room that was paused stays paused. Every room that heard it gets its own volume back, also when you used `--volume`. A group is never taken apart: it hears the announcement through the room that leads it, and `--all` plays once per group. If a room left its group while the announcement played, it joins again.

**Every way out.** It puts things back when the sound ends, when you press Ctrl-C, when the speaker says no, when the speaker never asks for the file (the firewall hint comes with it), when the sound runs longer than 2 minutes (it is stopped), and when something inside sonostune breaks. If a room is not back, the command says which room and what to do, and ends with a failing exit code. If something else started on a room while the announcement played (from the Sonos app, say), we stop waiting at once, leave that room alone and say so. A volume someone changed meanwhile is left as it is. It is never louder than you asked: if a room is above `--volume` and its volume can't be read or lowered, nothing plays there and the command says so.

**If sonostune is killed halfway.** A note in your settings folder keeps the volume before and what played: the address of the TV, a line-in or the queue, the track and the place in it. The next command puts back what is still ours, like after a measurement. The note never holds the speaker's own description of the music, because that can carry account details. So a radio station or a music service can't be started again from the note. The next start says what was playing and asks you to start it in the Sonos app.

**The voice.** `say` uses the voice of the computer: `say` on a Mac, the speech built into Windows (through PowerShell), and espeak-ng, espeak or flite on Linux. If none is there, we say what to install, and `announce` with a recording works anywhere. The text goes to the voice program in a file, never inside a command. A message can have 1000 characters. We have not tried the Windows and Linux voices on real computers yet. The Android app can't say a message yet; it can play a sound file once it has the command.

`--all` looks at every room, so it can't be combined with `--room`. `--json` gives `ok`, `message`, `heard`, `stopped`, `failed` and `problems` (see [For scripts](#for-scripts-and-home-automation)).

### What played: a history you can search

sonostune can keep a list of what each room played and when, also the songs a radio station played. It is off until you turn it on, and it stays on this computer. Nothing is sent anywhere and no account is needed.

```bash
sonostune history on                  start keeping it
sonostune history                     the newest 20 (--limit 50, or 0 for all)
sonostune history miles blue          only entries with every word, in any case (also: history search miles blue)
sonostune history export plays.csv    save everything to a new file for a spreadsheet
sonostune history record              keep what this room plays, until Ctrl-C
sonostune history off                 stop keeping it, at once. What was kept stays
sonostune history clear               empty it for good
```

**It only sees what plays while sonostune runs.** The window keeps it while it is open. Without the window, run `history record` in a terminal. Music that plays while neither runs is not in the list. `history record` follows one room and keeps only its own music. In a group, run it for the room that leads, or use the window, which follows the leader.

A line is kept when a room starts a new song while it plays. A pause and a resume of the same song is one line. The TV and a line-in have no song, so they are not kept. Each line holds the time, the room, the title, the artist and the album. For a radio station the album holds the station's name, and the title and artist are what the station says it plays now. A station that doesn't say keeps its name alone. We never keep the address of the music, anything from the speaker's notices or anything from your account. A title that is itself an address is dropped.

The list lives in `history.txt` in your settings folder (readable only by you on macOS and Linux), and `history-on` there is the switch. It holds at most about 1 MB, which is a few thousand songs. When it is full the oldest lines go first. `history off` takes effect at the next song, in the window and in `record` alike. The window has a **history** part at the bottom with the switch, a search box, the newest 30 matches and **Empty the history**. It asks once before it empties.

`export` writes a CSV file with the columns `time` (UTC), `room`, `source`, `title`, `artist` and `album`, newest first. It starts with a byte order mark so a spreadsheet program reads accents right. Only you can read the file on macOS and Linux. It never replaces a file that is there, and a save that fails leaves no half file behind. A title that starts with `=`, `+`, `-` or `@` gets a quote mark in front so a spreadsheet doesn't read it as a formula.

### Live updates

The window now updates at once. When the track, the volume or a setting changes, also from the Sonos app, the speaker tells sonostune and the window reads it again right away. It still checks every 10 seconds as a safety net. The first time, your Mac may ask whether sonostune may accept incoming connections. That is the speaker sending its news. Saying no is fine: the window then checks every 2 seconds like before, and may say so in the line under the controls. If you allow it later, sonostune picks live updates up again by itself within a minute. It does the same after a speaker restart, a change of Wi-Fi or when the computer wakes up. `sonostune now` always asks the speaker once and doesn't use this.

### Volume ceiling

A highest volume for a room: for the kids' room, for the neighbours, for late hours.

```bash
sonostune ceiling 40       this room never stays above 40
sonostune ceiling          the rooms that have a ceiling
sonostune ceiling off      take it away
sonostune ceiling watch    keep the ceilings until Ctrl-C
```

When anyone goes above the ceiling, from any app or the buttons on the speaker, sonostune turns the volume down to it within a couple of seconds, and says so. **It only works while sonostune runs**: with the window open (whether the automatic profiles switch is on or off), with `sonostune auto` running, or with `sonostune ceiling watch` running. When none of them runs, nothing watches, and the volume goes where it is sent. On an Android phone the same holds while the app is open: with the app closed, nothing keeps a ceiling (not the lock screen player, a tile or a clock rule). While a fade, an announcement or a soft alarm's climb has the room, the ceiling is not looked at, but those keep to it themselves. In the window, the **volume ceiling** switch and slider are under the volume slider.

It only ever turns a volume down. It reads the volume, and only when it is above the ceiling it sets it to the ceiling, never to anything else. A volume at or under the ceiling is left alone. Two of them can look at one room (the window and a `ceiling watch`) without taking turns: each sets the ceiling itself, so the room ends at the ceiling and never below it. The one case that goes the other way is a person who turns the volume down in the same few milliseconds: they get the ceiling back, not less. `ceiling watch` takes the same lock as `sonostune auto` for the room, so a second one for that room says it is already running. Turning the ceiling off sends nothing to the speaker, and a ceiling you set sends nothing either: a volume above it comes down when sonostune next looks. The ceilings are kept in `ceilings.txt` in your settings folder, with the room's unit id, its name and the number. A line you edited into something that is not a ceiling (a level of 0 or 101, say) is an error that names the line. A file that can't be read is never taken for "no ceiling": the measurement, a profile with a volume, the move, a new alarm and the putting back of a volume stop (or leave the volume where it is) and say what to do, which is to fix that line or delete the file.

In a group, each room keeps its own ceiling, whatever the group volume does. A room that has none is left alone. The others are found by asking the speakers for the rooms, so a room that is off is named once and checked again every few seconds.

Where it meets other things:

- **Rules.** A profile that sets a volume is held under the ceiling when it is written, and the volume from before comes back under it too. A rule can set a ceiling of its own, see [Switching profiles by itself](#switching-profiles-by-itself). The lower of the two counts.
- **New alarms.** An alarm made in a room with a ceiling gets at most that volume, and we say so. Alarms made in the Sonos app are not changed: if one rings above the ceiling it is turned down within a moment while sonostune runs.
- **Moving the music.** The room that gets the music gets this room's volume, but never more than its own ceiling.
- **Measuring.** A measurement plays at 5 to 40 and would raise a quiet room, so a room whose ceiling is under that is refused before any noise, with the command to turn the ceiling off.
- **`say` and `play`** play at the volume the room has, which the ceiling already holds down. They don't change the volume.

`--json` gives `{"ceilings": [{"room": "Kids", "volume": 25}]}` for `sonostune ceiling`, and refuses `ceiling watch`.

### Sleep timer

The speaker can stop the music by itself after a while.

```bash
sonostune sleep 30m      stop in 30 minutes (also 1h, 1h30m, or 90 for minutes)
sonostune sleep          how much time is left
sonostune sleep off      cancel it
```

Add `--fade` to wind the volume down before it stops: `sonostune sleep 45m --fade 5m` sets the timer for 45 minutes, then over the last 5 minutes lowers the volume, pauses the music and puts the volume back for next time. **This part needs sonostune to stay open.** The speaker's own timer is set first for the whole time, so if sonostune is closed the music still stops at the end, just without the fade. The fade has to be shorter than the timer. No fade happens, and the volume is not touched, when the timer was cancelled or changed in the Sonos app while sonostune waited, or when the music was paused by then. If this computer went to sleep while sonostune waited, it says that instead: the wait runs on a clock that stops during sleep, so the timer on the speaker no longer matches. Ctrl-C while it waits leaves the speaker's timer running and says so (`sonostune sleep off` cancels it). During the fade the rules of a fade apply: a volume you turn by hand is left alone, the room's ceiling is never passed, a speaker that says "busy" counts as playing, and after a kill the next start puts the volume back.

The longest is 23 hours and 59 minutes. Setting a new time replaces the old one. If the speaker can't set a timer for what is playing, we say so and point you to the Sonos app. In the window, the **sleep** button under the track has a menu: 15, 30, 45, 60 or 90 minutes, or Off. The time left shows beside it.

### Wake up and wind down with a fade

A fade changes the volume slowly, so music can start soft in the morning and fade away at night.

```bash
sonostune fade out 20m           get quieter over 20 minutes, then pause
sonostune fade in 10m            start quiet and get louder over 10 minutes, up to the volume the room has now
sonostune fade in 10m --to 25    the same, up to volume 25
```

The length is written like the sleep timer: 10m, 1h, 1h30m, or 90 for minutes, from 1 minute to 3 hours. A fade in is for starting quietly: it sets the volume to 0, starts the music if it is stopped, and climbs to the volume you asked for, never past it. If music is already playing, a fade in climbs from the volume it has now, and only when you ask for a louder one with `--to`. Music that plays at that volume or louder is refused, with what to do. A fade never goes above the room's volume ceiling (see `sonostune ceiling`), also when it puts the volume back. A speaker that holds the volume below the one you asked for (a volume limit) ends the fade where it can.

The speaker has no fade we can count on, so sonostune sets the volume in small steps while it runs, never more often than every 5 seconds. **Keep sonostune open until the fade is done.** That means a terminal window for the command, or the window for the **fade...** button. Close it early and the fade stops where it was; the next time sonostune starts it puts the volume back.

The volume ends up where you expect, however the fade ends:

- **Nothing plays.** A fade out on paused or stopped music says so and changes nothing.
- **Done.** A fade in stays at the volume you asked for. A fade out pauses the music and puts the volume back to what it was, so the next song is not silent. If the music will not pause, the volume stays at 0 and we say so, so a loud volume never meets music that is still playing.
- **Stopped** (Ctrl-C, or **stop the fade** in the window). The volume goes back to what it was before the fade. Stopping a fade out leaves the music playing, at the volume it had. Music that a fade in started is paused. A fade in on music that was already playing has nothing to go back to: the volume stays where the fade got to, and we say so.
- **Failed, or a bug.** Same as stopped. If the speaker does not answer, we say what the volume is and what to do.
- **You turned the volume yourself.** Before it puts anything back, the fade checks the volume is the one it left. If you changed it, the fade stops, also when you press Ctrl-C after, and leaves it where you put it.
- **Killed or a power cut.** The next start pauses music that the fade started, then puts the volume back, but only while it is still a volume the fade could have set. One you set since is left alone, and we say so. If the music will not pause, the volume stays where it is.

In the window, the **fade...** button under the track has a menu: fade out over 5, 15, 30 or 60 minutes, or fade in to the volume the room has now over the same. While music plays, the fade in choices are greyed out, with the reason on hover, because a fade in is for starting quietly. While a fade runs, the button changes to the time left and **stop the fade**. Closing the window stops the fade and puts the volume back, like Ctrl-C. The demo has no fades. `--json` prints the answer once the fade is over.

### Alarms

The speaker keeps its own alarms, so the Sonos app shows the same ones.

```bash
sonostune alarm                                  list every alarm, in every room
sonostune alarm add 07:30                        a new alarm in this room, once
sonostune alarm add 07:30 --days weekdays        also daily, weekends, once, or days like mon,wed,fri
sonostune alarm add 6:45 --volume 15             volume 1 to 100 (20 if you leave it out)
sonostune alarm add 7:00 --play "Morning radio"  wake up to a Sonos favourite, by its name or its number (see sonostune favourites)
sonostune alarm add 7:00 --volume 30 --soft 10m  start quiet and climb to 30 over 10 minutes (needs sonostune open, see below)
sonostune alarm soft                             keep sonostune open to bring soft alarms up when they ring
sonostune alarm on 14                            turn alarm 14 on (the number is in the list)
sonostune alarm off 14
sonostune alarm remove 14
```

A new alarm plays **the Sonos chime** unless you pick a favourite with `--play` (see `sonostune favourites`). Want a playlist or a web radio link? Make a favourite of it in the Sonos app first, then use that favourite: alarms only take favourites, because the speaker describes a favourite in exactly the way an alarm needs. The alarm is stored on the speaker with the favourite as the speaker listed it, so the Sonos app shows it with that favourite and the speaker plays it. We look the favourite up when you make the alarm: one that is gone, or that matches more than one name, is said before anything is made. If a favourite is removed later, the alarm keeps working as long as the speaker can still play what it points at. A favourite from a streaming service plays only while that service is signed in on the speaker; we never sign in anywhere. What the speaker keeps with a favourite can include details of your music account. They go to the speaker as they came and are never shown, logged or saved by us: the alarm list shows the name only. An alarm rings for up to an hour. To stop it, pause the speaker or run `sonostune pause`. Turning an alarm on or off changes nothing else about it, so its music, volume and schedule stay as the app set them. Alarms in other rooms are listed with the room's name.

Times are the speaker's own clock, in the 24-hour format (`07:30`). We never convert them with this computer's clock, so an alarm rings at the time you see even when the speaker is in another time zone. In the window, the **alarms** section lists them with an on/off button, **remove** (it asks once more) and a row to add one. When the speaker has favourites, the row also has a menu to pick what plays: the chime or one of the favourites (nothing else is offered). The menu follows the speaker's list, which is read again every 15 seconds, and hovering shows a long title in full.

**Soft alarms.** The speaker's alarm has a time, days, what to play and a volume, and nothing about fading in, so a soft start is done by sonostune and **only works while sonostune is open**.

- **Adding one.** `alarm add 7:00 --volume 30 --soft 10m` keeps the alarm on the speaker at a start volume you can hear: a third of the volume you asked for, at least 5, and always below it (10 for 30). It remembers that it should climb to 30 over 10 minutes. The answer says so.
- **Running it.** Leave `sonostune alarm soft` running on a computer that stays on. **If sonostune is not running, the alarm still rings and wakes you, only at the start volume (10) and not at 30.**
- **When it climbs.** The climb starts when an alarm of the room rings: its time (by the speaker's own clock) was within the last 5 minutes, today is one of its days, the music has started and the room is at that alarm's start volume. The speaker may set the alarm's volume a moment after the music starts, so it keeps looking for about 20 seconds. It climbs once a day, so music you pause and start again inside the window is left alone.
- **Alarms it knows about.** A Once alarm that the Sonos app turned off as it rang still counts, but only when sonostune saw it on shortly before. With two soft alarms in a room, the one that is ringing climbs. Soft alarms whose alarm was removed in the Sonos app are forgotten, and an alarm you turned off, removed or gave another volume in the Sonos app is left alone. `alarm remove` forgets that it was soft.
- **Music that was already playing.** If an alarm starts over music that was already playing, it still climbs, once: inside the alarm's window the room's volume went to the alarm's start volume since the last look (sonostune looks every 5 seconds), or what plays became the alarm's. If the room was already at the start volume before the window, nothing shows that the alarm rang, so it is left alone and sonostune says so. Music you start yourself at any other time, and music that already played when `alarm soft` started, is left alone.
- **Volume.** A soft alarm needs a volume of 2 or more, and a ceiling on the room lowers where it climbs to.
- **While it climbs.** The climb is a fade in (see above): a volume you turn by hand is left alone, Ctrl-C leaves it where it got to, and after a kill the next start clears the note. A loop that is running for the room (the window, `sonostune auto`, `ceiling watch`) pauses for the climb and carries on after, also when it runs in another sonostune on the same computer. The climb waits up to 8 seconds for that. A measurement or a profile held for a while does not pause: a climb that could not start for that reason says why once and is not tried again that day.
- **What is kept.** In `soft_alarms.txt` in your settings folder: the alarm's number, the room, the volume and the length, never what it plays.
- **Limits.** `alarm soft` is refused for `--json`; `alarm add --soft` takes it. The window has no soft alarms yet.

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

### Measuring with the phone's microphone (Android test build)

The room screen has the same measure button as on a computer. What differs:

- **The microphone is asked for when you tap measure,** not before. The window first says what it is for: it listens only while a measurement runs and keeps no recording. If you say no, it says what you lose (measuring, nothing else) and asks once more if you tap again. After a second no, Android will not show the question any more, so the window shows a button to the app's page in the phone's settings. Switch the microphone on there ("While using the app").
- **It names the microphone before any noise:** the phone's own, or a headset or USB microphone when one is plugged in. Plugging one in or out changes it, so look again before you start.
- **Keep sonostune on the screen.** If you press Home, switch apps or the screen goes off, the noise stops and the speaker is put back, the same as the stop button. If the phone ends the app before that finishes, the next start puts the rest back.
- **Test without a change** (next to "play the noise") plays the same noise and switches nothing. The passes should agree. The result says between which frequencies they agree well enough to trust, with this microphone and this room. A phone microphone can be less steady at the lowest bass. Nothing is saved.
- **If the speaker can't reach the phone,** the message says so: a guest network, or a router setting called client isolation or AP isolation. Put the phone and the speaker on the same Wi-Fi network.

## Share to sonostune (Android test build)

In another app, open the share menu and pick sonostune to send an audio file or a link to audio, like a radio stream.

- **Nothing plays until you say so.** The window asks which room, then asks **Play what you shared?** with the room's name in it. **choose another room** keeps what you shared waiting while you pick.
- **Links** get the same checks as a link pasted in the window. A web page, or a link from a music site like Spotify or YouTube, is refused with a sentence that says what works: an audio file, a link that ends in .mp3 or .m3u, or a station's stream link.
- **Files** are read when you say yes and played from the phone while the window is open. The limit is 100 MB. A file is held in memory and never written to disk.
- **Privacy.** The address of what you shared is kept in memory until it plays or you say no. It is not saved and not logged.
- Sharing a list of files, or a folder, is not supported yet.

## Profiles from the app icon and from an NFC tag (Android test build)

Switch the sound without opening the app.

- **The app icon.** Long-press the sonostune icon. The menu lists **Film**, **Music**, **Late**, **Party** and the profiles you saved. Pick one and it is applied to your **favourite room**, the room you used last. A short message says what happened, also when the app is closed. The list is made when the app opens and again when it leaves the screen, so a profile you just saved is on the menu once you close or leave the app. Before you have picked a room, the message says to open sonostune once.
- **An NFC tag.** In the app's profiles part, **Write a profile to an NFC tag** lists your profiles. Pick one, then hold the back of the phone against a blank tag until the app says it is done. Tap the tag later and the room switches to that profile, even when sonostune is closed. The longest link we allow needs a tag with room for about 250 bytes, and a usual profile about 90. An NTAG215 (about 500 bytes) holds any of them. An NTAG213 (about 140 bytes) holds only short room and profile names. If the tag is too small the app says so, and a locked tag is not written. A tag that already holds something else is not overwritten: the app says so, and you use a blank tag or one you wrote with sonostune. A room or profile name that is too long for a tag is refused with a message to use a shorter one. The section does not show on a phone without NFC, and says so when NFC is switched off.
- **What is on the tag.** Only the room's name and the profile's name, and a record that makes the phone open sonostune. No address, no account, nothing about the speaker.
- **What is checked.** The tag must be one sonostune wrote, the profile must exist on this phone, and the room must be one the app already knows. The speaker's address always comes from the app's own list, never from the tag. If the room does not answer, or another speaker has its address now, you get a short message and nothing changes. The phone can't prove a tag was really tapped: an app that handled a real tag could send a forged tap. So the protection is that strict check, the profile existing and the room being known. The worst a forged tap can do is apply a profile you made to a room of yours.
- Both only change settings. Nothing plays, and the change can be undone from the app like any profile.

## A widget and a quick settings tile (Android test build)

The Android test build has a home screen widget and a tile for the quick settings. Both are for your **favourite room**, which is the room you used last in the app. Pick a room in the app once and they follow it from then on.

- **The widget** shows the room's name and what plays, with **Play** or **Pause**, **Quieter** and **Louder** (one step a press, like the plus and minus in the window; **Louder** stops at the limit you set for the phone's volume keys). When the room plays the TV it also has **Night sound** and **Speech** switches, and they work like Play and Pause: a switch sends only the way its label says, and does nothing if the speaker is already that way. Rooms that don't play the TV don't show them. The button always does what its label says: if someone paused the room since the widget was drawn, **Pause** sends nothing, says so and shows how it is now. A room that plays together with another gets Play and Pause on the room that leads. Tap the text under the name to read the speaker again, and the name to open the app.
- **The tile** plays or pauses the room. It is greyed out when there is nothing to press, for example on the TV input, and says why. While a tap works it is greyed out and says so. When it can't read the room, tapping it either opens the app (no room picked yet, or another speaker has the old address) or tries again (the speaker doesn't answer).
- Both work after you closed the app. They read the speaker when you add the widget or open the quick settings, and when you tap. They never check on a timer.
- Before you have picked a room, or when the speaker has moved to another address (or another speaker has that address now), they say so, send nothing, and ask you to open sonostune once. Tapping the widget there opens the app. When the speaker just doesn't answer (it is off, or the Wi-Fi is), tapping the text under the name tries again.

## The line-in

Some speakers have a line-in, a socket for a cable (a Five or a Port, for example). `sonostune line-in` makes the room play it, and `sonostune line-in --from Shed` makes this room play what is plugged into the line-in of the Shed. The speaker with the cable keeps playing it too. In the window, **line-in...** sits next to **move music...**: it lists this room's line-in and the line-in of every other room that has one, and it is not shown at all when no room has one.

**The whole group follows.** When the room leads a group, everyone in the group plays the line-in. A room that only plays along can't switch by itself, and sonostune says which room to switch from.

Switching is what you asked for, so it is not put back afterwards. If the room switches but can't start, sonostune puts it back on what it played before, plays again when it was playing, and says what it did. A room that played its queue goes back to the same track, also when it was paused or stopped, and a paused room stays quiet. A speaker that answers slowly may still have switched, and the message says so. If even that fails, it says so and tells you to choose the source in the Sonos app. A speaker without a line-in says so and changes nothing, and a room you name with `--from` must have one too. A line-in can't be paused, and its sound can't move to another room. `auto add line-in ...` (see below) still works as a rule.

## Pinning rooms

With several rooms, put the ones you use most at the top.

```bash
sonostune pin Kitchen          Kitchen goes to the top
sonostune pin "Living Room"   and this one comes after it
sonostune rooms               pinned rooms first, in that order, then the rest from A to Z
sonostune unpin Kitchen       back to its place among the others
```

`rooms` marks the pinned ones, and the window's room picker (first run, and **Switch room**) lists them in the same order, with a **pin** button next to each room. Names don't need the right capitals. A room that is switched off or gone is not listed, but stays pinned, so it is back at its place when it returns. `sonostune unpin` works for it too, without the speaker being on. The list is the plain text file `pinned.txt` in your settings folder. Lines with odd characters in it are dropped. If that file can't be read, we list the rooms from A to Z, say so, and tell you to delete the file.

## Moving the music to another room

`sonostune move Kitchen` moves what plays in the room you control to Kitchen. The music goes on there, at the same place in the track and with the same queue. This room keeps its volume, goes quiet and plays on its own.

**Volume.** If Kitchen is louder than this room, it is turned down first, so it never joins loud. Once Kitchen has the music, it is set to this room's volume. A room that was in the group already keeps its own. A Kitchen that can't be turned down is refused, and nothing is changed.

In the window, **move music...** next to **join...** lists the other rooms.

```
sonostune --room "Living Room" move Kitchen
```

Under the hood Kitchen joins this room's group, takes over as the leader, and this room steps out. Nothing is copied, and the address of a radio station is never kept or written down.

We say no, and change nothing, when:

- **The TV or a line-in plays.** That sound can't move to another room.
- **Nothing plays.**
- **This room plays together with another room.** The music is that room's. We name the room and the command to run from there.
- **The other room is in a group of its own, is playing something, or is set to the TV or a line-in.** Moving the music there would break the group or stop what plays, and a TV or line-in sound doesn't come back by itself. Take it out of the group or stop it first.

**When something goes wrong.**

- The speakers take a moment to report the new layout. We wait up to five seconds for it.
- If the move fails half way, Kitchen is taken out again and this room keeps playing. The message says "Both rooms are as they were."
- If the layout never shows the move, we put the rooms back and say: "The move didn't go through in time, so sonostune put the rooms back. If the music moved anyway, check Kitchen first."
- If the layout can't be read, we don't guess and put nothing back. The message says the speakers didn't say whether it worked, and to look at Kitchen first, then this room, in the Sonos app.
- If putting back fails, the message says to look at Kitchen first, then this room.
- Kitchen gets its old volume back only when it is out of the group again, and two layout readings in a row say so. Until then it stays turned down, and the message says "Kitchen was turned down so it can't be louder than" this room.
- Rooms that played together with this room keep playing, now with Kitchen.

Not tested on a real speaker yet: the speaker's own hand-over of the lead.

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

On Android, while the window is open, the phone's volume keys move the speaker instead of the phone. A **limit the volume keys** switch under the slider (off by default) sets the highest level the keys can reach, so presses in a pocket do not get loud. The **-** and **+** buttons keep to it too. The speaker's own level decides, not what the window shows: if it is already at or above the limit, a press up does nothing (it never makes the speaker quieter) and says so. In a group, no room goes above the limit: the group stops where its loudest room reaches it. Going down always works, and the slider ignores the limit. With the window closed or the screen off, the keys are the media notification's job (see "Lock screen player" in `android/README.md`): they move the speaker while it plays, and keep to the same limit.

On Android 17 and newer the test build asks first whether it may reach the speakers on your home network, and says why: without it no speaker shows up. Choose **Allow**. If you say no, a box says what that costs and has a button to the app's page in the phone's settings. Android calls the switch **Nearby devices** (Permissions > Nearby devices). Switch it on, then come back: the window looks for speakers again by itself. The widget, the tile and the notification do not send anything until it is allowed, and say so. A clock rule that goes off without it shows a notification that opens the app. Older Android versions never ask.

On Android the test build also shows a media notification with the song and the play, next and previous buttons, on the lock screen too. **Privacy:** the song, the artist and the room name are readable on the lock screen without unlocking the phone, and so are the buttons. Anyone holding the phone can pause, skip or change the volume. To get rid of it, switch notifications off for sonostune in the phone's settings. **Hide player** only hides it until you open the app again. The notification, and the volume keys for the speaker, need the notification permission: the app asks when you first pick a speaker, and says why. If you say **Not now**, or say no in Android's own box, it asks once more the next time you open the app, and then not again. Without it there is no lock screen player and the volume keys stay the phone's own. The keys are the speaker's only while it plays. **Battery:** while the speaker plays and the screen is on, the phone asks it one small question every 15 seconds. With the screen off it asks once every 5 minutes, and a button press or a volume key is one request. Nothing stays awake in between, and the notification goes away after 15 minutes without music or when you press **Hide player**. A Play key that comes from a headset, a car or a Bluetooth connect only resumes the speaker if you used the app or a notification button in the last 5 minutes. On Android 8 (the oldest we build for) the lock screen's Play button cannot be told from a headset's, so it is held back the same way; the notification's own buttons always work there. This is an estimate from how often it asks, not a measurement on a phone.

## Sharing a profile

A profile can travel as a short text, for the same sound on two computers or phones, or to give a tuning to a friend with the same speakers.

```
sonostune export evening
sonostune import sonostune1:...
```

`export` prints one line that starts with `sonostune1:`. Send it in any message. `import` saves it as a profile: it never changes the speaker, you apply it with `sonostune profile <name>` like any other. If the room you used last answers within two seconds (or the one you name with `--room`), it also says which settings the profile sets there and which it leaves out because the room doesn't have them (no sub, no TV input, no Sonos Amp). It never searches the network for this, and the whole check is given up on after two seconds: with no room that answers, it saves the profile and says the room couldn't be checked. A `--room` that matches no room you have used says so. The profile keeps all of them, so another room can use the rest. It never replaces a profile you already have: use `--name` to save it under another name.

In the window, the **profiles** part has a row of names under **share a profile**: click one to copy its text, and paste someone else's into the box at the bottom, then **import**.

The text holds the name and the sound settings only: bass, treble, sub, surround and the like. It leaves out the volume, the light, the button lock and anything about your account. A text that was cut short or changed on the way is noticed, and nothing is saved from it: ask for it again and copy all of it.

## A profile for a while, then back

```
sonostune late --for 2h
sonostune profile evening --for 30m
```

`--for` works with film, music, late, party and any profile you saved. It switches to the profile now, and when the time is up it puts the sound from before back. Write the time as `30m`, `2h`, `1h30m` or a bare number of minutes. It can't be longer than 12 hours.

- **Only what is still as the profile left it goes back.** Say it turns the sub to 0 and you turn it up to +3 yourself an hour later: the sub stays at +3, and the rest comes back. The same rule as for automatic profiles and a killed run.
- **It needs sonostune to keep running.** `sonostune late --for 2h` stays in the terminal until the time is up. Ctrl-C ends it early and puts the sound back. In the window, the **profiles** part has a **for a while** row: pick a length, then a profile. It shows how much time is left and has an **end now** button. Closing the window puts the sound back first. The speaker can't keep time for us, so with sonostune closed nothing ends it. The end is by the computer's clock, not by time awake: a 2 hour hold that starts at 22:00 ends at 24:00 even if the computer slept in between, and the sound comes back as soon as it wakes.
- **If sonostune is killed or the power goes**, it leaves a note, the same note automatic profiles leave. The next start (any command, or the window) puts back what is still as the profile left it and says what it did. A note older than a day is only reported.
- **The volume ceiling holds.** A profile with a volume is capped at the room's ceiling, and a volume raised above it while the profile is on is turned down.
- **One at a time per room.** It takes the room's lock, so it won't start beside automatic profiles, a measurement or another hold for that room, and it says so. In the window, the rules' loop puts its sound back first, waits while the profile is held, and starts again after.
- **Not with `--json`**, because it keeps running until the time is up. Not in `--demo`. The phone app has no `--for` yet.

## Switching profiles by itself

Rules say which profile to use when. For example: when the TV is on between 22:00 and 07:00, use Late. Night sound and speech enhancement are part of a profile, so a rule can switch those too.

```bash
sonostune auto add tv 22:00-07:00 Late    when the TV is on, late in the evening
sonostune auto add tv Film                the rest of the time the TV is on
sonostune auto add line-in Music          when the line-in plays
sonostune auto add atmos Film             when the TV sends Dolby Atmos
sonostune auto add stereo Music           when the TV sends plain stereo
sonostune auto add any 23:00-06:00 late   at those hours, whatever plays
sonostune auto list                       the rules, in the order they are tried
sonostune auto remove 2                   remove rule 2
sonostune auto                            follow the rules; Ctrl-C ends it
```

A rule is a source (`tv`, `atmos`, `surround`, `stereo`, `music`, `line-in` or `any`), an optional time window and a profile (built in, or one you saved), or one of the group actions below. Times are 24-hour on this computer's clock. The start counts and the end doesn't, and `22:00-07:00` runs past midnight. **The first rule that fits wins**, so put the narrow ones first.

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

**The status light and the button lock.** A rule can also set the status light and lock the buttons while it is in charge. Write `+light on|off` and `+lock on|off` after the profile, or on their own. They go last, before `+regroup`, and a rule can have both.

```bash
sonostune auto add any 22:00-07:00 +light off          the light is off at night
sonostune auto add any 17:00-20:00 +lock on            the buttons are locked while the kids are up
sonostune auto add tv 22:00-07:00 Late +light off      a profile and the light together
```

When the rule ends, the light and the lock go back to what they were, the same way a profile's settings do: when no rule fits any more, when you switch automatic profiles off, when you stop sonostune, and when it fails. They are in the note for a kill or a power cut too, and the next start puts one back only while it still has the value the rule gave it. If you changed the light or the lock yourself in the meantime, it stays as you left it, and sonostune says so. Rules are tried in order and the first that fits wins, but a light or lock set by one rule stays as it is when the next rule takes over, and goes back only when no rule is in charge any more, or when you stop. A speaker that has no status light or no button lock leaves them out, and a rule that only sets them says it changed nothing. They can't go in the same rule as `+join` or `+lead`: make a second rule. In the window, the rule form shows them only for a speaker that has them.

**A volume ceiling.** A rule can also cap the volume while it fits: `+ceiling 30`, a number from 1 to 100, after the profile or on its own, before `+regroup`. "After 22:00, never above 30" is one rule. It can go with `+join` and `+lead` too.

```bash
sonostune auto add any 22:00-07:00 +ceiling 30         from 22:00 to 07:00, never above 30
sonostune auto add tv 22:00-07:00 Late +ceiling 25     a profile and a ceiling together
```

It only turns a volume down, and only while sonostune runs it: the window (the automatic profiles switch can be on or off), `sonostune auto` or `sonostune ceiling watch`. A ceiling is not tied to the first rule that fits, which is the rule that picks the profile: the lowest `+ceiling` of every rule that fits right now (and applies to the speaker) holds, whichever rule is in charge of the profile. So a `+ceiling` rule written after a `tv` rule still caps the room while the `tv` rule is in charge. When no rule with a ceiling fits any more, the cap is gone and nothing is put back: the volume stays where it is. The room's own ceiling (above) holds the whole time, and the lowest counts. A rule that only sets a ceiling changes nothing on the speaker. The phone's clock rules don't enforce it.

Rules that group run on a computer or in the window. The phone's clock rules (below) switch profiles, the status light and the button lock, and don't group.

**What it does.** It looks when the speaker says the source changed (see [Live updates](#live-updates)) and once a minute for the time windows. When the rule in charge changes, it applies that profile and keeps the sound from before the first switch. The switch can be undone with the normal undo. When the source goes away (the TV turns off, the music stops) and no rule fits for 90 seconds, it puts back what the switches changed. The wait is so a paused film doesn't flip the sound back and forth. If you turn the switch off or remove the rule that is on, the sound goes back at once. It leaves the rest alone: a volume you set with the remote stays, and so does any setting you changed by hand while a rule was on.

**The TV counts as on** when the speaker is on its TV input and the TV is sending sound. A soundbar stays on its TV input all day, so the input alone says nothing.

**It doesn't fight you.** If you change a setting a rule set, it won't set it again until the source or the rule changes. A setting you changed by hand stays as you left it when the sound goes back, unless a later rule sets the same thing.

**Rules that follow the sound format.** `atmos`, `surround` and `stereo` are `tv` rules that also look at what the TV sends: `atmos` is Dolby Atmos, `surround` is five channels or more without Atmos (Dolby 5.1 or 7.1, DTS, multichannel PCM) and `stereo` is two channels. A format we don't know matches none of them. "When Dolby Atmos, use Film; when stereo, use Music" is two rules. A film that drops to stereo for a moment does not flip the profile back and forth: the rule in charge keeps it until the format has been away for 90 seconds, the same wait as for a source that goes away. Then the next rule fits, or the sound goes back as it was. They can set a profile, `+lead`, `+light` and `+lock` like a `tv` rule, but not `+join` (a room that joins a group loses the TV sound) or `+regroup`.

**Only what the speaker has.** A `tv`, `atmos`, `surround` or `stereo` rule on a speaker without a TV input, or a `line-in` rule on one without line-in, is shown as never firing and is skipped. The window only offers sources the speaker has.

**One at a time per room.** Only one sonostune on this computer runs the rules for a room. A second one says "Another sonostune is already looking after <room>: it runs automatic profiles, or its window keeps a volume ceiling. Close it, then try again." and doesn't start. In the window that means its own switch shows as off and says why; the switch saved in `auto.txt` is left alone, so the sonostune that is running keeps going. Press the switch to try again. The operating system holds the lock while sonostune runs and lets go of it when sonostune ends, however it ends, so nothing is left behind. The lock may not work on a network drive, so keep the settings folder on this computer.

**Fades, announcements and soft alarms.** A fade (the window's fade button, `fade`, `sleep --fade`), an announcement and the climb of a soft alarm each need the room to themselves, and the loops above hold it for as long as they run. So a loop pauses while one of them runs:

- **It steps aside.** When a fade or an announcement starts, the loop stops looking at the room, waits, and carries on when it is over. This works for a job in the same sonostune and for one in another sonostune on the same computer. The job waits up to 8 seconds for the loop to answer. In the window, a loop that was turned away for a moment while a fade or an announcement runs quietly tries again every few seconds, and starts by itself once the room is free.
- **Nothing is put back first.** The sound the rules switched stays as it is, so it is where the fade or the announcement starts from. The rules and the ceilings are not looked at meanwhile.
- **Two notes.** The job keeps its own note, separate from the loop's, so the loop's note stays on disk the whole time. If the job is killed, the loop puts back what the job changed when it gets the room back, and any sonostune that starts later does the same: the job's change first, then the loop's.
- **Stopping the loop meanwhile.** It waits up to 40 seconds for the job (the terminal says so). If the job is still going, nothing is written over it: the loop's note stays, and the sound is put back the next time sonostune starts or with `sonostune recover`.
- **What does not pause.** A measurement and a profile held for a while (`--for`) keep the room: a fade or announcement then says the room is busy. While a loop is paused for a job, nothing else can take the room either. A measurement, a hold, a second `auto` or `recover --forget` is told the room is busy, so the loop's note is never taken for a dead run's.

**While you measure,** automatic profiles stay out. When you press "play the noise", the window first stops its own loop, which puts the sound back, and only then does the measurement start. The window starts the loop again afterwards if the switch is on. `sonostune measure` and the window both take the room's lock, so a measurement won't start while another sonostune runs the rules for that room, and the rules can't start during it. If something can't be put back (the speaker doesn't answer), it is kept and tried again every few seconds, and a new switch keeps the same "before" sound.

**It only works while sonostune runs.** `sonostune auto` runs in the terminal and prints each switch. The sound is put back as it was before the first switch when you press Ctrl-C, when the terminal is closed (the stop signals SIGTERM and SIGHUP), when you close the window or switch room, when it hits an error, and when a bug makes it panic. When sonostune is killed hard (`kill -9`, a crash of the whole program) or the power goes, the sound can't be put back at that moment. The loop keeps a note of the sound from before the first switch, so the next start puts back what still has the value the loop left in it, before it switches anything new, and says what it did. A setting you changed by hand in the meantime is left alone. `sonostune undo` still works as before. In the window, the **automatic profiles** section lists the rules, adds and removes them, and has an on/off switch for the whole thing. The switch starts off, and while it is off nothing runs and nothing is said. Each switch shows in the line under the controls. The command line ignores that switch.

**Where the rules live.** In `auto.txt` in your settings folder, one rule per line, written the same way as on the command line. `switch on` or `switch off` is the window's switch, and `#` starts a comment. A line sonostune can't read is kept as it is, and `auto list` points it out.

```text
switch on
tv 22:00-07:00 Late
tv Film
```

### On an Android phone, with the app closed

A rule with a time and no source (`any 21:00-23:00 Late`, or `any 22:00-07:00 +light off`) is a **clock rule**. On the Android test build it runs with the app closed: Android wakes sonostune at 21:00, the profile goes on, and at 23:00 the sound is put back, with the same note as above, so a phone that is switched off or killed in between is put right the next time the app opens. The room screen has a **Clock rules** part to add and remove them. **A volume ceiling is not kept with the app closed**, and a clock rule does not cap its profile's volume under the room's ceiling: the ceiling only works while the app is open.

- **This works while the phone is at home.** The phone has to reach the speaker on your Wi-Fi. A computer running `sonostune auto` is the other way: it also follows the TV and music.
- **Only the speaker you used last.** The rules go to the room the app remembers.
- **Alarms & reminders.** The first clock rule asks for this access, and says why first. Without it the rules still run, but up to an hour late, and the screen says so.
- **A profile that could not be put back** (the speaker was out of reach when the rule ended) is tried again every quarter of an hour for four hours, and the window puts it back when you open it. Taking a rule out while its profile is on puts the sound back at once.
- **A rule that was missed is never applied late by itself.** If the speaker could not be reached at 21:00, or another sonostune had the room, the app keeps a note. The next time you open it, it lists what was missed, and you choose **apply now** (only while that rule is still in charge) or **skip**.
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

With `--demo` every answer also has `"demo": true`, right after the version, so a script can never take it for a real speaker.

`pause --all` and `resume --all` answer with `ok`, `message` and one list per outcome: `paused`, `resumed`, `left` (each `{"room": ..., "reason": "tv"}` or `"no_pause"`), `forgotten` (rooms someone changed since, so they were not started) and `failed` (a sentence each). `ok` is false and the exit code is 1 when `failed` is not empty. Rooms in `left` are not failures:

```json
{"version":1,"ok":true,"message":"Paused Kitchen.\nLeft alone, because a TV can't be paused: Den.","paused":["Kitchen"],"resumed":[],"left":[{"room":"Den","reason":"tv"}],"forgotten":[],"failed":[]}
```

`say` and `announce` answer with `ok`, `message`, `heard` (the rooms that heard it), `stopped` (Ctrl-C or a stop came before it ended), `failed` (a sentence for each room where it did not play) and `problems` (a sentence for each thing that is not back). `ok` is false and the exit code is 1 when either list has something in it.

`alarm` answers with `alarms` (each with `id`, `enabled`, `time`, `days`, `volume`, `plays`, `room` and `this_room`) and `unreadable`. `days` and `plays` are words for a person and follow the language, so don't test them in a script. Use the fixed words next to them: `recurrence` is `once`, `daily`, `weekdays`, `weekends`, `days` (some days) or `own` (a schedule only the Sonos app makes), `on_days` lists the days as `mon` to `sun` (empty for `once` and `own`), and `source` is `chime`, `named`, `unnamed` or `chosen`.

**A doorbell.** Any script that runs when the bell is pressed can call `announce`. This one rings in every room at volume 45, and writes a line when something did not come back:

```bash
#!/bin/sh
# doorbell.sh: run it from your home automation when the bell is pressed
out=$(sonostune announce /home/me/doorbell.mp3 --all --volume 45 --json) || echo "doorbell: $out" >&2
```

The music, the TV and the volumes are back when the script ends. Leave out `--all` to ring only in the room you picked with `use`. If `sonostune auto`, `ceiling watch` or the window runs on the same computer, the script asks it for the room: it pauses for the length of the announcement, carries on after, and keeps what it switched (the profile of a rule stays on). The script waits up to 8 seconds for that. A measurement or a profile held for a while does not pause, and the script then says the room is busy and plays nothing: the `|| echo` line above is how you find out, and the script can try again.

`history` answers with `enabled`, `kept` (how many entries are kept), `matching` (how many match the words asked for) and `entries`, newest first, each with `at` (seconds since 1970), `time` (UTC text), `room`, `source` (`queue`, `spotify`, `radio`, `file` or `stream`), `title`, `artist` and `album` (the station's name for radio). `history on`, `off`, `clear` and `export` answer with `ok` and `message`.

`blind` answers with `setting` (the key, like `loudness`), `first` and `second` (the two values compared), `was` (what the setting was before, and is again unless `kept`), `rounds` (each with `round`, `a`, `b`, `answer` as `a`, `b` or `same`, and `preferred`, null for `same`), `tally` (`first`, `second` and `same` are counts), `winner` (null for a tie or a test that was stopped), `stopped` and `kept`. A switch's values are `true` and `false`, a level's are numbers. The questions go to stderr and the answers are read from stdin, so only the result is on stdout. Pass `--keep` to keep a winner.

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
| `nothing_restored` | `restore` read the backup, but none of its rooms can be used, so nothing was put back. The message names each room and says what to do |
| `nothing_to_undo` | This room has no undo step |
| `nothing_playing` | `blind` needs your music to be playing, and nothing is |
| `undo_unreadable` | The undo file for this room can't be read |
| `speaker_said_no` | The speaker or a music server refused the request |
| `upnp_off` | The speaker was found, but its UPnP switch in the Sonos app is off. See [the UPnP switch](#if-the-speaker-is-found-but-sonostune-says-upnp-is-off) |
| `usage` | The command line can't be read (exit code 2), or `--json` was given no command |
| `not_for_json` | `--json` with a command that has no JSON answer |
| `bug` | sonostune stopped because of a bug |
| `failed` | Anything else |

`--json` works with the commands that answer once. It refuses `play`, `restore`, `watch`, `check --watch`, `ceiling watch`, `serve`, `paths`, `recover`, `history record`, `tuning`, `measure`, `sub-helper`, `spectrum`, `auto`, `alarm soft`, `window`, `--for`, `library play`, `library add`, `queue play`, `queue remove`, `queue move`, `queue clear` and `queue save`, because they keep running, ask questions or change what plays. Those stay plain text, and the refusal comes in the same error shape (`code` is `not_for_json`). A test keeps this list and the refusal in the program the same. The one command that keeps running and still takes `--json` is `events`, which prints a line for each change (see [A stream of changes](#a-stream-of-changes)).

**Commands that keep running.** `watch`, `check --watch`, `events`, `history record`, `serve`, `auto` on its own, the window, and `play` with a file, a folder, a playlist file or `--queue` / `--add` stay running while they serve the music (press Ctrl-C to stop). `measure`, `say` and `spectrum` run for a while and then end by themselves. `play` with a web link, `--favourite` or `--playlist` gives the speaker the job and returns at once. In a script, start the ones that keep running in the background.

### A stream of changes

`sonostune events` stays running and prints one line for each change on the speaker, until you press Ctrl-C. With `--json` each line is one JSON object, for a status bar or home automation:

```
$ sonostune --room Living --json events
{"version":1,"event":"volume","volume":34,"room":"Living","at":1796718000,"initial":false}
{"version":1,"event":"track","title":"Song","artist":"Band","album":null,"room":"Living","at":1796718012,"initial":false}
```

Without `--json` you get one short sentence per change, with how long it has been since you started. It prints nothing for what is true when it starts, unless you add `--initial`: then it first prints the current value of every kind (one line each, `"initial": true`), and after that only changes. Without it, ask `status` or `now` for how things are. It only reads. Nothing on the speaker changes, and it opens no port beyond the one [live updates](#live-updates) already use. When the speaker's notices can't reach this computer it checks every 2 seconds instead and says so on stderr, so the lines still come, a little later. Ctrl-C tells the speaker we are done and ends it (more under "How it ends" below).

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

**Questions and exit codes.** A command that asks (replacing the queue, removing tracks) needs a person at the keyboard. With no terminal, as in a script or cron, it stops with `needs_yes` and exit code 1 instead of waiting; add `--yes` (or `-y`) to go ahead without asking. sonostune doesn't read answers from a pipe, so `yes | sonostune ...` doesn't work. Answering no at a terminal is not an error: it says "Nothing changed." and exits 0. A profile or an undo that only partly worked exits 1 and says what failed.

**Rooms and the default speaker.** `--room` is for the one command: it doesn't change the speaker sonostune uses next time, unless none was chosen yet. `sonostune use` does change it. If two rooms have the same name, a name isn't enough: `--room` takes the address or the id instead (`rooms` shows both, as `address` and `uuid` in JSON). Undo is kept for each room on its own. Text from the speaker is cleaned of control characters, as in the plain output. An empty title or a thing the speaker doesn't have is `null`, never an empty string or a missing key.

| Command | What you get |
| --- | --- |
| `check` | `sonostune`, `system`, `speakers` (`number`, `room`, `model`, `software`, `address` masked, `control`: `answers`, `upnp_off` or `no_answer`, `reaches_us`: `yes`, `no`, `failed` or `not_checked`, `stereo_pair`, `sub`, `surrounds`, `grouped_with`), `tried` (only when no speaker was found: `searched_from`, `connections_known`, `vpn_may_be_on`, `search_failed`, `sonos_answered`) and `text` (the same report as plain text) |
| `rooms` | `rooms`: a list of `room`, `address`, `uuid`, `in_use`, `pinned`, pinned rooms first |
| `status` | `room`, `address`, `volume`, `muted`, `bass`, `treble`, `sub`, `surround`, `height`, `loudness`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_input`, `atmos_why`, `transport`, `now_playing` |
| `volume`, `sub`, `speech`, ... (no value) | `setting`, `available`, `value`, `message`. For `volume` in a group of rooms also `group_volume` and `rooms`: a list of `room`, `uuid`, `volume` |
| `now` | `room`, `address`, `source`, `state`, `title`, `artist`, `album`, `position_s`, `duration_s`, `controls`, `art` |
| `profiles` | `profiles`: a list of `name`, `saved`, `about` |
| `export` | `ok` and `message`: the profile as one line of text, starting with `sonostune1:` |
| `import` | `ok` and `message`: what was saved, what it sets and what the room leaves out (or that the room couldn't be checked). Errors use the usual shape: a damaged text is `failed` with a message that says to copy it again |
| `favourites`, `playlists` | a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `service` |
| `library` | `servers`: a list of `number`, `name`, `address`, `id` |
| `library SERVER [PATH]` | `server`, `folder` (`id`, `title`; null for one song), `items`: a list of `number`, `id`, `title`, `kind`, `artist`, `album`, `track_number`, `duration_s`, `count`, and `total`, `skipped`, `truncated` |
| `queue` | `room` (the leader when grouped), `update_id`, `current`, and `tracks`: a list of `number`, `title`, `artist`, `album`, `duration_s` |
| `alarm`, `alarm list` | `alarms`: a list of `id`, `enabled`, `time`, `days`, `volume`, `plays`, `room`, `this_room`, and `unreadable` |
| `auto list` | `rules`: a list of `number`, `when` (`tv`, `atmos`, `surround`, `stereo`, `music`, `line-in` or `any`), `between`, `action` (`profile`, `join`, `lead` or `nothing`), `profile` (null for a rule that groups, or one that only sets the light or the lock), `rooms`, `regroup`, `light` and `lock` (true, false, or null when the rule leaves it alone), `description`, `never_fires`, and `unreadable_lines`. It doesn't search for speakers. `never_fires` is filled in only when it can ask the speaker you used last (or the address you gave with `--room`) and that speaker answers; otherwise it is `null` |
| `sleep` (no time) | `active`, `seconds_left` |
| `suggest` | `result`, `message`, `measured_at`, `age_days`, `note`, `setting`, `from`, `to`, `hz`, `from_hz`, `to_hz`, `db`, `wobble_db`, `tried`, `tried_message` |
| `compare` | `compared`, `before`, `after`, `before_volume`, `after_volume`, `summary`, `note`, `overall_db`, `level_corrected`, `bands_judged`, `bands_too_quiet`, `bands_without_wobble`, `bands_in_one_file`, `bands`, `skipped_files`, and `before_software`, `after_software` and `software_note` (null when a file has no version, or both are the same) |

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
{"version":1,"compared":"trueplay_on","before":"trueplay-1.csv","after":"trueplay-2.csv","before_volume":12,"after_volume":12,"summary":"Bass around 63 Hz is 4 dB louder, and no other band changed enough to count.","note":null,"before_software":null,"after_software":null,"software_note":null,"overall_db":0.0,"level_corrected":true,"bands_judged":6,"bands_too_quiet":0,"bands_without_wobble":0,"bands_in_one_file":0,"bands":[{"hz":63.0,"before_db":0.0,"after_db":4.0,"diff_db":4.0,"wobble_db":0.71,"changed":true}],"skipped_files":[]}
```

**What the fields mean**

- **Units are in the name** where there is one: `position_s`, `duration_s`, `seconds_left` are whole seconds, `_db` is decibels (two decimals), `hz` is hertz. `volume` is 0 to 100. `bass`, `treble`, `sub`, `surround`, `height` are the same steps the commands take (`bass` and `treble` -10 to 10, `sub` and `surround` -15 to 15, `height` -10 to 10). `music_surround` is -15 to 15, `audio_delay` is 0 to 5 steps (not milliseconds) and `sub_crossover_hz` is 50 to 110.
- **`status`** has null for what this speaker doesn't have: no sub means `"sub": null`. The same goes for the home theatre extras (`surrounds_on`, `music_surround_mode`, `music_surround`, `audio_delay`, `sub_crossover_hz`): null when the speaker doesn't have the hardware, and also when it gave a number Sonos doesn't allow. `trueplay` is `on`, `off` or `not_tuned`. `speech_enhancement` is `off`, `low`, `med`, `high` or `max`. `transport` is `playing`, `paused`, `stopped` or `starting`. `tv_input.family` is `atmos`, `dolby`, `pcm`, `silent` or `other`. `atmos_why` is null unless the speaker plays Atmos and the TV sends a lesser format. Then it is `{"summary": "...", "causes": ["..."]}`: one sentence and the things to check, in the language of the program.
- **A single setting** is `available: false` with the reason in `message` when the speaker doesn't have it (no sub, no TV input). `value` is a number, `true` or `false`, or a word for speech enhancement. It is null when the speaker doesn't say. The names are `volume`, `bass`, `treble`, `loudness`, `sub`, `surround`, `height`, `night_sound`, `speech_enhancement`, `surrounds_on`, `music_surround_mode` (`ambient` or `full`), `music_surround`, `audio_delay`, `sub_crossover_hz`, `status_light`, `touch_lock`, `trueplay`, `tv_volume`.
- **`now`**: `source` is `tv`, `line_in`, `queue`, `spotify`, `radio`, `file`, `stream`, `other_room` or `nothing`. `state` is `playing`, `paused`, `stopped` or `starting`. `controls` says which of `pause`, `next`, `previous`, `seek` this source allows. A radio station has no `duration_s`.
- **`queue`**: `number` is what `queue play` takes. `current` is the number of the track playing from the queue, null when something else plays. `update_id` is the speaker's number for this state of the queue. `duration_s` is null when the speaker doesn't say.
- **`library`**: `number` is what `library` takes for the server and for a step in a path. `kind` is `album`, `artist`, `playlist`, `genre`, `folder` or `song`; `id` is what `--id` takes. `skipped` counts video and pictures that were left out, `elsewhere` songs left out for an address on another machine, `truncated` is true when the folder holds more than the 2000 things we read. Playing (`--play`, `--add`) has no JSON answer. In scripts use the server's name, not its number: numbers follow the order of the list, which changes when a server is switched off.
- **Alarm times** are the speaker's own clock, as in the Sonos app. `number` in `favourites` and `playlists` is what `play --favourite` takes.
- **`suggest`**: `result` is one of `try`, `flat`, `noisy`, `no_setting`, `at_limit`, `changed`, `old_file`, `room_dip`, `room_peak`, `rolloff` or `low_rolloff` (fixed words), and `message` is the sentence for a person. The fields about the step (`setting`, `from`, `to`, `hz`, `from_hz`, `to_hz`, `db`, `wobble_db`) are null unless `result` is `try`. `db` is positive when that part is louder than the rest. `tried` is true only when `--try` was given and the step was taken, and `tried_message` then says how to undo it. Only in builds with the measuring feature.
- **`compare`**: a band is `changed` only when its difference is bigger than the measurements' own wobble. `wobble_db` is null when a file has no wobble to judge by, and `overall_db` when the overall level couldn't be worked out. `compared` is `trueplay_on` or `room_only` (with `--room-only`). `before_software` and `after_software` are the software versions the two files were measured at, and `software_note` is a sentence when they differ; all three are null when a file has no version. `compare` is only in builds with the measuring feature, like the plain command.

## Roadmap and known limitations

**Done**

- **Grouped rooms.** We won't measure a room that is grouped with other rooms unless you add `--ungroup` (or tick the box in the window), and say so ([#1](https://github.com/nijkampr/sonostune/issues/1)). The room leaves its group for the measurement and the group is put back afterwards ([#29](https://github.com/nijkampr/sonostune/issues/29)).
- **Folders and playlists.** `play` takes a folder or an `.m3u` / `.m3u8` file, with `--shuffle`, in the command line and the window ([#2](https://github.com/nijkampr/sonostune/issues/2)).
- **Pause everywhere.** `pause --all` and `resume --all`, and a button in the window ([#136](https://github.com/nijkampr/sonostune/issues/136)).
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
- **Alarms.** List, add, turn on or off and remove the speaker's alarms, from the command line and the window ([#44](https://github.com/nijkampr/sonostune/issues/44)). New alarms play the Sonos chime, or a Sonos favourite you pick ([#133](https://github.com/nijkampr/sonostune/issues/133)).
- **Save the room tuning.** `tuning save` keeps a read-only copy of what the speaker reports, and `tuning show` reads it back ([#52](https://github.com/nijkampr/sonostune/issues/52)). Sending a copy back is not built into the commands yet.
- **Web radio and audio links.** `play` takes an `http://` or `https://` link to a radio stream, a playlist (`.m3u`, `.m3u8`, `.pls`) or an audio file, in the command line and the window ([#48](https://github.com/nijkampr/sonostune/issues/48)).
- **A stream of changes for scripts.** `sonostune events --json` prints a line for each change of volume, mute, play state, track, source, group and TV audio format, from the same live updates the window uses ([#143](https://github.com/nijkampr/sonostune/issues/143)). See [A stream of changes](#a-stream-of-changes).
- **Output for scripts.** `--json` on the commands that show or change something once, with documented field names and errors in JSON too ([#47](https://github.com/nijkampr/sonostune/issues/47)). See [For scripts and home automation](#for-scripts-and-home-automation).
- **Music from a NAS or media server.** Browse a music server on your network and put an album or a song on the speaker, from the command line and the window, with nothing to sign in to ([#46](https://github.com/nijkampr/sonostune/issues/46)).
- **Pin rooms.** `sonostune pin Kitchen` puts a room at the top of the list, in the order you pinned them; the rest follow from A to Z. `unpin` takes it off. The window's room picker has a **pin** button next to each room, and `--json rooms` has a `pinned` field ([#49](https://github.com/nijkampr/sonostune/issues/49)). A pinned room that is switched off stays pinned and shows up again when it is back.
- **Put the speaker back after a kill.** A measurement or an automatic switch keeps a note of what the speaker had. If sonostune is killed or the power goes, the next start puts back what still looks like ours, leaves what you changed since, and says what it found ([#80](https://github.com/nijkampr/sonostune/issues/80)). The phone app gets the same rules later.
- **Measure what any setting changes.** `sonostune measure --setting loudness`, or `--setting sub --values 0,4` for two levels of a setting, and a setting picker in the window ([#85](https://github.com/nijkampr/sonostune/issues/85)). The setting goes back in every case, also after a kill.
- **Safer on the network.** The file server only answers the speaker, with one time limit for each request. Searching uses every network connection and only trusts addresses on your own network. Album art only comes from the speaker. An answer that is cut off is an error, and the "can't find a speaker" message has Mac, Windows and Linux steps ([#72](https://github.com/nijkampr/sonostune/issues/72)).
- **Say so when UPnP is switched off.** A speaker that is found but has the UPnP switch off gets its own message in the window and on the command line, with its own `upnp_off` code in `--json`. The README explains the switch and what Sonos advises ([#81](https://github.com/nijkampr/sonostune/issues/81)).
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
- **Back up the whole system and put it back.** `backup` and `restore` ([#122](https://github.com/nijkampr/sonostune/issues/122)).
- **Share a profile.** `export` and `import` turn a profile into a short text ([#146](https://github.com/nijkampr/sonostune/issues/146)).
- **Rules.** Rules can group rooms ([#91](https://github.com/nijkampr/sonostune/issues/91)), follow the sound format of the TV ([#123](https://github.com/nijkampr/sonostune/issues/123)) and switch the status light and the button lock ([#137](https://github.com/nijkampr/sonostune/issues/137)).
- **Move the music to another room.** `move Kitchen` ([#135](https://github.com/nijkampr/sonostune/issues/135)).
- **Check my system.** A report you can copy, and `check --watch` for speakers that drop off ([#86](https://github.com/nijkampr/sonostune/issues/86), [#140](https://github.com/nijkampr/sonostune/issues/140)).
- **Try it without a speaker.** `--demo` and a button in the window ([#142](https://github.com/nijkampr/sonostune/issues/142)).
- **More home theatre settings.** Surround speakers, music at the back, delay and crossover ([#87](https://github.com/nijkampr/sonostune/issues/87)).
- **Why is there no Atmos?** The window and `status --why` say what to check ([#141](https://github.com/nijkampr/sonostune/issues/141)).
- **Group rooms and fast volume.** The window remembers every room ([#36](https://github.com/nijkampr/sonostune/issues/36)), keeps up with a fast drag ([#37](https://github.com/nijkampr/sonostune/issues/37)) and has a layout for a phone ([#34](https://github.com/nijkampr/sonostune/issues/34)).
- **Messages that can be translated.** Every text comes from one language file; only English exists so far ([#96](https://github.com/nijkampr/sonostune/issues/96)).
- **Safer files and links.** Files are private and capped, and a web link can't lead to your own network ([#74](https://github.com/nijkampr/sonostune/issues/74)).
- **A start that fits on Windows.** More stack for the program at start ([#155](https://github.com/nijkampr/sonostune/issues/155)).
- **Old Shoutcast stations.** Radio stations that answer in the old Shoutcast way play ([#65](https://github.com/nijkampr/sonostune/issues/65)).
- **An Android test build.** It finds speakers, shows a lock screen player, has a widget and a tile, runs clock rules, applies profiles from the app icon and from NFC tags, takes shared audio and measures with the phone's microphone ([#35](https://github.com/nijkampr/sonostune/issues/35), [#38](https://github.com/nijkampr/sonostune/issues/38), [#39](https://github.com/nijkampr/sonostune/issues/39), [#40](https://github.com/nijkampr/sonostune/issues/40), [#41](https://github.com/nijkampr/sonostune/issues/41), [#43](https://github.com/nijkampr/sonostune/issues/43), [#88](https://github.com/nijkampr/sonostune/issues/88), [#89](https://github.com/nijkampr/sonostune/issues/89), [#145](https://github.com/nijkampr/sonostune/issues/145)). There is no phone app to install yet.

**Next**

- **Phase two: our own room tuning, favourites and streaming search** ([#51](https://github.com/nijkampr/sonostune/issues/51)). `tuning save` only reads and keeps what the speaker reports today. The next step is to learn from real files what they hold.
- **An Android app you can install** ([#5](https://github.com/nijkampr/sonostune/issues/5)). The test build does a lot already (see Done), but there is still no phone app to install: it is for trying things out (see `android/README.md`). No iPhone version: Apple charges a yearly fee for that.
- **A small remote in the tray or menu bar, and the media keys** ([#144](https://github.com/nijkampr/sonostune/issues/144)).
- **Battery level for Move and Roam** ([#139](https://github.com/nijkampr/sonostune/issues/139)).
- **Front left and right speakers** ([#92](https://github.com/nijkampr/sonostune/issues/92)). Research first, to see what the speaker lets us read and set.
- **A signed Android release file** on GitHub Releases ([#42](https://github.com/nijkampr/sonostune/issues/42)), and a spike on a GameActivity build and TalkBack ([#33](https://github.com/nijkampr/sonostune/issues/33)).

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

A release is a tag `vX.Y.Z` on a commit that is on `main`. The version in `Cargo.toml` must be `X.Y.Z`, and `CHANGELOG.md` must have a `## X.Y.Z` section: the release stops before it builds anything if the tag and the version differ, if the section is missing or empty, or if the tag is not on `main`. Then `.github/workflows/release.yml` builds the Mac app (one app for both kinds of Mac, signed only ad hoc), the Windows zip and the Linux tarball, and publishes them with `SHA256SUMS.txt`, a signed proof of where they were built, and the changelog section as the release notes. `AGENTS.md` has the steps.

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
