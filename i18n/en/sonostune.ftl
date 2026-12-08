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
# Same words as window-music-look-again, kept apart so each can be translated for where it sits.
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

# window-hud-* are short labels the window shows in capitals, so keep them short and say them as a label.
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
# What a rule listens to. window-trigger-* are short labels the window shows in capitals, so keep them short.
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
# Same words as window-look-again, kept apart so each can be translated for where it sits.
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
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Shown with the next message.
window-chart-summary = { $bands ->
    [one] { $real } of { $bands } band changed for real. Measurement noise is ±{ $noise } dB.
   *[other] { $real } of { $bands } bands changed for real. Measurement noise is ±{ $noise } dB.
  }
# { $pairs } is a whole number of pairs of measurements. { $secs } is a number of seconds. { $volume } is the volume. Shown after the previous message.
window-chart-summary-run = { $pairs ->
    [one] { $pairs } pair of { $secs } s at volume { $volume }.
   *[other] { $pairs } pairs of { $secs } s at volume { $volume }.
  }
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

# How a list of items is joined. { $head } is the items so far and { $tail } the next one: keep the comma or use your language's separator.
list-comma = { $head }, { $tail }
# Two items in a spoken list, for example "Mon and Fri".
list-and-two = { $first } and { $second }
# The last item of a spoken list of three or more. { $rest } is the items before it, already joined, for example "Mon, Wed" and { $last } is "Fri".
list-and-last = { $rest } and { $last }

# Alarms typed on the command line or in the window (src/domain/alarm.rs).
alarm-volume-zero = An alarm at volume 0 would not make a sound. Use a number from 1 to 100.
# { $got } is what was typed.
alarm-volume-range = The alarm volume goes from 1 to 100, not { $got }. Use a number from 1 to 100.
# { $text } is what was typed.
alarm-volume-unreadable = Couldn't read "{ $text }" as a volume. Use a number from 1 to 100.
# { $text } is what was typed. The examples are what to type: keep 07:30 and 18:05.
alarm-time-unreadable = Couldn't read "{ $text }" as a time. Use the 24-hour clock, like 07:30 or 18:05.
# { $text } is what was typed. once, daily, weekdays, weekends and mon,wed,fri are words the person types: keep them as they are.
alarm-days-unreadable = Couldn't read "{ $text }" as days. Use once, daily, weekdays, weekends, or days like mon,wed,fri.
# The days an alarm rings on. Short day names are used in lists, for example "Mon, Wed and Fri".
alarm-days-once = Once
alarm-days-every-day = Every day
alarm-days-weekdays = Mon to Fri
alarm-days-weekends = Sat and Sun
alarm-days-none = No days
# { $from } and { $to } are short day names, for example "Mon" and "Fri".
alarm-days-range = { $from } to { $to }
alarm-day-mon = Mon
alarm-day-tue = Tue
alarm-day-wed = Wed
alarm-day-thu = Thu
alarm-day-fri = Fri
alarm-day-sat = Sat
alarm-day-sun = Sun
alarm-days-own-schedule = On its own schedule
# { $what } is the schedule as the speaker writes it.
alarm-days-own-schedule-with = On its own schedule ({ $what })
# What an alarm plays.
alarm-plays-chime = the Sonos chime
alarm-plays-unnamed = nothing we can name
alarm-plays-chosen = music chosen in the Sonos app

# Automatic profile rules (src/domain/auto.rs). tv, music, line-in and any are words the person types: keep them as they are.
# { $text } is what was typed.
rule-trigger-unknown = '{ $text }' isn't something a rule can listen to. Use tv, music, line-in or any.
# { $text } is what was typed. 22:00-07:00 is what to type: keep that form.
rule-times-unreadable = Couldn't read the times '{ $text }'. Write the start and the end in 24-hour time, like 22:00-07:00.
rule-times-same = The start and the end of '{ $text }' are the same time, so the rule would never or always apply. Pick two different times.
# Keep "tv 22:00-07:00 Late": it is what to type.
rule-needs-source = A rule needs a source and a profile, like: tv 22:00-07:00 Late
rule-needs-profile = This rule has no profile. Add the name of one, like: tv 22:00-07:00 Late (sonostune profiles lists them).
rule-no-tv = this speaker has no TV input
rule-no-line-in = this speaker has no line-in
# The rule in a sentence. { $trigger } is a key the program picks: tv, music, line-in or any. Keep the keys. { $profile } is the name of a profile.
rule-says = { $trigger ->
    [tv] when the TV is on, use { $profile }
    [music] when music is playing, use { $profile }
    [line-in] when the line-in is playing, use { $profile }
   *[any] always, use { $profile }
  }
# The same with a time window. { $from } and { $to } are times like 22:00 and 07:00.
rule-says-window = { $trigger ->
    [tv] when the TV is on, between { $from } and { $to }, use { $profile }
    [music] when music is playing, between { $from } and { $to }, use { $profile }
    [line-in] when the line-in is playing, between { $from } and { $to }, use { $profile }
   *[any] between { $from } and { $to }, use { $profile }
  }
# Why a rule is in charge now. It fills "switched to ... because ...", so it has no full stop. { $trigger } is a key the program picks: keep the keys.
rule-because = { $trigger ->
    [tv] the TV is on
    [music] music is playing
    [line-in] the line-in is playing
   *[any] a rule for any time says so
  }
