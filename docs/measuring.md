# Measuring what Trueplay changed

## What did Trueplay change?

Trueplay writes a correction into the speaker, and Sonos gives you no way to read it back. So we measure the result instead. Start it from the measure section of the window, or with `sonostune measure`. It takes a few minutes. Keep the room quiet and put the computer where you normally sit. If the room is grouped with other rooms, we won't start unless you say so, because the noise would play in all of them. Add `--ungroup` (`sonostune measure --ungroup`) and the room leaves its group for the measurement and joins back at the end. The window asks first, with a tick box. The group goes back when the measurement finishes, when you stop it, when it fails and when something inside breaks. It comes back after the volume, the measured setting and the source are put back. If it was a member, it joins its old group again. If the room led the group, the other rooms join it again, but the music they played may not come back. If a room can't be put back, we say which one and give the exact command to run, for example `sonostune --room "Kitchen" group "Living Room"`, or you use the **join...** menu in the window. If we can't tell how the room is grouped, we don't touch anything and say so.

<p align="center"><img src="measurement.svg" alt="The measurement: the quiet room first, then Trueplay switches on and off under steady noise, and the difference per frequency becomes the curve" width="880"></p>

1. We listen to the quiet room for a few seconds, so we know its background noise. If something plays (you added `--force`), we stop it first, so the music is not counted as noise, and it is put back with everything else at the end. Only the TV input comes back playing: a queue, a station or music from an app is selected again but stays stopped, so start it again yourself (for Spotify or AirPlay, choose the speaker again in that app if it does not start). A TV that sends no sound needs no stop. TV sound that keeps coming in after the stop, or any other source that will not stop, is refused with a message for that source, because the quiet part would not be quiet. Pause it in the Sonos app (or in the app for Spotify or AirPlay), or turn the TV sound off, and try again. The program only says the music is stopped when it saw the speaker stop; if it could not check, it says so. If a run is cut short in the quiet part, the next start says the music may be stopped, and starts the TV input again if nothing else took over the speaker.
2. The speaker plays a steady soft hiss (pink noise).
3. Underneath it, Trueplay switches **on, off, on, off, on, off** (three pairs by default, `--pairs` changes it), 10 seconds each, while the microphone listens.
4. Each pass is split into narrow frequency bands, from the deepest bass (50 Hz) to the highest treble (16.5 kHz), with the room's own noise taken out.
5. **On minus off**, band by band, is the curve. The microphone colours the sound the same way in both, so that cancels out, and a laptop microphone does the job.
6. **Real or noise.** Two passes with the same setting show how much the measurement wobbles by itself. A band only counts as a real change when it clearly beats that wobble, rises above the room noise, and is at least half a decibel. Those are drawn solid, the rest hollow. Each pass has to be long enough for the microphone to give at least one full analysis window (about 5 seconds for a microphone that listens at 8 kHz, under 1 second at 48 kHz); a shorter pass is refused before any noise plays, and the message says how long to make it (`--secs`). With around 50 bands, the odd band can still look real by chance, so trust the shape more than a single dot. The summary line says so: when the bands that changed are spread out and no more than chance alone gives (each band has a 5 % chance of looking changed by luck, worked out from its 95 % interval; three or more neighbouring bands that moved the same way are never taken for chance), it reads "No clear change" and gives the numbers, in the command and in the window. `compare` adds a sentence for the same, and `compare --json` has `changes_within_chance`.

(The curve in the picture is an illustration, not a real room.)

**Measure another setting.** The same noise and the same passes work for any setting that changes how the room sounds, not only Trueplay. Name it with `--setting`:

```
sonostune measure --setting loudness            loudness off against on
sonostune measure --setting night               night sound off against on (needs a TV input)
sonostune measure --setting sub --values 0,4    the sub at 0 against the sub at +4
```

