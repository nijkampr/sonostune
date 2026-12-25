# The background service

The rules, the volume ceilings, the soft alarms and the history only work while sonostune runs. The background service is one sonostune that starts when you sign in and keeps running with no window and no terminal. It is off until you install it.

## Install, check, remove

```bash
sonostune service install     start at every sign-in, and start now
sonostune service status      installed? running? paused?
sonostune service remove      stop it and take it away
```

Installing twice changes nothing. If you moved the app, `service status` says the sign-in item points to the old place, and `service install` points it at the new one. None of this needs admin rights, and nothing is written outside your own account.

| System | What is made | Where |
|---|---|---|
| Mac | a login item (LaunchAgent) | `~/Library/LaunchAgents/io.github.nijkampr.sonostune.service.plist` |
| Linux | a systemd user service | `~/.config/systemd/user/sonostune.service` (or under `$XDG_CONFIG_HOME`) |
| Windows | a task that runs when you sign in | the Task Scheduler, named `sonostune` |

The [small remote](tray.md) has its own sign-in item next to this one (`sonostune tray login on`): `io.github.nijkampr.sonostune.tray.plist` on a Mac, `~/.config/autostart/sonostune-tray.desktop` on Linux (an autostart entry of the desktop, not a systemd unit) and a task named `sonostune-tray` on Windows. `service install` and `service remove` never touch it, and `tray login off` never touches the service's.

`service remove` first asks the running service to end, so it puts every rule's sound back itself, and waits up to 55 seconds. If it does not let go in time, it is stopped the hard way. Either way sonostune then looks in every room for a note that is left and puts that back. After that it takes the item away and ends a pause. It keeps no log file. A short empty lock file stays in the settings folder, like the lock files of the rooms.

## What it does

- **Rules.** For the room you used last, when the rules are switched on (the switch in the window, or `sonostune auto on` and `auto off`). A rule has no room of its own, so the service follows the same room `sonostune auto` would. Only that room runs the rules. A clock rule or a `+play` rule changes nothing else. A `+join` rule moves that room into another room's group, and a `+lead` rule brings other rooms into that room's group; both put the groups back when the rule ends. When you pick another room, the rules move there and the first room's sound is put back.
- **Volume ceilings.** For every room that has one, rules on or off. A room that is not the picked one gets its ceiling and nothing else.
- **Soft alarms.** The climb of every room that has a soft alarm, the same as `alarm soft`.
- **The history.** What every room plays, while the history is on.

It opens no port and serves no page. It is reached through the lock files and the settings files that already exist, so a rule you add in the window or on the command line counts within seconds. It only knows the rooms sonostune has seen: open the window or run any command once.

**How often it looks.** The settings are read every 2 seconds. A room with soft alarms is asked every 30 seconds, and every 5 seconds from 3 minutes before an alarm until it has rung. The history asks a room that plays nothing every 20 seconds. A speaker that does not answer after a kill is asked again after 5, 15 and then every 60 seconds. The window does not climb a soft alarm while the service runs: the service does it.

**Rules and the service.** The service runs the rules for the room you picked last, and for that room only. An alarm with `--with` that is made in another room groups its rooms only while that room is the picked one, or while `sonostune --room "<room>" auto` runs. Two rules that lead the same room are refused: the second says which rule moved it already.

## Which speaker answers

A room is stored with an address. After a router restart two speakers can swap addresses, and then the address belongs to another room. The service asks the speaker at the address for its id before it changes anything, and a speaker that answers as another room is left alone.

- **When it asks.** Before a room's loops start, then every 30 seconds in the background, and before a change when the last answer is more than 5 seconds old. A look that only reads costs nothing extra, so the 2 second look is not slowed down. The put-back when a loop ends is a change, so it asks too. A speaker that does not answer one look, but said it was the room less than a minute ago, still counts as the room, so a healthy speaker that misses one answer does not fail a fade or a soft alarm. A speaker that answers as another room is refused at once. The gap that stays is those 5 seconds: a swap in the 5 seconds after an answer is seen at the next change.
- **When another speaker answers.** Nothing is written there, the loops of that room let go, and the note stays. The service asks the other rooms where the room is now (every room reports the whole house) and keeps the new address. When it can't find it, it says so in the window and in `service status`, and tries again every 30 seconds. When the address answers as the room again, the put-back happens from the note.
- **Changes to another room** (grouping rooms, the volume of a room in a group, a rule that moves another room) are checked the same way: the address of that room must answer as that room. When it does not, sonostune looks in the layout of the house for where the room is now and uses that address only if it answers as the room. When it can't tell (nothing answers, the layout can't be read, the device is not a speaker), nothing is sent. This check is in the speaker itself, so the command line and the window have it too, and so has everything that puts back from a note that holds a room's address.
- **`service remove`, `sonostune recover` and the start of the service** do the same check before they put anything back. A note that can't be put back for this reason stays.

## What the service could not put back

The output of the service goes nowhere on a Mac (it is sent to `/dev/null`) and on Windows (the task is hidden), so a message it says there reaches nobody. What a person has to know is kept in `service-left` in the settings folder, a short list kept under a lock file, so the service and the window can both change it: one entry per room, kind and note, at most 12 entries, and an entry older than 30 days goes. The window shows the list above its sections, so a folded section can't hide it, each with a **Got it** button. `sonostune service status` prints it, and takes it away only when the print worked and a person reads the terminal (piped to a file it stays, and it does not say it is shown once). An entry you have seen does not come back for the same situation while the service keeps running.