rule-because-window = { $trigger ->
    [tv] the TV is on, between { $from } and { $to }
    [music] music is playing, between { $from } and { $to }
    [line-in] the line-in is playing, between { $from } and { $to }
   *[any] it is between { $from } and { $to }
  }

# Picking a favourite, playlist, server or item by number or name (src/domain/library.rs). { $noun } is a key the program picks: favourite, playlist, server or item. Keep the keys and translate only the text after them.
# { $command } is a command to type, for example sonostune playlists.
library-see-list = Run { $command } to see the list.
# { $number } is the number that was typed. { $count } is how many there are. { $see } is a whole sentence that says where to look at the list.
pick-no-number = { $noun ->
    [favourite] There is no favourite number { $number }. You have { $count }. { $see }
    [playlist] There is no playlist number { $number }. You have { $count }. { $see }
    [server] There is no server number { $number }. You have { $count }. { $see }
   *[item] There is no item number { $number }. You have { $count }. { $see }
  }
# { $see } is a whole sentence that says where to look at the list.
pick-say-which = { $noun ->
    [favourite] Say which favourite, by its number or its name. { $see }
    [playlist] Say which playlist, by its number or its name. { $see }
    [server] Say which server, by its number or its name. { $see }
   *[item] Say which item, by its number or its name. { $see }
  }
# { $query } is what was typed. { $see } is a whole sentence that says where to look at the list.
pick-none-called = { $noun ->
    [favourite] No favourite is called "{ $query }". { $see }
    [playlist] No playlist is called "{ $query }". { $see }
    [server] No server is called "{ $query }". { $see }
   *[item] No item is called "{ $query }". { $see }
  }
# { $names } is a list of entries with their numbers, for example "2) Jazz, 5) Jazz Classics".
pick-several = { $noun ->
    [favourite] More than one favourite matches "{ $query }": { $names }. Use its number or more of its name.
    [playlist] More than one playlist matches "{ $query }": { $names }. Use its number or more of its name.
    [server] More than one server matches "{ $query }": { $names }. Use its number or more of its name.
   *[item] More than one item matches "{ $query }": { $names }. Use its number or more of its name.
  }
# Nothing in a list of favourites or playlists. { $noun } is a key: favourite or playlist.
pick-empty = { $noun ->
    [favourite] There are no Sonos favourites yet. Add one in the Sonos app, then try again.
   *[playlist] There are no Sonos playlists yet. Add one in the Sonos app, then try again.
  }
pick-empty-here = There is nothing here yet.
pick-see-back = Run the same command without that last part to see what is here.
# Track numbers in the queue (src/domain/playqueue.rs).
# { $text } is what was typed.
track-unreadable = Couldn't read "{ $text }" as a track number. Use a number like 3. Run sonostune queue to see the numbers.
track-zero = Track numbers start at 1. Run sonostune queue to see the numbers.
# { $last } and { $first } are track numbers, written as a range to type, for example 5-3.
track-range-order = Write the range from the smaller number to the larger one, like { $last }-{ $first }.
track-move-how = Say which track goes where, like: sonostune queue move 5 to 2
# Songs a music server gave addresses for that we don't send on (src/domain/musicserver.rs). { $count } is a whole number.
musicserver-elsewhere = { $count ->
    [one] { $count } song was left out: { $server } gave its song addresses on another machine, and we don't send those to the speaker. Check { $server }'s network or base address setting so it uses this address: { $host }.
   *[other] { $count } songs were left out: { $server } gave song addresses on another machine, and we don't send those to the speaker. Check { $server }'s network or base address setting so it uses this address: { $host }.
  }
# What was left out of a list of music files (src/domain/tracklist.rs). { $count } is a whole number. The pieces are joined by the list-comma message into the next one.
tracklist-missing = { $count } not found
tracklist-unsupported = { $count } not a song file
tracklist-unreadable = { $count ->
    [one] { $count } folder that couldn't be opened
   *[other] { $count } folders that couldn't be opened
  }
tracklist-linked = { $count ->
    [one] { $count } linked folder not opened
   *[other] { $count } linked folders not opened
  }
tracklist-web = { $count ->
    [one] { $count } web address
   *[other] { $count } web addresses
  }
# { $list } is the pieces above, joined.
tracklist-left-out = Left out: { $list }.
# Built-in profile descriptions (src/domain/profile.rs). { $profile } is a key: film, music, late or party.
profile-about = { $profile ->
    [film] more sub and height for films
    [music] close to flat, a little sub
    [late] night sound and clearer speech, for late evenings
   *[party] more sub and bass
  }
# { $name } is the name that was typed.
profile-name-bad = '{ $name }' won't work as a profile name: use up to 40 characters, which can be the letters A to Z (no accents), digits, spaces, - or _. Pick another name.
profile-name-built-in = '{ $name }' is a built-in profile. Pick another name.
# Sleep timer (src/domain/sleep.rs). 30m, 1h, 1h30m, 90 and off are what to type: keep them.
# { $text } is what was typed.
sleep-unreadable = Couldn't read "{ $text }" as a sleep time. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
sleep-too-short = A sleep timer needs at least 1 minute. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
sleep-too-long = The longest sleep timer is 23 hours and 59 minutes. Use something like 30m, 1h, 1h30m or 90 (minutes), or off to cancel it.
# Time left, in short form. { $hours } and { $minutes } are whole numbers.
sleep-left-none = less than a minute
sleep-left-minutes = { $minutes } min
sleep-left-hours = { $hours } h
sleep-left-both = { $hours } h { $minutes } min

