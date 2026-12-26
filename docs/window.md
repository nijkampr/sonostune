# The window

Run `sonostune` with no command (or open the app) and the window opens on your speaker. The player is always in view. When the window is too short for all of it, the cover shrinks and goes first, and then the player scrolls. Under it, or beside it, is a row of tabs, and only the page of the open tab scrolls. Each tab remembers where you scrolled it.

## The player

From 900 points wide the player is a column on the left, 304 points wide. In a narrower window (and at large text sizes) it is a strip across the top. It has:

- **The room's name,** with a menu under it: **Switch room**, **Rooms and groups** (opens that tab), **Pause everywhere** and, while some rooms wait for it, **Resume what I paused**. Pause everywhere pauses every playing room except the TV and line-in. The demo has one room and no pause everywhere.
- **What plays:** the cover, the title and artist, where it comes from, whether Trueplay is on, and the time with a progress bar you can drag when the source allows it. The buttons are previous, pause and next, only those the source supports. With the TV as the source it shows the TV's audio format (Dolby Atmos, Dolby or PCM), and on an Atmos speaker, when the TV sends something lesser, a short line says why and what to check.
- **Shuffle and repeat,** two icon buttons beside previous, pause and next, while the speaker's own queue plays. Shuffle is filled when it is on. Repeat goes off, all, one (a small 1 on the button) with each press. They are hidden for radio, the TV input and a line-in. **Crossfade** is a switch at the top of the Queue tab. In a group they change the room that leads. A speaker in a play mode sonostune doesn't know shows a line that says to change it in the Sonos app. Not tried on a real speaker yet.
- **Volume,** with a mute button at its left (it turns the sound off in every room of a group, and a tap again turns it back on), minus and plus (on a muted room, plus and the slider turn the sound back on at the volume you ask for, and minus changes the volume and leaves it muted; the word **muted** is a button that turns the sound back on). For a group of rooms the slider is the group's.
- **The four built-in profiles and your own,** one tap each. You can give one of the four your own sound on Sound, after a question, and put the original back. A profile that was switched on says what it changed, with **Undo**.
- **The line for what the last action did** is at the bottom of the window, under every tab.

After a click on a button or a tab, Space presses that one. Space plays and pauses when nothing has the keyboard.

## The tabs

