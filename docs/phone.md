# The phone (Android test build)

There is no phone app to install yet. The Android test build is for trying things out; the technical notes are in [android/README.md](../android/README.md).

## A narrow window, and the phone

A window narrower than 600 points shows one screen at a time instead of the whole column. The window opens wider than that on a computer, so you only see it when you make the window narrow, and on a phone. Try it with `SONOSTUNE_SIZE=480x1200 sonostune`.

To look at a screen without a phone, make a picture of it: `SONOSTUNE_SHOT=/tmp/sound.bmp SONOSTUNE_SCREEN=sound sonostune --demo` saves one and closes. `SONOSTUNE_SIZE` sets the window's size (like `480x1200`) with or without a picture, but a window is never under 400 wide. Only with `SONOSTUNE_SHOT` may it go down to 360. `SONOSTUNE_TEXT_SIZE` sets the text size the way the phone's setting does, from 0.8 to 2 (`2` is the largest), and also works only together with `SONOSTUNE_SHOT`. `SONOSTUNE_GROUP=Kitchen` (with `SONOSTUNE_SHOT`) shows the room as playing together with Kitchen, for a picture of what Playing says then.

- **The bar at the bottom** has four places: **Playing**, **Sound**, **Sleep** and **More**. The one you are in has a line over it and brighter words. On every screen except Playing, a small player above the bar shows the song with a pause or play button; a tap beside the button opens Playing. Like the bar it reaches both edges of the screen, and its words and button stay clear of the camera hole.
- **Playing** has what plays, the volume (for a group: the group's slider), your profiles and a button for the queue. **Undo** is right under the volume, so a volume change is one tap from being undone. The room's name is at the top with an arrow beside it, and a tap on it opens **Rooms**. When the room plays together with others, a line under the name says which rooms, because the one volume slider moves them all.
- **More** is a list: **Rooms** (plays together with, join, leave, move the music, line-in, pause everywhere, the volume of each room in a group, and switch room), **Favourites** (left out in the demo), **Alarms**, **Automatic profiles** (while they are on or the phone runs clock rules) and **Measure** (measuring, seats and the blind test).
- **Sleep** has the sleep timer and, under it, the fade by hand (fade out or in over a while, stop the fade).
- **Sound** is one tap from there. It has bass, treble and the rest, and Back returns to Playing. Every slider has a minus and a plus, one step for each tap, and the value stands above the slider and again above your finger while you drag, so your finger never covers it. The modes are switches that say On or Off, and speech is one row of five choices. A screen reader says the name and value of each slider, and "bass lower" and "bass higher" for the buttons. **Undo** is at the bottom of the screen, so a slider change is undone from the screen where you made it. A speaker without a sub has no sub slider, and one without a TV input has no night mode or speech setting.
- Every button and slider is at least 48 points tall, so a thumb can hit it. On a phone the text follows the text size you set in the phone's settings. Nothing is wider than the screen, in English and in Dutch, also at the largest text size: a long title ends in "...", and other words wrap.
- Turning the phone keeps you on the screen you were on.
- While automatic profiles are on, the room screen has a button to switch them off. The rules themselves are made on a computer for now.
- **Back** (the phone's button and the gesture) goes one page back: from a page under More to More, from Sound, Sleep, More and the queue to Playing, and out of the app from Playing. **Rooms** goes back to where you opened it from: Playing when you tapped the room's name, More when you tapped its row. An open question or menu is closed first, and the page stays.
- Every page under More, and the queue, has an arrow at the top next to its heading ("Back to More" or "Back to Playing" for a screen reader) that does the same as Back. It is 48 points wide and tall. The bar is also a way back: a tap on More from a page under it opens More.
- A screen reader is told that the page is cut off above the bar and the small player: what is scrolled out of sight under them is not offered as if it were there (a reader may still be offered the one item after the last visible one, so it can scroll to it).
- The window is drawn edge to edge and keeps clear of the status bar, the camera hole, the gesture bar and the keyboard itself. The bar reaches the bottom of the screen with its words above the gesture bar, and goes away while the keyboard is up, so it never sits on top of a text box. The last item of every page can be scrolled clear of the bar and the small player. The screens before a room is chosen (the address and the list of rooms) have no bar. Turned sideways the window is wide, so the computer's layout shows: it keeps inside the same space, and a screen reader is told the page is cut off at its edges, so what is scrolled out of sight is not listed under the bars (a test in `fit.rs` checks every control).
- The layout grows with the text size up to 1.5 and the text takes the rest (text size 2 is a layout of 1.5 with the text 4/3 as big), so a 360 wide phone has 240 points to draw in at the largest text size.
  - **Favourites:** one button for each favourite. A tap plays it. A playlist or an album that would replace songs in the queue asks first.
  - **Sleep timer:** the same lengths as on the computer, and **off**. The time left shows at the top. The button is not there when nothing plays, or when the speaker said no to a timer for this music.
  - **Alarms:** each alarm has its time and days, a button to switch it on or off and one to remove it (it asks once more). Below them you type a time, pick the days and what plays, and tap **add**.
  - **Queue:** tap a track to play it, or **remove** to take it out. Moving tracks, emptying the queue and saving it as a playlist stay on the computer.
- Playing a file or a folder from this computer is not on the phone screens, and rules are made on a computer.

## Measuring with the phone's microphone (Android test build)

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

### A profile from a QR code

This needs the Android test build. A link to a profile can come from a scan or from a page, so the window asks before it saves.

`sonostune export evening --qr` on a computer, or **share a profile** in the window, shows a QR code. Scan it with the phone's camera and open the link in sonostune. The window asks **Save this profile?** with the profile's name and the open room's name. **save it** saves the profile, like `import`. It is never played or applied, nothing on the speaker changes, and a profile with the same name is never replaced. The phone must have the room open, because the window asks about the open room. The link holds the profile's name and sound settings only, no volume and nothing about your account. See [Sharing a profile](rules-and-timers.md#sharing-a-profile).

## Profiles from the app icon and from an NFC tag (Android test build)

Switch the sound without opening the app.

- **The app icon.** Long-press the sonostune icon. The menu lists **Film**, **Music**, **Late**, **Party** and the profiles you saved. Pick one and it is applied to your **favourite room**, the room you used last. A short message says what happened, also when the app is closed. The list is made when the app opens and again when it leaves the screen, so a profile you just saved is on the menu once you close or leave the app. A profile you removed is gone from the menu the same way. Until then, picking it says there is no such profile and changes nothing. Before you have picked a room, the message says to open sonostune once.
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