# The name of a source of sound (src/domain/now.rs). { $source } is a key the program picks: keep the keys.
source-word = { $source ->
    [tv] TV
    [line-in] line-in
    [queue] queue
    [spotify] Spotify
    [radio] radio
    [file] a file from this computer
    [stream] an internet stream
    [following] another room
   *[nothing] nothing
  }
# The same, for text that says what is playing, with line-in explained.
source-explained = { $source ->
    [line-in] the line-in (a cable plugged into the speaker)
   *[other] { $label }
  }
# The first line of the now-playing strip when the speaker gave no title. It starts with a capital in English.
source-headline = { $source ->
    [tv] TV
    [line-in] Line-in
    [queue] Queue
    [spotify] Spotify
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
    [following] Another room
   *[nothing] Nothing
  }
# The name of a setting (src/domain/setting.rs). { $setting } is a key the program picks: keep the keys.
setting-name = { $setting ->
    [vol] volume
    [bass] bass
    [treble] treble
    [loudness] loudness
    [sub] sub
    [surround] surround
    [height] height
    [night] night sound
    [speech] speech enhancement
    [light] status light
    [lock] touch lock
    [trueplay] trueplay
   *[tvvol] fixed TV volume
  }
# { $name } is the name of a setting. { $min } and { $max } are numbers. { $raw } is what was typed.
setting-level-bad = { $name } wants a number from { $min } to { $max }, got '{ $raw }'
setting-switch-bad = { $name } is on or off, got '{ $raw }'
# off, low, med, high and max are words the person types: keep them.
setting-speech-bad = speech enhancement is off | low | med | high | max, got '{ $raw }'
setting-tvvolume-bad = fixed TV volume wants a number from 0 to 100, or off, got '{ $raw }'
# A one-line report of a change, for example "sub -> +4". { $name } is the name of a setting and { $value } its new value.
setting-describe = { $name } -> { $value }
setting-needs-sub = this speaker has no sub connected
setting-needs-surrounds = this speaker has no surround speakers connected
setting-needs-height = this speaker has no height (up-firing) speakers
setting-needs-tv = this speaker has no TV input
setting-not-tuned = This room has no Trueplay tuning yet. Tune it in the Sonos app first (Settings > System > the room > Trueplay). Trueplay tuning needs an iPhone or iPad.
# Where the speaker's sound comes from in a note about a run (src/domain/player.rs).
source-queue-label = queue

# A value of a setting, shown to a person. { $value } is a key the program picks: on, off, low, med, high or max. Keep the keys.
setting-value = { $value ->
    [on] on
    [low] low
    [med] med
    [high] high
    [max] max
   *[off] off
  }

# Automatic profiles, the loop that runs them (src/app/auto.rs).
auto-unreachable = Couldn't reach the speaker, so automatic profiles are waiting. Check that it is on and on the same Wi-Fi. We keep trying.
# Said first, then the next message.
auto-rule-gone = That rule is gone.
auto-no-rule-fits = No rule fits any more.
auto-off-now = Automatic profiles are off.
# { $profile } is the name of a profile. { $why } is the reason.
auto-cant-switch = Can't switch to '{ $profile }': { $why }. Remove that rule, or save a profile with that name.
auto-switch-failed = Couldn't switch to '{ $profile }': the speaker didn't take it. Check that it is on and on the same Wi-Fi.
# { $because } says why, for example "the TV is on, between 22:00 and 07:00".
auto-switched = Switched to '{ $profile }' by itself: { $because }. Undo puts the sound back.
# { $list } is the names of the settings that could not be set.
auto-couldnt-set = Couldn't set { $list }.
# { $why } is the reason from the computer.
auto-note-clear-failed = Couldn't remove the note about the sound switches ({ $why }). It is looked at again at the next start, and finds nothing to put back.
# { $names } is the settings that were not put back, for example "sub and height". { $count } is how many.
auto-no-read = { $count ->
    [one] Couldn't read the speaker to check what you changed by hand, so { $names } was not put back.
   *[other] Couldn't read the speaker to check what you changed by hand, so { $names } were not put back.
  }
auto-final-left = { $count ->
    [one] Couldn't put back the sound: { $names } was not put back.
   *[other] Couldn't put back the sound: { $names } were not put back.
  }