A switch (loudness, night sound) is measured off against on. A level (sub, surround, height, bass, treble, musicsurround, and crossover on an Amp) needs `--values` with exactly two numbers, inside the range of that setting, and the result shows the second value against the first. The window has a row of buttons for this in the measure box: it only lists the settings your speaker has (no sub, no sub button), and a level gets two number boxes. We refuse a setting the speaker doesn't have, a value outside the range and two equal values, before anything plays, and say what to type instead. The result has the same confidence band as before. Trueplay is not needed for the others, so a room that was never tuned can measure them. The setting goes back to what it was in every case the volume does: when the measurement finishes, when you stop it, when it fails, when something inside breaks, and after a kill (the note keeps the value it had, and the next start puts it back only while it still looks like ours). Measurements of another setting are saved like the others, with the setting and the two values in the file, and are shown on their own: `compare` only works on Trueplay measurements for now: with no files it takes the newest two Trueplay ones and skips the others.

**Safety first.** Before it starts, we check that nothing else is playing and say how long it takes. If we can't read what the speaker plays, nothing starts: no sound, no change, and the message says what to do. The noise never plays louder than volume 40. **When it ends, or when you stop it** (the stop button, closing the window, or Ctrl-C), we put the volume, Trueplay and whatever was playing back, and read them from the speaker to make sure. That also happens if something goes wrong halfway. If something could not be put back, the result says what it is and how to set it right by hand, and the window stays open so you can read it. Each pass takes 3 to 60 seconds.

**If sonostune is killed.** A hard kill or a power cut gives the program no chance to put anything back. So before a measurement or an automatic switch changes the speaker, sonostune writes a small note in your settings folder (`notes`, one file per room). It holds the volume, Trueplay, source and group the speaker had, the sound settings it is about to change, and what it set them to. When everything is back, the note is removed.

If a note is still there, the last run ended halfway. Then:

- **The next start puts the speaker back by itself.** That is any command that connects to the room (`status` too, so even a quick look does it), or opening the window. It happens before the command does its own work. The message goes to stderr, so `--json` output stays clean.
- **Only what still looks like ours goes back.** If the volume is still the measurement volume, it goes back. If someone changed it since, it stays as it is, and we say what we found. The same goes for Trueplay, the source, the group and the sound settings of automatic profiles.
- **The note doesn't keep your music.** It keeps the TV, a line-in or the queue by address, and for anything else (a radio station, a music service) only a word like "radio", because the speaker's description of it can hold account details. A measurement that finishes, is stopped or fails puts the exact source back from memory. After a kill, we say when we can't start it again, and you start it in the Sonos app.
- **A note older than a day is only reported.** We say what it held, put nothing back and remove it. For automatic profiles the age counts from the last time the loop wrote the note: at every switch, and at least once an hour while a profile is held. So a loop that held a profile for days and was killed is still put back.
- **A layout we can't read is never taken for "alone".** When the list of rooms can't be read, the put-back still puts back the volume, the source and the setting, but it neither joins nor leaves any group. It says so and gives the command to join by hand, and the note stays so the next start looks again.
- **A group is only put back from a note less than an hour old,** because rooms get regrouped all the time. Before a room joins, we also check that the device at its old address is still that room. If it isn't, or doesn't answer, nobody joins, and we say which command to run by hand.
- **A note that can't be used is reported and removed,** and nothing is changed. That is a note that can't be read, is too big, is for another room, holds a volume outside 0 to 100 or names a room that isn't on your network.
- **The note stays when we can't finish.** That is when it can't be read right now, the speaker can't be reached, something can't be put back or Trueplay, the status light or the touch lock couldn't be read (a speaker that says it doesn't have one is fine; one that doesn't answer is not). A setting that keeps failing to read keeps the note until it is a day old, then it is only reported. The next start looks at that setting again and puts it back if it still has the value we set, or leaves it alone if it has another value. For Trueplay, which is only on or off, that means it goes back whenever it still has the value we set, even if you set it yourself. The volume, the source and the group are not touched again. The message starts with "The speaker is not back yet" (the window shows it as a problem), and we try again at the next start. Nothing new starts for that room until the old note is dealt with.
- **If another sonostune is using the room,** its note is left alone, and `sonostune recover` says so.

