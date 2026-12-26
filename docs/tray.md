# The small remote

A small icon in the menu bar on a Mac, and in the tray on Windows and Linux. It shows what plays and lets you pause, change the volume and switch a profile, with the big window closed.

## Start it

```bash
sonostune tray
```

Or open the window, go to **More**, and press **Start the small remote**. The window says it is starting, and says it is on only when the icon really shows. When this desktop has no tray, or the icon did not show within a few seconds, it says so and what to do. Only one icon runs at a time: starting it again says so and changes nothing.

The icon is its own small program. It is not the [background service](service.md) and it is not the window. If it stops, the rules, the ceilings and your music carry on, and the other way round.

## What the menu has

- **The room and what plays:** the title and artist, or "Nothing is playing", or the TV.
- **Play or Pause.** Only when what plays can do it. The TV and a line-in have neither.
- **Volume,** with **Louder** and **Softer**. One click moves it 2 steps, the same step as the phone's volume keys, and it stops at the limit you set for those keys. A room with a fixed volume says so and has no buttons.
- **The volume line, "Volume: 33",** opens a list of levels near the present one: steps of 5, up to 20 away on each side, never above the limit and never below 0. The present level is shown but can't be picked. A click sets that level through the same safety limits and group rules as Louder and Softer. A room in a group keeps its balance, and when a louder level would not fit in the group, nothing changes. A click carries the level it shows, but the limit is read again at the click, so an old open menu can't go above a limit you lowered since.
- **Profiles,** the four built-in ones and your own. Applying one can be undone from the window, as always.
- **Room to control,** when you have more than one. It starts with the room sonostune remembers (the one `use` or the window last picked).
- **Pause everywhere,** when more than one room is known. It pauses every room that plays, whichever room the icon controls. It shows when the controlled room does not answer too, and while you still have to pick a room. The rooms are looked for at the click, first from the controlled room's room layout (what the window asks), else by a search. When none is found, the menu says so and nothing is paused. A room that does not answer is named. A room on the TV or a line-in is left alone and named. When every room was paused, the menu says nothing. The demo has neither line.
- **Resume what I paused,** while rooms wait for it. It starts again only the rooms that Pause everywhere paused (from the window, the phone, the command line or this menu) and that nobody has started or changed since. The line comes from the list kept in the settings folder and goes when the list is empty or its entries are a day old. A room that was started or changed since is named and forgotten. A room that can't be reached stays on the list, so you can try again.
- **Open the window.** Starts the window. While a window is open, however it was started (the app, the command line, this icon), it does not start a second one: the menu says the window is open already. An open window holds a lock in the settings folder that goes with it, so a window that crashed does not count. If that lock can't be read, a window opens anyway.
- **Close this icon.** Takes the icon away. Nothing on the speaker changes.

What these two say stays at the top of the menu for 20 seconds, in the same sentences as `sonostune pause --all` and the window, each on its own lines and with no "That didn't work" in front, because some rooms may have been paused. The work runs on the icon's own thread: the menu keeps opening meanwhile, and a click made while it runs waits its turn. With a speaker that does not answer this can take a minute or so. A media key pressed meanwhile is dropped when it has waited more than 3 seconds. **Close this icon** takes the icon away at once, and the program ends when the work is done. A second Pause everywhere that finds nothing left to pause does not replace a note that says more, and says nothing when the first one has just paused every room. Resume with nothing to resume says nothing.

When the speaker does not answer, the menu says so and what to check, and the icon looks again by itself. Nothing changes on a speaker until you click.

## Start at sign-in

It is off until you turn it on. Two ways:

```bash
sonostune tray login on       start the icon every time you sign in
sonostune tray login off      stop doing that
sonostune tray login          what is set now
```

Or open the window, go to **More**, and switch on **Start the small remote when I sign in**, next to the button. Turning it on starts nothing now: use the button or `sonostune tray` for that. Turning it off removes the sign-in item and leaves an icon that is running alone.

