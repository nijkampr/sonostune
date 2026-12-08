# What people read when a run that was killed halfway is put right (src/app/recover.rs).
# A message is whole sentences with named values. The commands and file names in them are made by the
# program and passed in, so they are never changed by a translation.
#
# For translators: { $name } is a value the program fills in. Keep every name as it is and move it where
# your sentence needs it. A word in [ ] inside a { $name -> ... } block is a key the program picks: keep
# the keys as they are and translate only the text after them. The line with * is the one used when no
# key fits.

# Said first in every message about a speaker that is not back. The window shows it as a problem.
recover-stuck = The speaker is not back yet.

# { $why } is the reason from the computer, for example "disk full".
recover-no-note = Couldn't keep a note of what the speaker had ({ $why }), so if sonostune is closed halfway it can't put things back by itself. It still puts them back when it finishes.

# { $file } is the path of the note file. { $command } is a command to type, for example sonostune recover --forget --room "Den". Keep it exactly as it is.
recover-way-out-file = To skip the put-back, delete { $file }. That works even when the speaker is off. Or run: { $command }. Either one leaves the speaker as it is now.
# { $command } is a command to type. Keep it exactly as it is.
recover-way-out-command = To skip the put-back, run: { $command }. It leaves the speaker as it is now.

# { $why } is the reason from the computer.
recover-note-stays = The note couldn't be removed ({ $why }), so it is looked at again at the next start.
# { $file } is the path of the note file.
recover-note-stays-file = The note couldn't be removed ({ $why }), so it is looked at again at the next start. Delete { $file } by hand.

# { $room } is the name of the room. { $why } is the reason from the computer.
recover-lock-failed = A note about a run for { $room } that ended halfway is there, but we couldn't take the room's lock ({ $why }), so we can't tell whether a run still uses it. We put nothing back.
recover-unreadable = A note about a run for { $room } that ended halfway is there, but it can't be read right now ({ $why }). We try again at the next start.
recover-unreachable = A run for { $room } ended halfway, and we couldn't reach the speaker to put things back. Check that it is on and on the same Wi-Fi. We try again at the next start, and only put back what still looks like ours.

# { $why } says what is wrong with the note, for example "it is dated in the future".
recover-unusable = A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We removed it and changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.
recover-unusable-kept = A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.

# { $age } is a length of time made by the recover-age messages, for example "3 hours". { $held } says what the note held, for example "sub was 4".
recover-too-old = A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing and removed the note. Check { $room } in the Sonos app.
recover-too-old-kept = A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing. Check { $room } in the Sonos app.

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

recover-ended-auto = Last time automatic profiles for { $room } ended before it finished (sonostune was closed or the computer lost power).
recover-ended-measure = Last time the measurement of { $room } ended before it finished (sonostune was closed or the computer lost power).
# { $list } is a list of short items made by the recover-item and recover-now messages, separated by commas, for example "volume 20, Trueplay on".
recover-put-back = Put back: { $list }.
recover-left-alone = Left alone, because it changed since: { $list }.
recover-failed = Couldn't put back: { $list }. Set that by hand in the Sonos app, or we try again at the next start.

# { $setting } is the name of a setting, for example "sub". { $value } is its value, for example "+4".
recover-now = { $setting } is { $value } now
# { $level } is a number.
recover-item-volume = volume { $level }
# { $state } is a key the program picks: is-on or is-off. Keep the keys.
recover-item-trueplay = { $state ->
    [is-on] Trueplay on
   *[is-off] Trueplay off
  }
# { $label } is the name of a source, for example "TV".
recover-item-source = the source ({ $label })

# { $other } is the name of a room. { $hint } is a whole sentence that says how to join the group by hand.
recover-group-other = { $room } was not put back in its group, because the device at { $other }'s old address is not { $other } any more. { $hint }
recover-group-silent = { $room } was not put back in its group, because nothing answered at { $other }'s old address. { $hint }

# { $volume } is a number. { $trueplay } is a key the program picks: is-on or is-off. Keep the keys.
recover-cannot-measure = This version of sonostune can't measure, so it can't put { $room } back by itself. Before the measurement the volume was { $volume } and Trueplay was { $trueplay ->
    [is-on] on
   *[is-off] off
  }. Set them in the Sonos app.

