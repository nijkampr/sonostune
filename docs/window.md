# The window

Run `sonostune` with no command (or open the app) and the window opens on your speaker. It is one column. From the top:

- **One card for what plays.** With music it shows the track, where it comes from, the time, whether Trueplay is on and whether the room is muted (the word **muted** is a button: it turns the sound back on at the volume the speaker has), and when the speaker says, the sound quality of the file (for example "FLAC, 16-bit, 44.1 kHz"). The buttons are previous, pause, next, **Sleep** and **Fade...**, only those the source supports. There is no separate TV box while music plays.
- **The TV, when it is the source.** The same card shows the TV's audio format (Dolby Atmos, Dolby or PCM) in big letters instead of a track. On an Atmos speaker, when the TV sends something lesser, a short line says why and what to check. A speaker that plays nothing shows a box with the format and status.
- **Volume,** with minus and plus (on a muted room, plus and the slider turn the sound back on at the volume you ask for, and minus changes the volume and leaves it muted; there is no button to mute, use `sonostune mute`), and the **Volume ceiling** switch and slider. For a group of rooms there is a slider for the group and one for each room.
- **EQ.** Sub, bass, treble, height and the TV delay. A speaker without a sub has no sub slider, and one without a TV input has no night mode or speech setting.
- **Modes.** Loudness, night sound, Trueplay and speech enhancement.
- **Profiles.** The four built-in profiles and your own, a small × by each profile you saved (it asks first, and a profile an automatic rule uses can't be removed), a box to save the current sound, **for a while** (a profile that goes back by itself) and **share a profile** (its text, and a QR code for a phone). **Undo** puts the sound from before the last change back.
- **Automatic profiles, favourites, the music server, the queue and alarms.** Each part opens when you click it. Favourites and the music server show only on a real speaker, not in the demo.
- **Say something.** A text box with **say it** speaks the message through this computer's voice. **play a sound** plays a file from this computer, like a doorbell. Pick **this room** or **every room**, and switch on **own volume** to give the announcement its own volume. A room with a volume limit stays under it, and the window says when it did. While it plays there is a **stop** button, and stopping puts the music and the volume back. So does closing the window in the middle of one. If a room plays music you started in another app, like Spotify, the window asks first, because that music can't be put back. On Android the phone's own text to speech reads the message (see [the phone](phone.md)); with no engine installed the **say it** button is dimmed and the page says what to install. The same thing works from a terminal with `say` and `announce`.
- **Measure.** One button to measure the room. See [Measuring](measuring.md).
- **Play.** Play a file, a folder or a link, or drop one on the window.

Each part has its own page: [rules and timers](rules-and-timers.md), [music](music.md) and [measuring](measuring.md).

The window only shows what your speaker has. No sub, no sub slider. No TV input, no TV settings.

## Live updates

The window changes at once when the track, the volume or a setting changes, also from the Sonos app. The speaker tells sonostune about the change and the window reads it again right away. It still checks every 10 seconds as a safety net. For this the speaker has to reach your computer, so the first time your Mac may ask whether sonostune may accept incoming connections. Saying no is fine: the window then checks every 2 seconds instead, and may say so in the line under the controls. If you allow it later, sonostune picks live updates up again by itself within a minute. It does the same after a speaker restart, a change of Wi-Fi or when the computer wakes up. `sonostune now` always asks the speaker once and doesn't use this.

## Language

sonostune comes in English and Dutch (Nederlands). It starts in the language your computer is set to, and in English when it has no text for that language. To pick one yourself, use the **language** row at the bottom of the window: **this computer's language**, **English** or **Nederlands**. The choice is kept in the settings folder (`language.txt`) and applies the next time you open sonostune, and the window tells you so. On a command line, `SONOSTUNE_LANGUAGE=nl sonostune status` (or `en`) wins over everything else, for that one run. Everything you read follows the language: the window, the messages and errors, the chart and the picture of a measurement. The commands, the options, the words you type in rules and the `--json` field names and error codes stay the same in every language, and so does the help text of `--help`, which is English.

## A narrow window

A window narrower than 600 points, and a phone, shows one screen at a time, with a bar at the bottom for Playing, Sound, Sleep and More. See [The phone](phone.md).

## Screenshots

The pictures below are from the demo (`sonostune --demo`), a made-up speaker.

![The top of the window: one card for what plays, with Trueplay and the sound quality, then volume, sound sliders and profiles](images/window-top.png)

![Further down: the queue, alarms, the measure button and the play buttons](images/window-more.png)

![The phone layout, Playing: the cover, the buttons, the volume and four profiles, with the bar for Playing, Sound, Sleep and More at the bottom](images/window-phone.png)

![The phone layout, Sound: the profiles and the sliders for sub, bass, treble and height, each with a minus and a plus](images/window-phone-sound.png)

The other phone screens are in [The phone](phone.md).
