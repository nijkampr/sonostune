# A made-up language for the tests: English with "xx: " in front, so a test can tell it from English.
# It is not shipped.
# A message is whole sentences with named values. The commands and file names in them are made by the
# program and passed in, so they are never changed by a translation.
#
# For translators: { $name } is a value the program fills in. Keep every name as it is and move it where
# your sentence needs it. A word in [ ] inside a { $name -> ... } block is a key the program picks: keep
# the keys as they are and translate only the text after them. The line with * is the one used when no
# key fits.

# Said first in every message about a speaker that is not back. The window shows it as a problem.
recover-stuck = xx: The speaker is not back yet.

# { $why } is the reason from the computer, for example "disk full".
recover-no-note = xx: Couldn't keep a note of what the speaker had ({ $why }), so if sonostune is closed halfway it can't put things back by itself. It still puts them back when it finishes.

# { $file } is the path of the note file. { $command } is a command to type, for example sonostune recover --forget --room "Den". Keep it exactly as it is.
recover-way-out-file = xx: To skip the put-back, delete { $file }. That works even when the speaker is off. Or run: { $command }. Either one leaves the speaker as it is now.
# { $command } is a command to type. Keep it exactly as it is.
recover-way-out-command = xx: To skip the put-back, run: { $command }. It leaves the speaker as it is now.

# { $why } is the reason from the computer.
recover-note-stays = xx: The note couldn't be removed ({ $why }), so it is looked at again at the next start.
# { $file } is the path of the note file.
recover-note-stays-file = xx: The note couldn't be removed ({ $why }), so it is looked at again at the next start. Delete { $file } by hand.

# { $room } is the name of the room. { $why } is the reason from the computer.
recover-lock-failed = xx: A note about a run for { $room } that ended halfway is there, but we couldn't take the room's lock ({ $why }), so we can't tell whether a run still uses it. We put nothing back.
recover-unreadable = xx: A note about a run for { $room } that ended halfway is there, but it can't be read right now ({ $why }). We try again at the next start.
recover-unreachable = xx: A run for { $room } ended halfway, and we couldn't reach the speaker to put things back. Check that it is on and on the same Wi-Fi. We try again at the next start, and only put back what still looks like ours.

# { $why } says what is wrong with the note, for example "it is dated in the future".
recover-unusable = xx: A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We removed it and changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.
recover-unusable-kept = xx: A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.

# { $age } is a length of time made by the recover-age messages, for example "3 hours". { $held } says what the note held, for example "sub was 4".
recover-too-old = xx: A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing and removed the note. Check { $room } in the Sonos app.
recover-too-old-kept = xx: A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing. Check { $room } in the Sonos app.

# { $count } is a whole number. The keys are Fluent's plural categories for your language.
recover-age-days = { $count ->
    [one] xx: { $count } day
   *[other] xx: { $count } days
  }
recover-age-hours = { $count ->
    [one] xx: { $count } hour
   *[other] xx: { $count } hours
  }
recover-age-minutes = { $count ->
    [one] xx: { $count } minute
   *[other] xx: { $count } minutes
  }

recover-ended-auto = xx: Last time automatic profiles for { $room } ended before it finished (sonostune was closed or the computer lost power).
recover-ended-measure = xx: Last time the measurement of { $room } ended before it finished (sonostune was closed or the computer lost power).
# { $list } is a list of short items made by the recover-item and recover-now messages, separated by commas, for example "volume 20, Trueplay on".
recover-put-back = xx: Put back: { $list }.
recover-left-alone = xx: Left alone, because it changed since: { $list }.
recover-failed = xx: Couldn't put back: { $list }. Set that by hand in the Sonos app, or we try again at the next start.

# { $setting } is the name of a setting, for example "sub". { $value } is its value, for example "+4".
recover-now = xx: { $setting } is { $value } now
# { $level } is a number.
recover-item-volume = xx: volume { $level }
# { $state } is a key the program picks: is-on or is-off. Keep the keys.
recover-item-trueplay = { $state ->
    [is-on] xx: Trueplay on
   *[is-off] xx: Trueplay off
  }
# { $label } is the name of a source, for example "TV".
recover-item-source = xx: the source ({ $label })

# { $other } is the name of a room. { $hint } is a whole sentence that says how to join the group by hand.
recover-group-other = xx: { $room } was not put back in its group, because the device at { $other }'s old address is not { $other } any more. { $hint }
recover-group-silent = xx: { $room } was not put back in its group, because nothing answered at { $other }'s old address. { $hint }

# { $volume } is a number. { $trueplay } is a key the program picks: is-on or is-off. Keep the keys.
recover-cannot-measure = xx: This version of sonostune can't measure, so it can't put { $room } back by itself. Before the measurement the volume was { $volume } and Trueplay was { $trueplay ->
    [is-on] on
   *[is-off] off
  }. Set them in the Sonos app.

recover-forget-busy = xx: A measurement or automatic profiles is running for { $room }, and it uses the note. Stop that first, then try again.
recover-forget-none = xx: There is no note for { $room }. Nothing to forget.
recover-forget-done = xx: Removed the note for { $room }.
recover-forget-nothing-back = xx: Nothing was put back.
recover-forget-check = xx: Nothing was put back, so check { $room } in the Sonos app.
# { $held } says what the note held, for example "sub was 4".
recover-held = xx: It said { $held }.
recover-held-unreadable = xx: It couldn't be read ({ $why }), so we don't know what it held.

# ------------------------------------------------------------------------------------------------
# The window (src/ui/gui).
#
# Most of the window shows its words in capitals, whatever is written here. Write them the way a
# person would say them. A { $name } is a value the program fills in. Names, rooms, commands, file
# names, times and numbers are made by the program and passed in: never change them.
# ------------------------------------------------------------------------------------------------

# --- the start of the window and the screens before the speaker is chosen

# { $why } is the reason from the computer.
window-cant-open = xx: couldn't open the window: { $why }
window-searching = xx: Looking for Sonos speakers on this network. This takes a few seconds.
window-pick-title = xx: which room?
window-pick-hint = xx: sonostune remembers your choice. You can switch rooms later from the top of the window.
window-pin = xx: pin
window-pinned = xx: pinned
window-pin-tip = xx: Pin this room to put it at the top of the list.
window-pinned-tip = xx: Pinned rooms come first. Click to unpin.
# Same words as window-music-look-again, kept apart so each can be translated for where it sits.
window-look-again = xx: look again
window-address-prompt = xx: room name or speaker address, like 192.168.1.20
window-connect = xx: connect
window-problem-heading-upnp-off = xx: speaker found, UPnP is off
window-problem-heading-missing = xx: no speaker yet
window-lost = xx: We can't reach the speaker right now. Check that it's on and on the same Wi-Fi. We keep trying.
window-worker-gone = xx: Part of sonostune stopped working. Close this window and open it again.

# Printed in the terminal the window was started from. Ctrl-C is a key to press: keep it as it is.
window-signal-closing = xx: closing sonostune and putting the speaker back, one moment
window-signal-waiting = xx: still putting the speaker back. Press Ctrl-C once more to quit without that.
window-signal-quit = xx: quitting without putting the speaker back. Check it in the Sonos app.
# { $why } is the reason from the computer.
window-ctrlc-failed = xx: sonostune: couldn't set up Ctrl-C ({ $why }). Close the window to put the speaker back, not the terminal.

# Printed in the terminal when the window is started with SONOSTUNE_SHOT to save a picture of itself (for checking the layout).
# { $path } is the file it saved. { $width } and { $height } are numbers of pixels.
window-shot-saved = xx: screenshot: { $path } ({ $width }x{ $height })
# { $why } is the reason from the computer.
window-shot-failed = xx: screenshot failed: { $why }

# --- closing the window while the speaker is put back

window-closing = xx: Putting the sound back, then this window closes. It can take a few seconds.
window-check-measuring = xx: Check the volume, Trueplay and what was playing in the Sonos app.
window-check-sound = xx: Check the volume, bass, treble and the other sound settings in the Sonos app.
window-quit-title = xx: the speaker isn't back yet
# { $check } is a whole sentence that says what to check by hand: window-check-measuring or window-check-sound.
window-quit-question = xx: Close anyway? { $check }
window-keep-waiting = xx: keep waiting
window-close-anyway = xx: close anyway
# Printed in the terminal the window was started from. { $check } is a whole sentence, as above.
window-closed-early = xx: sonostune closed before the speaker was back. { $check }

# --- the top of a room