recover-forget-busy = A measurement or automatic profiles is running for { $room }, and it uses the note. Stop that first, then try again.
recover-forget-none = There is no note for { $room }. Nothing to forget.
recover-forget-done = Removed the note for { $room }.
recover-forget-nothing-back = Nothing was put back.
recover-forget-check = Nothing was put back, so check { $room } in the Sonos app.
# { $held } says what the note held, for example "sub was 4".
recover-held = It said { $held }.
recover-held-unreadable = It couldn't be read ({ $why }), so we don't know what it held.

# ------------------------------------------------------------------------------------------------
# The window (src/ui/gui).
#
# Most of the window shows its words in capitals, whatever is written here. Write them the way a
# person would say them. A { $name } is a value the program fills in. Names, rooms, commands, file
# names, times and numbers are made by the program and passed in: never change them.
# ------------------------------------------------------------------------------------------------

# --- the start of the window and the screens before the speaker is chosen

# { $why } is the reason from the computer.
window-cant-open = couldn't open the window: { $why }
window-searching = Looking for Sonos speakers on this network. This takes a few seconds.
window-pick-title = which room?
window-pick-hint = sonostune remembers your choice. You can switch rooms later from the top of the window.
window-pin = pin
window-pinned = pinned
window-pin-tip = Pin this room to put it at the top of the list.
window-pinned-tip = Pinned rooms come first. Click to unpin.
window-look-again = look again
window-address-prompt = room name or speaker address, like 192.168.1.20
window-connect = connect
window-problem-heading-upnp-off = speaker found, UPnP is off
window-problem-heading-missing = no speaker yet
window-lost = We can't reach the speaker right now. Check that it's on and on the same Wi-Fi. We keep trying.
window-worker-gone = Part of sonostune stopped working. Close this window and open it again.

# Printed in the terminal the window was started from. Ctrl-C is a key to press: keep it as it is.
window-signal-closing = closing sonostune and putting the speaker back, one moment
window-signal-waiting = still putting the speaker back. Press Ctrl-C once more to quit without that.
window-signal-quit = quitting without putting the speaker back. Check it in the Sonos app.
# { $why } is the reason from the computer.
window-ctrlc-failed = sonostune: couldn't set up Ctrl-C ({ $why }). Close the window to put the speaker back, not the terminal.

# Printed in the terminal when the window is started with SONOSTUNE_SHOT to save a picture of itself (for checking the layout).
# { $path } is the file it saved. { $width } and { $height } are numbers of pixels.
window-shot-saved = screenshot: { $path } ({ $width }x{ $height })
# { $why } is the reason from the computer.
window-shot-failed = screenshot failed: { $why }

# --- closing the window while the speaker is put back

window-closing = Putting the sound back, then this window closes. It can take a few seconds.
window-check-measuring = Check the volume, Trueplay and what was playing in the Sonos app.
window-check-sound = Check the volume, bass, treble and the other sound settings in the Sonos app.
window-quit-title = the speaker isn't back yet
# { $check } is a whole sentence that says what to check by hand: window-check-measuring or window-check-sound.
window-quit-question = Close anyway? { $check }
window-keep-waiting = keep waiting
window-close-anyway = close anyway
# Printed in the terminal the window was started from. { $check } is a whole sentence, as above.
window-closed-early = sonostune closed before the speaker was back. { $check }

# --- the top of a room

window-reading-speaker = reading the speaker
window-switch-room = switch room
window-switch-room-tip = Pick another Sonos room on this network.
# { $rooms } is the names of the other rooms, separated by commas, for example "Kitchen, Den".
window-plays-together = plays together with { $rooms }
window-leave-group = leave group
window-leave-group-tip = Play on this room's own again.
window-join = join...
window-join-tip = Play together with another room.
window-join-note = plays what that room plays. a soundbar on the tv loses the tv sound until it leaves the group and you press tv.

window-hud-tv-input = tv input
window-hud-now = now
window-hud-playing-label = playing
window-hud-no-tv-sound = no sound from the tv
window-hud-atmos = atmos
window-hud-dolby = dolby
window-hud-pcm = pcm
window-hud-idle = idle
window-hud-signal = signal
window-hud-playing = playing
window-hud-paused = paused
window-hud-loading = loading
window-hud-stopped = stopped
window-trueplay-on = trueplay on
window-trueplay-off = trueplay off
window-trueplay-not-tuned = room not tuned
window-muted = muted
window-muted-tip = Unmute it in the Sonos app or on the speaker.

# --- volume, sound settings and modes

