# Rules, timers and alarms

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

**A profile that sets nothing.** A profile saved before 0.6.0 may hold only a volume, the status light or the touch lock, which a profile no longer sets. A rule that names it does not switch to it: it says so once, changes nothing and leaves the undo step as it is. If the rule has its own `+light` or `+lock`, those are still set, and the sentence does not say the profile was switched. A rule's `+play`, `+volume` and `+ceiling` still work. The same goes for a profile whose settings this speaker does not have. `sonostune auto add` refuses a rule that names such a profile unless the rule does something else as well (light, lock, music, ceiling or `+regroup`), and a profile held with `--for` is refused before anything changes. Save the profile again to fix it.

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

**The status light and the button lock.** A rule can also set the status light and lock the buttons while it is in charge. Write `+light on|off` and `+lock on|off` after the profile, or on their own. They go last, before `+regroup`, and a rule can have both. In the window the two choices are in a new rule's **More options** only with **Expert settings** on (0.5.1 showed them without the switch). A rule that has them stays in the list with the switch off, and the rule keeps working. Typing the rule on the command line works either way.

```bash
sonostune auto add any 22:00-07:00 +light off          the light is off at night
sonostune auto add any 17:00-20:00 +lock on            the buttons are locked while the kids are up
sonostune auto add tv 22:00-07:00 Late +light off      a profile and the light together
```

When the rule ends, the light and the lock go back to what they were, the same way a profile's settings do: when no rule fits any more, when you switch automatic profiles off, when you stop sonostune, and when it fails. They are in the note for a kill or a power cut too, and the next start puts one back only while it still has the value the rule gave it. If you changed the light or the lock yourself in the meantime, it stays as you left it, and sonostune says so. Rules are tried in order and the first that fits wins, but a light or lock set by one rule stays as it is when the next rule takes over, and goes back only when no rule is in charge any more, or when you stop. A speaker that has no status light or no button lock leaves them out, and a rule that only sets them says it changed nothing. They can't go in the same rule as `+join` or `+lead`: make a second rule. In the window, the rule form shows them only for a speaker that has them.

**A volume ceiling.** A rule can also cap the volume while it fits: `+ceiling 30`, a number from 1 to 100, after the profile or on its own, before `+regroup`. "After 22:00, never above 30" is one rule. It can go with `+join` and `+lead` too. In the window, the rule form has a **volume ceiling** box next to the status light and the button lock: type a number from 1 to 100, or leave it empty. A room whose volume is fixed has no ceiling box.

```bash
sonostune auto add any 22:00-07:00 +ceiling 30         from 22:00 to 07:00, never above 30
sonostune auto add tv 22:00-07:00 Late +ceiling 25     a profile and a ceiling together
```

It only turns a volume down, and only while sonostune runs it: the window (the automatic profiles switch can be on or off), the background service (`sonostune service install`), `sonostune auto` or `sonostune ceiling watch`. A ceiling is not tied to the first rule that fits, which is the rule that picks the profile: the lowest `+ceiling` of every rule that fits right now (and applies to the speaker) holds, whichever rule is in charge of the profile. So a `+ceiling` rule written after a `tv` rule still caps the room while the `tv` rule is in charge. When no rule with a ceiling fits any more, the cap is gone and nothing is put back: the volume stays where it is. The room's own ceiling (see Volume ceiling) holds the whole time, and the lowest counts. A rule that only sets a ceiling changes nothing on the speaker. The phone's clock rules don't enforce it.