window-reading-speaker = xx: reading the speaker
window-switch-room = xx: switch room
window-switch-room-tip = xx: Pick another Sonos room on this network.
# { $rooms } is the names of the other rooms, separated by commas, for example "Kitchen, Den".
window-plays-together = xx: plays together with { $rooms }
window-leave-group = xx: leave group
window-leave-group-tip = xx: Play on this room's own again.
window-join = xx: join...
window-join-tip = xx: Play together with another room.
window-join-note = xx: plays what that room plays. a soundbar on the tv loses the tv sound until it leaves the group and you press tv.

# window-hud-* are short labels the window shows in capitals, so keep them short and say them as a label.
window-hud-tv-input = xx: tv input
window-hud-now = xx: now
window-hud-playing-label = xx: playing
window-hud-no-tv-sound = xx: no sound from the tv
window-hud-atmos = xx: atmos
window-hud-dolby = xx: dolby
window-hud-pcm = xx: pcm
window-hud-idle = xx: idle
window-hud-signal = xx: signal
window-hud-playing = xx: playing
window-hud-paused = xx: paused
window-hud-loading = xx: loading
window-hud-stopped = xx: stopped
window-trueplay-on = xx: trueplay on
window-trueplay-off = xx: trueplay off
window-trueplay-not-tuned = xx: room not tuned
window-muted = xx: muted
window-muted-tip = xx: Unmute it in the Sonos app or on the speaker.

# --- volume, sound settings and modes

window-section-volume = xx: volume
window-section-eq = xx: eq
window-eq-flat = xx: 0 = flat
# The names of the sound settings next to their sliders.
window-setting-sub = xx: sub
window-setting-bass = xx: bass
window-setting-treble = xx: treble
window-setting-surround = xx: surround
window-setting-height = xx: height
window-section-modes = xx: modes
window-mode-loudness = xx: loudness
window-mode-loudness-tip = xx: Fuller bass and treble at low volume.
window-mode-night = xx: night
window-mode-night-tip = xx: Quiet sounds louder and loud ones softer, for late evenings.
window-mode-trueplay = xx: trueplay
window-mode-trueplay-tip = xx: Sonos room tuning. Switch it off and on to hear what it does.
window-mode-speech = xx: speech
window-mode-speech-tip = xx: Makes voices easier to follow.
# The strengths of the speech setting, from none to the strongest.
window-speech-off = xx: off
window-speech-low = xx: low
window-speech-med = xx: med
window-speech-high = xx: high
window-speech-max = xx: max

# --- profiles

window-section-profiles = xx: profiles
window-profiles-undo = xx: undo puts the sound back
window-profiles-yours = xx: yours
window-profiles-name-hint = xx: name for the current sound
window-profiles-save = xx: save

# --- automatic profiles

window-section-auto = xx: automatic profiles
window-auto-only-open = xx: only while sonostune is open
window-switch-on = xx: on
window-switch-off = xx: off
window-auto-switch-tip = xx: Switch profiles by themselves, following the rules below. The sound from before is put back when no rule fits.
window-auto-following = xx: following the rules
window-auto-not-switching = xx: not switching
window-auto-no-rules = xx: No rules yet. Pick what to listen to, a profile, and press add.
# { $number } is the place of the rule in the list. { $rule } is the rule in words.
window-auto-rule = xx: { $number }. { $rule }
window-auto-never = xx: never fires
window-auto-remove = xx: remove
window-auto-when = xx: when
# What a rule listens to. window-trigger-* are short labels the window shows in capitals, so keep them short.
window-trigger-tv = xx: tv
window-trigger-music = xx: music
window-trigger-line-in = xx: line-in
window-trigger-any = xx: any
window-auto-between = xx: between
window-auto-and = xx: and
window-auto-both-or-empty = xx: (both, or leave empty)
window-auto-use = xx: use
window-auto-add = xx: add rule
window-auto-add-tip = xx: Rules are tried from the top. The first that fits wins.

# --- putting the sound back, and what the window says in its status line

window-putting-back = xx: Putting the sound back...
window-putting-back-before-measuring = xx: Putting the sound back before measuring...
window-measuring-drop = xx: measuring right now; drop the file again when the noise stops
window-measuring-link = xx: measuring right now; play the link when the noise stops
window-cant-see-rooms = xx: Couldn't see the other rooms. Check that the speaker is on and on the same Wi-Fi, then try again.
window-sharing = xx: Sharing your songs while this window is open.
# { $name } is the name of a file, a radio stream or a link.
window-playing-name = xx: playing { $name }

# --- the footer