window-section-volume = volume
window-section-eq = eq
window-eq-flat = 0 = flat
# The names of the sound settings next to their sliders.
window-setting-sub = sub
window-setting-bass = bass
window-setting-treble = treble
window-setting-surround = surround
window-setting-height = height
window-section-modes = modes
window-mode-loudness = loudness
window-mode-loudness-tip = Fuller bass and treble at low volume.
window-mode-night = night
window-mode-night-tip = Quiet sounds louder and loud ones softer, for late evenings.
window-mode-trueplay = trueplay
window-mode-trueplay-tip = Sonos room tuning. Switch it off and on to hear what it does.
window-mode-speech = speech
window-mode-speech-tip = Makes voices easier to follow.
# The strengths of the speech setting, from none to the strongest.
window-speech-off = off
window-speech-low = low
window-speech-med = med
window-speech-high = high
window-speech-max = max

# --- profiles

window-section-profiles = profiles
window-profiles-undo = undo puts the sound back
window-profiles-yours = yours
window-profiles-name-hint = name for the current sound
window-profiles-save = save

# --- automatic profiles

window-section-auto = automatic profiles
window-auto-only-open = only while sonostune is open
window-switch-on = on
window-switch-off = off
window-auto-switch-tip = Switch profiles by themselves, following the rules below. The sound from before is put back when no rule fits.
window-auto-following = following the rules
window-auto-not-switching = not switching
window-auto-no-rules = No rules yet. Pick what to listen to, a profile, and press add.
# { $number } is the place of the rule in the list. { $rule } is the rule in words.
window-auto-rule = { $number }. { $rule }
window-auto-never = never fires
window-auto-remove = remove
window-auto-when = when
# What a rule listens to.
window-trigger-tv = tv
window-trigger-music = music
window-trigger-line-in = line-in
window-trigger-any = any
window-auto-between = between
window-auto-and = and
window-auto-both-or-empty = (both, or leave empty)
window-auto-use = use
window-auto-add = add rule
window-auto-add-tip = Rules are tried from the top. The first that fits wins.

# --- putting the sound back, and what the window says in its status line

window-putting-back = Putting the sound back...
window-putting-back-before-measuring = Putting the sound back before measuring...
window-measuring-drop = measuring right now; drop the file again when the noise stops
window-measuring-link = measuring right now; play the link when the noise stops
window-cant-see-rooms = Couldn't see the other rooms. Check that the speaker is on and on the same Wi-Fi, then try again.
window-sharing = Sharing your songs while this window is open.
# { $name } is the name of a file, a radio stream or a link.
window-playing-name = playing { $name }

# --- the footer