An entry is kept when:

- a note was older than 24 hours when the service found it and could be removed (a note that can't be removed is not entered again at every look). The service changes nothing then, because the sound may have been changed on purpose since. The entry names the room, what the note said had changed, and says to set the room in the Sonos app.
- a note could not be used (damaged, or from another version).
- a room's address answers as another speaker and the room could not be found.

The last one goes by itself when the room answers as itself again, also after the service was started over. An entry holds the room's name and id, the time, the date of the note it is about, and for an old note a short description of what stayed changed (the settings' names, in the language of the day it was written). The other texts are made when the entry is shown. It holds no account data and no part of a notice. Two old notes of one room are two entries. The entry is kept before the note is deleted, so a stop in between can give the message twice and never not at all. When the list can't be written (a full disk, no rights on the folder), the old note is set aside, so the room's ceiling, soft alarms and rules start anyway:

- The note is moved to `<room id>-stale` in the notes folder. Nothing is ever put back from it.
- The service tries to enter its message from there every 30 seconds, and removes the note once that works.
- A room has one place aside. When it is taken, the next old note stays where it is and the room waits, so no message is replaced. It moves aside after the first one is entered.
- A note aside that is damaged is told to the person as a saved change that could not be read, and then removed.
- A damaged note that can't be read in the first place can't be moved: the room waits until the list can be written.
- `sonostune recover --forget` removes the note aside too.
- A short lock file (`auto-<room id>-aside.lock` in the `locks` folder) covers the place aside, so the service and a recovery can't step on each other. When it is taken, nothing is moved or removed and the next round tries again. A program that stops lets go of it.

## One owner per room

While the service keeps a room, a second rules or ceiling loop in a terminal (`auto`, `ceiling watch`, `alarm soft`) is not started, and says the service has it. The window starts none and leaves them to the service.

Jobs ask the service for the room, and you type nothing:

- **A fade, an announcement and the climb of a soft alarm** borrow the room. The service lets go for as long as they need, with its sound as their starting point.
- **A measurement, the blind test, the sub helper, a restore, `move` and `late --for`** need the room as it was. The service puts back what its rules changed, lets go of the lock, and takes the room again when the job is over. While a job has a room, the service also leaves that room's soft alarm climb alone. A job waits up to 25 seconds for this.

`sonostune service pause` does the same for every room at once, for 30 minutes unless you say another number (`service pause 10`). `service resume` ends it sooner. It is not forgotten: it ends by itself, and the service takes the rooms again. `service status` and the window's line say which room the rules follow.

## The ways out

Stopping the service (`service remove`, Ctrl-C or the stop signal of `service run`, a pause) puts back what a rule changed. When it is killed or the power goes, the note that every loop keeps is used: when the service starts it looks in every room for a note, whether or not a rule wants that room, and puts the sound back before anything new is switched. A note written while the service is running (a loop that was killed) is put back too, as soon as no loop holds that room. If `service remove` cannot stop the service in time, it puts the rooms back from their notes itself. The login items give it a minute to end by itself (the service itself waits up to 50 seconds for a job that has a room on loan). `sonostune service run` runs it in a terminal, which is also how to see what it says.

**Windows.** The stop reaches the service for Ctrl-C and for the console closing. A **sign-out or a shutdown does not reach it** (the program only listens for those two), so there the system ends it, and the sound is put back at the next start from the note. We have not seen what Task Scheduler sends to a hidden task at sign-out, so this is not tried.

A copy of `service run` started by hand while one runs says so and ends quietly, so the login item does not start it again every 30 seconds.

## Checklist for each system

This is how it is tried by hand. It runs nothing in the tests.

**Mac**
1. `sonostune service install`. Expect one file in `~/Library/LaunchAgents`, and `service status` saying it runs.
2. Close every window and terminal. Add a rule (`auto add tv Late`), switch it on (`auto on`), turn the TV on: the profile switches.
3. Set `ceiling 30`, push the volume above it from the Sonos app: it comes down.
4. Sign out and in: `service status` says it runs again. The first time, macOS may ask whether sonostune may find devices on the local network. Say yes.
5. Move the app, run `service status` (it says the item points elsewhere), then `service install` again.
6. `sonostune service remove`. Expect no file left in `~/Library/LaunchAgents`, and no sonostune process.

**Linux**
1. `sonostune service install`, then `systemctl --user status sonostune.service`.
2. The same rule, ceiling and soft alarm tries as above, with no terminal open.
3. Log out and in (also try a reboot without logging in: a user service starts at login, not at boot).
4. `sonostune service remove`. Expect `~/.config/systemd/user/sonostune.service` and the `default.target.wants` link gone.

**Windows**
1. `sonostune service install` in a normal (not admin) terminal. Expect no admin prompt, and the `sonostune` task in Task Scheduler.
2. Install from a Downloads folder or a drive that can go away: `service install` should warn that the program may move. A path with a line break in it is refused.
3. While a measurement or a restore runs, the command says it is asking the service to step aside, and the service gives the room back.
4. The same tries as above with the window closed. Note whether a console window shows when you sign in.
5. Sign out and in. Move the app and run `service status`.
6. Switch a rule on, let it switch the profile, then `sonostune service remove`. Expect the profile put back, and the task gone.

Not tried on a real system yet: whether the Windows task is accepted without admin rights on every Windows setup, the console window at sign-in on Windows, and the Mac network question after a restart.
