# Your own room tuning (experimental)

Trueplay makes a tuning from a measurement and writes it into the speakers. Sonos gives you no way to read it back. `sonostune tuning send` does the other thing: it writes a tuning that you made yourself, a list of filters per channel, into the speakers of one room. `tuning remove` takes it off again, and `tuning list` shows what was sent.

**This is experimental, and the commands have not been run on a real speaker yet.** They have only run against made-up speakers. The messages they send are the same ones that a test script of ours sent to an Arc Ultra with a Sub 4 and two Era 300s, and that wildheathen's own tool sent to an Arc with a Sub Mini and two Era 100 SL. Nothing is known about other set-ups. Read the risks below first.

## The risks

- **The Trueplay tuning on the speakers is lost, and can't be read back.** Sending replaces it. Removing deletes it. To get one again, run Trueplay in the Sonos app. sonostune asks before it does either, and says so.
- **Trueplay in the Sonos app overwrites a tuning you sent.** So does a new tune from the phone. Your file is kept, so you can send it again.
- **Removing changes the distance of the rear speakers.** The speakers move both rear distances from "far" to "middle" when a tuning is cleared. sonostune reads them right before the first change, puts them back and reads them again. If that fails it says which settings to set by hand. If they can't be read just before the change, nothing is changed.
- **A send that stops halfway is put right.** If a send fails, is stopped with Ctrl-C or goes wrong inside sonostune (a bug), and you sent a tuning before, that one is sent again. Otherwise the tuning is taken off every speaker of the room. The answer says plainly where the speakers are, also when the clean-up itself fails. A clean-up is never cut short by a second Ctrl-C. A removal is never stopped halfway at all: Ctrl-C says so, and it finishes first. If the send stops before anything was written, Trueplay is switched on again, but only when the send had switched it off. If that fails, or the speaker did not say whether Trueplay was on and the send may have switched it off, the answer says so and gives the command. If something was written and Trueplay ends on or off in a way that differs from before, the answer says that too, with the command that switches it. When the tuning is gone from every speaker there is nothing to switch on, so the answer then only says to make a new one with Trueplay in the Sonos app.
- **A bug inside sonostune does not hide where the speakers are.** The clean-up runs first, then you get a failure like any other, with the same fields for a script. When the clean-up goes wrong too, the answer says so: we do not know what the speakers hold, it says what became of the rear distances (with the commands to set them by hand when they are lost), and it says to run `tuning remove`. A bug in the middle of a removal says the same: we can't tell what the speakers hold, what became of the rear distances, and to run `tuning remove` again. With `--json` that is an error with the exit code 1.
- **A room that is a stereo pair is refused**, and so is a speaker that is only part of a room (a sub, a surround). So is a set sonostune can't read the layout of. Nothing is changed then.
- It talks to each speaker over the newer local connection (port 1443). It only calls the address of a speaker on your home network, never shows the answer and never saves it.

## The file

A plain text file. One filter per line.

```text
# A comment starts with a hash.
name Evening
L peak 125 -1.5 1.4
R lowshelf 80 -2 0.7
SUB peak 56 -4 1
```

- `name` is optional. Without it the name is the file's name without its ending. At most 60 characters.
- A filter line has five words: the channel, the type, the frequency in Hz, the gain in dB and Q.
- **Channels:** `L`, `R`, `C`, `SUB`, `LS`, `RS`, `LRS`, `RRS`, `LTM`, `RTM`, `LW`, `RW`, `MONO`, `LTR`, `RTR`. Any case.
- **Types:** `peak`, `lowshelf`, `highshelf`.
- **Numbers** are plain decimals with a dot, like `125` or `-1.5`. The frequency is 10 to 20000, the gain is -30 to 30 and Q is 0.1 to 20.
- At most 16 filters for a channel, and the file can be at most 64 KB.
- A channel with no line gets a neutral filter that does nothing. Every speaker of the room always gets a tuning, because the room stays "unavailable" if one of them has none.
- **No net boost.** If the filters of a channel make it louder than it is, by more than 0.01 dB at the loudest point, the file is refused, because the speaker could clip. Cut instead of boosting.

Every mistake is said with its line number and what to do, and nothing is sent until the whole file is right. The checks run before anything is written to a speaker.

## The commands

```text
sonostune tuning send FILE            send a tuning to the speakers of the room (asks first)
sonostune tuning send --number N      send one you sent before again
sonostune tuning remove               take the tuning off every speaker of the room (asks first)
sonostune tuning list                 what was sent, by room
```

- `--yes` (or `-y`) skips the question, for scripts. It still prints the warning.
- The room is the one `--room` or `sonostune use` picks, as for every command. `--demo` works on a made-up speaker and sends nothing.
- `tuning list` asks no speaker. `--room NAME` shows one room.
- `--json` never asks, so `send` and `remove` need `--yes` with it. See [Scripts](scripts.md#our-own-room-tuning) for the answers.

## What a send does, in order

1. It reads the record of the room and your file, and asks each speaker of the room which channels it has. If anything is missing or does not match, it stops here. Nothing has been written.
2. It reads the rear distances (and reads them again right before the first change, in case they changed while it waited for your answer).
3. It asks you (unless `--yes`).
4. It writes a note that a send is under way, switches Trueplay off, gives each speaker its tuning, switches Trueplay on and waits until every speaker says it is on.
5. It writes what the room holds now.

## The record

sonostune keeps a record for each room in the `own-tunings` folder of your settings folder: the number of each tuning, its name, when it was kept, its filters, and the tuning that is on the speakers now. The file is private to you and is replaced whole, so a crash never leaves half a file. A record that still says a send is under way (a crash) shows in `tuning list` with the way out. A settings folder from before this version has no record, and works as it did. A record that is damaged or from a newer sonostune is named and left alone: `tuning send` refuses it, and `tuning remove` goes on without it, says that the record could not be read, and never writes to it. A removal or a send that is not confirmed leaves a note in the record, so `tuning list` shows it and gives the way out. With `--demo` the record lives in memory only, so `--json` says `record_saved: false`.

It keeps the 100 most recent tunings. The one on the speakers is never dropped.

## What is stored

The record of a room holds: the number, name, filters and date of each tuning you sent (made from your own file), which one is on the speakers, a note while a send or removal is under way, and the calibration ID that was sent. **The calibration ID holds the unit id of the room's main speaker** (the Sonos app makes it the same way), and the file is **named after that unit id**. Both stay on your computer: messages, `tuning list` and `--json` never show the ID or the file name, and an error about the record names the folder only. Nothing from a speaker's answer is kept, and no account token is ever read. A send takes about a minute; if a speaker does not answer it can take several minutes, because each step waits for the speakers and gives up after a time limit.
