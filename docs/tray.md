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
- **Profiles,** the four built-in ones and your own. Applying one can be undone from the window, as always.
- **Room to control,** when you have more than one. It starts with the room sonostune remembers (the one `use` or the window last picked).
- **Open the window.** Starts the window. While a window is open, however it was started (the app, the command line, this icon), it does not start a second one: the menu says the window is open already. An open window holds a lock in the settings folder that goes with it, so a window that crashed does not count. If that lock can't be read, a window opens anyway.
- **Close this icon.** Takes the icon away. Nothing on the speaker changes.

When the speaker does not answer, the menu says so and what to check, and the icon looks again by itself. Nothing changes on a speaker until you click.

## What it does not do yet

No media keys, no keyboard shortcuts, and it does not start at sign-in. Those come in later parts of [issue 144](https://github.com/nijkampr/sonostune/issues/144).

## On each system

**Mac.** The icon is a template: the menu bar draws it in black or white as the bar needs. There is no Dock icon. The system sees the icon as the sonostune app, so opening sonostune from the Dock, Finder or `open` while only the icon runs would find the app running and show nothing. The icon answers that by opening the window.

**Windows.** Windows may hide new icons behind the little arrow in the tray. Drag the icon out of that list onto the bar to keep it in view (Settings, Personalization, Taskbar, Other system tray icons).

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

**Windows**
1. `sonostune tray` in a normal terminal. Expect an icon in the tray (maybe behind the arrow), no extra console window when it is started from the window's button.
2. The same tries as on the Mac, steps 2 to 7.
3. Check the icon on a light and a dark taskbar.
4. Open the icon's menu and leave it open while the song or the volume changes (from the phone or the window). When a change comes, the menu must not close or break under the mouse, and a click on it must still do what its line says. The library destroys a replaced menu's handle on Windows; sonostune keeps replaced menus for five minutes so an open one is not destroyed. The source does not settle what the system does otherwise, so this is the thing to watch.

**Linux**
1. On KDE or a GNOME with the extension: `sonostune tray` shows an icon. The same tries as on the Mac, steps 2 to 7.
2. On a GNOME without the extension: it says what to install and ends with an error. It does not hang.
3. With no desktop session (a plain SSH login): it ends with an error and shows nothing.
4. The window's **Start the small remote** on a GNOME without the extension: the window says there is no tray and what to install, and does not say the remote is on.
5. Open the menu and leave it open while the song changes. The tray service numbers lines by position: when the number of lines changes, a click on an old line is refused, and when only the text changes the click goes to the line at that place now. Check that nothing wrong is done, for example when Play and Pause swap.

Not tried on a real system yet: Windows and Linux, how the icon looks on a dark taskbar, and whether the check for a missing tray service (it asks `busctl`) is right on every desktop.