The switch shows what is really there, not what was asked. When the item was removed by hand, the switch is off. When the app moved and the item points to the old place, the window says so and has a **Repair** link. On Linux the same happens when the entry is switched off in the desktop's list of startup programs. On a Mac and on Windows sonostune sees only that the item is there and where it points, not whether the system has switched it off. On the command line, `sonostune tray login` says the same and what to type. The window reads this in the background, so it never waits for it.

The item is its own and sits next to the service's one without touching it. Turning one on or off never changes the other.

| System | What is made | Where |
|---|---|---|
| Mac | a login item (LaunchAgent) | `~/Library/LaunchAgents/io.github.nijkampr.sonostune.tray.plist` |
| Linux | an autostart entry of the desktop | `~/.config/autostart/sonostune-tray.desktop` (or under `$XDG_CONFIG_HOME`) |
| Windows | a task that runs when you sign in | the Task Scheduler, named `sonostune-tray` |

It runs `sonostune tray --at-sign-in`. That flag is hidden and is only for the item. It differs from a start by hand in these ways:

- **It does not come back after a crash.** The item has no restart rule on any system, so a bug can't make a loop. Closing the icon from its menu keeps it closed until the next sign-in.
- **On Linux it is the desktop's own autostart entry,** not a systemd service (the background service is one). The desktop starts it with the session, in the session's own environment, so **Open the window** finds the screen. A systemd unit would start before the desktop has set that up, would start for a sign-in with no desktop (SSH), and would end every program the icon started, a window included, when the icon ends. Your desktop's list of startup programs shows the entry, and switching it off there is seen as "switched off" by `sonostune tray login` and the window, as is `Hidden=true` or `X-GNOME-Autostart-enabled=false` in the file. No tool runs for it: the file is written or deleted.
- **Linux waits for the tray.** At sign-in the desktop may not show tray icons yet. The icon waits up to 2 minutes for it, and then ends with the usual error.
- **Windows shows no console window.**
- **The Mac item does not change how the app reopens.** Opening sonostune while only the icon runs still opens the window.
- **A window the icon opened stays when the icon ends, with one exception on Linux.** On a Mac the window has a process group of its own, and launchd only ends the processes in the job's own group (`AbandonProcessGroup` in `man launchd.plist` is the key that turns even that off). On Windows the window is started outside the task's job object when the job allows it. On Linux it depends on how the desktop starts autostart entries. Some start them themselves, and then nothing ends the window. KDE Plasma and newer GNOME start them through `systemd-xdg-autostart-generator`, as a systemd user unit. From systemd 250 that unit has `ExitType=cgroup` (the generator's source sets it, and `man systemd.service` says it arrived in 250), so the unit lasts as long as the window runs and nothing ends it. systemd 246 to 249 (Ubuntu 22.04 has 249) make the unit without it, and then the system ends everything the icon started, a window included, when the icon ends. There the window closes with the icon. sonostune does not work around that yet: the fix would be to start the window in its own scope (`systemd-run --user --scope`) and fall back when that fails, and failing is hard to see from outside. Start the window from the desktop's launcher when you need it to stay.

On a Mac the item can also be switched off in System Settings, General, Login Items. sonostune does not see that: the switch and `sonostune tray login` still say it is on. The same goes for a task that is switched off in Windows' Task Scheduler.

Installing the item moves nothing on the speaker, so it takes no room back and puts nothing back.

## The media keys

The play, pause, next and previous keys on your keyboard can control the room through the icon. It is off until you turn it on. Three ways, all the same switch:

```bash
sonostune tray keys on        switch them on
sonostune tray keys off       switch them off
sonostune tray keys           what is set now
```

Or tick **Media keys** in the icon's menu, or use the switch **Use the media keys with the small remote** on More, under the remote's button. The switch is a small file in the settings folder (`media_keys.txt`). A running icon looks at it twice a second, so a change needs no restart. Switching it on starts no icon: the keys work while the icon runs, and `tray keys` says when none does.

**What this costs.** Keys are not grabbed. The system sends them to whoever holds its "now playing" place, and the icon takes that place while the keys are on. So the keys may stop reaching the music player you used before (Spotify or Music, for example) meanwhile. Switching off gives the place back, and so does closing the icon, however it ends. Whether the system then hands the keys back to that player at once, nobody has tried yet.

- **Which key does what.** Play, pause and the play-pause key press play and pause. Stop is a pause. Next and previous skip tracks. Each key reads the room first, so a key never goes by what the menu showed seconds ago, and a pause on a room that is paused does nothing.
- **What the TV and a line-in get.** They have no buttons, so no key does anything there. Next and previous only work where the source has them (a queue, a streaming service), and nothing is said when a key means nothing. A key the speaker refuses shows as a note at the top of the menu, like a click.
- **No volume keys.** And no keys that work from any program: only the system's own media keys.
- **What the system shows.** The title, the artist, and the album with the room (or "Playing in" the room when there is no album), and whether it plays or is paused. No cover picture: the system would have to fetch it from the speaker, and sonostune hands it no address of a speaker. The system's own seek bar, volume and next or previous buttons may show on some desktops all the same. They do nothing: the icon ignores seeking and volume, and next and previous follow the rule above.
- **When the system refuses.** The icon goes on, the **Media keys** line stays ticked, and the menu says why the keys don't work. Switch the keys off and on to try again. On Linux this happens in two ways. Before it takes the place, sonostune looks for a session bus (the address in `DBUS_SESSION_BUS_ADDRESS`, or the `bus` socket in `XDG_RUNTIME_DIR`), and with none it refuses at once. The menu says it in plain words: the media keys only work when you are logged in on the desktop of this computer itself, a login from another computer does not work, and the maker has not tested it on Linux yet. When the bus is there but the player's name is taken, or the connection breaks later, the library gives no answer when the place is taken: its own thread stops and prints a panic message on the terminal. sonostune finds out at the next write to the place, which is the next time what plays changes, so the menu may say so a little late. A failed write on a Mac or Windows is not taken as a lost place: the keys stay on. **Linux has not been tried at all.**
- **A key can be dropped.** A key waits in line while the icon reads the room. When the speaker does not answer, that read can take several seconds, and a key that is older than 3 seconds by then is dropped without a word, so the music does not start or skip long after you pressed. If you did mean that key, press it again.

How it is built: the logic (which key means which click, what to show, taking and giving back the place) is in `src/app/media_keys.rs` and tested with fakes. The system's side is the `souvlaki` library (MIT, 0.9.3, maintained) behind a small trait in `src/adapters/now_playing.rs`: Now Playing on the Mac, MPRIS on Linux (its zbus build, which is pure Rust and needs no libdbus), the system media transport controls on Windows (with the icon's own window as the handle it needs). On the Mac and Linux it needs no window and no event loop of its own, and on Windows the icon's own loop is the one the system calls.