window-replace-title = xx: Replace the queue?
# { $notice } is a whole sentence that says what is replaced, for example "This replaces the queue in Den (12 tracks)."
window-replace-question = xx: { $notice } The queue can't be put back afterwards.
window-replace-it = xx: replace it
window-cancel = xx: cancel
window-undo = xx: undo
window-undo-tip = xx: Put back the sound from before the last change.
window-play-file = xx: play a file
window-play-file-tip = xx: Play an audio file from this computer.
# The name of the filter in the box that picks a file: it lists audio files.
window-audio-files = xx: audio
window-play-folder = xx: play a folder
window-play-folder-tip = xx: Play every song in a folder, one after another.
window-drop-hint = xx: or drop a file, folder or playlist
window-link-hint = xx: paste a radio stream or audio link (http:// or https://)
window-play-link = xx: play link
window-play-link-tip = xx: Play a web radio stream or an audio link on this speaker. The speaker plays it from the internet.
window-queue-folder = xx: queue a folder
window-queue-folder-tip = xx: Put every song in a folder in the speaker's own queue, so the Sonos app shows them. Replaces the queue.
window-queue-add-folder = xx: add a folder to the queue
window-queue-add-folder-tip = xx: Put every song in a folder at the end of the speaker's queue. What plays now carries on.
window-sharing-label = xx: sharing your songs for the queue: keep this window open
window-stop-sharing = xx: stop sharing
window-stop-sharing-tip = xx: Stop sharing your songs with the speaker. What plays carries on, but the songs in the queue won't play.
window-previous-track = xx: previous track
window-previous-track-tip = xx: Back one song, or the start of this one.
window-next-track = xx: next track

# --- the strip with what plays now

window-strip-previous = xx: previous
window-strip-pause = xx: pause
window-strip-play = xx: play
window-strip-next = xx: next
window-sleep = xx: sleep
window-sleep-off = xx: Off
# { $time } is the time left, for example "20 min".
window-sleep-left = xx: { $time } left

# --- favourites

window-section-favourites = xx: favourites
window-favourites-source = xx: from the sonos app
window-favourites-cant-read = xx: can't read the favourites right now.
window-try-again = xx: try again
window-favourites-reading = xx: reading the favourites
window-favourites-none = xx: no favourites yet
window-favourites-none-hint = xx: add some in the sonos app, then press reload.
window-play = xx: play
# { $title } is the name of a favourite, a folder, a song or a file.
window-play-tip = xx: Plays { $title } on this speaker.
# { $notice } is a whole sentence that says what is replaced. { $title } is the name of what plays.
window-replace-and-play-question = xx: { $notice } playing { $title }.
window-replace-and-play = xx: replace and play
window-keep-queue = xx: keep the queue
window-show-fewer = xx: show fewer
# { $count } is a whole number.
window-show-all = xx: show all { $count }
window-reload = xx: reload
window-favourites-reload-tip = xx: Reads the favourites from the speaker again.

# --- music servers

window-section-music = xx: music server
window-music-on-network = xx: on your network
window-music-working = xx: working on it
window-music-looking = xx: looking for music servers
window-music-explain = xx: a music server on your network, such as a NAS (a storage box) or a computer sharing its music, with media sharing turned on.
window-open = xx: open
# { $title } is the name of a music server or a folder.
window-open-tip = xx: Look inside { $title }.
# Same words as window-look-again, kept apart so each can be translated for where it sits.
window-music-look-again = xx: look again
window-music-look = xx: look for servers
window-music-look-tip = xx: Searches the network. This takes a few seconds.
window-music-back = xx: back
window-music-servers = xx: servers
window-music-reading-folder = xx: reading the folder
window-music-empty = xx: nothing in here
window-add = xx: add
window-music-add-tip = xx: Puts it at the end of the queue and leaves what plays alone.
# { $count } is a whole number.
window-music-show-more = xx: show more ({ $count } left)
# { $shown } and { $total } are whole numbers.
window-music-showing-first = xx: showing the first { $shown } of { $total }.
# { $count } is a whole number of things the server has that sonostune does not show.
window-music-left-out = { $count ->
    [one] xx: { $count } item is left out: video or pictures.
   *[other] xx: { $count } items are left out: video or pictures.
  }

# --- the queue

# The queue changed in the Sonos app while the window showed it.
window-queue-changed = xx: The queue changed in the Sonos app. The list is up to date now. Try again.
window-section-queue = xx: queue
window-queue-cant-read = xx: can't read the queue right now.
window-queue-reading = xx: reading the queue
window-queue-empty = xx: the queue is empty
window-queue-empty-hint = xx: put songs in it with "queue a folder", or in the sonos app.
window-queue-play-tip = xx: Plays the queue from this track.
window-queue-up = xx: up
window-queue-up-tip = xx: Moves this track up one place.
window-queue-down = xx: down
window-queue-down-tip = xx: Moves this track down one place.
window-queue-remove = xx: remove
window-queue-remove-tip = xx: Takes this track out of the queue.
# { $place } is the place of the track in the queue. { $track } is the title and artist.
window-queue-row = xx: { $place }  { $track }
window-queue-reload-tip = xx: Reads the queue from the speaker again.
window-queue-empty-it-ask = xx: empty the queue
window-queue-empty-it = xx: empty it
window-queue-keep-it = xx: keep it
window-queue-name-hint = xx: playlist name
window-queue-save = xx: save as playlist
window-queue-save-tip = xx: Keeps the queue as a Sonos playlist.
# { $name } is the name the person typed.
window-queue-name-taken = xx: There is already a Sonos playlist called "{ $name }". Saving makes a second one with the same name.
window-queue-save-another = xx: save another

# --- alarms

window-section-alarms = xx: alarms
window-alarms-cant-read = xx: can't read the alarms right now. we keep trying.
window-alarms-reading = xx: reading the alarms
window-alarms-none = xx: no alarms
window-alarm-turn-off-tip = xx: Turn this alarm off.
window-alarm-turn-on-tip = xx: Turn this alarm on.
window-alarm-keep = xx: keep
window-alarm-yes-remove = xx: yes, remove
window-alarm-remove = xx: remove
window-alarm-remove-tip = xx: Remove this alarm. It asks once more first.
# { $plays } says what the alarm plays. { $volume } is a number. { $room } is the name of a room.
window-alarm-plays-volume = xx: { $plays }, volume { $volume }
window-alarm-plays-room = xx: { $plays }, in { $room }
window-alarm-plays-volume-room = xx: { $plays }, volume { $volume }, in { $room }
# { $count } is a whole number of alarms. { $command } is a command to type. Keep it exactly as it is.
window-alarms-unreadable = { $count ->
    [one] xx: { $count } alarm can't be shown here, see { $command } or the Sonos app.
   *[other] xx: { $count } alarms can't be shown here, see { $command } or the Sonos app.
  }
window-alarm-add = xx: add alarm
window-alarm-add-tip = xx: Adds an alarm in this room that plays the Sonos chime at a gentle volume.
# { $volume } is a number.
window-alarm-footnote = xx: times are the speaker's own clock. new alarms play the sonos chime at volume { $volume }.

# --- measuring the room

window-lost-measurement = xx: The measurement stopped unexpectedly. Check the volume and Trueplay in the Sonos app and put them back if they changed. Then try again.
window-measure-stopping = xx: stopping and putting your settings back
window-measure-done = xx: measured; the speaker is back the way it was
window-measure-starting = xx: starting
# { $room } is the name of the room.
window-measure-grouped-now = xx: { $room } is in a group now. Tick the box to take it out of the group for the measurement, then try again.
window-section-room = xx: room
window-room-what-changed = xx: what trueplay changed
# { $elapsed } and { $total } are numbers of seconds. { $log } is what the measurement is doing now.
window-measuring = xx: measuring, { $elapsed } of about { $total } s: { $log }
window-measure-stop = xx: stop
window-measure-stop-tip = xx: Stops the noise and puts everything back.
window-measure-start = xx: measure the room
window-measure-noise-title = xx: this makes noise
# { $quiet } and { $noise } are numbers of seconds. { $volume } is the volume the noise plays at.
window-measure-explain = xx: First { $quiet } seconds of listening to the quiet room, then about { $noise } seconds of pink noise (a steady hiss) at volume { $volume }. Put the computer where you sit. Trueplay switches on and off underneath; volume, Trueplay and what was playing go back afterwards.
# { $room } is the name of this room. { $others } is the names of the rooms it plays together with.
window-measure-group-ask = xx: { $room } is grouped with { $others }, and the noise would play in all of them. Take it out of the group for the measurement? It joins back when the measurement ends, also if you stop it. If it led the group, the other rooms join it again, but the music they played may not come back.
window-measure-ungroup-box = xx: yes, take it out of the group and put it back after
window-measure-force-box = xx: measure anyway
window-measure-play = xx: play the noise
window-compare-title = xx: compare newest with
window-compare-none = xx: none
window-compare-room-only = xx: the room itself (Trueplay off)
window-room-intro = xx: The Sonos app never shows what Trueplay changed. This measures it: pink noise from the speaker, Trueplay switched on and off underneath, this computer's microphone listening from your seat.
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Shown with the next message.
window-chart-summary = { $bands ->
    [one] xx: { $real } of { $bands } band changed for real. Measurement noise is ±{ $noise } dB.
   *[other] xx: { $real } of { $bands } bands changed for real. Measurement noise is ±{ $noise } dB.
  }
# { $pairs } is a whole number of pairs of measurements. { $secs } is a number of seconds. { $volume } is the volume. Shown after the previous message.
window-chart-summary-run = { $pairs ->
    [one] xx: { $pairs } pair of { $secs } s at volume { $volume }.
   *[other] xx: { $pairs } pairs of { $secs } s at volume { $volume }.
  }
# { $cut } and { $lift } are numbers of decibels with their sign, for example "-3.2". { $cut_hz } and { $lift_hz } are frequencies, for example "120 Hz".
window-chart-extremes-both = xx: Deepest cut { $cut } dB at { $cut_hz }, biggest lift { $lift } dB at { $lift_hz }.
window-chart-extremes-cut = xx: Deepest cut { $cut } dB at { $cut_hz }.
window-chart-extremes-lift = xx: Biggest lift { $lift } dB at { $lift_hz }.
window-chart-runs = xx: runs
# { $hz } is a number of hertz, { $khz } a number of kilohertz.
window-hz = xx: { $hz } Hz
window-khz = xx: { $khz } kHz

# --- the charts

# The legend over the chart. The window shows it in capitals.
window-plot-title = xx: Trueplay on − off
window-plot-noise = xx: □ noise
window-plot-real = xx: real
window-plot-compare-title = xx: older (grey) and newest
window-plot-compare-marked = xx: marked as different
# The unit under the frequency axis.
window-plot-axis-hz = xx: Hz
# { $number } is a number of thousands of hertz, for example 2 for 2000 Hz.
window-plot-tick-k = xx: { $number }k
# What shows when the pointer is on a band. { $hz } is a frequency, { $db } and { $range } are numbers of decibels, { $note } is a key the program picks: real, noise or buried. Keep the keys.
window-plot-readout = { $note ->
    [buried] xx: { $hz }  { $db } dB  ±{ $range }  · buried in room noise
    [noise] xx: { $hz }  { $db } dB  ±{ $range }  · within noise
   *[real] xx: { $hz }  { $db } dB  ±{ $range }
  }
# { $day } is the day of the month, { $month } the name of the month (from window-month), { $time } the time of day, for example "09:40".
window-when = xx: { $day } { $month } { $time }
# { $month } is a key the program picks, from m1 to m12. Keep the keys.
window-month = { $month ->
    [m1] xx: Jan
    [m2] xx: Feb
    [m3] xx: Mar
    [m4] xx: Apr
    [m5] xx: May
    [m6] xx: Jun
    [m7] xx: Jul
    [m8] xx: Aug
    [m9] xx: Sep
    [m10] xx: Oct
    [m11] xx: Nov
    [m12] xx: Dec
   *[other] xx: ?
  }

# How a list of items is joined. { $head } is the items so far and { $tail } the next one: keep the comma or use your language's separator.
list-comma = xx: { $head }, { $tail }
# Two items in a spoken list, for example "Mon and Fri".
list-and-two = xx: { $first } and { $second }
# The last item of a spoken list of three or more. { $rest } is the items before it, already joined, for example "Mon, Wed" and { $last } is "Fri".
list-and-last = xx: { $rest } and { $last }

# Alarms typed on the command line or in the window (src/domain/alarm.rs).
alarm-volume-zero = xx: An alarm at volume 0 would not make a sound. Use a number from 1 to 100.
# { $got } is what was typed.
alarm-volume-range = xx: The alarm volume goes from 1 to 100, not { $got }. Use a number from 1 to 100.
# { $text } is what was typed.
alarm-volume-unreadable = xx: Couldn't read "{ $text }" as a volume. Use a number from 1 to 100.
# { $text } is what was typed. The examples are what to type: keep 07:30 and 18:05.
alarm-time-unreadable = xx: Couldn't read "{ $text }" as a time. Use the 24-hour clock, like 07:30 or 18:05.
# { $text } is what was typed. once, daily, weekdays, weekends and mon,wed,fri are words the person types: keep them as they are.
alarm-days-unreadable = xx: Couldn't read "{ $text }" as days. Use once, daily, weekdays, weekends, or days like mon,wed,fri.
# The days an alarm rings on. Short day names are used in lists, for example "Mon, Wed and Fri".
alarm-days-once = xx: Once
alarm-days-every-day = xx: Every day
alarm-days-weekdays = xx: Mon to Fri
alarm-days-weekends = xx: Sat and Sun
alarm-days-none = xx: No days
# { $from } and { $to } are short day names, for example "Mon" and "Fri".
alarm-days-range = xx: { $from } to { $to }
alarm-day-mon = xx: Mon
alarm-day-tue = xx: Tue
alarm-day-wed = xx: Wed
alarm-day-thu = xx: Thu
alarm-day-fri = xx: Fri
alarm-day-sat = xx: Sat
alarm-day-sun = xx: Sun
alarm-days-own-schedule = xx: On its own schedule
# { $what } is the schedule as the speaker writes it.
alarm-days-own-schedule-with = xx: On its own schedule ({ $what })
# What an alarm plays.
alarm-plays-chime = xx: the Sonos chime
alarm-plays-unnamed = xx: nothing we can name
alarm-plays-chosen = xx: music chosen in the Sonos app

# Automatic profile rules (src/domain/auto.rs). tv, music, line-in and any are words the person types: keep them as they are.
# { $text } is what was typed.
rule-trigger-unknown = xx: '{ $text }' isn't something a rule can listen to. Use tv, music, line-in or any.
# { $text } is what was typed. 22:00-07:00 is what to type: keep that form.
rule-times-unreadable = xx: Couldn't read the times '{ $text }'. Write the start and the end in 24-hour time, like 22:00-07:00.
rule-times-same = xx: The start and the end of '{ $text }' are the same time, so the rule would never or always apply. Pick two different times.
# Keep "tv 22:00-07:00 Late": it is what to type.
rule-needs-source = xx: A rule needs a source and a profile, like: tv 22:00-07:00 Late
rule-needs-profile = xx: This rule has no profile. Add the name of one, like: tv 22:00-07:00 Late (sonostune profiles lists them).
rule-no-tv = xx: this speaker has no TV input
rule-no-line-in = xx: this speaker has no line-in
# The rule in a sentence. { $trigger } is a key the program picks: tv, music, line-in or any. Keep the keys. { $profile } is the name of a profile.
rule-says = { $trigger ->
    [tv] xx: when the TV is on, use { $profile }
    [music] xx: when music is playing, use { $profile }
    [line-in] xx: when the line-in is playing, use { $profile }
   *[any] xx: always, use { $profile }
  }
# The same with a time window. { $from } and { $to } are times like 22:00 and 07:00.
rule-says-window = { $trigger ->
    [tv] xx: when the TV is on, between { $from } and { $to }, use { $profile }
    [music] xx: when music is playing, between { $from } and { $to }, use { $profile }
    [line-in] xx: when the line-in is playing, between { $from } and { $to }, use { $profile }
   *[any] xx: between { $from } and { $to }, use { $profile }
  }
# Why a rule is in charge now. It fills "switched to ... because ...", so it has no full stop. { $trigger } is a key the program picks: keep the keys.
rule-because = { $trigger ->
    [tv] xx: the TV is on
    [music] xx: music is playing
    [line-in] xx: the line-in is playing
   *[any] xx: a rule for any time says so
  }
rule-because-window = { $trigger ->
    [tv] xx: the TV is on, between { $from } and { $to }
    [music] xx: music is playing, between { $from } and { $to }
    [line-in] xx: the line-in is playing, between { $from } and { $to }
   *[any] xx: it is between { $from } and { $to }
  }

# Picking a favourite, playlist, server or item by number or name (src/domain/library.rs). { $noun } is a key the program picks: favourite, playlist, server or item. Keep the keys and translate only the text after them.
# { $command } is a command to type, for example sonostune playlists.
library-see-list = xx: Run { $command } to see the list.
# { $number } is the number that was typed. { $count } is how many there are. { $see } is a whole sentence that says where to look at the list.
pick-no-number = { $noun ->
    [favourite] xx: There is no favourite number { $number }. You have { $count }. { $see }
    [playlist] xx: There is no playlist number { $number }. You have { $count }. { $see }
    [server] xx: There is no server number { $number }. You have { $count }. { $see }
   *[item] xx: There is no item number { $number }. You have { $count }. { $see }
  }
# { $see } is a whole sentence that says where to look at the list.
pick-say-which = { $noun ->
    [favourite] xx: Say which favourite, by its number or its name. { $see }
    [playlist] xx: Say which playlist, by its number or its name. { $see }
    [server] xx: Say which server, by its number or its name. { $see }
   *[item] xx: Say which item, by its number or its name. { $see }
  }
# { $query } is what was typed. { $see } is a whole sentence that says where to look at the list.
pick-none-called = { $noun ->
    [favourite] xx: No favourite is called "{ $query }". { $see }
    [playlist] xx: No playlist is called "{ $query }". { $see }
    [server] xx: No server is called "{ $query }". { $see }
   *[item] xx: No item is called "{ $query }". { $see }
  }
# { $names } is a list of entries with their numbers, for example "2) Jazz, 5) Jazz Classics".
pick-several = { $noun ->
    [favourite] xx: More than one favourite matches "{ $query }": { $names }. Use its number or more of its name.
    [playlist] xx: More than one playlist matches "{ $query }": { $names }. Use its number or more of its name.
    [server] xx: More than one server matches "{ $query }": { $names }. Use its number or more of its name.
   *[item] xx: More than one item matches "{ $query }": { $names }. Use its number or more of its name.
  }
# Nothing in a list of favourites or playlists. { $noun } is a key: favourite or playlist.
pick-empty = { $noun ->
    [favourite] xx: There are no Sonos favourites yet. Add one in the Sonos app, then try again.
   *[playlist] xx: There are no Sonos playlists yet. Add one in the Sonos app, then try again.
  }
pick-empty-here = xx: There is nothing here yet.
pick-see-back = xx: Run the same command without that last part to see what is here.
# Track numbers in the queue (src/domain/playqueue.rs).
# { $text } is what was typed.
track-unreadable = xx: Couldn't read "{ $text }" as a track number. Use a number like 3. Run sonostune queue to see the numbers.
track-zero = xx: Track numbers start at 1. Run sonostune queue to see the numbers.
# { $last } and { $first } are track numbers, written as a range to type, for example 5-3.
track-range-order = xx: Write the range from the smaller number to the larger one, like { $last }-{ $first }.
track-move-how = xx: Say which track goes where, like: sonostune queue move 5 to 2
# Songs a music server gave addresses for that we don't send on (src/domain/musicserver.rs). { $count } is a whole number.
musicserver-elsewhere = { $count ->
    [one] xx: { $count } song was left out: { $server } gave its song addresses on another machine, and we don't send those to the speaker. Check { $server }'s network or base address setting so it uses this address: { $host }.
   *[other] xx: { $count } songs were left out: { $server } gave song addresses on another machine, and we don't send those to the speaker. Check { $server }'s network or base address setting so it uses this address: { $host }.
  }
# What was left out of a list of music files (src/domain/tracklist.rs). { $count } is a whole number. The pieces are joined by the list-comma message into the next one.
tracklist-missing = xx: { $count } not found
tracklist-unsupported = xx: { $count } not a song file
tracklist-unreadable = { $count ->
    [one] xx: { $count } folder that couldn't be opened
   *[other] xx: { $count } folders that couldn't be opened
  }
tracklist-linked = { $count ->
    [one] xx: { $count } linked folder not opened
   *[other] xx: { $count } linked folders not opened
  }
tracklist-web = { $count ->
    [one] xx: { $count } web address
   *[other] xx: { $count } web addresses
  }
# { $list } is the pieces above, joined.
tracklist-left-out = xx: Left out: { $list }.
# Built-in profile descriptions (src/domain/profile.rs). { $profile } is a key: film, music, late or party.
profile-about = { $profile ->
    [film] xx: more sub and height for films
    [music] xx: close to flat, a little sub
    [late] xx: night sound and clearer speech, for late evenings
   *[party] xx: more sub and bass
  }
# { $name } is the name that was typed.
profile-name-bad = xx: '{ $name }' won't work as a profile name: use up to 40 characters, which can be the letters A to Z (no accents), digits, spaces, - or _. Pick another name.
profile-name-built-in = xx: '{ $name }' is a built-in profile. Pick another name.
# Sleep timer (src/domain/sleep.rs). 30m, 1h, 1h30m, 90 and off are what to type: keep them.
# { $text } is what was typed.
sleep-unreadable = xx: Couldn't read "{ $text }" as a sleep time. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
sleep-too-short = xx: A sleep timer needs at least 1 minute. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
sleep-too-long = xx: The longest sleep timer is 23 hours and 59 minutes. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
# Time left, in short form. { $hours } and { $minutes } are whole numbers.
sleep-left-none = xx: less than a minute
sleep-left-minutes = xx: { $minutes } min
sleep-left-hours = xx: { $hours } h
sleep-left-both = xx: { $hours } h { $minutes } min

# The name of a source of sound (src/domain/now.rs). { $source } is a key the program picks: keep the keys.
source-word = { $source ->
    [tv] xx: TV
    [line-in] xx: line-in
    [queue] xx: queue
    [spotify] xx: Spotify
    [radio] xx: radio
    [file] xx: a file from this computer
    [stream] xx: an internet stream
    [following] xx: another room
   *[nothing] xx: nothing
  }
# The same, for text that says what is playing, with line-in explained.
source-explained = { $source ->
    [line-in] xx: the line-in (a cable plugged into the speaker)
   *[other] xx: { $label }
  }
# The first line of the now-playing strip when the speaker gave no title. It starts with a capital in English.
source-headline = { $source ->
    [tv] xx: TV
    [line-in] xx: Line-in
    [queue] xx: Queue
    [spotify] xx: Spotify
    [radio] xx: Radio
    [file] xx: A file from this computer
    [stream] xx: An internet stream
    [following] xx: Another room
   *[nothing] xx: Nothing
  }
# The name of a setting (src/domain/setting.rs). { $setting } is a key the program picks: keep the keys.
setting-name = { $setting ->
    [vol] xx: volume
    [bass] xx: bass
    [treble] xx: treble
    [loudness] xx: loudness
    [sub] xx: sub
    [surround] xx: surround
    [height] xx: height
    [night] xx: night sound
    [speech] xx: speech enhancement
    [light] xx: status light
    [lock] xx: touch lock
    [trueplay] xx: trueplay
   *[tvvol] xx: fixed TV volume
  }
# { $name } is the name of a setting. { $min } and { $max } are numbers. { $raw } is what was typed.
setting-level-bad = xx: { $name } wants a number from { $min } to { $max }, got '{ $raw }'
setting-switch-bad = xx: { $name } is on or off, got '{ $raw }'
# off, low, med, high and max are words the person types: keep them.
setting-speech-bad = xx: speech enhancement is off | low | med | high | max, got '{ $raw }'
setting-tvvolume-bad = xx: fixed TV volume wants a number from 0 to 100, or off, got '{ $raw }'
# A one-line report of a change, for example "sub -> +4". { $name } is the name of a setting and { $value } its new value.
setting-describe = xx: { $name } -> { $value }
setting-needs-sub = xx: this speaker has no sub connected
setting-needs-surrounds = xx: this speaker has no surround speakers connected
setting-needs-height = xx: this speaker has no height (up-firing) speakers
setting-needs-tv = xx: this speaker has no TV input
setting-not-tuned = xx: This room has no Trueplay tuning yet. Tune it in the Sonos app first (Settings > System > the room > Trueplay). Trueplay tuning needs an iPhone or iPad.
# Where the speaker's sound comes from in a note about a run (src/domain/player.rs).
source-queue-label = xx: queue

# A value of a setting, shown to a person. { $value } is a key the program picks: on, off, low, med, high or max. Keep the keys.
setting-value = { $value ->
    [on] xx: on
    [low] xx: low
    [med] xx: med
    [high] xx: high
    [max] xx: max
   *[off] xx: off
  }

# Automatic profiles, the loop that runs them (src/app/auto.rs).
auto-unreachable = xx: Couldn't reach the speaker, so automatic profiles are waiting. Check that it is on and on the same Wi-Fi. We keep trying.
# Said first, then the next message.
auto-rule-gone = xx: That rule is gone.
auto-no-rule-fits = xx: No rule fits any more.
auto-off-now = xx: Automatic profiles are off.
# { $profile } is the name of a profile. { $why } is the reason.
auto-cant-switch = xx: Can't switch to '{ $profile }': { $why }. Remove that rule, or save a profile with that name.
auto-switch-failed = xx: Couldn't switch to '{ $profile }': the speaker didn't take it. Check that it is on and on the same Wi-Fi.
# { $because } says why, for example "the TV is on, between 22:00 and 07:00".
auto-switched = xx: Switched to '{ $profile }' by itself: { $because }. Undo puts the sound back.
# { $list } is the names of the settings that could not be set.
auto-couldnt-set = xx: Couldn't set { $list }.
# { $why } is the reason from the computer.
auto-note-clear-failed = xx: Couldn't remove the note about the sound switches ({ $why }). It is looked at again at the next start, and finds nothing to put back.
# { $names } is the settings that were not put back, for example "sub and height". { $count } is how many.
auto-no-read = { $count ->
    [one] xx: Couldn't read the speaker to check what you changed by hand, so { $names } was not put back.
   *[other] xx: Couldn't read the speaker to check what you changed by hand, so { $names } were not put back.
  }
auto-final-left = { $count ->
    [one] xx: Couldn't put back the sound: { $names } was not put back.
   *[other] xx: Couldn't put back the sound: { $names } were not put back.
  }
auto-keep-trying = xx: Couldn't put back { $names }. We keep trying; check them in the window or with sonostune status, then set them by hand.
# { $list } is the settings with the value they had, for example "sub to +4, volume to 20".
auto-set-by-hand = xx: Set { $list } by hand, or run sonostune undo.
# { $name } is the name of a setting, { $value } the value it had.
setting-set-to = xx: { $name } to { $value }
auto-put-back-done = xx: Put the sound back as it was before the automatic switch.
auto-internal-error = xx: sonostune hit an internal error. The sound was put back; start automatic profiles again.
# { $room } is the name of a room.
auto-already-running = xx: Another sonostune is already running automatic profiles for { $room }. Close it, then try again.
auto-busy-here = xx: Something else in sonostune is using this room (a measurement, or putting the sound back). Wait a moment, then try again.
auto-cant-measure = xx: Automatic profiles are running for { $room } in another sonostune, and they would change the sound during the measurement. Close that one (Ctrl-C there, or switch it off in its window), then measure.
# The rules (add, remove, list). { $rule } is the rule in a sentence, made by the rule-says messages.
auto-rule-exists = xx: That rule is already there: { $rule }.
# { $number } is the place of the rule in the list.
auto-rule-added = xx: Added rule { $number }: { $rule }. Rules are tried in this order, and the first that fits wins.
auto-times-both = xx: Fill in both times, like 22:00 and 07:00, or leave both empty to use the rule at any time.
auto-pick-profile = xx: Pick a profile for the rule first.
auto-switch-on = xx: Automatic profiles are on. The rules switch the sound while sonostune is open.
auto-switch-off = xx: Automatic profiles are off. If a rule had switched the sound, it is put back.
auto-no-rules = xx: There are no rules to remove.
# { $text } is what was typed. { $count } is how many rules there are.
auto-bad-number = xx: '{ $text }' isn't a rule number. Use a number from 1 to { $count }; sonostune auto list shows them.
auto-rule-removed = xx: Removed rule { $number }: { $rule }.
auto-list-line = xx: { $number }. { $rule }
# { $why } says why the speaker can't use the rule, for example "this speaker has no TV input".
auto-list-line-never = xx: { $number }. { $rule } (never fires: { $why })
# { $line } is the line from the rules file.
auto-unread-line = xx: Couldn't read this line in the rules file, so it does nothing: { $line }

# Everyday control: change a setting, undo, profiles, the TV input (src/app/control.rs).
# { $key } is what was typed.
control-no-setting = xx: there's no setting called '{ $key }'
# { $room } is the name of a room.
control-nothing-to-undo = xx: There is nothing to undo yet for { $room }. Undo puts back the sound from before your last change, so change something first.
control-undone = xx: put back the sound from before the last change
control-undo-partly = xx: Undo only partly worked
control-undo-then = xx: Run sonostune undo again to try once more.
# { $name } is the name of a profile. { $count } is how many settings were set.
control-profile-applied = { $count ->
    [one] xx: profile '{ $name }' applied ({ $count } setting)
   *[other] xx: profile '{ $name }' applied ({ $count } settings)
  }
control-profile-partly = xx: Profile '{ $name }' was only partly applied
control-profile-then = xx: Run it again, or run sonostune undo to put the sound back.
control-no-profile = xx: there's no profile called '{ $name }' (`sonostune profiles` lists them)
control-saved = xx: saved the current sound as '{ $name }'
control-no-tv-input = xx: This speaker has no TV input, so there is nothing to switch back to. Pick a soundbar (an Arc, Beam or Ray, for example) with --room, or choose the source in the Sonos app.
control-source-tv = xx: source -> TV
# { $name } is the name of a setting and { $why } the reason it could not be set.
control-write-failed = xx: { $name }: { $why }
# { $partly } says what went partly wrong, { $failed } lists the settings that failed and { $then } says what to do.
control-partly = xx: { $partly }: { $failed }. { $then }

# Web links for radio streams (src/domain/link.rs). http:// and https:// are what to type: keep them. .mp3, .aac and .m3u are file endings: keep them.
link-empty = xx: Paste a link first. It starts with http:// or https://, for example the stream link of a radio station.
link-other-scheme = xx: Only web links work here, ones that start with http:// or https://. Copy the link of the stream from the station's website and try again.
link-not-a-link = xx: That doesn't look like a web link. A link starts with http:// or https://. Copy it from the station's website and try again.
# { $text } is what was typed.
link-incomplete = xx: That link isn't complete: { $text }. Copy the whole link from the station's website, from http:// or https:// to the end, and try again.
link-login = xx: Links with a user name and password in them aren't supported. Look for the stream link without the login part, and try again.
link-playlist-empty = xx: Couldn't find a stream link inside that playlist. Open the playlist in a text editor, copy the first link in it that starts with http:// or https:// and play that.
link-hls = xx: That link is an HLS stream, which the speaker can't play from a link. Look for the station's MP3 or AAC stream link instead, and try again.
link-playlist-of-playlists = xx: That playlist points to another playlist. Open it and look for a link that ends in .mp3 or .aac, or the station's stream link.
link-web-page = xx: That link opens a web page, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
# { $kind } is a key the program picks: picture or video. Keep the keys.
link-not-sound = { $kind ->
    [picture] xx: That link is a picture, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
   *[video] xx: That link is a video, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
  }
# Why a note about a run that ended halfway can't be used (src/domain/note.rs). Each one ends the sentence "A note about a run ... couldn't be used (...)", so none starts with a capital or ends with a full stop.
# { $key } is the name of a setting.
note-bad-setting = xx: it names a setting we don't know ({ $key })
# { $key } is the name of a setting and { $value } the value written for it.
note-bad-value = xx: it holds a value that makes no sense ({ $key }={ $value })
# { $why } is the reason from the computer.
note-not-ours = xx: it isn't a note sonostune wrote ({ $why })
# { $version } is a number.
note-other-version = xx: it is from a different version of sonostune (note version { $version })
note-no-room = xx: it doesn't say which room it is for
# { $volume } and { $set_volume } are numbers.
note-bad-volume = xx: it holds a volume outside 0 to 100 ({ $volume } and { $set_volume }), so it is not used
note-future = xx: it is dated in the future, so it is not used
# What a note says the speaker had. The pieces are joined by the list-comma message. { $volume } is a number.
note-held-volume = xx: the volume was { $volume }
# { $state } is a key the program picks: is-on or is-off. Keep the keys.
note-held-trueplay = { $state ->
    [is-on] xx: Trueplay was on
   *[is-off] xx: Trueplay was off
  }
# { $label } is a source, for example "TV" or a file name.
note-held-source = xx: it was playing { $label }
# { $room } is the name of a room.
note-held-follows = xx: it played with { $room }
# { $rooms } is a list of room names, for example "Den and Kitchen".
note-held-leads = xx: { $rooms } played with it
# { $name } is the name of a setting and { $value } the value it had.
note-held-setting = xx: { $name } was { $value }
# What changed since a run, said when a note is only reported. { $now } is the volume now, { $used } the volume the run used and { $was } the volume before.
note-theirs-volume = xx: the volume is { $now } (the measurement used { $used }, it was { $was })
# { $now } and { $was } are keys: is-on or is-off.
note-theirs-trueplay = { $now ->
    [is-on] xx: { $was ->
        [is-on] xx: Trueplay is on, and it was on
       *[is-off] xx: Trueplay is on, and it was off
      }
   *[is-off] xx: { $was ->
        [is-on] xx: Trueplay is off, and it was on
       *[is-off] xx: Trueplay is off, and it was off
      }
  }
note-theirs-group-old = xx: the room is not in its group, but the note is too old to rejoin it
# { $rooms } is a list of room names.
note-theirs-grouped = xx: the room is grouped with { $rooms } now

# What a comparison of two measurements says (src/domain/compare.rs). One idea per line; the lines are shown one under the other.
compare-wobble-1 = xx: A band is a slice of the sound, from low to high.
compare-wobble-2 = xx: dB says how loud: 6 dB is clearly audible.
compare-wobble-3 = xx: Wobble: how much a measurement differs from itself when nothing changes.
compare-wobble-4 = xx: A band is marked when it differs by more than the wobble of both measurements together.
compare-wobble-5 = xx: A difference smaller than the wobble can still be real.
compare-wobble-6 = xx: With this many bands, one or two can be marked by chance.
compare-wobble-7 = xx: Trust a change that shows up in neighbouring bands, or again in a new measurement.
compare-wobble-8 = xx: For a fair comparison, measure from the same seat, with the microphone at the same spot and height, both times.
compare-which-on = xx: with Trueplay on (what you hear now)
compare-which-off = xx: with Trueplay off (the room itself)
compare-no-correction = xx: No overall level correction was made: no band between 100 Hz and 10 kHz could be trusted. If one measurement was louder overall, that can show up as a change.
# { $db } is a number of decibels. { $how } is a key the program picks: louder or quieter. Keep the keys.
compare-overall = { $how ->
    [louder] xx: The whole sound is { $db } dB louder in the second one. That is left out: it comes from the volume or where the microphone stood, not the room.
   *[quieter] xx: The whole sound is { $db } dB quieter in the second one. That is left out: it comes from the volume or where the microphone stood, not the room.
  }
# { $count } is a whole number of bands. { $db } is a number of decibels.
compare-too-quiet = { $count ->
    [one] xx: { $count } band was too quiet to judge (less than { $db } dB above the room's own noise).
   *[other] xx: { $count } bands were too quiet to judge (less than { $db } dB above the room's own noise).
  }
compare-no-wobble = { $count ->
    [one] xx: { $count } band had no noise check in one of the files, so could not count.
   *[other] xx: { $count } bands had no noise check in one of the files, so could not count.
  }
compare-only-in-one = { $count ->
    [one] xx: { $count } band was in only one of the two files and was left out.
   *[other] xx: { $count } bands were in only one of the two files and were left out.
  }
compare-nothing-in-common = xx: These two measurements have no bands in common, so there is nothing to compare.
compare-old-file = xx: One of these files is from an older version and has no noise check, so nothing could be judged. Measure again to compare.
compare-all-too-quiet = xx: Nothing could be judged: every band was too quiet (less than { $db } dB above the room's own noise). Measure again with the room as quiet as you can.
# { $judged } and { $bands } are whole numbers of bands.
compare-judged = { $bands ->
    [one] xx: Only { $judged } of { $bands } band could be judged.
   *[other] xx: Only { $judged } of { $bands } bands could be judged.
  }
compare-no-change = xx: No band changed enough to count.
# { $list } is the bands that changed, for example "Bass around 60 Hz is 4 dB louder and Middle around 1 kHz is 2 dB quieter".
compare-changes = xx: { $list }, and no other band changed enough to count.
# Frequencies. { $value } is a number.
compare-hz = xx: { $value } Hz
compare-khz = xx: { $value } kHz
# One band that changed. { $region } is a key: bass, middle or treble. { $dir } is a key: louder or quieter. Keep the keys. { $hz }, { $from } and { $to } are frequencies made by the messages above. { $size } is a number of decibels.
compare-change-around = { $region ->
     [bass] xx: { $dir ->
        [louder] xx: Bass around { $hz } is { $size } dB louder
       *[quieter] xx: Bass around { $hz } is { $size } dB quieter
      }
     [middle] xx: { $dir ->
        [louder] xx: Middle around { $hz } is { $size } dB louder
       *[quieter] xx: Middle around { $hz } is { $size } dB quieter
      }
   *[treble] xx: { $dir ->
        [louder] xx: Treble around { $hz } is { $size } dB louder
       *[quieter] xx: Treble around { $hz } is { $size } dB quieter
      }
  }
compare-change-between = { $region ->
     [bass] xx: { $dir ->
        [louder] xx: Bass from { $from } to { $to } is { $size } dB louder
       *[quieter] xx: Bass from { $from } to { $to } is { $size } dB quieter
      }
     [middle] xx: { $dir ->
        [louder] xx: Middle from { $from } to { $to } is { $size } dB louder
       *[quieter] xx: Middle from { $from } to { $to } is { $size } dB quieter
      }
   *[treble] xx: { $dir ->
        [louder] xx: Treble from { $from } to { $to } is { $size } dB louder
       *[quieter] xx: Treble from { $from } to { $to } is { $size } dB quieter
      }
  }

# Alarms (src/app/alarms.rs).
alarm-cant-list = xx: The speaker couldn't say what alarms it has. Check the Sonos app, then try again.
alarm-cant-change = xx: The speaker said no to that alarm change. Check the Sonos app, then try again.
# Said for an alarm in a room we can't name (switched off, or not on the network right now).
alarm-other-room = xx: another room
# An alarm in a line. { $time }, { $days } and { $plays } are made by the alarm messages above. { $level } is the volume, a number. { $room } is a room name.
alarm-summary = xx: { $time }, { $days }, { $plays }
alarm-summary-volume = xx: { $time }, { $days }, { $plays } at volume { $level }
alarm-summary-room = xx: { $time }, { $days }, { $plays }, in { $room }
alarm-summary-volume-room = xx: { $time }, { $days }, { $plays } at volume { $level }, in { $room }
# { $summary } is the alarm in a line. { $id } is the number the speaker gave it.
alarm-added = xx: added alarm { $id }: { $summary }. It is on.
alarm-added-no-id = xx: added an alarm: { $summary }. It is on.
alarm-stop-hint = xx: It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.
alarm-once-hint = xx: It rings once. Add --days daily or --days mon,wed to repeat it.
# { $id } is the number of an alarm. { $time } and { $days } say when it rings. { $on } is a key the program picks: is-on or is-off. Keep the keys.
alarm-already = { $on ->
    [is-on] xx: alarm { $id } ({ $time }, { $days }) is already on.
   *[is-off] xx: alarm { $id } ({ $time }, { $days }) is already off.
  }
alarm-now = { $on ->
    [is-on] xx: alarm { $id } ({ $time }, { $days }) is now on.
   *[is-off] xx: alarm { $id } ({ $time }, { $days }) is now off.
  }
alarm-removed = xx: removed alarm { $id } ({ $time }, { $days })
alarm-none = xx: There is no alarm { $id }. Run sonostune alarm list to see the alarms.
# Comparing two saved measurements (src/app/compare.rs). { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number.
compare-need-two = { $count ->
    [one] xx: { $skips }There is { $count } saved measurement, and comparing needs two. Make another one with: sonostune measure
   *[other] xx: { $skips }There are { $count } saved measurements, and comparing needs two. Make another one with: sonostune measure
  }

# Putting rooms together (src/app/grouping.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
group-say-which = xx: say which room { $room } should join. Rooms: { $rooms }
group-join-itself = xx: { $room } can't join itself. Pick another room, for example one of: { $rooms }
# { $wanted } is the room name that was typed.
group-no-other-room = xx: there's no room called '{ $wanted }' here, and no other room to group { $room } with. Check that the other speakers are on and on the same Wi-Fi.
group-cant-check = xx: Couldn't check how { $room } is grouped. Check that it is on and on the same Wi-Fi, then try again.
group-already = xx: { $room } already plays together with { $other }. Nothing changed.
group-no-layout = xx: Couldn't find { $other } in the room layout. Check that it is on and on the same Wi-Fi, then try again.
# { $why } is the reason from the speaker. { $stands } and { $tv } are whole sentences that follow.
group-join-unsure = xx: Couldn't be sure that { $room } joined { $other } ({ $why }).
group-now-with = xx: { $room } now plays together with { $rooms }.
group-joined = xx: { $room } joined { $other }.
group-tv-gone = xx: { $room }'s TV sound is off while it is grouped. To get it back, run sonostune ungroup, then sonostune tv.
group-alone = xx: { $room } plays on its own.
group-is-with = xx: { $room } is now in a group with { $rooms }.
group-check-app = xx: Check the Sonos app, or run sonostune ungroup.
group-not-grouped = xx: { $room } isn't grouped with any other room. Nothing changed.
group-leave-unsure = xx: Couldn't be sure that { $room } left its group ({ $why }).
group-now-alone = xx: { $room } now plays on its own.
group-still = xx: { $room } still plays together with { $rooms }. Check the Sonos app, or run sonostune ungroup again.
group-leave-unchecked = xx: Asked { $room } to leave its group, but couldn't check the result. Check the Sonos app to be sure.

# Putting a group back after a measurement (src/app/regroup.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
regroup-cant-say = xx: Couldn't work out how { $room } is grouped, so we can't put the group back afterwards. Check that it is on and on the same Wi-Fi, then try again.
# { $why } is the reason from the speaker.
regroup-cant-take-out = xx: Couldn't take { $room } out of its group ({ $why }). Check the Sonos app to see how it is grouped.
regroup-stayed = xx: it stayed in the group
regroup-back-follows = xx: group back, { $room } plays with { $other }
# { $count } is how many rooms are in the list.
regroup-back-leads = { $count ->
    [one] xx: group back, { $rooms } plays with { $room }
   *[other] xx: group back, { $rooms } play with { $room }
  }
# { $commands } is the commands to type, made by the program: keep them as they are.
regroup-by-hand-follows = xx: Couldn't put { $room } back with { $other }. To join again, run: { $commands }, or use the join... menu in the window.
regroup-by-hand-leads = xx: Couldn't put { $rooms } back with { $room }. To join again, run: { $commands }, or use the join... menu in the window.
regroup-join-again = xx: To join again, run: { $commands }

# Playing in a group (src/app/leader.rs). { $rooms } is a list of room names.
# { $what } is a file or a title.
leader-playing-what = xx: Playing { $what } in { $rooms }.
leader-playing = xx: Playing in { $rooms }.
leader-speaking = xx: Speaking in { $rooms }.
# { $lead } is the room that leads the group and { $room } the room that was picked.
leader-queue = xx: Using { $lead }'s queue, because { $room } plays together with { $lead }.
# { $room } is a room name. { $why } is the reason from the speaker.
leader-cant-check = xx: Couldn't check whether { $room } plays together with another room: { $why }. Check the speaker is on and on the same network, then try again.
leader-lost = xx: Couldn't find the room that leads the group { $room } is in. Check the other speakers are on and on the same Wi-Fi, then try again.
# Pinning rooms (src/app/rooms.rs). Kitchen is an example of a room name that the person types: keep the command as it is.
rooms-pin-which = xx: Say which room to pin, for example: sonostune pin "Kitchen"
rooms-unpin-which = xx: Say which room to unpin, for example: sonostune unpin "Kitchen"
# { $wanted } is the room name that was typed. { $rooms } is a list of room names.
rooms-no-room = xx: there's no room called '{ $wanted }' here. Rooms: { $rooms }
# { $address } is the address of the speaker.
rooms-cant-pin-address = xx: { $address } has a name that can't be pinned. Rename the room in the Sonos app, then try again.
rooms-cant-pin = xx: This room has a name that can't be pinned. Rename the room in the Sonos app, then try again.
rooms-already-pinned = xx: { $room } is already pinned.
rooms-pinned = xx: Pinned { $room }. Pinned rooms come first, in the order you pinned them.
rooms-not-pinned-none = xx: '{ $wanted }' isn't pinned, and no rooms are. Pin one with: sonostune pin "Kitchen"
rooms-not-pinned = xx: '{ $wanted }' isn't pinned. Pinned rooms: { $pins }
rooms-unpinned = xx: Unpinned { $room }. It is back among the rooms in A to Z order.
# Finding the speaker (src/app/connect.rs). { $address } is what the person typed.
connect-not-a-speaker = xx: { $address } answered, but it isn't a Sonos speaker. Check the address in the Sonos app under Settings > System > About My System, then try again.
connect-no-answer = xx: no Sonos speaker answered at { $address }. Check the speaker is on and on the same network as this computer, and that the address is right (the Sonos app shows it under Settings > System > About My System), then try again. If it keeps failing, allow sonostune in your firewall.
# { $count } is how many rooms have the name (two or more). { $name } is the name. { $address } is an address to type after --room.
connect-several = xx: There are { $count } rooms called '{ $name }'. Say which one with --room <address or id>, for example --room { $address }.
# One room in that list. { $address } and { $id } are what to type after --room.
connect-several-line = xx: { $room }  address { $address }  id { $id }

# The sleep timer (src/app/sleep.rs). { $room } is a room name. { $left } is a time, made by the sleep-left messages.
sleep-refused = xx: The speaker can't set a sleep timer for what is playing now. Use the Sonos app instead.
sleep-cant-say = xx: The speaker couldn't say if a sleep timer is set. Check the Sonos app, then try again.
sleep-set = xx: sleep timer set: { $room } stops in { $left }
sleep-off = xx: sleep timer off on { $room }
sleep-status = xx: { $left } left on the sleep timer on { $room }.
sleep-none = xx: No sleep timer is set.
# The speaker found, but UPnP is off (src/app/upnp_off.rs). The first sentence is the problem, the rest is what to do. Keep the link as it is.
upnp-off = xx: The speaker was found, but its UPnP setting (the setting that lets other apps on your network control the speaker) is off, so sonostune can't control it. To turn it on, open the Sonos app, go to Account, then Privacy & Security, switch UPnP on, then try again. Sonos advises leaving UPnP off for security, so you can switch it off again when you are done. The README explains what it does and what you give up: https://github.com/nijkampr/sonostune#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
# Said once in the window when live updates don't work. Not a problem: the window works the same, only a little later.
live-no-updates-mac = xx: Updates every 2 seconds. To see changes at once, allow incoming connections for sonostune in System Settings, Network, Firewall.
live-no-updates = xx: Updates every 2 seconds. A firewall may be blocking updates from the speaker.
# Playing a file or a web link (src/app/play.rs, src/app/web.rs).
play-firewall = xx: The speaker hasn't asked for the file. A firewall on this computer may be blocking it. On a Mac, allow sonostune in System Settings > Network > Firewall. On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall. Then try again.
# { $file } is the path of the file.
play-no-file = xx: can't find the file { $file }. Check the spelling, or drag the file into the terminal window to paste its full path.
# Playing a favourite (src/app/favourites.rs). { $room } is a room name. { $title } is the name of the favourite. { $why } is a whole sentence about what went wrong.
favourite-queue-emptied = xx: The queue in { $room } was emptied, but "{ $title }" didn't go in: { $why } Play it again to fill the queue.
favourite-wont-start = xx: "{ $title }" is in the queue in { $room }, but it wouldn't start: { $why } Check the speaker is on, then play it again.

# A number of tracks. { $count } is a whole number.
track-count = { $count ->
    [one] xx: { $count } track
   *[other] xx: { $count } tracks
  }
# What a track is called when it has no title.
track-no-title = xx: (no title)
# Editing the speaker's queue (src/app/queue_edit.rs). { $room } is a room name. { $count } is a whole number of tracks.
queue-changed = xx: The queue changed in the Sonos app. Run sonostune queue to look again, then retry.
queue-no-version = xx: The speaker doesn't say which version of its queue this is, so sonostune can't check that the queue hasn't changed. Make this change in the Sonos app.
# Used by the alarm, sleep timer and queue messages.
speaker-no-wifi = xx: Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.
queue-is-empty = xx: The queue in { $room } is empty. Put songs in it first.
# { $number } is a track number.
queue-no-track = { $count ->
    [one] xx: There is no track { $number } in the queue in { $room }. It has { $count } track. Look at the queue for the numbers.
   *[other] xx: There is no track { $number } in the queue in { $room }. It has { $count } tracks. Look at the queue for the numbers.
  }
# { $number } is a track number. { $title } is the track's name.
queue-track-named = xx: track { $number } ("{ $title }")
# { $got } and { $total } are whole numbers of tracks.
queue-read-partial = { $total ->
    [one] xx: Couldn't read the whole queue in { $room }: got { $got } of { $total } track. Try again.
   *[other] xx: Couldn't read the whole queue in { $room }: got { $got } of { $total } tracks. Try again.
  }
# { $track } is a track, made by queue-track-named.
queue-playing = xx: Playing { $track } from the queue in { $room }.
queue-removed-one = xx: Removed { $track } from the queue in { $room }.
# { $first } and { $last } are track numbers.
queue-removed-many = { $count ->
    [one] xx: Removed tracks { $first } to { $last } ({ $count } track) from the queue in { $room }.
   *[other] xx: Removed tracks { $first } to { $last } ({ $count } tracks) from the queue in { $room }.
  }
# { $from } and { $to } are places in the queue.
queue-already-there = xx: Track { $from } is already in place { $to }. Nothing changed.
queue-moved = xx: Moved { $track } to place { $to } in the queue in { $room }.
queue-ask-remove-one = xx: This takes { $track } out of the queue in { $room }.
queue-ask-remove-many = { $count ->
    [one] xx: This takes { $count } track out of the queue in { $room }:
   *[other] xx: This takes { $count } tracks out of the queue in { $room }:
  }
# { $number } is a track number, { $title } its name. The tracks are listed under the line above.
queue-ask-line = xx: { $number }  { $title }
# { $count } is a whole number of tracks not listed.
queue-ask-more = xx: and { $count } more
queue-ask-no-undo = xx: They can't be put back.
# What to type is y for yes and N for no: keep [y/N] as it is.
queue-go-on = xx: Go on? [y/N]
queue-ask-move = xx: This moves { $track } to place { $to } in the queue in { $room }.
# { $number } is a track number, { $title } the track's name and { $said } what the person said it was.
queue-expect = xx: Track { $number } is "{ $title }", not "{ $said }", so nothing was changed. Run sonostune queue to look again.
queue-ask-empty = { $count ->
    [one] xx: This empties the queue in { $room } ({ $count } track). It can't be put back.
   *[other] xx: This empties the queue in { $room } ({ $count } tracks). It can't be put back.
  }
queue-emptied = xx: Emptied the queue in { $room }.
queue-name-needed = xx: Give the playlist a name.
queue-save-empty = xx: The queue in { $room } is empty, so there is nothing to save. Put songs in it first.
# { $name } is the name of the new playlist.
queue-saved = { $count ->
    [one] xx: Saved the queue in { $room } ({ $count } track) as the Sonos playlist "{ $name }". It shows with the other playlists in the Sonos app.
   *[other] xx: Saved the queue in { $room } ({ $count } tracks) as the Sonos playlist "{ $name }". It shows with the other playlists in the Sonos app.
  }

# Measuring what Trueplay changed (src/app/measure.rs).
measure-stopped = xx: Stopped before the end, so nothing was saved. Measure again whenever you like.
# { $min } and { $max } are whole numbers of rounds.
measure-bad-pairs = xx: Measure { $min } to { $max } rounds of Trueplay on and off. The result compares the rounds with each other to know how far to trust it. Pick a number in that range, then try again.
# { $min } and { $max } are numbers of seconds.
measure-bad-secs = xx: Each pass has to last { $min } to { $max } seconds to be measured reliably. Pick a time in that range, then try again.
measure-bad-waits = xx: The waiting times have to be numbers from 0 to { $max } seconds. Pick values in that range, then try again.
# { $room } is a room name. { $names } is a list of room names.
measure-grouped = xx: { $room } is grouped with { $names }. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.
measure-muted = xx: The speaker is muted. Unmute it, then try again.
# { $format } is the name of the sound format the TV sends.
measure-tv-sending = xx: The TV is sending sound ({ $format }). Turn the TV off or pause it, so we only measure our test noise.
# { $now } is what plays.
measure-playing = xx: Something is playing ({ $now }). Pause it, then try again.
# { $said } is a message about the speaker not being back.
measure-pending = xx: { $said } Sort that out first, then measure again.
measure-cant-check-group = xx: Couldn't check whether { $room } is grouped with other rooms. Check the network, then try again.
measure-internal-group = xx: sonostune hit an internal error while taking the room out of its group
measure-internal = xx: sonostune hit an internal error during the measurement
measure-in-group = xx: { $room } is in its group.
# { $label } is what played before, for example "TV" or a file name.
measure-not-back-source = xx: The speaker is not back on { $label }. Switch it back in the Sonos app.
measure-still-noise = xx: The speaker is still on the test noise. Switch it back to { $label } in the Sonos app.
# { $got } is how it is now and { $want } how it was.
measure-trueplay-differs = xx: Trueplay is { $got }, and it was { $want }. Set it back to { $want }.
measure-volume-differs = xx: The volume is { $got }, and it was { $want }. Set it back to { $want }.
measure-cant-read-after = xx: We couldn't read the speaker afterwards, so we can't tell if the volume and Trueplay are back. Check them in the Sonos app.
# { $fixes } is what to do, one or more whole sentences.
measure-saved-speaker = xx: The measurement is saved, but the speaker is not back the way it was. { $fixes }
measure-saved-group = xx: The measurement is saved, but the group is not back. { $fixes }
measure-done-speaker = xx: The measurement is done, but the speaker is not back the way it was. { $fixes }
measure-done-group = xx: The measurement is done, but the group is not back. { $fixes }
# { $why } is what went wrong with the measurement.
measure-also-speaker = xx: { $why }. Also, the speaker is not back the way it was. { $fixes }
measure-only-group = xx: { $why }. { $fixes }
measure-no-start = xx: The speaker never started playing the test noise. Check that it is on and on the same network as this computer, that your firewall lets sonostune share files, then try again.
