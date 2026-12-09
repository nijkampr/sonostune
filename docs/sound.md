# What sonostune can do

- **Every sound setting** the speaker has. Settings for hardware you don't have stay hidden: if there is no sub, we hide the sub slider. The full list:
  - volume, bass, treble and loudness
  - sub level, surround level, and height level (the up-firing speakers for Dolby Atmos)
  - night sound and speech enhancement
  - home theatre extras: surround speakers on or off, ambient or full surround for music, the surround level for music, the TV delay (dialog sync), and the sub crossover on a Sonos Amp. Each one shows only when the speaker has it and gives a value Sonos allows. Sub polarity and the rear delays are not here: we looked in the SoCo project, which lists the Sonos settings, and found no names or ranges for them, and a wrong guess could leave a speaker sounding wrong
  - the status light and the button lock
  - Trueplay on or off
  - the volume the speaker jumps to when the TV turns on
- **A fixed volume.** A Port, an Amp or a Connect can have its volume set to fixed in the Sonos app, and then it ignores every volume command. When the speaker says so, the window shows no volume slider and one line that says why. `fade`, `ceiling` and an announcement with `--volume` stop at the start, change nothing, and tell you to set the volume to variable in the Sonos app first. Not tried on a real Port or Amp yet: if yours says nothing about it, open an issue on GitHub.
- **Undo.** Every change keeps the sound from before it, so one click or `sonostune undo` puts it back. Each room has its own undo step. A volume change to a group of rooms keeps how loud every room was, and undo puts them all back.
- **Profiles.** Four starting points (`film`, `music`, `late`, `party`) and your own, saved from whatever the speaker sounds like right now. A profile can be shared as a short text (see "Sharing a profile").
- **The TV audio format, live.** Dolby Atmos, Dolby or PCM (plain uncompressed sound), straight from the speaker. The Sonos app doesn't show this. On a speaker that plays Atmos, when the TV sends something lesser, the window says why in one line and lists what to check (the TV's sound output setting, the HDMI port and cable, the app, the content), and `sonostune status --why` prints the same. It shows only while the speaker plays the TV. A speaker counts as an Atmos speaker when it answers a height level or is a known Atmos model (Arc, Arc SL, Arc Ultra, Beam (Gen 2), Era 300). Nothing shows when the TV already sends Atmos, for a format we don't know, or on a speaker without Atmos. `status --why` says in one sentence when it can't tell whether the speaker plays Atmos, or when the TV is not the source.
- **What Trueplay changed.** Sonos never shows the correction Trueplay applies. We measure it with your computer's microphone, draw it, and show which parts are real and which are measurement noise.
- **Play a file from this computer** on the speaker. It starts quickly because we serve it the way Sonos likes it.