auto-keep-trying = Couldn't put back { $names }. We keep trying; check them in the window or with sonostune status, then set them by hand.
# { $list } is the settings with the value they had, for example "sub to +4, volume to 20".
auto-set-by-hand = Set { $list } by hand, or run sonostune undo.
# { $name } is the name of a setting, { $value } the value it had.
setting-set-to = { $name } to { $value }
auto-put-back-done = Put the sound back as it was before the automatic switch.
auto-internal-error = sonostune hit an internal error. The sound was put back; start automatic profiles again.
# { $room } is the name of a room.
auto-already-running = Another sonostune is already running automatic profiles for { $room }. Close it, then try again.
auto-busy-here = Something else in sonostune is using this room (a measurement, or putting the sound back). Wait a moment, then try again.
auto-cant-measure = Automatic profiles are running for { $room } in another sonostune, and they would change the sound during the measurement. Close that one (Ctrl-C there, or switch it off in its window), then measure.
# The rules (add, remove, list). { $rule } is the rule in a sentence, made by the rule-says messages.
auto-rule-exists = That rule is already there: { $rule }.
# { $number } is the place of the rule in the list.
auto-rule-added = Added rule { $number }: { $rule }. Rules are tried in this order, and the first that fits wins.
auto-times-both = Fill in both times, like 22:00 and 07:00, or leave both empty to use the rule at any time.
auto-pick-profile = Pick a profile for the rule first.
auto-switch-on = Automatic profiles are on. The rules switch the sound while sonostune is open.
auto-switch-off = Automatic profiles are off. If a rule had switched the sound, it is put back.
auto-no-rules = There are no rules to remove.
# { $text } is what was typed. { $count } is how many rules there are.
auto-bad-number = '{ $text }' isn't a rule number. Use a number from 1 to { $count }; sonostune auto list shows them.
auto-rule-removed = Removed rule { $number }: { $rule }.
auto-list-line = { $number }. { $rule }
# { $why } says why the speaker can't use the rule, for example "this speaker has no TV input".
auto-list-line-never = { $number }. { $rule } (never fires: { $why })
# { $line } is the line from the rules file.
auto-unread-line = Couldn't read this line in the rules file, so it does nothing: { $line }

# Everyday control: change a setting, undo, profiles, the TV input (src/app/control.rs).
# { $key } is what was typed.
control-no-setting = there's no setting called '{ $key }'
# { $room } is the name of a room.
control-nothing-to-undo = There is nothing to undo yet for { $room }. Undo puts back the sound from before your last change, so change something first.
control-undone = put back the sound from before the last change
control-undo-partly = Undo only partly worked
control-undo-then = Run sonostune undo again to try once more.
# { $name } is the name of a profile. { $count } is how many settings were set.
control-profile-applied = { $count ->
    [one] profile '{ $name }' applied ({ $count } setting)
   *[other] profile '{ $name }' applied ({ $count } settings)
  }
control-profile-partly = Profile '{ $name }' was only partly applied
control-profile-then = Run it again, or run sonostune undo to put the sound back.
control-no-profile = there's no profile called '{ $name }' (`sonostune profiles` lists them)
control-saved = saved the current sound as '{ $name }'
control-no-tv-input = This speaker has no TV input, so there is nothing to switch back to. Pick a soundbar (an Arc, Beam or Ray, for example) with --room, or choose the source in the Sonos app.
control-source-tv = source -> TV
# { $name } is the name of a setting and { $why } the reason it could not be set.
control-write-failed = { $name }: { $why }
# { $partly } says what went partly wrong, { $failed } lists the settings that failed and { $then } says what to do.
control-partly = { $partly }: { $failed }. { $then }

# Web links for radio streams (src/domain/link.rs). http:// and https:// are what to type: keep them. .mp3, .aac and .m3u are file endings: keep them.
link-empty = Paste a link first. It starts with http:// or https://, for example the stream link of a radio station.
link-other-scheme = Only web links work here, ones that start with http:// or https://. Copy the link of the stream from the station's website and try again.
link-not-a-link = That doesn't look like a web link. A link starts with http:// or https://. Copy it from the station's website and try again.
# { $text } is what was typed.
link-incomplete = That link isn't complete: { $text }. Copy the whole link from the station's website, from http:// or https:// to the end, and try again.
link-login = Links with a user name and password in them aren't supported. Look for the stream link without the login part, and try again.
link-playlist-empty = Couldn't find a stream link inside that playlist. Open the playlist in a text editor, copy the first link in it that starts with http:// or https:// and play that.
link-hls = That link is an HLS stream, which the speaker can't play from a link. Look for the station's MP3 or AAC stream link instead, and try again.
link-playlist-of-playlists = That playlist points to another playlist. Open it and look for a link that ends in .mp3 or .aac, or the station's stream link.
link-web-page = That link opens a web page, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
# { $kind } is a key the program picks: picture or video. Keep the keys.
link-not-sound = { $kind ->
    [picture] That link is a picture, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
   *[video] That link is a video, not a sound stream. Look for a link that ends in .mp3, .aac or .m3u, or the station's stream link.
  }
# Why a note about a run that ended halfway can't be used (src/domain/note.rs). Each one ends the sentence "A note about a run ... couldn't be used (...)", so none starts with a capital or ends with a full stop.
# { $key } is the name of a setting.
note-bad-setting = it names a setting we don't know ({ $key })
# { $key } is the name of a setting and { $value } the value written for it.
note-bad-value = it holds a value that makes no sense ({ $key }={ $value })
# { $why } is the reason from the computer.
note-not-ours = it isn't a note sonostune wrote ({ $why })
# { $version } is a number.
note-other-version = it is from a different version of sonostune (note version { $version })
note-no-room = it doesn't say which room it is for
# { $volume } and { $set_volume } are numbers.
note-bad-volume = it holds a volume outside 0 to 100 ({ $volume } and { $set_volume }), so it is not used
note-future = it is dated in the future, so it is not used
# What a note says the speaker had. The pieces are joined by the list-comma message. { $volume } is a number.
note-held-volume = the volume was { $volume }
# { $state } is a key the program picks: is-on or is-off. Keep the keys.
note-held-trueplay = { $state ->
    [is-on] Trueplay was on
   *[is-off] Trueplay was off
  }