**To skip the put-back,** delete the file the message names (`notes/<room id>.json` in your settings folder; a fade or an announcement that was killed while an automatic loop was paused for it leaves a second file, `notes/<room id>-job.json`, and the message names both when both are there). That works even when the speaker is off. Or run `sonostune recover --forget --room "Living Room"`, which removes the note (both files, when there are two), says what it held and leaves the speaker as it is. On Mac and Linux the room name in these commands is in single quotes, so a name with a `!`, a `$` or an apostrophe (`'Tom'\''s Den'`) pastes safely. On Windows it is in double quotes, with each `"` inside the name escaped; a name with a `$` or a backtick needs typing by hand in PowerShell. `sonostune recover` alone looks for the note now and says where things stand. If your computer has no settings folder, no note is kept and we say so; everything is still put back when sonostune ends by itself.

**Closing the window.** The window does the same when you press Ctrl-C in the terminal it was started from, when that terminal is closed, and when you quit with Cmd-Q on a Mac. If you close the window while a measurement runs or automatic profiles have changed the sound, it stays open, says it is putting the sound back, and closes by itself. Switching room waits until then. Press close a second time and it asks "The speaker isn't back yet. Close anyway?", with what to check in the Sonos app if you do. Quitting with Cmd-Q can take up to 40 seconds while the sound goes back, and gives up after that. A hard kill (`kill -9`) or a power cut can't put anything back at that moment. Before it changes anything, sonostune writes a small note in your settings folder about what the speaker had and what it set it to, and the next start uses it (see **If sonostune is killed** above).

**From a script.** Measuring with no one at the keyboard needs `--yes` to say the noise is fine. Without it the command refuses and changes nothing.

The first measurement asks for microphone access: click **Allow**. (On a phone, see "Measuring with the phone's microphone" in [The phone](phone.md).) If you missed it, the result says the microphone heard only silence. Then allow it in **System Settings > Privacy & Security > Microphone** on a Mac, or **Settings > Privacy & security > Microphone** on Windows (allow desktop apps).

The results are saved as CSV files, so you can open them in a spreadsheet. `sonostune paths` shows where. Each row is one band of pitches. `on_db` and `off_db` are the levels as measured. `room_on_db` and `room_off_db` are corrected so that a room with an even sound shows as a flat line: use those two to judge the room.

**Finding the sub level that fits.** `sonostune sub-helper` is for a room with a Sonos Sub (no sub, no helper: it says so and plays nothing). It measures the sub at its current level against each of a few other levels, 2 and 4 steps either side by default (`--range 4 --step 2`; range 1 to 8, step 1 to 4), then prints the curves between 50 and 150 Hz side by side, each number with its confidence band, and a last row that says how uneven each level is. Lower is flatter. The microphone of a computer or phone rolls off in this range, the same at every level, so the best level is worked out for a whole range of roll-offs, from none up to a small microphone that is 3 dB down at 150 Hz and falls from there (12 dB an octave, 19 dB down at 50 Hz). One level that is flattest over all of them is named. When the flattest level moves with the roll-off, it says so plainly (the microphone may explain the difference) and names the levels it lies between; more rounds do not help then. A level is called the flattest only when it beats every other by more than the wobble of both, and by at least half a dB. Otherwise it says "no clear winner" and leaves it to your ears. If too little of that range was heard, it says so and what to try (move the microphone closer to the sub, or measure louder). Each step is a normal measurement with the same safety: the sub, the volume and the source are put back after every step, when it finishes, when you stop it (Ctrl-C), when it fails, when something inside breaks, and after a kill (the next start puts the sub back before it reads what it was). A step that could not put everything back ends the helper before more noise plays. The sub is only set when you pick: answer `y` at the question, or add `--apply` to set a clear winner without asking. It takes `--volume`, `--secs`, `--pairs`, `--force`, `--ungroup` and `--yes` like `measure`, and it is refused with `--json`. With `--force`, music that was playing comes back between steps. Every step is saved as a measurement of the sub (see `measure --show last`). Polarity is not offered: we know of no speaker call that reads it. The window has it too: open **measure the room** and press **find the best sub level**. It shows the levels as lines on a small chart, says the same sentence the command does, and offers **use this level** only when one level is clearly flattest. Nothing is set until you press it, and **undo** takes it back.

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

