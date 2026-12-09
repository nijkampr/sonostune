# The window

Run `sonostune` with no command (or open the app) and the window opens on your speaker. It is one column. From the top:

- **Now playing.** The track, where it comes from, the time, and the buttons: previous, pause, next, **Sleep** and **Fade...**.
- **The TV card,** when the speaker plays the TV: the audio format (Dolby Atmos, Dolby or PCM), and on an Atmos speaker a short line about why the TV is not sending Atmos, when it is not.
- **Volume,** with minus and plus, and the **Volume ceiling** switch and slider. For a group of rooms there is a slider for the group and one for each room.
- **EQ.** Sub, bass, treble, height and the TV delay. A speaker without a sub has no sub slider, and one without a TV input has no night mode or speech setting.
- **Modes.** Loudness, night sound, Trueplay and speech enhancement.
- **Profiles.** The four built-in profiles and your own, a box to save the current sound, **for a while** (a profile that goes back by itself) and **share a profile**. **Undo** puts the sound from before the last change back.
- **Automatic profiles, favourites, the music server, the queue and alarms.** Each part opens when you click it. Favourites and the music server show only on a real speaker, not in the demo.
- **Measure.** One button to measure the room. See [Measuring](measuring.md).
- **Play.** Play a file, a folder or a link, or drop one on the window.

Each part has its own page: [rules and timers](rules-and-timers.md), [music](music.md) and [measuring](measuring.md).

The window only shows what your speaker has. No sub, no sub slider. No TV input, no TV settings.

## Live updates

The window changes at once when the track, the volume or a setting changes, also from the Sonos app. The speaker tells sonostune about the change and the window reads it again right away. It still checks every 10 seconds as a safety net. For this the speaker has to reach your computer, so the first time your Mac may ask whether sonostune may accept incoming connections. Saying no is fine: the window then checks every 2 seconds instead, and may say so in the line under the controls. If you allow it later, sonostune picks live updates up again by itself within a minute. It does the same after a speaker restart, a change of Wi-Fi or when the computer wakes up. `sonostune now` always asks the speaker once and doesn't use this.

## A narrow window

A window narrower than 600 points, and a phone, shows one screen at a time. See [The phone](phone.md).

## Screenshots

The pictures below are from the demo (`sonostune --demo`), a made-up speaker.

![The top of the window: the track playing, the TV card, volume and sound sliders](images/window-top.png)

![Further down: saving a profile, a profile for a while, automatic profiles, the queue, alarms and the measure button](images/window-more.png)

![The phone layout: one room at a time, with now playing and volume](images/window-phone.png)

![The phone layout, second screen: the sound settings](images/window-phone-sound.png)