# { $label } is a source, for example "TV" or a file name.
note-held-source = it was playing { $label }
# { $room } is the name of a room.
note-held-follows = it played with { $room }
# { $rooms } is a list of room names, for example "Den and Kitchen".
note-held-leads = { $rooms } played with it
# { $name } is the name of a setting and { $value } the value it had.
note-held-setting = { $name } was { $value }
# What changed since a run, said when a note is only reported. { $now } is the volume now, { $used } the volume the run used and { $was } the volume before.
note-theirs-volume = the volume is { $now } (the measurement used { $used }, it was { $was })
# { $now } and { $was } are keys: is-on or is-off.
note-theirs-trueplay = { $now ->
    [is-on] { $was ->
        [is-on] Trueplay is on, and it was on
       *[is-off] Trueplay is on, and it was off
      }
   *[is-off] { $was ->
        [is-on] Trueplay is off, and it was on
       *[is-off] Trueplay is off, and it was off
      }
  }
note-theirs-group-old = the room is not in its group, but the note is too old to rejoin it
# { $rooms } is a list of room names.
note-theirs-grouped = the room is grouped with { $rooms } now

# What a comparison of two measurements says (src/domain/compare.rs). One idea per line; the lines are shown one under the other.
compare-wobble-1 = A band is a slice of the sound, from low to high.
compare-wobble-2 = dB says how loud: 6 dB is clearly audible.
compare-wobble-3 = Wobble: how much a measurement differs from itself when nothing changes.
compare-wobble-4 = A band is marked when it differs by more than the wobble of both measurements together.
compare-wobble-5 = A difference smaller than the wobble can still be real.
compare-wobble-6 = With this many bands, one or two can be marked by chance.
compare-wobble-7 = Trust a change that shows up in neighbouring bands, or again in a new measurement.
compare-wobble-8 = For a fair comparison, measure from the same seat, with the microphone at the same spot and height, both times.
compare-which-on = with Trueplay on (what you hear now)
compare-which-off = with Trueplay off (the room itself)
compare-no-correction = No overall level correction was made: no band between 100 Hz and 10 kHz could be trusted. If one measurement was louder overall, that can show up as a change.
# { $db } is a number of decibels. { $how } is a key the program picks: louder or quieter. Keep the keys.
compare-overall = { $how ->
    [louder] The whole sound is { $db } dB louder in the second one. That is left out: it comes from the volume or where the microphone stood, not the room.
   *[quieter] The whole sound is { $db } dB quieter in the second one. That is left out: it comes from the volume or where the microphone stood, not the room.
  }