## What it does not do yet

No keyboard shortcuts that work from any program, and no volume keys.

## On each system

**Mac.** The icon is a template: the menu bar draws it in black or white as the bar needs. There is no Dock icon. The system sees the icon as the sonostune app, so opening sonostune from the Dock, Finder or `open` while only the icon runs would find the app running and show nothing. The icon answers that by opening the window.

**Windows.** Windows may hide new icons behind the little arrow in the tray. Drag the icon out of that list onto the bar to keep it in view (Settings, Personalization, Taskbar, Other system tray icons). The window says this too after it starts the icon.

**Linux.** The icon needs a desktop that shows StatusNotifier tray icons: KDE Plasma, XFCE, Cinnamon, MATE and others do. GNOME shows none unless you install the **AppIndicator and KStatusNotifierItem Support** extension. Without one, `sonostune tray` says so and ends with an error. No GTK is needed.

## Checklist for each system

This is how it is tried by hand. It runs nothing in the tests.

**Mac**
1. `sonostune tray`. Expect an icon in the menu bar, no Dock icon, and the menu to open at once even with no speaker found.
2. With a speaker: the room and the title show. Pause and Play work, and Louder and Softer move the volume by 2.
3. Apply a profile, then check the window's undo undoes it.
4. Start it a second time (also from More in the window): it says it runs already, and there is still one icon.
5. **Open the window** twice in a row: one window, and the second click says it is open already. Open a window with `sonostune window` in a terminal, then click **Open the window**: no second window.
6. Switch the Wi-Fi off for a minute: the menu says the room does not answer. Switch it on: the menu recovers by itself.
7. **Close this icon**, and Ctrl-C in the terminal: both remove the icon and leave the music playing.
8. Check light and dark menu bars.
9. With only the icon running (the app installed in Applications), open sonostune from Finder: the window opens. Close the window and open sonostune again: the window opens again. With the window open, open sonostune again: no second window.
10. Open the volume line: levels near the present one, the present one can't be picked. Pick one: the volume goes there. Set the limit lower from the phone's keys limit, open a menu before and click a level above it after: it stops at the limit.
11. `sonostune tray login on`, then look in `~/Library/LaunchAgents`: the `.tray.plist` is there, the service's file (if you have the service) is unchanged, and no icon started. Sign out and in: one icon. Open the window from the icon, then close the icon from its menu: the window stays. Kill the icon from Activity Monitor: it does not come back. Close it from its menu and sign in again: it is back.
12. With the item on, repeat step 9. Then `sonostune tray login off`: the file is gone and a running icon stays.
13. Switch on **Start the small remote when I sign in** in the window. Remove the file by hand: the switch is off after a moment. Move the app and look again: the window says it points elsewhere, and **Repair** fixes it.
14. Media keys: in the demo (`sonostune --demo tray`) or with a speaker, tick **Media keys** in the menu. Open Control Centre: the title, artist and "album in room" show under Now Playing, with no picture. Press play-pause on the keyboard: the room pauses or plays (a real speaker only; ask first, it makes sound). Press next and previous on a queue. Play something in Spotify or Music: the keys may go there, which is what the switch says. Untick it, and see whether the keys go back to Spotify or Music, and how fast. Tick it, then **Close this icon**: the same. Nobody has tried this, so write down what you saw.
15. `sonostune tray keys on` while the icon runs: the tick shows within a moment, with no restart. `tray keys off`: the place is given back. With the icon closed, `tray keys on` says the keys do nothing yet.
16. On the TV source, press play-pause, next and previous: nothing happens and the menu shows no error.