**Only on some days.** A rule can end in `+days weekdays`, `+days weekends`, `+days daily` or days like `+days mon,wed,fri`, and then it only fits on those days (this computer's day). A time window that crosses midnight counts the day it starts on. Put it at the end, after the other `+` words. `+off` at the very end switches a rule off without removing it. The phone's clock rules don't know days yet, so a rule with `+days` only runs while sonostune runs the rules.

```bash
sonostune auto add any 06:57-08:00 +lead Kitchen +days weekdays   on weekdays, group the kitchen with this room
```

**Start music.** A rule with a time and no source (a clock rule, `any 07:00-09:00 ...`) can start a Sonos favourite when its time begins. Write `+play "Morning radio"` after the profile or the group, and `+volume 15` if the music should start at that volume. "At 07:00 on weekdays, group the kitchen and the bathroom and start the morning radio at volume 15" is one rule:

```bash
sonostune auto add any 07:00-09:00 +lead Kitchen, Bathroom +play "Morning radio" +volume 15
sonostune auto add any 07:00-09:00 +play "Morning radio"       no volume: the volume stays as it is
```

The music starts once, in the minute the rule begins. Starting sonostune later inside the time, or turning the rules on then, starts nothing. Starting it in the first minute of the time (at 07:00 for a rule that begins at 07:00) does start the music. If the start is missed, the music still starts when the speaker answers again, but only up to 5 minutes after the start (07:05 for a start at 07:00, the whole minute counts): a speaker that did not answer at 07:00 starts the radio at 07:03, and one that comes back at 07:10 gets none that day. That is only for a sonostune that was running all along and a rule that was already in the list, switched on and unchanged at the look before the start. Nothing starts when the computer slept for more than about 3 minutes, when a rule was added, changed, restored from a backup or switched on after its start time, when the rules were switched off and on, or when the clock jumped (a new time zone, the time set by hand, the night the clocks go forward, when a start at 02:30 does not exist). The same limit of 5 minutes holds for a start that waited for a note it could not save. The music never starts twice for one start. The name is the name of the favourite on the speaker (see `sonostune favourites`), capitals don't matter. Only a station or a single song can start: a playlist or an album would replace the queue, and nobody is there to say yes, so sonostune says so and starts nothing. A rule that follows the TV or the music can't use `+play`, and neither can `+join` (use `+lead`).

A room that is already playing (or plays with another room) is left alone, and the answer says so. A room that is paused or stopped is free. The volume never goes above the room's ceiling or the rule's own `+ceiling`.

When the rule ends, the music is paused, but only if it is still the favourite the rule started and it is playing. If you picked something else, or paused it yourself, nothing is sent. If something else is still playing, the volume is left where it is as well, so it never gets louder under music you chose, and sonostune says so. The same holds when the pause fails on the way out (Ctrl-C, the switch turned off, a crash): the volume, a profile's included, stays where it is and stays in the note, and the next start pauses the music first and then puts it back. Otherwise the volume goes back after the pause. The note for a kill or a power cut holds a short code for the music, never its address or anything the speaker keeps with the favourite, so the next start pauses it the same way, and only while it is still that music. The phone's clock rules leave `+play` to the window and `sonostune auto`. In the window, the rule form has a box for the favourite and one for the volume once you fill in a time with the source "any".

Rules that group run on a computer or in the window. The phone's clock rules (below) switch profiles, the status light and the button lock, and don't group.

**What it does.** It looks when the speaker says the source changed (see [Live updates](window.md#live-updates)) and once a minute for the time windows. When the rule in charge changes, it applies that profile and keeps the sound from before the first switch. The switch can be undone with the normal undo. When the source goes away (the TV turns off, the music stops) and no rule fits for 90 seconds, it puts back what the switches changed. The wait is so a paused film doesn't flip the sound back and forth. If you turn the switch off or remove the rule that is on, the sound goes back at once. It leaves the rest alone: a volume you set with the remote stays, and so does any setting you changed by hand while a rule was on.

**The TV counts as on** when the speaker is on its TV input and the TV is sending sound. A soundbar stays on its TV input all day, so the input alone says nothing.

**It doesn't fight you.** If you change a setting a rule set, it won't set it again until the source or the rule changes. A setting you changed by hand stays as you left it when the sound goes back, unless a later rule sets the same thing.

**Rules that follow the sound format.** `atmos`, `surround` and `stereo` are `tv` rules that also look at what the TV sends: `atmos` is Dolby Atmos, `surround` is five channels or more without Atmos (Dolby 5.1 or 7.1, DTS, multichannel PCM) and `stereo` is two channels. A format we don't know matches none of them. "When Dolby Atmos, use Film; when stereo, use Music" is two rules. A film that drops to stereo for a moment does not flip the profile back and forth: the rule in charge keeps it until the format has been away for 90 seconds, the same wait as for a source that goes away. Then the next rule fits, or the sound goes back as it was. They can set a profile, `+lead`, `+light` and `+lock` like a `tv` rule, but not `+join` (a room that joins a group loses the TV sound) or `+regroup`.

**Only what the speaker has.** A `tv`, `atmos`, `surround` or `stereo` rule on a speaker without a TV input, or a `line-in` rule on one without line-in, is shown as never firing and is skipped. The window only offers sources the speaker has.

**One at a time per room.** Only one sonostune on this computer runs the rules for a room. A second one says "Another sonostune is already looking after <room>: it runs automatic profiles, or its window keeps a volume ceiling. Close it, then try again." and doesn't start. In the window that means its own switch shows as off and says why; the switch saved in `auto.txt` is left alone, so the sonostune that is running keeps going. Press the switch to try again. The operating system holds the lock while sonostune runs and lets go of it when sonostune ends, however it ends, so nothing is left behind. The lock may not work on a network drive, so keep the settings folder on this computer.

**Fades, announcements and soft alarms.** A fade (the window's fade buttons on the Sleep tab, `fade`, `sleep --fade`), an announcement and the climb of a soft alarm each need the room to themselves, and the loops above hold it for as long as they run. So a loop pauses while one of them runs:

- **It steps aside.** When a fade or an announcement starts, the loop stops looking at the room, waits, and carries on when it is over. This works for a job in the same sonostune and for one in another sonostune on the same computer. The job waits up to 8 seconds for the loop to answer. In the window, a loop that was turned away for a moment while a fade or an announcement runs quietly tries again every few seconds, and starts by itself once the room is free.
- **Nothing is put back first.** The sound the rules switched stays as it is, so it is where the fade or the announcement starts from. The rules and the ceilings are not looked at meanwhile.
- **Two notes.** The job keeps its own note, separate from the loop's, so the loop's note stays on disk the whole time. If the job is killed, the loop puts back what the job changed when it gets the room back, and any sonostune that starts later does the same: the job's change first, then the loop's.
- **Stopping the loop meanwhile.** It waits up to 40 seconds for the job (the terminal says so). If the job is still going, nothing is written over it: the loop's note stays, and the sound is put back the next time sonostune starts or with `sonostune recover`.
- **What does not pause.** A measurement and a profile held for a while (`--for`) keep the room: a fade or announcement then says the room is busy. While a loop is paused for a job, nothing else can take the room either. A measurement, a hold, a second `auto` or `recover --forget` is told the room is busy, so the loop's note is never taken for a dead run's.

**While you measure,** automatic profiles stay out. When you press "play the noise", the window first stops its own loop, which puts the sound back, and only then does the measurement start. The window starts the loop again afterwards if the switch is on. `sonostune measure` and the window both take the room's lock, so a measurement won't start while another sonostune runs the rules for that room, and the rules can't start during it. If something can't be put back (the speaker doesn't answer), it is kept and tried again every few seconds, and a new switch keeps the same "before" sound.

**It works while sonostune runs, or with the [background service](service.md).** `sonostune auto` runs in the terminal and prints each switch. The sound is put back as it was before the first switch when you press Ctrl-C, when the terminal is closed (the stop signals SIGTERM and SIGHUP), when you close the window or switch room, when it hits an error, and when a bug makes it panic. When sonostune is killed hard (`kill -9`, a crash of the whole program) or the power goes, the sound can't be put back at that moment. The loop keeps a note of the sound from before the first switch, so the next start puts back what still has the value the loop left in it, before it switches anything new, and says what it did. A setting you changed by hand in the meantime is left alone. `sonostune undo` still works as before. In the window, the **automatic profiles** section lists the rules, adds and removes them, and has an on/off switch for the whole thing. The switch starts off, and while it is off nothing runs and nothing is said. Each switch shows in the line under the controls. The command line ignores that switch.

**No note, no change.** Before a profile, a hold, a start volume, a group or the music of a rule changes the speaker, sonostune saves a note of what to put back, so a crash or a power cut can't leave it changed. If the note can't be saved (a full disk, a settings folder that can't be written), nothing is changed. It says why once, with what to check, and tries again at the next look.

**Where the rules live.** In `auto.txt` in your settings folder, one rule per line, written the same way as on the command line. `switch on` or `switch off` is the window's switch, and `#` starts a comment. A line sonostune can't read is kept as it is, and `auto list` points it out.

```text
switch on
tv 22:00-07:00 Late
tv Film
```

### On an Android phone, with the app closed

A rule with a time and no source (`any 21:00-23:00 Late`, or `any 22:00-07:00 +light off`) is a **clock rule**. On the Android test build it runs with the app closed: Android wakes sonostune at 21:00, the profile goes on, and at 23:00 the sound is put back, with the same note as above, so a phone that is switched off or killed in between is put right the next time the app opens. On the phone, **Automatic profiles** under More lists them and has the form to add one (from, to and which profile). Each rule has **Remove**, which asks first. **A volume ceiling is not kept with the app closed**, and a clock rule does not cap its profile's volume under the room's ceiling: the ceiling only works while the app is open.

- **This works while the phone is at home.** The phone has to reach the speaker on your Wi-Fi. A computer running `sonostune auto` is the other way: it also follows the TV and music.
- **Only the speaker you used last.** The rules go to the room the app remembers.
- **Alarms & reminders.** The first clock rule asks for this access, and says why first. Without it the rules still run, but up to an hour late, and the screen says so.
- **A profile that could not be put back** (the speaker was out of reach when the rule ended) is tried again every quarter of an hour for four hours, and the window puts it back when you open it. Taking a rule out while its profile is on puts the sound back at once.
- **A rule that was missed is never applied late by itself.** If the speaker could not be reached at 21:00, or another sonostune had the room, the app keeps a note. The next time you open it, it lists what was missed, and you choose **apply now** (only while that rule is still in charge) or **skip**.
- **Rules for the TV or for music** need the app open, or a computer.

## A profile for a while, then back

```
sonostune late --for 2h
sonostune profile evening --for 30m
```

`--for` works with film, music, late, party and any profile you saved. It switches to the profile now, and when the time is up it puts the sound from before back. Write the time as `30m`, `2h`, `1h30m` or a bare number of minutes. It can't be longer than 12 hours.

- **Only what is still as the profile left it goes back.** Say it turns the sub to 0 and you turn it up to +3 yourself an hour later: the sub stays at +3, and the rest comes back. The same rule as for automatic profiles and a killed run.
- **It needs sonostune to keep running.** `sonostune late --for 2h` stays in the terminal until the time is up. Ctrl-C ends it early and puts the sound back. In the window, the **Profiles** part of the Sound tab has a **for a while** row: pick a length, then a profile. It shows how much time is left and has an **end now** button. Closing the window puts the sound back first. The speaker can't keep time for us, so with sonostune closed nothing ends it. The end is by the computer's clock, not by time awake: a 2 hour hold that starts at 22:00 ends at 24:00 even if the computer slept in between, and the sound comes back as soon as it wakes.
- **If sonostune is killed or the power goes**, it leaves a note, the same note automatic profiles leave. The next start (any command, or the window) puts back what is still as the profile left it and says what it did. A note older than a day is only reported.
- **The volume ceiling holds.** A profile never sets the volume, so it can't take the room above its ceiling. A volume raised above the ceiling while the profile is on is turned down.
- **One at a time per room.** It takes the room's lock, so it won't start beside automatic profiles, a measurement or another hold for that room, and it says so. In the window, the rules' loop puts its sound back first, waits while the profile is held, and starts again after.
- **Not with `--json`**, because it keeps running until the time is up. Not in `--demo`. On the phone, **For a while** is on the Sound screen, under the profiles.

## Sharing a profile

A profile can travel as a short text, for the same sound on two computers or phones, or to give a tuning to a friend with the same speakers.

```
sonostune export evening
sonostune import sonostune1:...
```

`export` prints one line that starts with `sonostune1:`. Send it in any message. `import` saves it as a profile: it never changes the speaker, you apply it with `sonostune profile <name>` like any other. If the room you used last answers within two seconds (or the one you name with `--room`), it also says which settings the profile sets there and which it leaves out because the room doesn't have them (no sub, no TV input, no Sonos Amp). It never searches the network for this, and the whole check is given up on after two seconds: with no room that answers, it saves the profile and says the room couldn't be checked. A `--room` that matches no room you have used says so. The profile keeps all of them, so another room can use the rest. It never replaces a profile you already have: use `--name` to save it under another name.

In the window, with **Expert settings** on (0.5.1 showed this without the switch), the **Profiles** part of the Sound tab has a row of names under **share a profile**: click one to copy its text. To use a profile somebody sent you, open **Use a profile somebody sent you** under it, paste the text into the box, then **import**. That part is there with the switch off too.

### From a computer to a phone with a code

```
sonostune export evening --qr
```

`--qr` prints the text and then draws a QR code in the terminal. In the window (with Expert settings on), clicking a name under **share a profile** shows the same code under the text. Point the phone's camera at it. The phone offers to open the link in sonostune. The sonostune Android test build then asks **Save this profile?** and saves it only when you say yes. Nothing is played and nothing on the speaker changes. It never replaces a profile you already have: if the name is taken, you get a message that says to import it again under another name (paste the text from the computer, with the name box in the window).

The code holds a link that starts with `sonostune://import?p=` and then the same text as above, so it carries nothing more than the text does. A profile pasted as that link works with `import` too. The longest profile there can be still fits in a code a phone reads from a screen. If one is ever too long, you are told, and the text still works. A terminal with colours draws the code black on white. Without colours it is drawn for a dark terminal, so use a window with a dark background. `--json` prints the text only.

The text holds the name and the sound settings only: bass, treble, sub, surround and the like. It leaves out the volume, the light, the button lock and anything about your account. A text that was cut short or changed on the way is noticed, and nothing is saved from it: ask for it again and copy all of it.

## Volume ceiling

A highest volume for a room: for the kids' room, for the neighbours, for late hours.

```bash
sonostune ceiling 40       this room never stays above 40
sonostune ceiling          the rooms that have a ceiling
sonostune ceiling off      take it away
sonostune ceiling watch    keep the ceilings until Ctrl-C
```

When anyone goes above the ceiling, from any app or the buttons on the speaker, sonostune turns the volume down to it within a couple of seconds, and says so. **It works while sonostune runs**, or with the [background service](service.md) installed: with the window open (whether the automatic profiles switch is on or off), with `sonostune auto` running, or with `sonostune ceiling watch` running. When none of them runs, nothing watches, and the volume goes where it is sent. On an Android phone the same holds while the app is open: with the app closed, nothing keeps a ceiling (not the lock screen player, a tile or a clock rule). While a fade, an announcement or a soft alarm's climb has the room, the ceiling is not looked at, but those keep to it themselves. In the window, the **volume ceiling** switch and slider are under the volume slider.

It only ever turns a volume down. It reads the volume, and only when it is above the ceiling it sets it to the ceiling, never to anything else. A volume at or under the ceiling is left alone. Two of them can look at one room (the window and a `ceiling watch`) without taking turns: each sets the ceiling itself, so the room ends at the ceiling and never below it. The one case that goes the other way is a person who turns the volume down in the same few milliseconds: they get the ceiling back, not less. `ceiling watch` takes the same lock as `sonostune auto` for the room, so a second one for that room says it is already running. Turning the ceiling off sends nothing to the speaker, and a ceiling you set sends nothing either: a volume above it comes down when sonostune next looks. The ceilings are kept in `ceilings.txt` in your settings folder, with the room's unit id, its name and the number. A line you edited into something that is not a ceiling (a level of 0 or 101, say) is an error that names the line. A file that can't be read is never taken for "no ceiling": the measurement, a profile with a volume, the move, a new alarm and the putting back of a volume stop (or leave the volume where it is) and say what to do, which is to fix that line or delete the file.

In a group, each room keeps its own ceiling, whatever the group volume does. A room that has none is left alone. The others are found by asking the speakers for the rooms, so a room that is off is named once and checked again every few seconds.

Where it meets other things:

- **Rules.** A profile does not set the volume, so a rule's profile never takes it above the ceiling (a rule's own `+volume` for the music it starts is held under it). A rule can set a ceiling of its own, see [Switching profiles by itself](#switching-profiles-by-itself). The lower of the two counts.
- **New alarms.** An alarm made in a room with a ceiling gets at most that volume, and we say so. Alarms made in the Sonos app are not changed: if one rings above the ceiling it is turned down within a moment while sonostune runs.
- **Moving the music.** The room that gets the music gets this room's volume, but never more than its own ceiling. If the move fails and the other room's volume is put back, that holds under the ceiling too.
- **Measuring.** A measurement plays at 5 to 40 and would raise a quiet room, so a room whose ceiling is under that is refused before any noise, with the command to turn the ceiling off. A ceiling you lower while a measurement runs holds the volume that is put back at the end.
- **`say` and `play`** play at the volume the room has, which the ceiling already holds down. They don't change the volume, and an announcement that raised or lowered it puts it back under the ceiling as it is at the end.

`--json` gives `{"ceilings": [{"room": "Kids", "volume": 25}]}` for `sonostune ceiling`, and refuses `ceiling watch`.

## Sleep timer

The speaker can stop the music by itself after a while.

```bash
sonostune sleep 30m      stop in 30 minutes (also 1h, 1h30m, or 90 for minutes)
sonostune sleep          how much time is left
sonostune sleep off      cancel it
```

Add `--fade` to wind the volume down before it stops: `sonostune sleep 45m --fade 5m` sets the timer for 45 minutes, then over the last 5 minutes lowers the volume, pauses the music and puts the volume back for next time. **This part needs sonostune to stay open.** The speaker's own timer is set first for the whole time, so if sonostune is closed the music still stops at the end, just without the fade. The fade has to be shorter than the timer. No fade happens, and the volume is not touched, when the timer was cancelled or changed in the Sonos app while sonostune waited, or when the music was paused by then. If this computer went to sleep while sonostune waited, it says that instead: the wait runs on a clock that stops during sleep, so the timer on the speaker no longer matches. Ctrl-C while it waits leaves the speaker's timer running and says so (`sonostune sleep off` cancels it). During the fade the rules of a fade apply: a volume you turn by hand is left alone, the room's ceiling is never passed, a speaker that says "busy" counts as playing, and after a kill the next start puts the volume back.

The longest is 23 hours and 59 minutes. Setting a new time replaces the old one. If the speaker can't set a timer for what is playing, we say so and point you to the Sonos app. In the window, the Sleep tab has buttons for 15, 30, 45, 60 or 90 minutes, or Off, and shows the time left. It also has **fade out over the last 5 minutes**: with it ticked, a timer is set the way `sleep 30m --fade 5m` sets it. The speaker's own timer is set first, then sonostune waits and fades the volume down at the end. While it waits, the fade button shows **stop the fade**. Stopping it, or closing the window, drops the fade but the timer stays and still stops the music. Off ends it too. A room with a fixed volume refuses the fade, before any timer is set.

## Wake up and wind down with a fade

A fade changes the volume slowly, so music can start soft in the morning and fade away at night.

```bash
sonostune fade out 20m           get quieter over 20 minutes, then pause
sonostune fade in 10m            start quiet and get louder over 10 minutes, up to the volume the room has now
sonostune fade in 10m --to 25    the same, up to volume 25
```

The length is written like the sleep timer: 10m, 1h, 1h30m, or 90 for minutes, from 1 minute to 3 hours. A fade in is for starting quietly: it sets the volume to 0, starts the music if it is stopped, and climbs to the volume you asked for, never past it. If music is already playing, a fade in climbs from the volume it has now, and only when you ask for a louder one with `--to`. Music that plays at that volume or louder is refused, with what to do. A fade never goes above the room's volume ceiling (see `sonostune ceiling`), also when it puts the volume back. A ceiling you set or lower while the fade runs counts from the next step. A speaker that holds the volume below the one you asked for (a volume limit) ends the fade where it can.

The speaker has no fade we can count on, so sonostune sets the volume in small steps while it runs, never more often than every 5 seconds. **Keep sonostune open until the fade is done.** That means a terminal window for the command, or the window for the **fade...** button. Close it early and the fade stops where it was; the next time sonostune starts it puts the volume back.

The volume ends up where you expect, however the fade ends:

- **Nothing plays.** A fade out on paused or stopped music says so and changes nothing.
- **Done.** A fade in stays at the volume you asked for. A fade out pauses the music and puts the volume back to what it was, so the next song is not silent. If the music will not pause, the volume stays at 0 and we say so, so a loud volume never meets music that is still playing.
- **Stopped** (Ctrl-C, or **stop the fade** in the window). The volume goes back to what it was before the fade. Stopping a fade out leaves the music playing, at the volume it had. Music that a fade in started is paused. A fade in on music that was already playing has nothing to go back to: the volume stays where the fade got to, and we say so.
- **Failed, or a bug.** Same as stopped. If the speaker does not answer, we say what the volume is and what to do.
- **You turned the volume yourself.** Before it puts anything back, the fade checks the volume is the one it left. If you changed it, the fade stops, also when you press Ctrl-C after, and leaves it where you put it.
- **Killed or a power cut.** The next start pauses music that the fade started, then puts the volume back, but only while it is still a volume the fade could have set. One you set since is left alone, and we say so. If the music will not pause, the volume stays where it is.

In the window, the Sleep tab has two rows of fade buttons: fade out over 5, 15, 30 or 60 minutes, or fade in to the volume the room has now over the same. While music plays, the fade in choices are greyed out, with the reason on hover, because a fade in is for starting quietly. While a fade runs, the Sleep tab shows the time left and **stop the fade**. Closing the window stops the fade and puts the volume back, like Ctrl-C. The demo has no fades. `--json` prints the answer once the fade is over.

## Alarms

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
sonostune alarm edit 14 07:45                    change alarm 14: only what you name changes
sonostune alarm edit 14 --days weekdays --volume 25 --length 45m
sonostune alarm edit 14 --play "Morning radio"   or --chime for the Sonos chime
sonostune alarm edit 14 --soft 10m               or --no-soft; --with Kitchen, Bathroom or --no-with; --in Office moves it to a room
sonostune alarm snooze                           snooze the alarm that rings in this room now (10 minutes), or: alarm snooze 5m
```

A new alarm plays **the Sonos chime** unless you pick a favourite with `--play` (see `sonostune favourites`). Want a playlist or a web radio link? Make a favourite of it in the Sonos app first, then use that favourite: alarms only take favourites, because the speaker describes a favourite in exactly the way an alarm needs. The alarm is stored on the speaker with the favourite as the speaker listed it, so the Sonos app shows it with that favourite and the speaker plays it. We look the favourite up when you make the alarm: one that is gone, or that matches more than one name, is said before anything is made. If a favourite is removed later, the alarm keeps working as long as the speaker can still play what it points at. A favourite from a streaming service plays only while that service is signed in on the speaker; we never sign in anywhere. What the speaker keeps with a favourite can include details of your music account. They go to the speaker as they came and are never shown, logged or saved by us: the alarm list shows the name only. An alarm rings for up to an hour. To stop it, pause the speaker or run `sonostune pause`. Turning an alarm on or off changes nothing else about it, so its music, volume and schedule stay as the app set them. Alarms in other rooms are listed with the room's name.

Times are the speaker's own clock, in the 24-hour format (`07:30`). We never convert them with this computer's clock, so an alarm rings at the time you see even when the speaker is in another time zone. In the window, the **alarms** section lists them with an on/off button, **remove** (it asks once more) and a row to add one. When the speaker has favourites, the row also has a menu to pick what plays: the chime or one of the favourites (nothing else is offered). The menu follows the speaker's list, which is read again every 15 seconds, and hovering shows a long title in full.

**An alarm in several rooms.** `--with` makes the alarm ring in other rooms too: `sonostune alarm add 07:00 --days weekdays --with Kitchen, Bathroom`. It turns on the speaker's "include grouped rooms" switch for the alarm and adds a rule (`any 06:57-08:00 +lead Kitchen, Bathroom +days weekdays`) that groups those rooms with this one 3 minutes before the alarm and until it is over. Then the rooms go back to their own groups, the same way as for any rule that groups rooms: when the time is over, when you switch the rules off, when you stop sonostune, and after a crash at the next start. A room someone grouped differently since is left alone.

- **Only while sonostune runs the rules.** Keep the background service (`sonostune service install`) or `sonostune --room "Room name" auto` (or the window with automatic profiles on) running on a computer that stays on. **If it is not running, the alarm rings, but only in the rooms that happen to be grouped with it then.** The answer says so. The rule is run for the room the alarm is in.
- **Days.** The alarm uses the speaker's clock and the rule uses this computer's clock. If they differ by a lot, the rooms join at the wrong time. `--with` can't be used with `--days once` (the rule repeats every week) or with `--soft`.
- **`alarm` lists the rooms.** An alarm that rings in other rooms says "also in Kitchen and Bathroom". One made in the Sonos app with the switch on says "also in the rooms grouped with it". The window's add row has a room picker when the house has other rooms.
- **Its rule is marked.** The rule `alarm add --with` writes ends in `+alarm 12`, the number the speaker gave the alarm, for example `any 06:57-08:00 +lead Kitchen, Bathroom +days weekdays +alarm 12`. `alarm remove`, `alarm off` and `alarm on` look for that marker and nothing else. They do so even when the "include grouped rooms" switch was turned off in the Sonos app. A rule you wrote yourself has no marker, so those commands never touch it, even when its time, days and rooms look the same. Every alarm has a rule of its own, so turning one alarm off never switches off the rule of another.
- **Off and on.** `alarm off` (and the window's switch) switches the alarm's rule off with it: it stays in your rules, marked `+off`, with its rooms, and `alarm on` brings it back. If the rooms are grouped at that moment, they go back to their own groups. If the rules file can't be changed, the answer says the rooms still join and where to look (`sonostune auto list`).
- **Removing.** `alarm remove` takes the alarm's rule away too. An alarm removed or turned off in the Sonos app (not through sonostune) keeps its rule, and the loop doesn't look at the speaker's alarms: the rooms still join at that time until you run `sonostune alarm off 12` or remove the rule with `sonostune auto remove <number>`.
- **Put `--with` last.** It takes every word after it as a room, so `alarm add --with Kitchen 07:00` reads 07:00 as a room. When that leaves the time out, the error says so.
- **First rule wins.** An earlier rule for the same time can hide the new one. The answer says so when it sees one.
- **Not checked on a real speaker.** What the switch does when the rooms are grouped but one of them plays something else is unverified.

**Soft alarms.** The speaker's alarm has a time, days, what to play and a volume, and nothing about fading in, so a soft start is done by sonostune and **only works while the window is open or the background service runs** (`sonostune service install`).

- **Adding one.** `alarm add 7:00 --volume 30 --soft 10m` keeps the alarm on the speaker at a start volume you can hear: a third of the volume you asked for, at least 5, and always below it (10 for 30). It remembers that it should climb to 30 over 10 minutes. The answer says so.
- **Running it.** Leave `sonostune alarm soft` running on a computer that stays on. **If sonostune is not running, the alarm still rings and wakes you, only at the start volume (10) and not at 30.**
- **When it climbs.** The climb starts when an alarm of the room rings: its time (by the speaker's own clock) was within the last 5 minutes, today is one of its days, the music has started and the room is at that alarm's start volume. The speaker may set the alarm's volume a moment after the music starts, so it keeps looking for about 20 seconds. It climbs once a day, so music you pause and start again inside the window is left alone.
- **Alarms it knows about.** A Once alarm that the Sonos app turned off as it rang still counts, but only when sonostune saw it on shortly before. With two soft alarms in a room, the one that is ringing climbs. Soft alarms whose alarm was removed in the Sonos app are forgotten, and an alarm you turned off, removed or gave another volume in the Sonos app is left alone. `alarm remove` forgets that it was soft.
- **Music that was already playing.** If an alarm starts over music that was already playing, it still climbs, once: inside the alarm's window the room's volume went to the alarm's start volume since the last look (sonostune looks every 5 seconds), or what plays became the alarm's. If the room was already at the start volume before the window, nothing shows that the alarm rang, so it is left alone and sonostune says so. Music you start yourself at any other time, and music that already played when `alarm soft` started, is left alone.
- **Volume.** A soft alarm needs a volume of 2 or more, and a ceiling on the room lowers where it climbs to.
- **While it climbs.** The climb is a fade in (see above): a volume you turn by hand is left alone, Ctrl-C leaves it where it got to, and after a kill the next start clears the note. A loop that is running for the room (the window, `sonostune auto`, `ceiling watch`) pauses for the climb and carries on after, also when it runs in another sonostune on the same computer. The climb waits up to 8 seconds for that. A measurement or a profile held for a while does not pause: a climb that could not start for that reason says why once and is not tried again that day.
- **What is kept.** In `soft_alarms.txt` in your settings folder: the alarm's number, the room, the volume and the length, never what it plays.
- **In the window.** The alarm row has **start soft, over 10 min**. It makes the same alarm as `alarm add --soft 10m` (volume 20, so it starts at 6). While the window is open it does what `alarm soft` does, and it stops when you close it, unless the [background service](service.md) runs: then it climbs with the window closed too. A climb that is stopped, as with `alarm soft` and Ctrl-C, leaves the volume where it got to. With the window closed, the alarm still rings at the start volume. A room with a fixed volume refuses a soft alarm and says why.
- **Limits.** `alarm soft` is refused for `--json`; `alarm add --soft` takes it.

**Changing an alarm.** `alarm edit 14 ...` takes the same options as `alarm add`, and only what you name changes. Everything else goes back to the speaker exactly as the speaker gave it, also the things we have no word for: an alarm made in the Sonos app on a streaming service keeps its service, its shuffle mode and its length when you change its time. `--length 45m` sets how long the alarm plays, and `--in Office` moves it to another room. The answer says what the alarm is now, and says so when it is off: an edit never switches an alarm on or off (`alarm on 14` does).

- **Nothing to change.** `alarm edit 14` with no option says what you can name. A change that leaves the alarm as it is writes nothing and says so.
- **Written from the alarm as it is now.** The alarm is read again right before the write. In the window the form is opened on the alarm as it was shown: if the alarm changed in the meantime (in the Sonos app, say), or is gone, nothing is written and the window says so. Cancel and open the form again to see the alarm as it is.
- **Rooms that ring with it.** A new time, days or length moves the rule that groups the other rooms (the one marked `+alarm 12`), and `--with` replaces the rooms (`--no-with` takes them away). A rule you wrote yourself is never touched. An alarm that rings once can't have other rooms: change to once together with `--no-with`.
- **A soft start.** A new time leaves the climb alone. A new `--volume` moves where it climbs to and its start volume together. `--no-soft` gives the alarm the volume it climbed to. `--with` and `--soft` still exclude each other.
- **If the speaker says no, or the answer is lost.** Our own files (the rule and the soft list) are written first and the speaker is asked once. When the speaker refuses, the files go back as they were. When the answer is lost, the alarms are read again to see what the speaker did, and the files follow that. If the files can't be put back, the answer says what is out of step and that the same change again puts it right. When the speaker can't be reached either way, the answer says to look with `alarm list` and repeat the change.
- **Other rooms.** An alarm of another room is changed from here by its number, but a soft start, rooms that ring with it, or a new time for an alarm that has them belong to its own room: the answer gives the command with `--room`. An alarm with a soft start or rooms can't be moved to another room.
- **Room ceilings.** A new volume is held under the room's ceiling, and so is an alarm that moves into a room with one. A new time alone never touches the volume.
- **In the window.** Each alarm has **edit**. It opens the form for a new alarm, filled in with what the alarm has, under that alarm. Days that are none of the choices, and music that is not the chime, come as a choice of their own, **as it is now**, and stay unless you pick another. The form has no volume slider: change the volume with `alarm edit 14 --volume 25`.

**Snoozing.** `alarm snooze` asks the speaker for the alarm that rings in this room now (`GetRunningAlarmProperties`) and snoozes it (`SnoozeAlarm`) for 10 minutes, or the time you give, from 1 minute to 1 hour: `alarm snooze 5m`. The answer says when it comes back, by the speaker's own clock. When nothing rings, it says so and does nothing. In the window the alarm that rings shows **ringing now** and **snooze 10 min**.

- **A soft alarm** comes back at its start volume. It climbs once a day, so after a snooze it may not climb again. The answer says so.
- **Rooms that ring with it** stay grouped until the time the alarm is set to ring for is over. A snooze that ends after that rings in this room only. The answer says so.

**Not tried on a real speaker yet.** `alarm edit` and `alarm snooze` are tested against a fake speaker only. Unverified: that a real speaker takes a new room in `UpdateAlarm`, what a real speaker answers to `SnoozeAlarm`, and what it answers to `GetRunningAlarmProperties` when nothing rings (we treat a UPnP error there as "nothing rings", which is a guess). No public source says the snooze calls fail on current speakers, so they are in.

If we can't read an alarm (it has no number), the list says how many and points you to the Sonos app.