window-replace-title = Replace the queue?
# { $notice } is a whole sentence that says what is replaced, for example "This replaces the queue in Den (12 tracks)."
window-replace-question = { $notice } The queue can't be put back afterwards.
window-replace-it = replace it
window-cancel = cancel
window-undo = undo
window-undo-tip = Put back the sound from before the last change.
window-play-file = play a file
window-play-file-tip = Play an audio file from this computer.
# The name of the filter in the box that picks a file: it lists audio files.
window-audio-files = audio
window-play-folder = play a folder
window-play-folder-tip = Play every song in a folder, one after another.
window-drop-hint = or drop a file, folder or playlist
window-link-hint = paste a radio stream or audio link (http:// or https://)
window-play-link = play link
window-play-link-tip = Play a web radio stream or an audio link on this speaker. The speaker plays it from the internet.
window-queue-folder = queue a folder
window-queue-folder-tip = Put every song in a folder in the speaker's own queue, so the Sonos app shows them. Replaces the queue.
window-queue-add-folder = add a folder to the queue
window-queue-add-folder-tip = Put every song in a folder at the end of the speaker's queue. What plays now carries on.
window-sharing-label = sharing your songs for the queue: keep this window open
window-stop-sharing = stop sharing
window-stop-sharing-tip = Stop sharing your songs with the speaker. What plays carries on, but the songs in the queue won't play.
window-previous-track = previous track
window-previous-track-tip = Back one song, or the start of this one.
window-next-track = next track

# --- the strip with what plays now

window-strip-previous = previous
window-strip-pause = pause
window-strip-play = play
window-strip-next = next
window-sleep = sleep
window-sleep-off = Off
# { $time } is the time left, for example "20 min".
window-sleep-left = { $time } left

# --- favourites

window-section-favourites = favourites
window-favourites-source = from the sonos app
window-favourites-cant-read = can't read the favourites right now.
window-try-again = try again
window-favourites-reading = reading the favourites
window-favourites-none = no favourites yet
window-favourites-none-hint = add some in the sonos app, then press reload.
window-play = play
# { $title } is the name of a favourite, a folder, a song or a file.
window-play-tip = Plays { $title } on this speaker.
# { $notice } is a whole sentence that says what is replaced. { $title } is the name of what plays.
window-replace-and-play-question = { $notice } playing { $title }.
window-replace-and-play = replace and play
window-keep-queue = keep the queue
window-show-fewer = show fewer
# { $count } is a whole number.
window-show-all = show all { $count }
window-reload = reload
window-favourites-reload-tip = Reads the favourites from the speaker again.

# --- music servers

window-section-music = music server
window-music-on-network = on your network
window-music-working = working on it
window-music-looking = looking for music servers
window-music-explain = a music server on your network, such as a NAS (a storage box) or a computer sharing its music, with media sharing turned on.
window-open = open
# { $title } is the name of a music server or a folder.
window-open-tip = Look inside { $title }.
window-music-look-again = look again
window-music-look = look for servers
window-music-look-tip = Searches the network. This takes a few seconds.
window-music-back = back
window-music-servers = servers
window-music-reading-folder = reading the folder
window-music-empty = nothing in here
window-add = add
window-music-add-tip = Puts it at the end of the queue and leaves what plays alone.
# { $count } is a whole number.
window-music-show-more = show more ({ $count } left)
# { $shown } and { $total } are whole numbers.
window-music-showing-first = showing the first { $shown } of { $total }.
# { $count } is a whole number of things the server has that sonostune does not show.
window-music-left-out = { $count ->
    [one] { $count } item is left out: video or pictures.
   *[other] { $count } items are left out: video or pictures.
  }

# --- the queue

# The queue changed in the Sonos app while the window showed it.
window-queue-changed = The queue changed in the Sonos app. The list is up to date now. Try again.
window-section-queue = queue
window-queue-cant-read = can't read the queue right now.
window-queue-reading = reading the queue
window-queue-empty = the queue is empty
window-queue-empty-hint = put songs in it with "queue a folder", or in the sonos app.
window-queue-play-tip = Plays the queue from this track.
window-queue-up = up
window-queue-up-tip = Moves this track up one place.
window-queue-down = down
window-queue-down-tip = Moves this track down one place.
window-queue-remove = remove
window-queue-remove-tip = Takes this track out of the queue.
# { $place } is the place of the track in the queue. { $track } is the title and artist.
window-queue-row = { $place }  { $track }
window-queue-reload-tip = Reads the queue from the speaker again.
window-queue-empty-it-ask = empty the queue
window-queue-empty-it = empty it
window-queue-keep-it = keep it
window-queue-name-hint = playlist name
window-queue-save = save as playlist
window-queue-save-tip = Keeps the queue as a Sonos playlist.
# { $name } is the name the person typed.
window-queue-name-taken = There is already a Sonos playlist called "{ $name }". Saving makes a second one with the same name.
window-queue-save-another = save another

# --- alarms

window-section-alarms = alarms
window-alarms-cant-read = can't read the alarms right now. we keep trying.
window-alarms-reading = reading the alarms
window-alarms-none = no alarms
window-alarm-turn-off-tip = Turn this alarm off.
window-alarm-turn-on-tip = Turn this alarm on.
window-alarm-keep = keep
window-alarm-yes-remove = yes, remove
window-alarm-remove = remove
window-alarm-remove-tip = Remove this alarm. It asks once more first.
# { $plays } says what the alarm plays. { $volume } is a number. { $room } is the name of a room.
window-alarm-plays-volume = { $plays }, volume { $volume }
window-alarm-plays-room = { $plays }, in { $room }
window-alarm-plays-volume-room = { $plays }, volume { $volume }, in { $room }
# { $count } is a whole number of alarms. { $command } is a command to type. Keep it exactly as it is.
window-alarms-unreadable = { $count ->
    [one] { $count } alarm can't be shown here, see { $command } or the Sonos app.
   *[other] { $count } alarms can't be shown here, see { $command } or the Sonos app.
  }
window-alarm-add = add alarm
window-alarm-add-tip = Adds an alarm in this room that plays the Sonos chime at a gentle volume.
# { $volume } is a number.
window-alarm-footnote = times are the speaker's own clock. new alarms play the sonos chime at volume { $volume }.

# --- measuring the room

window-lost-measurement = The measurement stopped unexpectedly. Check the volume and Trueplay in the Sonos app and put them back if they changed. Then try again.
window-measure-stopping = stopping and putting your settings back
window-measure-done = measured; the speaker is back the way it was
window-measure-starting = starting
# { $room } is the name of the room.
window-measure-grouped-now = { $room } is in a group now. Tick the box to take it out of the group for the measurement, then try again.
window-section-room = room
window-room-what-changed = what trueplay changed
# { $elapsed } and { $total } are numbers of seconds. { $log } is what the measurement is doing now.
window-measuring = measuring, { $elapsed } of about { $total } s: { $log }
window-measure-stop = stop
window-measure-stop-tip = Stops the noise and puts everything back.
window-measure-start = measure the room
window-measure-noise-title = this makes noise
# { $quiet } and { $noise } are numbers of seconds. { $volume } is the volume the noise plays at.
window-measure-explain = First { $quiet } seconds of listening to the quiet room, then about { $noise } seconds of pink noise (a steady hiss) at volume { $volume }. Put the computer where you sit. Trueplay switches on and off underneath; volume, Trueplay and what was playing go back afterwards.
# { $room } is the name of this room. { $others } is the names of the rooms it plays together with.
window-measure-group-ask = { $room } is grouped with { $others }, and the noise would play in all of them. Take it out of the group for the measurement? It joins back when the measurement ends, also if you stop it. If it led the group, the other rooms join it again, but the music they played may not come back.
window-measure-ungroup-box = yes, take it out of the group and put it back after
window-measure-force-box = measure anyway
window-measure-play = play the noise
window-compare-title = compare newest with
window-compare-none = none
window-compare-room-only = the room itself (Trueplay off)
window-room-intro = The Sonos app never shows what Trueplay changed. This measures it: pink noise from the speaker, Trueplay switched on and off underneath, this computer's microphone listening from your seat.
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. { $pairs } is a whole number. { $secs } is a number of seconds. { $volume } is the volume.
window-chart-summary = { $real } of { $bands } { $bands ->
    [one] band
   *[other] bands
  } changed for real, measurement noise ±{ $noise } db, { $pairs ->
    [one] { $pairs } pair
   *[other] { $pairs } pairs
  } of { $secs } s at volume { $volume }
# { $cut } and { $lift } are numbers of decibels with their sign, for example "-3.2". { $cut_hz } and { $lift_hz } are frequencies, for example "120 Hz".
window-chart-extremes-both = Deepest cut { $cut } dB at { $cut_hz }, biggest lift { $lift } dB at { $lift_hz }.
window-chart-extremes-cut = Deepest cut { $cut } dB at { $cut_hz }.
window-chart-extremes-lift = Biggest lift { $lift } dB at { $lift_hz }.
window-chart-runs = runs
# { $hz } is a number of hertz, { $khz } a number of kilohertz.
window-hz = { $hz } Hz
window-khz = { $khz } kHz

# --- the charts

# The legend over the chart. The window shows it in capitals.
window-plot-title = Trueplay on − off
window-plot-noise = □ noise
window-plot-real = real
window-plot-compare-title = older (grey) and newest
window-plot-compare-marked = marked as different
# The unit under the frequency axis.
window-plot-axis-hz = Hz
# { $number } is a number of thousands of hertz, for example 2 for 2000 Hz.
window-plot-tick-k = { $number }k
# What shows when the pointer is on a band. { $hz } is a frequency, { $db } and { $range } are numbers of decibels, { $note } is a key the program picks: real, noise or buried. Keep the keys.
window-plot-readout = { $note ->
    [buried] { $hz }  { $db } dB  ±{ $range }  · buried in room noise
    [noise] { $hz }  { $db } dB  ±{ $range }  · within noise
   *[real] { $hz }  { $db } dB  ±{ $range }
  }
# { $day } is the day of the month, { $month } the name of the month (from window-month), { $time } the time of day, for example "09:40".
window-when = { $day } { $month } { $time }
# { $month } is a key the program picks, from m1 to m12. Keep the keys.
window-month = { $month ->
    [m1] Jan
    [m2] Feb
    [m3] Mar
    [m4] Apr
    [m5] May
    [m6] Jun
    [m7] Jul
    [m8] Aug
    [m9] Sep
    [m10] Oct
    [m11] Nov
    [m12] Dec
   *[other] ?
  }