**Windows**
1. `sonostune tray` in a normal terminal. Expect an icon in the tray (maybe behind the arrow), no extra console window when it is started from the window's button.
2. The same tries as on the Mac, steps 2 to 7.
3. Check the icon on a light and a dark taskbar.
4. `sonostune tray login on`: the `sonostune-tray` task is in Task Scheduler, and the `sonostune` one (if you have the service) is unchanged. Sign out and in: one icon and no console window. Open the window from the icon, then close the icon: the window stays. End the icon from the Task Manager: no restart. `login off` removes the task and leaves a running icon. The message after the window's button says the icon may be behind the little arrow.
5. Open the icon's menu and leave it open while the song or the volume changes (from the phone or the window). When a change comes, the menu must not close or break under the mouse, and a click on it must still do what its line says. The library destroys a replaced menu's handle on Windows; sonostune keeps replaced menus for five minutes so an open one is not destroyed. The source does not settle what the system does otherwise, so this is the thing to watch.
6. Media keys: tick **Media keys**. Press the keyboard's play-pause, next and previous (and look at the volume flyout, which shows the title and artist). The room follows, and the flyout shows no cover picture. Untick, or close the icon, and see whether the keys go back to the player they were with before (nobody has tried this, so write down what you saw). A track with no artist must not show the artist of the track before. The icon needs its own window as the handle, which only exists once the icon shows: tick it before and after the icon first shows (the switch is read at the start too) and see that both work.