# { $count } is a whole number of bands. { $db } is a number of decibels.
compare-too-quiet = { $count ->
    [one] { $count } band was too quiet to judge (less than { $db } dB above the room's own noise).
   *[other] { $count } bands were too quiet to judge (less than { $db } dB above the room's own noise).
  }
compare-no-wobble = { $count ->
    [one] { $count } band had no noise check in one of the files, so could not count.
   *[other] { $count } bands had no noise check in one of the files, so could not count.
  }
compare-only-in-one = { $count ->
    [one] { $count } band was in only one of the two files and was left out.
   *[other] { $count } bands were in only one of the two files and were left out.
  }
compare-nothing-in-common = These two measurements have no bands in common, so there is nothing to compare.
compare-old-file = One of these files is from an older version and has no noise check, so nothing could be judged. Measure again to compare.
compare-all-too-quiet = Nothing could be judged: every band was too quiet (less than { $db } dB above the room's own noise). Measure again with the room as quiet as you can.
# { $judged } and { $bands } are whole numbers of bands.
compare-judged = { $bands ->
    [one] Only { $judged } of { $bands } band could be judged.
   *[other] Only { $judged } of { $bands } bands could be judged.
  }
compare-no-change = No band changed enough to count.
# { $list } is the bands that changed, for example "Bass around 60 Hz is 4 dB louder and Middle around 1 kHz is 2 dB quieter".
compare-changes = { $list }, and no other band changed enough to count.
# Frequencies. { $value } is a number.
compare-hz = { $value } Hz
compare-khz = { $value } kHz
# One band that changed. { $region } is a key: bass, middle or treble. { $dir } is a key: louder or quieter. Keep the keys. { $hz }, { $from } and { $to } are frequencies made by the messages above. { $size } is a number of decibels.
compare-change-around = { $region ->
     [bass] { $dir ->
        [louder] Bass around { $hz } is { $size } dB louder
       *[quieter] Bass around { $hz } is { $size } dB quieter
      }
     [middle] { $dir ->
        [louder] Middle around { $hz } is { $size } dB louder
       *[quieter] Middle around { $hz } is { $size } dB quieter
      }
   *[treble] { $dir ->
        [louder] Treble around { $hz } is { $size } dB louder
       *[quieter] Treble around { $hz } is { $size } dB quieter
      }
  }
compare-change-between = { $region ->
     [bass] { $dir ->
        [louder] Bass from { $from } to { $to } is { $size } dB louder
       *[quieter] Bass from { $from } to { $to } is { $size } dB quieter
      }
     [middle] { $dir ->
        [louder] Middle from { $from } to { $to } is { $size } dB louder
       *[quieter] Middle from { $from } to { $to } is { $size } dB quieter
      }
   *[treble] { $dir ->
        [louder] Treble from { $from } to { $to } is { $size } dB louder
       *[quieter] Treble from { $from } to { $to } is { $size } dB quieter
      }
  }

# Alarms (src/app/alarms.rs).
alarm-cant-list = The speaker couldn't say what alarms it has. Check the Sonos app, then try again.
alarm-cant-change = The speaker said no to that alarm change. Check the Sonos app, then try again.
# Said for an alarm in a room we can't name (switched off, or not on the network right now).
alarm-other-room = another room
# An alarm in a line. { $time }, { $days } and { $plays } are made by the alarm messages above. { $level } is the volume, a number. { $room } is a room name.
alarm-summary = { $time }, { $days }, { $plays }
alarm-summary-volume = { $time }, { $days }, { $plays } at volume { $level }
alarm-summary-room = { $time }, { $days }, { $plays }, in { $room }
alarm-summary-volume-room = { $time }, { $days }, { $plays } at volume { $level }, in { $room }
# { $summary } is the alarm in a line. { $id } is the number the speaker gave it.
alarm-added = added alarm { $id }: { $summary }. It is on.
alarm-added-no-id = added an alarm: { $summary }. It is on.
alarm-stop-hint = It rings for up to an hour. To stop it, pause the speaker or run sonostune pause.
alarm-once-hint = It rings once. Add --days daily or --days mon,wed to repeat it.
# { $id } is the number of an alarm. { $time } and { $days } say when it rings. { $on } is a key the program picks: is-on or is-off. Keep the keys.
alarm-already = { $on ->
    [is-on] alarm { $id } ({ $time }, { $days }) is already on.
   *[is-off] alarm { $id } ({ $time }, { $days }) is already off.
  }
alarm-now = { $on ->
    [is-on] alarm { $id } ({ $time }, { $days }) is now on.
   *[is-off] alarm { $id } ({ $time }, { $days }) is now off.
  }
alarm-removed = removed alarm { $id } ({ $time }, { $days })
alarm-none = There is no alarm { $id }. Run sonostune alarm list to see the alarms.
# Comparing two saved measurements (src/app/compare.rs). { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number.
compare-need-two = { $count ->
    [one] { $skips }There is { $count } saved measurement, and comparing needs two. Make another one with: sonostune measure
   *[other] { $skips }There are { $count } saved measurements, and comparing needs two. Make another one with: sonostune measure
  }

# Putting rooms together (src/app/grouping.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
group-say-which = say which room { $room } should join. Rooms: { $rooms }
group-join-itself = { $room } can't join itself. Pick another room, for example one of: { $rooms }
# { $wanted } is the room name that was typed.
group-no-other-room = there's no room called '{ $wanted }' here, and no other room to group { $room } with. Check that the other speakers are on and on the same Wi-Fi.
group-cant-check = Couldn't check how { $room } is grouped. Check that it is on and on the same Wi-Fi, then try again.
group-already = { $room } already plays together with { $other }. Nothing changed.
group-no-layout = Couldn't find { $other } in the room layout. Check that it is on and on the same Wi-Fi, then try again.
# { $why } is the reason from the speaker. { $stands } and { $tv } are whole sentences that follow.
group-join-unsure = Couldn't be sure that { $room } joined { $other } ({ $why }).
group-now-with = { $room } now plays together with { $rooms }.
group-joined = { $room } joined { $other }.
group-tv-gone = { $room }'s TV sound is off while it is grouped. To get it back, run sonostune ungroup, then sonostune tv.
group-alone = { $room } plays on its own.
group-is-with = { $room } is now in a group with { $rooms }.
group-check-app = Check the Sonos app, or run sonostune ungroup.
group-not-grouped = { $room } isn't grouped with any other room. Nothing changed.
group-leave-unsure = Couldn't be sure that { $room } left its group ({ $why }).
group-now-alone = { $room } now plays on its own.
group-still = { $room } still plays together with { $rooms }. Check the Sonos app, or run sonostune ungroup again.
group-leave-unchecked = Asked { $room } to leave its group, but couldn't check the result. Check the Sonos app to be sure.

# Putting a group back after a measurement (src/app/regroup.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
regroup-cant-say = Couldn't work out how { $room } is grouped, so we can't put the group back afterwards. Check that it is on and on the same Wi-Fi, then try again.
# { $why } is the reason from the speaker.
regroup-cant-take-out = Couldn't take { $room } out of its group ({ $why }). Check the Sonos app to see how it is grouped.
regroup-stayed = it stayed in the group
regroup-back-follows = group back, { $room } plays with { $other }
# { $count } is how many rooms are in the list.
regroup-back-leads = { $count ->
    [one] group back, { $rooms } plays with { $room }
   *[other] group back, { $rooms } play with { $room }
  }
# { $commands } is the commands to type, made by the program: keep them as they are.
regroup-by-hand-follows = Couldn't put { $room } back with { $other }. To join again, run: { $commands }, or use the join... menu in the window.
regroup-by-hand-leads = Couldn't put { $rooms } back with { $room }. To join again, run: { $commands }, or use the join... menu in the window.
regroup-join-again = To join again, run: { $commands }

# Playing in a group (src/app/leader.rs). { $rooms } is a list of room names.
# { $what } is a file or a title.
leader-playing-what = Playing { $what } in { $rooms }.
leader-playing = Playing in { $rooms }.
leader-speaking = Speaking in { $rooms }.
# { $lead } is the room that leads the group and { $room } the room that was picked.
leader-queue = Using { $lead }'s queue, because { $room } plays together with { $lead }.
# { $room } is a room name. { $why } is the reason from the speaker.
leader-cant-check = Couldn't check whether { $room } plays together with another room: { $why }. Check the speaker is on and on the same network, then try again.
leader-lost = Couldn't find the room that leads the group { $room } is in. Check the other speakers are on and on the same Wi-Fi, then try again.
# Pinning rooms (src/app/rooms.rs). Kitchen is an example of a room name that the person types: keep the command as it is.
rooms-pin-which = Say which room to pin, for example: sonostune pin "Kitchen"
rooms-unpin-which = Say which room to unpin, for example: sonostune unpin "Kitchen"
# { $wanted } is the room name that was typed. { $rooms } is a list of room names.
rooms-no-room = there's no room called '{ $wanted }' here. Rooms: { $rooms }
# { $address } is the address of the speaker.
rooms-cant-pin-address = { $address } has a name that can't be pinned. Rename the room in the Sonos app, then try again.
rooms-cant-pin = This room has a name that can't be pinned. Rename the room in the Sonos app, then try again.
rooms-already-pinned = { $room } is already pinned.
rooms-pinned = Pinned { $room }. Pinned rooms come first, in the order you pinned them.
rooms-not-pinned-none = '{ $wanted }' isn't pinned, and no rooms are. Pin one with: sonostune pin "Kitchen"
rooms-not-pinned = '{ $wanted }' isn't pinned. Pinned rooms: { $pins }
rooms-unpinned = Unpinned { $room }. It is back among the rooms in A to Z order.
# Finding the speaker (src/app/connect.rs). { $address } is what the person typed.
connect-not-a-speaker = { $address } answered, but it isn't a Sonos speaker. Check the address in the Sonos app under Settings > System > About My System, then try again.
connect-no-answer = no Sonos speaker answered at { $address }. Check the speaker is on and on the same network as this computer, and that the address is right (the Sonos app shows it under Settings > System > About My System), then try again. If it keeps failing, allow sonostune in your firewall.
# { $count } is how many rooms have the name (two or more). { $name } is the name. { $address } is an address to type after --room.
connect-several = There are { $count } rooms called '{ $name }'. Say which one with --room <address or id>, for example --room { $address }.
# One room in that list. { $address } and { $id } are what to type after --room.
connect-several-line = { $room }  address { $address }  id { $id }

# The sleep timer (src/app/sleep.rs). { $room } is a room name. { $left } is a time, made by the sleep-left messages.
sleep-refused = The speaker can't set a sleep timer for what is playing now. Use the Sonos app instead.
sleep-cant-say = The speaker couldn't say if a sleep timer is set. Check the Sonos app, then try again.
sleep-set = sleep timer set: { $room } stops in { $left }
sleep-off = sleep timer off on { $room }
sleep-status = { $left } left on the sleep timer on { $room }.
sleep-none = No sleep timer is set.
# The speaker found, but UPnP is off (src/app/upnp_off.rs). The first sentence is the problem, the rest is what to do. Keep the link as it is.
upnp-off = The speaker was found, but its UPnP setting (the setting that lets other apps on your network control the speaker) is off, so sonostune can't control it. To turn it on, open the Sonos app, go to Account, then Privacy & Security, switch UPnP on, then try again. Sonos advises leaving UPnP off for security, so you can switch it off again when you are done. The README explains what it does and what you give up: https://github.com/nijkampr/sonostune#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
# Said once in the window when live updates don't work. Not a problem: the window works the same, only a little later.
live-no-updates-mac = Updates every 2 seconds. To see changes at once, allow incoming connections for sonostune in System Settings, Network, Firewall.
live-no-updates = Updates every 2 seconds. A firewall may be blocking updates from the speaker.
# Playing a file or a web link (src/app/play.rs, src/app/web.rs).
play-firewall = The speaker hasn't asked for the file. A firewall on this computer may be blocking it. On a Mac, allow sonostune in System Settings > Network > Firewall. On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall. Then try again.
# { $file } is the path of the file.
play-no-file = can't find the file { $file }. Check the spelling, or drag the file into the terminal window to paste its full path.
# Playing a favourite (src/app/favourites.rs). { $room } is a room name. { $title } is the name of the favourite. { $why } is a whole sentence about what went wrong.
favourite-queue-emptied = The queue in { $room } was emptied, but "{ $title }" didn't go in: { $why } Play it again to fill the queue.
favourite-wont-start = "{ $title }" is in the queue in { $room }, but it wouldn't start: { $why } Check the speaker is on, then play it again.

# A number of tracks. { $count } is a whole number.
track-count = { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }
# What a track is called when it has no title.
track-no-title = (no title)
# Editing the speaker's queue (src/app/queue_edit.rs). { $room } is a room name. { $count } is a whole number of tracks.
queue-changed = The queue changed in the Sonos app. Run sonostune queue to look again, then retry.
queue-no-version = The speaker doesn't say which version of its queue this is, so sonostune can't check that the queue hasn't changed. Make this change in the Sonos app.
# Used by the alarm, sleep timer and queue messages.
speaker-no-wifi = Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.
queue-is-empty = The queue in { $room } is empty. Put songs in it first.
# { $number } is a track number.
queue-no-track = { $count ->
    [one] There is no track { $number } in the queue in { $room }. It has { $count } track. Look at the queue for the numbers.
   *[other] There is no track { $number } in the queue in { $room }. It has { $count } tracks. Look at the queue for the numbers.
  }
# { $number } is a track number. { $title } is the track's name.
queue-track-named = track { $number } ("{ $title }")
# { $got } and { $total } are whole numbers of tracks.
queue-read-partial = { $total ->
    [one] Couldn't read the whole queue in { $room }: got { $got } of { $total } track. Try again.
   *[other] Couldn't read the whole queue in { $room }: got { $got } of { $total } tracks. Try again.
  }
# { $track } is a track, made by queue-track-named.
queue-playing = Playing { $track } from the queue in { $room }.
queue-removed-one = Removed { $track } from the queue in { $room }.
# { $first } and { $last } are track numbers.
queue-removed-many = { $count ->
    [one] Removed tracks { $first } to { $last } ({ $count } track) from the queue in { $room }.
   *[other] Removed tracks { $first } to { $last } ({ $count } tracks) from the queue in { $room }.
  }
# { $from } and { $to } are places in the queue.
queue-already-there = Track { $from } is already in place { $to }. Nothing changed.
queue-moved = Moved { $track } to place { $to } in the queue in { $room }.
queue-ask-remove-one = This takes { $track } out of the queue in { $room }.
queue-ask-remove-many = { $count ->
    [one] This takes { $count } track out of the queue in { $room }:
   *[other] This takes { $count } tracks out of the queue in { $room }:
  }
# { $number } is a track number, { $title } its name. The tracks are listed under the line above.
queue-ask-line = { $number }  { $title }
# { $count } is a whole number of tracks not listed.
queue-ask-more = and { $count } more
queue-ask-no-undo = They can't be put back.
# What to type is y for yes and N for no: keep [y/N] as it is.
queue-go-on = Go on? [y/N]
queue-ask-move = This moves { $track } to place { $to } in the queue in { $room }.
# { $number } is a track number, { $title } the track's name and { $said } what the person said it was.
queue-expect = Track { $number } is "{ $title }", not "{ $said }", so nothing was changed. Run sonostune queue to look again.
queue-ask-empty = { $count ->
    [one] This empties the queue in { $room } ({ $count } track). It can't be put back.
   *[other] This empties the queue in { $room } ({ $count } tracks). It can't be put back.
  }
queue-emptied = Emptied the queue in { $room }.
queue-name-needed = Give the playlist a name.
queue-save-empty = The queue in { $room } is empty, so there is nothing to save. Put songs in it first.
# { $name } is the name of the new playlist.
queue-saved = { $count ->
    [one] Saved the queue in { $room } ({ $count } track) as the Sonos playlist "{ $name }". It shows with the other playlists in the Sonos app.
   *[other] Saved the queue in { $room } ({ $count } tracks) as the Sonos playlist "{ $name }". It shows with the other playlists in the Sonos app.
  }

# Measuring what Trueplay changed (src/app/measure.rs).
measure-stopped = Stopped before the end, so nothing was saved. Measure again whenever you like.
# { $min } and { $max } are whole numbers of rounds.
measure-bad-pairs = Measure { $min } to { $max } rounds of Trueplay on and off. The result compares the rounds with each other to know how far to trust it. Pick a number in that range, then try again.
# { $min } and { $max } are numbers of seconds.
measure-bad-secs = Each pass has to last { $min } to { $max } seconds to be measured reliably. Pick a time in that range, then try again.
measure-bad-waits = The waiting times have to be numbers from 0 to { $max } seconds. Pick values in that range, then try again.
# { $room } is a room name. { $names } is a list of room names.
measure-grouped = { $room } is grouped with { $names }. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.
measure-muted = The speaker is muted. Unmute it, then try again.
# { $format } is the name of the sound format the TV sends.
measure-tv-sending = The TV is sending sound ({ $format }). Turn the TV off or pause it, so we only measure our test noise.
# { $now } is what plays.
measure-playing = Something is playing ({ $now }). Pause it, then try again.
# { $said } is a message about the speaker not being back.
measure-pending = { $said } Sort that out first, then measure again.
measure-cant-check-group = Couldn't check whether { $room } is grouped with other rooms. Check the network, then try again.
measure-internal-group = sonostune hit an internal error while taking the room out of its group
measure-internal = sonostune hit an internal error during the measurement
measure-in-group = { $room } is in its group.
# { $label } is what played before, for example "TV" or a file name.
measure-not-back-source = The speaker is not back on { $label }. Switch it back in the Sonos app.
measure-still-noise = The speaker is still on the test noise. Switch it back to { $label } in the Sonos app.
# { $got } is how it is now and { $want } how it was.
measure-trueplay-differs = Trueplay is { $got }, and it was { $want }. Set it back to { $want }.
measure-volume-differs = The volume is { $got }, and it was { $want }. Set it back to { $want }.
measure-cant-read-after = We couldn't read the speaker afterwards, so we can't tell if the volume and Trueplay are back. Check them in the Sonos app.
# { $fixes } is what to do, one or more whole sentences.
measure-saved-speaker = The measurement is saved, but the speaker is not back the way it was. { $fixes }
measure-saved-group = The measurement is saved, but the group is not back. { $fixes }
measure-done-speaker = The measurement is done, but the speaker is not back the way it was. { $fixes }
measure-done-group = The measurement is done, but the group is not back. { $fixes }
# { $why } is what went wrong with the measurement.
measure-also-speaker = { $why }. Also, the speaker is not back the way it was. { $fixes }
measure-only-group = { $why }. { $fixes }
measure-no-start = The speaker never started playing the test noise. Check that it is on and on the same network as this computer, that your firewall lets sonostune share files, then try again.
