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

`service remove` stops it, takes that away and ends a pause. It keeps no log file. A short empty lock file stays in the settings folder, like the lock files of the rooms.

## What it does

- **Rules.** For the room you used last, when the rules are switched on (the switch in the window, or `sonostune auto on` and `auto off`). A rule has no room of its own, so the service follows the same room `sonostune auto` would.
- **Volume ceilings.** For every room that has one, rules on or off.
- **Soft alarms.** The climb of every room that has a soft alarm, the same as `alarm soft`.
- **The history.** What every room plays, while the history is on.

It opens no port and serves no page. It is reached through the lock files and the settings files that already exist, so a rule you add in the window or on the command line counts within seconds. It only knows the rooms sonostune has seen: open the window or run any command once.

## One owner per room

While the service keeps a room, a second loop in the window or a terminal (`auto`, `ceiling watch`, `alarm soft`, `late --for`) is not started, and says the service has it. A fade, an announcement and the climb of a soft alarm ask the service for the room, and it lets go for as long as they need.

A measurement, the blind test, the sub helper, a restore and `move` need the room to themselves and cannot ask. They say so, and `sonostune service pause` helps: the service puts the sound back and lets go of every room, for 30 minutes unless you say another number (`service pause 10`). `service resume` ends it sooner. It is not forgotten: it ends by itself, and the service takes the rooms again.

## The ways out

Stopping the service (sign-out, `service remove`, Ctrl-C of `service run`, a pause) puts back what a rule changed. When it is killed or the power goes, the note that every loop keeps is used: the next start puts the sound back first. `sonostune service run` runs it in a terminal, which is also how to see what it says.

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
2. The same tries as above with the window closed. Note whether a console window shows when you sign in.
3. Sign out and in. Move the app and run `service status`.
4. `sonostune service remove`. Expect the task gone.

Not tried on a real system yet: whether the Windows task is accepted without admin rights on every Windows setup, the console window at sign-in on Windows, and the Mac network question after a restart.