Each seat is one normal measurement, so the speaker is put back each time, and you have as long as you like to walk over: it starts when you press Enter. `seats` prints one line per seat, the sentence "The seats differ most between 125 and 200 Hz: Sofa is 5 dB louder than Desk there.", and a table of the bands where the seats differ. It uses the same wobble rule as `compare`: a difference smaller than the wobble of both measurements together is not called a difference, and the overall loudness of each seat (the volume, the distance to the speaker) is left out. Measure a seat again and the newest measurement of that name is used (capitals don't matter). A seat name is 1 to 40 characters. **Measure every seat with the same microphone**, in the same spot on the seat and at the same height. If the seats were measured with different microphones, or with different speaker software, `seats` says so, because the difference may be the microphone or an update and not the seat. **A known limit:** "differs most" is the biggest difference found over every pair of seats and every band. The more seats you add, the more chances one band has to stand out by luck, so the difference has to be a little bigger before it counts (about 1.3 times the wobble with three seats, 1.45 with four, 1 with two). It is still a pointer: measure the seat again before you move a sofa for it. Only Trueplay measurements count, seats from another room are left out, and `seats` only reads saved files: it plays nothing. The name is kept in the file as a `# seat=` line, which older versions skip. `seats --json` answers with `seats`, `result`, `summary`, `widest` and the bands (see [Scripts](scripts.md)). The window has the same map: type a name in the **seat** box when you measure the room with Trueplay, then open **seats** to see the seats as lines on one chart, with the same sentences.

In the window, the measure section has a "compare newest with" row: pick an older run and it is drawn next to the newest one, with the bands that really differ marked.

### A suggestion from a measurement

```
sonostune suggest          what stands out in your newest measurement and one small thing to try
sonostune suggest --try    the same, and try it now (undo takes it back)
```

**It is a suggestion, and the words say so.** It reads your newest saved measurement and the speaker's settings, then names the one part of the sound that stands out and one dial to move: "The bass is 6 dB louder than the rest of the sound around 63 Hz. This is only a suggestion: try sub 0, then measure again." It never plays a sound. It changes nothing unless you add `--try`, and then it moves that one setting by a few steps and keeps an undo step, so `sonostune undo` puts it back.

**Here's how sure it is.** The sound is read against the middle of the sound, and a part only counts when it is heard well above the room noise, stands out by more than the measurement's own wobble and by at least 3 dB, and it does so over at least half an octave (three bands in a row). A flat measurement, a noisy one, or a bump that is smaller than the wobble gives no suggestion, and the command says which. It only offers a dial your speaker has: no sub, no sub suggestion (the bass dial is used instead), and the middle of the sound has no dial, so it says so. A narrow dip or peak in the bass (under three quarters of an octave wide) is usually a room effect that is there at the seat you measured and gone a step away, so it names it and suggests moving the speaker or your seat, or measuring from another seat, instead of touching a dial. A broad dip in the low bass (below about 150 Hz) may be the microphone: laptop and phone microphones roll off there, so the sub and bass dials are left alone. A treble that falls away up to the top, or stands out as louder up to the top, may be the microphone and not the room (one measurement carries the microphone's own response), so it says so and leaves the dial alone. One step is about 3 dB of the difference, never more than three steps, and never past the end of the dial.

**It is a first try, not a correction, and it knows one seat.** The measurement was made at one spot, and the "wobble" it compares with is only how much two runs at that spot differ. The bass can be different a step away, so listen where you sit. Rooms are rarely flat, and a bump may be how you like it. A measurement 30 days old or more still works, but says how old it is and to measure again. Each measurement now keeps where the sub, bass and treble were. If any of them has moved since, the suggestion says so and asks you to measure again, so trying the same suggestion twice is refused and undo always reaches the original. It also only uses a measurement made in this room (the file keeps the room's unit id): one from another room, or from an earlier version that did not keep the room or the dials, is not used, and the message says to measure this room again. In the window, the suggestion shows under the chart with a **try it** button, which reads the dials again first and says "Tried it" only after the change went through. The **undo** button takes it back. When there is nothing to suggest, one quiet line says so.

## A blind listening test

Not sure whether loudness, Trueplay or a bit more sub really sounds better? Let the speaker decide without you knowing which is which.

```sh
sonostune blind loudness          # on against off
sonostune blind sub 0 4           # two levels of a setting: sub at 0 against +4
sonostune blind treble -2 3 --rounds 7
```

Start some music first. sonostune only changes the setting while your own music plays: it plays nothing itself, and if nothing is playing it says so and changes nothing. In each round you hear A, then B (press Enter after each), and type `a` or `b` for the one you like better, `s` if you heard no difference, `r` to hear both again or `q` to stop. Which value is A changes from round to round at random, and the names of the values stay hidden until the end. Then you see every round and the votes. It only says "You preferred ..." and offers to keep it when the lead is more than luck would give if you had answered by tossing a coin: 5 of 5 is (1 chance in 32), 3 of 5 or 4 of 5 is not, so with 5 rounds only a clean sweep counts (the default is 5; with 3 rounds nothing can, and 9 of 10 counts). Otherwise it says "No clear preference" with the votes, and a tie has none either. Rounds where you heard no difference are not votes.

Trueplay, loudness, night sound and the other switches take no values. A level (bass, treble, sub, surround, height) takes two numbers. A setting your speaker doesn't have, like the sub on a bar without one, is refused before anything changes. `--rounds` takes 3 to 10 (5 by default).

**Your setting always goes back** to what it was when the test ends, when you stop it with `q` or Ctrl-C, when something fails, and after a kill or a power cut at the next start (the same note that automatic profiles keep, so `sonostune recover` says what it found). The one exception is the winner: when there is one, you are asked whether to keep it (`--keep` says yes up front), and `sonostune undo` goes back to what it was. Only one thing at a time works on a room, so this waits for a measurement or automatic profiles to finish.

`--json` works here too: the questions go to stderr and are answered on stdin, and the one line on stdout is the result (see [for scripts](scripts.md)). Use `--keep` there, because a script has no one to ask.

**In the window** it is the **blind test** part of the measure section. Pick the setting, the two values and the number of rounds, and press **start the test**. It asks first, because it switches your sound while you listen. In each round press **A** and **B** as often as you like, then **I like this one** while the one you prefer plays (or **no difference**). At the end it shows every round and the winner, and you choose to keep it or put the setting back. **stop the test** and closing the window put the setting back too.

## Room tuning (experimental)

`sonostune tuning save` asks the speaker what room tuning it holds (what Trueplay made) and keeps a copy in a file in your settings folder, in a `tuning` folder, named with the date and time. `sonostune tuning show FILE` prints a saved file in a readable way. `sonostune paths` shows the folder.

**It changes nothing on the speaker.** It asks for the speaker's notices about the sound settings, waits up to 5 seconds for the first one, asks once for the Trueplay status, and writes the tuning values exactly as the speaker sent them. Nothing else from the notice is kept, only the names of what it held, because a notice can carry more than tuning. The room, the model, the software version and the time go in the file too. It says where the file went and one line about it: whether a calibration ID came, how many characters the coefficients have, and the mode.

```
sonostune tuning save
sonostune tuning show "$HOME/Library/Application Support/sonostune/tuning/tuning-20261207-182351.txt"
```

The values are kept in two forms, as read and exactly as the speaker wrote them, so a copy can go back to the speaker byte for byte later. If the speaker leaves out one of the ID, the coefficients or the mode, or sends something we can't read, the command says so and still saves what it got. "none reported" in the summary means the speaker didn't send that value. A notice bigger than 1 MiB, or one that isn't text, is refused with a request to report it on #51.

### Watching a Trueplay run

`sonostune tuning save` only caught the two on and off flags on an Arc Ultra. The speaker may announce the real tuning values only while Trueplay runs. `sonostune tuning watch` listens for that. Start it, wait for "Now run Trueplay in the Sonos app", then run Trueplay in the Sonos app as you always do. Press Ctrl-C when the app says it is done.

```
sonostune tuning watch
sonostune tuning watch --for 45m
```

**What it listens to**

- The main speaker and every speaker bonded to it (a sub, surrounds, the other half of a pair). They are named by role: main, sub, left rear, right rear. No address or unit id is shown or saved.
- It only listens: it changes nothing on a speaker and makes no sound. It renews its listening for as long as it runs, and says goodbye to every speaker when it ends (Ctrl-C, `--for` such as `30m` or `1h` up to 12 hours, or an error).
- It asks each speaker for its Trueplay status once a minute, and every 15 seconds once any speaker has reported a change.
- Speakers bonded to a bar usually do not let us listen. They are still asked for their status, and asked to be listened to again once a minute, because that may open up while Trueplay runs. The summary says so, not that "no notice came".
- A speaker that drops out, or a computer that slept, is listened to again at once. A speaker that comes back on another address is found again from the room layout. A Mac that sleeps hears nothing: start it as `caffeinate -i sonostune tuning watch`.
- Notices that come in a burst are queued. It is tested with 50 at the same moment. The system itself only keeps 128 waiting connections, so a speaker that sends hundreds in the same instant can still lose some before sonostune sees them. When it notices a loss it asks the speaker again at once, so the speaker sends its full state.
- A notice up to 8 MiB is taken (the window takes 1 MiB). A bigger one is said once and asked for again only now and then.

**What it keeps**

- A new file in the `tuning` folder, named `watch-` and the date and time. It grows while it runs, so a crash loses nothing that came before. Times are the computer's clock.
- The value, exactly as the speaker sent it, of each change of: `RoomCalibrationID`, `RoomCalibrationCoefficients`, `RoomCalibrationCalibrationMode`, `RoomCalibrationEnabled`, `RoomCalibrationAvailable`, and the two flags `SonarEnabled` and `SonarCalibrationAvailable` (Sonar is the speaker's own word for Trueplay). A value that comes back is not written twice: the entry says which earlier entry holds it. The status answers are kept the same way.
- Any other name that starts with `Sonar` or `RoomCalibration`: its name and the length of its value, not the value. The summary points it out.
- The names of other parts of a notice, the first time they show up (short names of letters, digits and `_ : - .`, at most 100, so an account token can never come in as a name). Never what those parts say.
- At the start and the end, the names of the actions in the speaker's sound service description that hold "Calibration" or "Sonar" (a read only). It says so when one appears while it listens.
- The screen shows one short line for each thing that came in, with how long the value is, not the value. No speaker address is ever shown, also not in an error.

**If the file can't be written.** A full disk or a folder that is gone does not end the run. It says so once, keeps what it heard in memory, tries again with each next entry and at the end. If that still fails it writes the missing part to a `sonostune-watch-unsaved-` file in the current folder, or shows it.

**If it sees nothing.** If no speaker sends a first notice within 5 seconds, it stops at once with the firewall advice from `tuning save`, so you don't find out after a whole Trueplay run. When it ends it says what came in from which speaker, and says so plainly when no tuning values came in. The file then still holds the names of what the speakers did send.

**Files from 0.3.0 and earlier** still hold the whole notice. Delete them (`sonostune paths` shows the folder) or save them again.

If no notice comes, nothing is saved. Allow incoming connections for sonostune (on a Mac: System Settings, Network, Firewall) and try again, the same as for [live updates](window.md#live-updates).

**Why it exists.** It is a first step towards keeping a Trueplay tuning safe and moving it between rooms or speakers ([#51](https://github.com/nijkampr/sonostune/issues/51)). Nobody has published what these values look like, so this first version only reads and keeps them, and we learn from real files what they hold. There is no command to send a saved file back to the speaker, on purpose: a wrong tuning could leave a room sounding bad, and only the Sonos app can make a new one. We don't know yet whether every speaker reports its tuning this way. If a file has no tuning in it, the command says so.
