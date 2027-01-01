# Troubleshooting

Start with `sonostune check`. It only reads, and it shows what we tried and what to look at next.

## The firewall

Playing a file from your computer, live updates and some other things need the speaker to reach back to your computer. If your firewall asks, allow sonostune on your home (private) network. On Windows the question pops up the first time, in a Windows Defender Firewall window: tick **Private networks** and click **Allow access**. On a Mac, open **System Settings > Network > Firewall**, click **Options**, and make sure sonostune is on the list with **Allow incoming connections**. On Linux with `ufw` or another firewall, allow incoming connections from your home network. If a file starts and then the speaker stays quiet, the firewall is the first thing to check.

## If sonostune can't find your speaker

- Run [`sonostune check`](#check-my-system-and-copy-a-report). It shows what we tried and what to look at next.
- Check the speaker is on, and that this computer is on the same Wi-Fi or cable network. A guest network or a VPN keeps them apart.
- On a Mac, check the privacy permission: System Settings > Privacy & Security > Local Network must allow sonostune (or the terminal app you started it from).
- Check your firewall. On Windows, choose **Allow** when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall.
- Give the address yourself: `sonostune --room 192.168.1.20 status`. The Sonos app shows it under Settings > System > About My System. If you named a room and the search misses it, sonostune also tries the address it used last time.
- sonostune searches on every network connection of this computer, so a VPN or a virtual network doesn't hide the speaker. It only talks to addresses on your own network.
- If you play a file and the speaker doesn't ask for it within 6 seconds, sonostune says so and points to the firewall. The speaker fetches the file from this computer, so the firewall has to let it in.

## If the speaker is found but sonostune says UPnP is off

**What it is.** UPnP is how programs on your home network talk to a Sonos speaker. sonostune uses it for everything: volume, sound settings, playing files, live updates. The Sonos app has a switch for it: **Account > Privacy & Security > UPnP**.

**What Sonos advises.** Sonos security advisory [SSA-2025-0002](https://www.sonos.com/en-us/security-advisory-2025-0002) (25 August 2025) tells owners to switch UPnP off, because anything on your network can then send the speaker commands. Switching it off is the safer choice. It also means apps that control the speaker over your own network, like sonostune, stop working.

**What happens with it off.** The speaker still shows up and still says who it is, but it turns away every command and every request for live updates (HTTP 403, with nothing in it). sonostune says so in those words: the speaker was found, its UPnP setting is off, and where to switch it on. It never says "no speaker found" for this. In scripts the error `code` is `upnp_off`. In the window, live updates fall back to reading every few seconds and say why, and ask again once a minute.

**What to do.** Switch UPnP on in the Sonos app, use sonostune, and switch it off again afterwards if you prefer. That choice is yours. sonostune never changes the switch, and can't: it has no way in while it is off.

## Check my system, and copy a report

Not sure what is wrong? Run `sonostune check`, or choose **check my system** in the window (the problem page and the room list have it). It looks at your network and lists every speaker it sees:

- the room name, model and software version
- how it is set up: a stereo pair, a sub, surround speakers, the rooms it plays together with (only what applies is shown)
- **which speaker plays which channel**, for a room with more than one speaker: the front (a bar, or the left or right of a stereo pair), the left and right rear speakers and each Sub, with the model of each. Each speaker is asked at the address the room's layout gives it (a Sub or a rear speaker does not come up in the search), and a slow answer is asked for once more. A speaker the layout lists but that does not answer reads "it does not answer", and the report says to check that it has power and is on the same network. One the room's map names but the layout does not list reads "not found now". Neither is called removed, because a speaker that is only off looks the same. When the layout itself could not be read, the report says so and nothing is said about the speakers. When a backup says a Sub or a rear speaker is gone, the setup note does not say it a second time. A map the speaker gives that cannot be read says so, and a channel we do not know is shown as "a job sonostune doesn't know", never guessed. A speaker on its own gets no such line. The list only reads what the speaker says about its room: sonostune never changes it
- whether it takes commands, and whether its UPnP setting is off
- how it is connected: Wi-Fi or network cable, and the Wi-Fi signal when the speaker reports one (only what the speaker says is shown). When the two speakers of a stereo pair are connected in different ways, the left one gets a line of its own, because a pair works best when both use the same kind
- how it is connected: Wi-Fi or network cable, and the Wi-Fi signal when the speaker reports one (only what the speaker says is shown). When the two speakers of a stereo pair are connected in different ways, the left one gets a line of its own, because a pair works best when both use the same kind
- whether it can reach this computer. We ask the speaker to send us one notice, wait a few seconds and say goodbye. That is how live updates work too, so a firewall on this computer shows up here.

- **whether your setup is still what you made.** The check keeps a short note of the rooms, stereo pairs, surround speakers and subs it saw, in `setup.txt` in your settings folder. It holds each room's name, its address with the last part hidden, the last number of the address (to tell two rooms with one name apart; together with the hidden part it is the whole address on your network) and a short code that stands for the speaker. The code is made from the speaker's id but is not the id, and someone who has the file could still work back to the id by guessing, so treat the file as private: it stays in your settings folder on this computer or phone and is never sent anywhere. When two rooms share a name, a line about one of them says which one it is: by the last number of its address ("address ending in 61"), or for one that is gone, by the whole address it had, for example 192.168.1.61. Keep that in mind before you paste the report. A speaker you rename is the same room. A speaker you replace shows as a room that is gone and a new one. The next check says what is different (a pair that came apart, a sub that is gone, a new room) and when the setup was last as before. It says it once, then the new setup is the one it keeps. The first check says it has started the note. Nothing is repaired: the report says what to look at.

  A room that one check does not find is not reported, because a search can miss a speaker or a speaker can be off for a moment. It is reported when two checks in a row miss it. If a speaker is found but does not answer, the setup is not compared that time. If a speaker's UPnP setting is off, the report names it and says to switch it on (see [UPnP is off](#if-the-speaker-is-found-but-sonostune-says-upnp-is-off)).

**Compared with a backup.** `sonostune check --backup house.txt` (or a `sonostune-backup.txt` in the folder you run it from) also compares each room's layout with the one in that backup, and says which backup file it used and, when the backup has it, when it was made. A `sonostune-backup.txt` in the current folder is used without being asked for, and the report names it, so you can see it was used. It says when a speaker that was in the room then is not part of it now (so take it out of the room by mistake and you see it), when a new one is there, and when left and right are swapped, for example the two rear speakers. A backup that has no layout for a room (made by an older version, or when the layout could not be read at that moment, which `backup` says) compares nothing for that room, and the report says so under that speaker (or in one line when no room was compared); make a new backup. A speaker alone in its room says "This speaker does the same job as in your backup ..." when it matches. When nothing could be compared (the file is damaged or from a newer sonostune, no speaker answered, none takes commands, none of the rooms is in it, or it has no layout), the report says so in one line and why. A named `--backup` file that cannot be read stops the check before it looks at the speakers. A room that gives no map counts as its main unit alone, so a Sub taken out of a bar is the only thing said to be gone. A speaker that was found but takes no commands (its UPnP setting is off, for instance) is left out and says so under its own lines, pointing to the advice above it. A speaker that is only unplugged looks the same as one that was taken out of the room, so the line says to check the plug first. A restore says the same things about the layout as the check, in the same words, and never changes it. Each fact is said once: when the layout lines already say that a Sub, the rear speakers or a stereo pair are gone (or that a Sub is new), the setup note leaves that out. The window's check shows the layout but has no comparison with a backup. To compare, run `sonostune check --backup house.txt` in a terminal. A backup is a file you keep anywhere, so sonostune does not go looking for the newest one.

Room names and model names appear as the speaker gives them, so look the report over before you post it.

When nothing is found, the report says what we tried: how many network connections we searched from, whether a VPN may be on, and what to check next.

**Nothing changes and nothing plays.** The check only reads. It does not try playing a file from this computer, because that makes a sound on the speaker. The report says so.

**What the report leaves out.** Account tokens, the speaker's own notices, serial numbers, hardware addresses and unit ids never go in. A network address loses its last part (`192.168.1.x`). A name or version that looks like an address, a unit id or a hardware address (with colons, dashes, dots or none) is hidden too, even when it is stuck to other text. That means a dotted version number with five or more parts, or twelve hex digits in a row, is hidden as well. In the window the report is shown first, and it is copied only when you click **copy report**. On the command line it is printed, so you can copy it yourself, or send it to a file: `sonostune check > report.txt`.

`sonostune --json check` gives the same report as JSON, masked in the same way (see [scripts](scripts.md)). **A known limit:** we have not found where a speaker reports its Wi-Fi signal, so for now `signal` is always null. The connection kind comes from the speaker's room layout, so it needs the speaker to take commands.

## The small remote shows no icon

- **Windows.** New icons start behind the little arrow in the tray. Drag the sonostune icon out of that list onto the bar (Settings, Personalization, Taskbar, Other system tray icons).
- **GNOME on Linux.** GNOME shows no tray icons without an extension. Install **AppIndicator and KStatusNotifierItem Support**, sign out and in, then run `sonostune tray` again. Without it, `sonostune tray` says so and ends with an error. KDE Plasma, XFCE, Cinnamon and MATE need nothing.
- **The menu says the room does not answer.** The speaker is off, asleep or on another network. The icon looks again by itself.
- **Two icons.** Only one runs at a time. A second `sonostune tray` says it runs already.

More in [The small remote](tray.md).

## Stats for nerds

Want the numbers behind the report? Run `sonostune check --nerds` (or press **Stats for nerds** on Check my system in the window or on the phone). It looks at every speaker of the room, a Sub and rear speakers too, twice, 10 seconds apart, and says per speaker:

- **the link:** the Wi-Fi channel, and whether it is on your Wi-Fi or linked to the main speaker of a home theatre (a soundbar has a link of its own to its Sub and rears, on a second channel)
- **the noise:** the background radio noise in dBm. Lower, like -95, is quieter and better. Some speakers give the same number all the time: four of them said -98 for half an hour, on two channels. Don't read too much into it
- **the traffic:** Mbit/s and packets a second, in and out. A film in Atmos sends several Mbit/s from the bar
- **errors and drops** on the radio and the cable in that time
- **garbled signals:** what the radio heard and could not make out. It can be other Wi-Fi nearby. A healthy speaker can count a thousand in 10 seconds and lose nothing, so they do not count as errors. The speaker starts this number from zero each time someone reads it, so another program that reads it in those 10 seconds makes it lower
- **the Trueplay tuning:** whether the speaker has one and whether it is on ("Trueplay tuning: on", "there is one, but it is off" or "none that it can use"). "None that it can use" mostly means the speaker has no tuning, but not always: on one set a soundbar that had taken a tuning kept saying this until all four speakers had one. When some speakers of one set have a tuning and others say this, the report says so in one line, because Trueplay may not switch on for the set then. A speaker that does not say (an older one, or no answer in time) gets no line, and is never reported as having no tuning. This is one read of the speaker's Trueplay status over its newer local connection (port 1443). It sends nothing else there, changes nothing and makes no sound
- **the totals** since the speaker started counting: gigabytes in and out, errors and drops
- **the answers:** the speaker is asked 5 times in the 10 seconds. You see the fastest, the middle and the slowest, and how many did not come. The Wi-Fi of your computer or phone is part of that time

On an Android phone the numbers of its own microphones come last: how sensitive each one is, the quietest and loudest sound it can take, and how it hears low and high tones. They come from the maker of the phone and may be typical ones. Many phones leave some or all of them out, and then the page says so. Reading them records nothing.

The first line says "No errors seen", or on which speaker errors or drops were seen. Answers that did not come are said apart ("Some answers did not come from ..."), so a speaker with a clean error count is never named for errors. When a speaker gave no count of errors, it names that speaker instead of calling everything fine, also under a first line that is about errors on another speaker. When you ask for every room and some room could not be read, the report says how many (never which address) and does not say "No errors seen". **These are the numbers the speakers count themselves.** They are not proof that the sound never drops. The errors and drops of the bridge (`br0`) are left out on purpose: every speaker ignores broadcast frames and counts them as dropped, which is not loss on the radio. Some speakers, a Sub Mini for one, count nothing on their own links. Then the traffic is that of the bridge, and the report says that this speaker gives no reliable count of errors and drops. An error it did count is still shown. A speaker that counts again from zero during the look (any of its counters going down) is named, and no rate, no count of errors and no count of garbled signals is made from it. The totals are still those of the second look. It counts as not checked, never as clean. Older speakers and other models may not give these numbers, and then it says so. It only reads, makes no sound and never shows a network address, hardware address or network name. Ctrl-C stops it.

## Does a speaker keep dropping off?

Run `sonostune check --watch` and leave it for a day. It asks every speaker for its description every 30 seconds (`--interval 60` for slower, 5 seconds is the least) and writes one line when a speaker stops answering and one when it is back, with both times and how long it was gone:

```
Kitchen stopped answering at 2026-12-08 14:02:10.
Kitchen is back at 2026-12-08 14:05:40. It was gone from 2026-12-08 14:02:10, for 3 minutes 30 seconds.
```

A speaker counts as gone after it misses two answers in a row, so one lost answer is not a drop. When you press Ctrl-C you get a summary with every gap, which you can copy like the check report. Press Ctrl-C a second time to quit at once, without the summary. It has no network addresses, serial numbers or account details in it, and the times are the clock on this computer. To keep the lines in a file, run `sonostune check --watch > drops.txt`.

It only reads, so nothing changes and nothing plays. A sub or a surround speaker is watched too, under its room name and model. If this computer sleeps, the summary says so. A gap that was open when it went to sleep ends where we last looked and is marked, and answers missed in the minute or two after waking are not counted. A sleep shorter than one and a half times the interval plus 5 seconds (50 seconds with the 30 second default) may not be noticed, and then the speakers can look gone for that long, because the Wi-Fi may need that long to come back. Speakers that did not answer when the watch started are named in the first lines (with the last part of their address hidden), and are not watched.

**Reading the result.** One speaker dropping alone points at that speaker or its Wi-Fi spot. All your speakers dropping at the same moment (every one of them, not just two) points at this computer or the router, not at the speakers, and the summary says so when it sees it. `--interval` is 5 to 3600 seconds: less than 5 becomes 5 and more than 3600 becomes 3600. Two limits for now. We don't yet know whether a speaker is on Wi-Fi or a cable, so the lines don't say. And a speaker that the router gives a new address shows as gone until you start the watch again.