**Linux**
1. On KDE or a GNOME with the extension: `sonostune tray` shows an icon. The same tries as on the Mac, steps 2 to 7.
2. On a GNOME without the extension: it says what to install and ends with an error. It does not hang.
3. With no desktop session (a plain SSH login): it ends with an error and shows nothing.
4. The window's **Start the small remote** on a GNOME without the extension: the window says there is no tray and what to install, and does not say the remote is on.
5. `sonostune tray login on`: `~/.config/autostart/sonostune-tray.desktop` is there, the service's unit (if you have the service) is unchanged, and nothing started. The desktop's list of startup programs (GNOME Tweaks, KDE System Settings, `xfce4-session-settings`) shows "sonostune small remote". Sign out and in: one icon. Slow desktops (KDE after a cold boot): the icon waits and then shows, with no error. **Open the window** from the icon, then **Close this icon**: the window stays. On a desktop with systemd 246 to 249 that starts autostart entries through systemd (see `systemctl --user --version`, and `systemctl --user status app-sonostune-tray@autostart.service` while the icon runs), the window is expected to close with the icon, and from 250 it must stay: write down which you saw. Kill the icon: it stays gone. Switch the entry off in the desktop's list: the window's switch and `sonostune tray login` say it is switched off. `login off` deletes the file and leaves a running icon.
6. Open the menu and leave it open while the song changes. The tray service numbers lines by position: when the number of lines changes, a click on an old line is refused, and when only the text changes the click goes to the line at that place now. Check that nothing wrong is done, for example when Play and Pause swap.
7. Media keys: on a desktop that shows MPRIS players (KDE, GNOME, XFCE with a panel plugin), tick **Media keys**: "sonostune" shows as a player with the title, artist and "album in room". Press the keyboard's play-pause, next and previous: the room follows. Run `playerctl -l` and `playerctl --player=sonostune status` to see it from a terminal. With no session bus (a plain SSH login), the tick stays and the menu says the keys only work when you are logged in on the desktop itself, and the icon goes on. Start the icon twice as two different users on one bus, or run a second `sonostune` player by hand first, to see what the menu says when the name is taken (the library gives no answer then, so the line may come a little late, at the next change of song). Untick: `playerctl -l` no longer lists sonostune. Another player (Spotify, a browser) is still there, and the keys may go to whichever played last.

Not tried on a real system yet: the media keys with a real keyboard press on every system (the Mac was tried only up to taking the place and showing a title, with no key pressed), Windows and Linux (including the sign-in item on both), how the icon looks on a dark taskbar, and whether the check for a missing tray service (it asks `busctl`) is right on every desktop.

## Take it away

`sonostune tray login off` removes the sign-in item and leaves a running icon alone. **Close this icon** in its menu ends the icon. Removing sonostune completely means doing both, and `sonostune service remove` if you installed the [service](service.md). The service's `remove` never touches the icon's item, and the other way round.

## When something is wrong

- **The switch says the item points to another place.** The app moved. Press **Repair**, or type `sonostune tray login on` from the new place.
- **The switch says the system has it switched off.** On Linux the entry is switched off in the desktop's list of startup programs. Press **Repair**, or type `sonostune tray login on`, which writes the entry again, switched on.
- **It does not start at sign-in on Linux.** Look for the entry in your desktop's list of startup programs. Some small window managers read no autostart entries. On GNOME without the extension it ends with the error about the missing tray, and does not start again.
- **It started once and is gone.** A crash does not restart it, on purpose. Start it again from the window or `sonostune tray`.
