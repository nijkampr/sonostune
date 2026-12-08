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
    [one] { $count } day
   *[other] { $count } days
  }
recover-age-hours = { $count ->
    [one] { $count } hour
   *[other] { $count } hours
  }
recover-age-minutes = { $count ->
    [one] { $count } minute
   *[other] { $count } minutes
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
# What a rule listens to.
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
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. { $pairs } is a whole number. { $secs } is a number of seconds. { $volume } is the volume.
window-chart-summary = xx: { $real } of { $bands } { $bands ->
    [one] xx: band
   *[other] xx: bands
  } changed for real, measurement noise ±{ $noise } db, { $pairs ->
    [one] xx: { $pairs } pair
   *[other] xx: { $pairs } pairs
  } of { $secs } s at volume { $volume }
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