- **Sound.** EQ: sub, bass, treble, height and the TV delay (a speaker without a sub has no sub slider, and one without a TV input has no night mode or speech setting). Modes: loudness, night sound, Trueplay and speech enhancement. Profiles: one line with a box and **Save this sound**, a **Switch for a while** link (it opens the lengths and the profiles and stays open until you pick a profile, click outside it or press Escape; the profile goes back by itself) and **Undo** (puts the sound from before the last change back); in a narrow window the link and Undo go under the box. Then your own profiles with **Remove** (it asks first, and a profile an automatic rule uses can't be removed) and, with Expert settings on, **share a profile** (its text, and a QR code for a phone). The box to paste a profile somebody sent you is always there, under **Use a profile somebody sent you**. Hover the names Music and Speech in Modes for a short explanation. The profile buttons themselves are in the player. Under the profiles: the volume ceiling switch and slider.
- **Queue.** The songs lined up: click a song to see **Play from here**, **Up**, **Down** and **Remove** on one line under it (play from a track, move it, take it out), **Reload** and **empty the queue** (it asks first) on one line and save it as a playlist. Under it, the history of what played (not in the demo), always open, with a switch for it and a button to clear it (it asks first).
- **Favourites.** Your Sonos favourites, on a real speaker, with a button to read the list again. The Sonos playlists come under them, read apart so a tap on **play** is taken before they are in; a quiet line says they are coming the first time. A playlist or an album that would replace the queue asks first. A playlist, an album or a song has a quiet **queue** word beside **play**. It opens **play next** and **add to the queue** under that row (a second tap closes them, one row is open at a time); they put it in the queue and start or stop nothing. A radio station has none. A Sonos playlist also has **Look inside** there: its songs (number, title, artist) come under the playlist, read on a thread of their own, and **Close the list**, right under the first line, puts them away. They come 50 at a time with a count and **Show more songs**; a long playlist, or one whose later part could not be read, shows what was read and says so. A second tap on **queue** closes the songs too. A Sonos playlist also has **Delete playlist** there (never a favourite, and never a playlist from a music service): it asks first in the page, naming the playlist, with **Keep** first and **Delete** second, and says what happened afterwards (see [Music](music.md)). A playlist from a music service has no Look inside. From ten favourites and playlists on, a **filter by name** box narrows both lists as you type.
- **Alarms.** One row for each alarm: the time large at the left (dimmed when the alarm is off), the days over what plays, the volume and the rooms, then the switch and **Remove** (it asks first) on the same line. A long text or a very large text puts the switch and Remove under the words. Under the list, a form for a new alarm: a small time box, the days in one row, what plays, the other rooms that ring with it, and the soft start with **Add alarm** on one line. **Edit** under an alarm opens the same form under that alarm, filled in with what the alarm has, with **Save changes** and **Cancel**. Days that are none of the choices and music that is not the chime or a favourite come as **as it is now**, and stay unless you pick another. If the alarm changed elsewhere while the form was open, or is gone, nothing is written and the window says so. The alarm that rings now says **ringing now** and has **Snooze 10 min**.
- **Sleep.** The sleep timer in minutes or off, with a fade out at the end, and a fade by hand in two rows: **Fade out over** 5 min, 15 min, 30 min or 1 h, and **Fade in to the volume the room has now, over** the same four. The time left is shown. While music plays, **Fade in** is grey and a line under it says to pause the music first. The buttons wrap onto more lines in a narrow window.
- **Automatic.** The switch for automatic profiles, whether the background service keeps them going, the rules (each rule is one line with **Remove** at the right, which asks first) and a short form for a new rule: what to listen to, the hours, and the profile. The rare choices (the status light, the button lock and the volume ceiling) are behind **More options**, which opens in place and opens by itself when one of them already has a value; closed, it counts how many are set. With Expert settings off, More options holds only the volume ceiling, and a rule that already sets a light or a lock stays in the list, in words, with **Remove**. See [rules and timers](rules-and-timers.md).
- **Rooms.** The same page as on the phone, with larger buttons. **Pause everywhere** and **Resume what I paused** are at the top. The rooms are in a list, the ones that play together first. Tap another room to control that room. Tap this room's own row to show or hide what you can do with it: play together with another room, leave the group, move the music here or to another room, and play a line-in. Under the list is the volume of the group and of each room. Under those are the **scenes**: run one with a tap, undo it, save the rooms as they play now, remove one ([Scenes](scenes.md)). The tab says so when there is no other room. When this room plays together with others, a line under its name in the player says with which.
- **More.** A list like the phone's, with a page behind each row and a way back at the top of it: **Say something**, **Language** and **Backup** (the demo has neither), **Check my system** and, with Expert settings on, **Measure the room** ([Measuring](measuring.md)), which has the seat and blind test pages. After This app comes the **Expert settings** switch (see below), and what it turns on is under it. Under the list, in text actions like the rest of the window: **Start the small remote** (on a computer, not on the phone), which starts the icon in the menu bar or the tray, with the switches **Start the small remote when I sign in** and **Use the media keys with the small remote** next to it (the second says that sonostune then holds the place where the computer shows what plays, so the keys may stop reaching Spotify or Music; see [The small remote](tray.md)); **New version**, the check for a new version, always; with Expert settings on, the music library (it lists the Sonos library too; the demo window has none, the command line demo has a small made-up library) and **Play from this computer** (a file, a folder or a link, or drop one on the window, and add a folder to the queue or replace the queue with a folder, which asks first when the queue has songs); and **Stop sharing** while songs are being shared, whatever the switch says. Rooms, Alarms, Favourites and Automatic are tabs, so they are not in the list. Escape goes back from a page to the list, unless a question, a menu or a text box has it first (then the first Escape closes that and the second goes back). A measurement or a blind test that runs takes the page over, and so does the Stop of an announcement.
- **Say something** (on the More tab). A text box with **say it** speaks the message through this computer's voice. **play a sound** plays a file from this computer, like a doorbell. Pick **this room** or **every room**, and switch on **own volume** to give the announcement its own volume. A room with a volume limit stays under it, and the window says when it did. While it plays there is a **stop** button, and stopping puts the music and the volume back. So does closing the window in the middle of one. If a room plays music you started in another app, like Spotify, the window asks first, because that music can't be put back. On Android the phone's own text to speech reads the message (see [the phone](phone.md)); with no engine installed the **say it** button is dimmed and the page says what to install. The same thing works from a terminal with `say` and `announce`.

If the names of the tabs do not fit the width (Dutch, or large text), the last ones go into a menu at the end of the row. The row never scrolls sideways. Tab and Shift+Tab move through the player and the tabs, the arrow keys move between tabs and open the one they land on, and Enter opens the tab that has the focus. A running measurement, a blind test and an announcement take the page over until they end: the tabs wait, the player stays, and the Stop of each is always in view.

Each part has its own page: [rules and timers](rules-and-timers.md), [music](music.md) and [measuring](measuring.md).

The window only shows what your speaker has. No sub, no sub slider. No TV input, no TV settings.

## Expert settings

On More, right after This app, is the switch **Expert settings**, with one line under it that names what it brings up on this device. It is off at first. It takes effect at once, needs no restart, and the choice is kept on this device in the settings folder (`expert.txt`; a missing or unreadable file means off). The phone, the computer's window and a tablet all have it. What the switch turns on appears under it, so it stays where it is when you press it.

**Version 0.5.1 showed all of this by default.** If you used it there, turn the switch on to get it back. Behind the switch:

- **Measure the room**, with the seat and blind test pages ([Measuring](measuring.md)).
- **Play from this computer**: a file, a folder or a link, and the two buttons that add a folder or replace the queue with one ([Music](music.md)). A tablet plays a link.
- **The music library**, which lists the library you set up in the Sonos app and the music servers on your network, with a search box inside a group and a small cover on each row ([Music](music.md#music-from-a-nas-or-media-server), [the Sonos library](music.md#the-music-library-you-set-up-in-sonos)).
- **Share a profile** as text and as a QR code, and, on Android with NFC, writing a profile to a tag ([Sharing a profile](rules-and-timers.md#sharing-a-profile)).
- **The status light and the button lock** in a new rule ([Rules and timers](rules-and-timers.md)).

The line under the switch lists only what the window you have open brings up: a narrow window shows the phone's screens, which have no music library, no buttons to play from the computer and no status light or button lock in a rule, and a phone or a computer without NFC does not name the tag.

Not behind it: Say something, the volume ceiling in a new rule, and the box to paste a profile somebody sent you (it has its own title on the Sound page, **Use a profile somebody sent you**).

The switch hides ways in, nothing else. It sends nothing to the speaker and stops nothing. A measurement, a blind test or a running announcement keeps its page and its Stop. Songs being shared keep **Stop sharing**. Turning the switch off while the phone waits for you to hold it to a tag ends that wait. A rule with a light or a lock stays in the list, in words, with **Remove**. If you turn the switch off while a form holds a hidden choice, the choice is cleared, not saved. A page of a hidden part that is open goes back to More. What comes from outside still works: a file or folder dropped on the window, a link or file shared to the Android app, a profile link or code sent to you, and a tap on an NFC tag you wrote before. The command line has every command, whatever the switch says. The demo does not keep the switch.

## Live updates

The window changes at once when the track, the volume or a setting changes, also from the Sonos app. The speaker tells sonostune about the change and the window reads it again right away. It still checks every 10 seconds as a safety net. For this the speaker has to reach your computer, so the first time your Mac may ask whether sonostune may accept incoming connections. Saying no is fine: the window then checks every 2 seconds instead, and may say so in the line under the controls. If you allow it later, sonostune picks live updates up again by itself within a minute. It does the same after a speaker restart, a change of Wi-Fi or when the computer wakes up. `sonostune now` always asks the speaker once and doesn't use this.

## Language

sonostune comes in English and Dutch (Nederlands). It starts in the language your computer is set to, and in English when it has no text for that language. To pick one yourself, use **Language** under the More tab: **this computer's language**, **English** or **Nederlands**. The choice is kept in the settings folder (`language.txt`) and applies the next time you open sonostune, and the window tells you so. On a command line, `SONOSTUNE_LANGUAGE=nl sonostune status` (or `en`) wins over everything else, for that one run. Everything you read follows the language: the window, the messages and errors, the chart and the picture of a measurement. The commands, the options, the words you type in rules and the `--json` field names and error codes stay the same in every language, and so does the help text of `--help`, which is English.

## A narrow window

A window narrower than 600 points, and a phone, shows one screen at a time, with a bar at the bottom for Playing, Sound, Sleep and More. See [The phone](phone.md). A tablet (an Android device with a shorter side of 600 points or more) gets the computer's window, with controls 48 points high. Its More tab has the phone's **Backup** page, with the phone's own file picker, and a question before a restore goes away when you leave the page or the app. A phone held sideways keeps the phone's screens, with the transport beside the title and the volume next to the progress, so both are in view above the system's bar.

## Screenshots

The pictures below are from the demo (`sonostune --demo`), a made-up speaker.

![The computer's window: the player in a column on the left, and the Sound tab with sliders for sub, bass, treble, height and the TV delay, the modes, and the profiles](images/window-sound.png)

![The Rooms tab: Pause everywhere, the rooms playing together and the other rooms, then the volume of the group and of each room](images/window-rooms.png)

![The More tab with Expert settings off: Say something, Check my system, the Expert settings switch with its help line, and the check for a new version](images/window-more-off.png)

![The More tab with Expert settings on: Measure the room, the music library and the buttons to play a file, a folder or a link are under the switch, which has not moved](images/window-more.png)

![A narrow window on a computer, 520 points wide, shows the phone's screens: More has the switch, and the line under it names only measuring the room and sharing a profile](images/window-more-narrow.png)

![The Sound tab with Expert settings off: Use a profile somebody sent you is there, sharing a profile is not](images/window-sound-sharing-off.png)

![The Sound tab with Expert settings on: Share a profile is there as well](images/window-sound-sharing-on.png)

![The Automatic tab with Expert settings off: More options holds only the volume ceiling](images/window-automatic-more-off.png)

![A tablet, 800 by 1116 points: the player across the top, the tabs under it, and the Rooms tab with larger buttons](images/window-tablet.png)

The rooms in the Rooms and tablet pictures are made up for the pictures: the demo has one room.

![The phone layout, Playing: the cover, the buttons, the volume and four profiles, with the bar for Playing, Sound, Sleep and More at the bottom](images/window-phone.png)

![The phone layout, Sound: the profiles and the sliders for sub, bass, treble and height, each with a minus and a plus](images/window-phone-sound.png)

The other phone screens are in [The phone](phone.md).
