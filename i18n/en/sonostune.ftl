# What people read when a run that was killed halfway is put right (src/app/recover.rs).
# A message is whole sentences with named values. The commands and file names in them are made by the
# program and passed in, so they are never changed by a translation.
#
# For translators: { $name } is a value the program fills in. Keep every name as it is and move it where
# your sentence needs it. A word in [ ] inside a { $name -> ... } block is a key the program picks: keep
# the keys as they are and translate only the text after them. The line with * is the one used when no
# key fits.

## Putting the speaker back after a run was cut short

# Said first in every message about a speaker that is not back. The window shows it as a problem.
recover-stuck = The speaker is not back yet.

# { $why } is the reason from the computer, for example "disk full".
recover-no-note = Couldn't keep a note of what the speaker had ({ $why }), so if sonostune is closed halfway it can't put things back by itself. It still puts them back when it finishes.

# { $room } is a room name. { $age } is how long ago, for example "7 hours". { $before } is the volume the room had before the fade.
recover-fade-old = A fade on { $room } was cut short { $age } ago. That is too long ago to know what is yours now, so the music and the volume were left as they are. The volume before the fade was { $before }. Set it by hand in the Sonos app if you want it back.

# { $room } is a room name. Said when a clock rule has switched a profile on in the room, and a measurement, a fade, an announcement or a blind test would have to undo it.
recover-clock-holds = A profile from a clock rule is on { $room } right now, so nothing was started and nothing was changed. Wait until the rule's time is over, then try again.

# { $room } is a room name. { $why } is the reason from the computer, for example "can't read clock.txt".
recover-clock-unreadable = Couldn't check whether a clock rule has a profile on { $room } ({ $why }), so nothing was started and nothing was changed. Check that the settings folder can be read, then try again.

# { $why } is the reason from the computer, for example "disk full".
recover-refuse-no-note = We couldn't save the note that lets sonostune put your speaker back after a crash ({ $why }). So we didn't start, and nothing was changed. Check that the settings folder can be written to, then try again.

# { $file } is the path of the note file. { $command } is a command to type, for example sonostune recover --forget --room "Den". Keep it exactly as it is.
recover-way-out-file = To skip the put-back, delete { $file }. That works even when the speaker is off. Or run: { $command }. Either one leaves the speaker as it is now.
# { $file } and { $other } are the paths of the two note files (the room's own and a job's). { $command } is a command to type. Keep it exactly as it is.
recover-way-out-files = To skip the put-back, delete { $file } and { $other }. That works even when the speaker is off. Or run: { $command }, which removes both. Either one leaves the speaker as it is now.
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
# Said in the list of what was put back or couldn't be: the fade started the music, so it is paused again.
recover-item-pause = pausing the music
# { $level } is a number.
recover-item-volume = volume { $level }

# { $name } is the name of a setting and { $value } its value, for example "sub +4". Made for the list of what was put back.
recover-item-setting = { $name } { $value }
# { $label } is the name of a source, for example "TV".
recover-item-source = the source ({ $label })
# Said in the list of what was put back: a run was cut short while the TV input was stopped for the quiet room, and it was started again.
recover-item-tv-start = the TV input, playing again
# The group a rule made, in the list of what was put back.
recover-item-group = the group

# { $name } is the name of a setting the speaker has but could not be read. Whole sentence for the person, said when a put-back can't tell if the setting is back.
recover-unread = We couldn't read { $name } on the speaker, so we don't know if it is back. Check it in the Sonos app. The next start looks again, and clears this by itself once it can read the setting.

# { $other } is the name of a room. { $hint } is a whole sentence that says how to join the group by hand.
recover-group-other = { $room } was not put back in its group, because the device at { $other }'s old address is not { $other } any more. { $hint }
recover-group-silent = { $room } was not put back in its group, because nothing answered at { $other }'s old address. { $hint }

# { $hint } is a whole sentence that says how to join the group by hand.
recover-group-unread = We couldn't check which rooms { $room } plays with, so we did not put it back in its group. The next start looks again. { $hint }

# { $volume } is a number. { $name } is the name of the setting the measurement switched and { $value } what it was.
recover-cannot-measure = This version of sonostune can't measure, so it can't put { $room } back by itself. Before the measurement the volume was { $volume } and { $name } was { $value }. Set them in the Sonos app.

# { $volume } is a number. A test without a change, so no setting was switched.
recover-cannot-measure-null = This version of sonostune can't measure, so it can't put { $room } back by itself. Before the measurement the volume was { $volume }. Set it in the Sonos app.

recover-forget-busy = Another sonostune is working with { $room }. Stop it first, then try again.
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

## The window

# { $why } is the reason from the computer.
window-cant-open = couldn't open the window: { $why }
window-searching = Looking for Sonos speakers on this network. This takes a few seconds.
# Over the rooms the app kept from last time, shown while it searches. Tapping a room uses it at once.
window-searching-kept = Rooms from last time. Tap one to start right away.
# Under a room kept from last time, while the app checks that the speaker is still there.
window-kept-checking = checking that it is still there
# Said when a kept room did not answer at its old address. { $room } is its name. The search is still going.
window-kept-gone = { $room } did not answer at its old address, so it is not in this list now. The search is still going.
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
window-check-measuring = Check the volume, the sound settings and what was playing in the Sonos app.
window-check-sound = Check the volume, bass, treble and the other sound settings in the Sonos app.
window-check-restoring = Check the sound settings, groups and alarms of your rooms in the Sonos app, because a backup was being put back.
window-check-rooms = Check in the Sonos app which rooms play together and what each room plays. Check the volume too.
# A command on other rooms failed after the person chose another room. { $room } is the room it was given in. { $said } is whole sentences saying what went wrong.
window-left-said = Earlier in { $room }: { $said }
# Window: the same for a scene. { $room } is a room name. { $scene } is the name of a scene. { $said } is what it said.
window-left-said-scene = Earlier in { $room }, scene { $scene }: { $said }
window-quit-title = the speaker isn't back yet
# { $check } is a whole sentence that says what to check by hand: window-check-measuring or window-check-sound.
window-quit-question = Close anyway? { $check }
window-keep-waiting = keep waiting
window-close-anyway = close anyway
# Printed in the terminal the window was started from. { $check } is a whole sentence, as above.
window-closed-early = sonostune closed before the speaker was back. { $check }

# --- the top of a room

window-reading-speaker = reading the speaker
# The phone's button for the list of rooms, next to the name of the room. Short: it is a label.
window-phone-rooms = rooms
# The phone's button from now playing to the sound settings (bass, treble and so on). Short: it is a label.
window-phone-sound = sound
window-phone-sound-tip = Bass, treble and the other sound settings of this room.
# The phone's button from the sound settings back to the room. Short: it is a label.
window-phone-back = back
# The phone's buttons from the room screen to the screens for favourites, the sleep timer, alarms and the queue. Short: they are labels.
window-phone-favourites = favourites
window-phone-favourites-tip = Play one of the favourites you saved in the Sonos app.
window-phone-sleep = sleep timer
window-phone-sleep-tip = Stop the music after a while.
window-phone-alarms = alarms
window-phone-alarms-tip = See, switch on or off, and add alarms.
window-phone-queue = queue
window-phone-queue-tip = See the songs lined up, play one or take one out.
# The names of the four places in the bar at the bottom of the phone are short labels: playing, sound, sleep, more.
window-phone-playing = playing
window-phone-playing-tip = The player: what plays, the volume and the sound profiles.
window-phone-more = more
window-phone-more-tip = Rooms, alarms, favourites and the rest.
# The hover texts of two rows in the list under "more".
window-phone-rooms-tip = Group rooms, move the music, pause everywhere, set the volume of each room and switch room.
window-phone-measure-tip = Measure how the room sounds, map your seats and run the blind test.
# The way back at the top of a page under "more" and of the queue: the name for a screen reader and the hover text. One message for each page it goes back to.
window-phone-back-to-playing = Back to Playing
window-phone-back-to-more = Back to More
# What a screen reader adds to the room's name at the top of the player, which opens the list of rooms.
window-phone-room-open = Tap to switch room or group rooms.
# The small player above the bar: a tap beside its pause button opens the player. The first is the name for a screen reader, short.
window-mini-open = open the player
window-mini-open-tip = Go to the player.
# The heading over the fade buttons on the sleep screen.
window-phone-fade = fade the volume now
# Said on the sleep timer screen when nothing plays any more.
window-phone-sleep-nothing = Nothing is playing, so there is nothing to stop. Start some music, then set the timer.
# Said on the sleep timer screen while no timer is set.
window-phone-sleep-none = No sleep timer is set. Pick how long the music should play.
window-phone-sleep-off = Turn the timer off
# The switch on the phone that fades the music out at the end of the sleep timer (the computer says how long in window-sleep-fade).
window-phone-sleep-fade = Fade out at the end
# Under that switch while it is greyed out because a fade runs or waits.
window-phone-sleep-fade-locked = Stop the fade first to change this.
# The phone's buttons for the switch of automatic profiles (they change the sound by themselves). Short: they are labels.
window-phone-auto-off = switch automatic profiles off
window-phone-auto-on = switch automatic profiles on
# { $rooms } is the names of the other rooms as a list, for example "Kitchen and Den" or "Kitchen, Den and Hall".
window-plays-together = plays together with { $rooms }
window-leave-group-tip = Play on this room's own again.
window-line-in-tip = Play a line-in here (a cable plugged into a speaker).

# --- the phone's Rooms page
# The label over the rooms that play together with the room you control.
window-rooms-together = Playing together
# The label over the other rooms, shown only when some rooms play together.
window-rooms-others = Other rooms
# What a room is doing, at the right of its name on the Rooms page. Short: it is a label.
window-rooms-playing = Playing
window-rooms-paused = Paused
window-rooms-quiet = Nothing playing
# A room that does not answer. The other rooms stay usable.
window-rooms-unreachable = Can't reach
# What the row of the room you control says about it (whole messages, one for each state).
window-rooms-this-playing = This room, playing
window-rooms-this-paused = This room, paused
window-rooms-this-quiet = This room, nothing playing
window-rooms-this-unreachable = This room, can't be reached
# What a room that plays together with other rooms elsewhere shows. { $rooms } is the names of those rooms as a list, for example "Kitchen and Den".
window-rooms-with = With { $rooms }
# What a screen reader says for a room that has the same name as another room. { $room } is the name, { $address } the speaker's address.
window-rooms-at = { $room } at { $address }
# What a screen reader says for a room's row. { $room } is its name, { $state } what it is doing (for example "Playing").
window-rooms-row = { $room }, { $state }
# The hint a screen reader adds to a row: the first for another room, the second for the room you control while it has actions, the third while it has none.
window-rooms-row-hint = Tap to control this room.
window-rooms-row-here-hint = This is the room you control. Tap to show or hide what you can do with it.
window-rooms-row-here-plain = This is the room you control.
# The text actions of the Rooms page. The ones that end in ... open a list of rooms to pick from.
window-rooms-pause-all = Pause everywhere
window-rooms-resume-all = Resume what I paused
# Under Pause everywhere: what it does.
window-rooms-pause-note = Pauses every playing room, except the TV and line-in. You can resume them.
window-rooms-join = Play together with...
window-rooms-leave = Leave the group
# Under Leave the group: what it does to this room.
window-rooms-leave-note = This room stops playing along with the other rooms. To hear something here again, start it here.
window-rooms-move-here = Move the music here from...
window-rooms-move-to = Move the music to...
window-rooms-line-in = Line-in...
# What a button of the Rooms page does, said whole: the result and the rooms it is about. { $room } is the room you pick, { $here } the room you control.
window-rooms-do-join = Play together with { $room }
window-rooms-do-move-here = Move the music from { $room } to { $here }
window-rooms-do-move-to = Move the music to { $room }
window-rooms-do-line-in-other = Play the line-in of { $room } in { $here }
window-rooms-do-line-in-own = Play the line-in of { $here }
# The sentence over the buttons of an action on the Rooms page: what it does, said before you tap.
window-rooms-join-note = This room plays what the room you pick plays. If this room is the TV's soundbar, the TV goes silent while it plays with another room. To get it back, leave the group and choose TV in the Sonos app.
# The same sentence for a room that has no TV input: only what playing together does.
window-rooms-join-note-plain = This room plays what the room you pick plays.
# One line over the other rooms of the Rooms page: a tap on one controls it.
window-rooms-tap-hint = Tap a room to control it.
window-rooms-move-here-note = The music, the place in it and the volume come here from the room you pick. This room can't take them while it plays something or is in another group.
window-rooms-move-to-note = The music, the place in it and the volume go to the room you pick. A room that plays something or is in another group can't take them.
window-rooms-line-in-note = The line-in plays in this room and in the rooms that play together with it. You can't pause a line-in. To stop it, play something else.
# Said once, when two rooms have the same name (their addresses are shown to tell them apart).
window-rooms-twin-note = Two rooms have the same name. Give one of them another name in the Sonos app and they are easy to tell apart.
# Said at the top of the Rooms page while the action just tapped runs.
window-rooms-working-pause = Pausing every room...
window-rooms-working-resume = Starting what was paused...
window-rooms-working-join = Putting the rooms together...
window-rooms-working-leave = Leaving the group...
window-rooms-working-move = Moving the music...
window-rooms-working-line-in = Switching to the line-in...
# Said under the only room there is, over the action "Look again".
window-rooms-alone = No other room found.
# Said over "Look again" when the last look could not read the rooms: the list shown is the one from before.
window-rooms-stale = Couldn't read the rooms just now. The list may be out of date.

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
# The sound quality line under what plays, for example "FLAC, 16-bit, 44.1 kHz": a file type, then the parts that are known.
# { $bits } is a number of bits, { $khz } thousands of samples a second, { $kbps } thousands of bits a second.
quality-bits = { $bits }-bit
quality-khz = { $khz } kHz
quality-kbps = { $kbps } kbps
window-trueplay-on = trueplay on
window-trueplay-off = trueplay off
window-trueplay-not-tuned = room not tuned
window-muted = muted
window-muted-tip = Tap muted to turn the sound back on.
# The same, for a room that plays in a group: the tap turns the sound on in every room of the group.
window-muted-tip-group = Tap muted to turn the sound back on in every room of the group.

# --- volume, sound settings and modes

window-section-volume = volume
window-section-volume-group = volume, whole group
window-volume-each-room = each room
window-level-all = same level for every room
window-level-all-tip = Put every room of the group at the level of the slider above.
window-volume-down = Volume down
window-volume-up = Volume up
# What a screen reader says for the minus and the plus beside a sound slider. { $name } is the name of the setting, for example "bass".
window-slider-lower = { $name } lower
window-slider-higher = { $name } higher
window-keys-limit = limit the volume keys
window-keys-limit-tip = The phone's volume keys will not take the volume above this level. Off means no limit.
window-keys-at-limit = The volume keys stop at { $limit }. Turn the limit up or off under the volume slider to go louder.
window-volume-this-room-only = Couldn't read every room of the group right now, so this slider sets only this room. Try again in a moment.
window-section-eq = eq
window-eq-flat = 0 = flat
# The names of the sound settings next to their sliders.
window-setting-sub = sub
window-setting-bass = bass
window-setting-treble = treble
window-setting-surround = surround
window-setting-height = height
window-setting-music-surround = music surround level
window-setting-delay = TV delay
window-setting-crossover = crossover Hz
# Hover help for two of the sliders.
window-setting-crossover-tip = Sounds below this pitch go to the sub.
window-setting-delay-tip = Holds the sound back so it lines up with the picture. 0 is no delay and 5 is the most.
window-setting-left-rear = left rear distance
window-setting-right-rear = right rear distance
window-setting-rear-tip = How far the speaker is from where you sit.
window-section-modes = modes
window-mode-loudness = loudness
window-mode-loudness-tip = Fuller bass and treble at low volume.
window-mode-night = night
window-mode-night-tip = Quiet sounds louder and loud ones softer, for late evenings.
window-mode-trueplay = trueplay
window-mode-trueplay-tip = Sonos room tuning. Switch it off and on to hear what it does.
window-mode-speech = speech
window-mode-speech-tip = Makes voices easier to follow.
window-mode-surrounds = surrounds
window-mode-surrounds-tip = Switch the surround speakers on or off.
window-mode-music = music at the back
window-mode-music-tip = Ambient keeps the surround speakers quiet and at the back while music plays. Full plays music from them as loudly as from the front.
# The two ways the surround speakers play music.
window-music-ambient = ambient
window-music-full = full
# The three distances of a rear speaker from where you sit.
window-distance-far = more than 3 m
window-distance-middle = 0.6 to 3 m
window-distance-near = less than 0.6 m
# The strengths of the speech setting, from none to the strongest.
window-speech-off = off
window-speech-low = low
window-speech-med = med
window-speech-high = high
window-speech-max = max

# --- profiles

window-section-profiles = profiles
window-profiles-undo = undo puts the sound back
window-profiles-name-hint = name for the current sound
window-profiles-save = save
window-profile-remove-title = Remove profile?
# { $name } is the name of a profile you saved.
window-profile-remove-question = Remove { $name }? You can't get it back.
window-profile-remove-it = Remove
window-profile-keep-it = Keep
# { $name } is one of the four built-in profiles (film, music, late, party).
window-builtin-save-title = Change { $name }?
# { $name } is one of the four built-in profiles. Asked before your sound replaces the one it has now.
window-builtin-save-question = Change { $name } to the sound you have now? What { $name } gives now is replaced. You can put the original back later.
# { $name } is one of the four built-in profiles. Asked before a shared sound replaces the one it has now.
window-builtin-import-question = Change { $name } to the sound you were sent? What { $name } gives now is replaced. You can put the original back later.
# Shown when a profile was shared (a link or a scan) while the Import box held text the person typed. The typed text stays.
window-import-shared-not-kept = The Import box already has text you typed, so the profile you were sent was not kept. Clear that box, then open the link or scan the code again.
# The answer that goes ahead with the change.
window-builtin-change-it = Change it
# { $name } is one of the four built-in profiles.
window-builtin-back-title = Put { $name } back?
# { $name } is one of the four built-in profiles. Asked before your own sound is thrown away.
window-builtin-back-question = Your own sound is removed and you can't get it back.
# The answer that puts the original back.
window-builtin-put-back = Put it back
# The heading over the four names you can save the present sound into. Film, music, late and party are the four profiles that come with sonostune.
window-builtin-save-heading = Or change one of the four to this sound
# Under the name of one of the four profiles that you changed.
window-builtin-changed = your own sound
# The button that gives one of the four profiles its original sound back.
window-builtin-original-back = Put the original back
# { $name } is one of the four built-in profiles. Said to a screen reader and when the pointer rests on the button.
window-builtin-original-back-tip = Put the original { $name } back
# { $name } is the name of a profile you saved. Shown when the pointer rests on its small remove button.
window-profile-remove-tip = Remove { $name }
window-phone-your-profiles = Your profiles
window-phone-save-sound = Save this sound
window-phone-profile-name-hint = Name

# --- automatic profiles

window-section-auto = automatic profiles
window-switch-on = on
window-switch-off = off
window-auto-switch-tip = Switch profiles by themselves, following the rules below. The sound from before is put back when no rule fits.
window-auto-following = following the rules
window-auto-not-switching = not switching
# { $number } is the place of the rule in the list. { $rule } is the rule in words.
window-auto-rule = { $number }. { $rule }
window-auto-remove = remove
window-auto-when = when
# The heading of the form for a new rule on the computer's Automatic tab.
window-auto-new-rule = new rule
# The label of what a rule does, after "when" and the times: use a profile, join a group, or nothing.
window-auto-then = then
# What a rule listens to. window-trigger-* are short labels on choice buttons, which show them with the first letter raised, so keep them short.
window-trigger-tv = TV
window-trigger-music = music
window-trigger-line-in = line-in
window-trigger-atmos = atmos
window-trigger-surround = surround
window-trigger-stereo = stereo
window-trigger-any = any
window-auto-between = between
window-auto-and = and
window-auto-both-or-empty = (both, or leave empty)
window-auto-use = use
window-auto-join = join the group of
window-auto-lead = bring in these rooms
# The rooms to type, separated by commas.
window-auto-room-hint = Kitchen, Office
window-auto-regroup = put the room back in the group it was in
window-auto-regroup-tip = Sonos takes a soundbar out of its group when the TV starts. When the TV is off, the room goes back into the group it was in, at the volume from before.
window-auto-keep = no profile
# The status light and the button lock a rule can set. The choices are leave it, or set it.
window-auto-light = status light
window-auto-lock = button lock
window-auto-leave = leave
window-auto-light-on = on
window-auto-light-off = off
window-auto-lock-on = locked
window-auto-lock-off = unlocked
# The row that opens the rarer parts of the form for a new rule on the computer's Automatic tab: the status light, the button lock and the volume ceiling.
window-auto-more = More options
# { $count } is how many of those rarer values are filled in. Shown on the row while it is closed, so a value is never hidden.
window-auto-more-count = More options ({ $count } set)
window-auto-add = add rule
window-auto-add-tip = Rules are tried from the top. The first that fits wins.

# --- putting the sound back, and what the window says in its status line

window-putting-back = Putting the sound back...
window-putting-back-before-measuring = Putting the sound back before measuring...
window-measuring-drop = measuring right now; drop the file again when the noise stops
window-measuring-link = measuring right now; play the link when the noise stops
window-cant-see-rooms = Couldn't see the other rooms. Check that the speaker is on and on the same Wi-Fi, then try again.
window-cant-see-rooms-pause = Couldn't see the other rooms, so nothing was paused. Check that the speaker is on and on the same Wi-Fi, then try again.
window-cant-see-rooms-resume = Couldn't see the other rooms, so nothing was resumed. Check that the speaker is on and on the same Wi-Fi, then try again.
window-sharing = Sharing your songs while this window is open.
# { $name } is the name of a file, a radio stream or a link.
window-playing-name = playing { $name }

# --- the footer

window-session-title = Interrupt it?
# The button that goes on although what plays can't be put back.
window-session-go-on = go on
# Said under the controls when a second question comes while one is still open: the first one stays, the new one is not asked.
window-question-open = Another question is still open. Answer it first, then try again.
# { $what } is the session-word text and { $room } a room name. Shown in the measure box when what plays can't be put back.
window-measure-session = { $what } is playing in { $room }, and sonostune can't put it back. If it is interrupted, you start it again in the app. If it does not start, choose the speaker again in that app.
window-measure-session-box = Go on anyway. I start it again in the app myself.

window-replace-title = Replace the queue?
# { $notice } is a whole sentence that says what is replaced, for example "This replaces the queue in Den (12 tracks)."
window-replace-question = { $notice } The queue can't be put back afterwards.
window-replace-it = replace it
window-cancel = cancel
window-undo = undo
window-undo-tip = Put back the sound from before the last change.
window-play-file = Play a file
window-play-file-tip = Play an audio file from this computer.
# The name of the filter in the box that picks a file: it lists audio files.
window-audio-files = audio
window-play-folder = Play a folder
window-play-folder-tip = Play every song in a folder, one after another.
window-drop-hint = or drop a file, folder or playlist
# Window, More tab: the name over the buttons that play a file, a folder or a link from this computer.
window-more-play = Play from this computer
# Window, More tab: the name over the button that checks for a new version of sonostune.
window-more-version = New version
window-link-hint = paste a radio stream or audio link (http:// or https://)
window-play-link = Play link
window-play-link-tip = Play a web radio stream or an audio link on this speaker. The speaker plays it from the internet.
window-queue-add-folder = Add a folder to the queue
window-queue-add-folder-tip = Put every song in a folder at the end of the speaker's queue. What plays now carries on.
window-queue-folder = Replace the queue with a folder
window-queue-folder-tip = Put every song in a folder in the speaker's own queue, so the Sonos app shows them. The queue that is there now goes, and you are asked first when it has songs in it.
window-sharing-label = sharing your songs for the queue: keep this window open
window-stop-sharing = Stop sharing
window-stop-sharing-tip = Stop sharing your songs with the speaker. What plays carries on, but the songs in the queue won't play.
window-previous-track = Previous track
window-previous-track-tip = Back one song, or the start of this one.
window-next-track = Next track

# --- the strip with what plays now

window-strip-previous = previous
window-strip-pause = pause
window-strip-play = play
window-strip-next = next
window-sleep = sleep
# { $time } is the time left, for example "20 min".
window-sleep-left = { $time } left

# --- favourites

window-section-favourites = favourites
window-favourites-source = from the sonos app
window-favourites-cant-read = can't read the favourites right now.
window-try-again = try again
window-favourites-reading = reading the favourites
window-play = play
# { $title } is the name of a favourite, a folder, a song or a file.
window-play-tip = Plays { $title } on this speaker.
# { $notice } is a whole sentence that says what is replaced. { $title } is the name of what plays.
window-replace-and-play-question = { $notice } playing { $title }.
window-replace-and-play = replace and play
window-keep-queue = keep the queue
# { $count } is a whole number.
window-show-all = show all { $count }
window-reload = reload
window-favourites-reload-tip = Reads the favourites from the speaker again.

# --- music servers

window-section-music = music library
window-music-on-network = in Sonos and on your network
window-music-working = working on it
window-music-looking = looking for your music
window-music-explain = a music server on your network, such as a NAS (a storage box) or a computer sharing its music, with media sharing turned on. The music library you set up in the Sonos app shows here too, when the speaker has one.
window-open = open
# { $title } is the name of a music server or a folder.
window-open-tip = Look inside { $title }.
# Same words as window-look-again, kept apart so each can be translated for where it sits.
window-music-look-again = look again
window-music-look = look for music
window-music-look-tip = Searches the network. This takes a few seconds.
window-music-search = search
window-music-search-hint = words to look for
window-music-search-tip = Looks in this list for names with these words in them.
window-music-back = back
window-music-servers = sources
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
window-queue-cant-read = can't read the queue right now.
window-queue-reading = reading the queue
window-queue-play-tip = Plays the queue from this track.
window-queue-up = up
window-queue-up-tip = Moves this track up one place.
window-queue-down = down
window-queue-down-tip = Moves this track down one place.
window-queue-remove = remove
window-queue-remove-tip = Takes this track out of the queue.
window-phone-queue-play-here = Play from here
window-phone-queue-row-tip = Shows what you can do with this track.
# The question before a track is taken out of the queue. { $track } is the title and artist.
window-queue-remove-title = Remove this track?
window-queue-remove-question = Take { $track } out of the queue?
window-phone-queue-empty = The queue is empty.
window-phone-queue-empty-hint = Add songs in the Sonos app.
# The empty queue on the computer's Queue tab: where to add songs. More is the last tab.
# { $expert } is a key the program picks: is-on or is-off, for the switch "Expert settings". Keep the keys.
window-queue-empty-hint-desk = { $expert ->
    [is-on] Add songs from More: play a folder or add a folder to the queue. Or add them in the Sonos app.
   *[is-off] Add songs in the Sonos app. To play your own files, turn on Expert settings under More.
}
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

window-alarms-cant-read = can't read the alarms right now. We keep trying.
window-alarms-reading = reading the alarms
window-alarms-none = no alarms
window-alarm-turn-off-tip = Turn this alarm off.
window-alarm-turn-on-tip = Turn this alarm on.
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
# The first choice in the list of what a new alarm plays. The rest are the names of the speaker's favourites.
window-alarm-music-chime = Sonos chime
window-alarm-add-tip = Adds an alarm in this room at a gentle volume. It plays the Sonos chime, or the favourite you picked.
# { $volume } is a number.
window-alarm-footnote = times are the speaker's own clock. New alarms play the Sonos chime or the favourite you pick, at volume { $volume }.

# --- measuring the room

window-lost-measurement = The measurement stopped unexpectedly. Check the volume and the sound settings in the Sonos app and put them back if they changed. Then try again.
window-measure-stopping = stopping and putting your settings back
window-measure-done = measured; the speaker is back the way it was
window-measure-starting = starting
# { $room } is the name of the room.
window-measure-grouped-now = { $room } is in a group now. Tick the box to take it out of the group for the measurement, then try again.
window-section-measure = measure
window-measure-what-changed = what Trueplay and the settings change
# { $elapsed } and { $total } are numbers of seconds. { $log } is what the measurement is doing now.
window-measuring = measuring, { $elapsed } of about { $total } s: { $log }
# { $n } is the number of this pass of the noise and { $total } how many there are. Said while a measurement runs.
window-measure-stage-noise = playing noise, { $n } of { $total }
# Said while a measurement listens to the quiet room, before any noise.
window-measure-stage-quiet = listening to the quiet room
# Said while a measurement works out the result, after the noise.
window-measure-stage-analysing = working out the result
# Said while a measurement puts the volume, the setting and what played back, however it ended.
window-measure-stage-putting-back = putting your settings back
# The header over a part that is folded away until someone opens it.
window-details = details
# The hint over the head of a part that folds away. Pressing the head opens it or closes it.
window-fold-tip = Opens or closes this section.
window-measure-stop = stop
window-measure-stop-tip = Stops the noise and puts everything back.
# { $room } is the room's name. { $seconds } is a number of seconds. Shown above the measure button, before anything plays.
window-measure-before-start = Measuring plays loud pink noise in { $room } for about { $seconds } seconds.
window-measure-start = measure the room
window-measure-noise-title = this makes noise
# { $quiet } and { $noise } are numbers of seconds. { $volume } is the volume the noise plays at.
window-measure-explain = First { $quiet } seconds of listening to the quiet room, then about { $noise } seconds of pink noise (a steady hiss) at volume { $volume }. Put the computer where you sit. The setting you picked is switched underneath; the volume, that setting and what was playing go back afterwards.

window-measure-pick = measure what this changes

# The label of the first of two values a level is measured at, for example "from -2 to +4".
window-measure-pick-first = from

# The label of the second of two values a level is measured at.
window-measure-pick-second = to
# { $room } is the name of this room. { $others } is the names of the rooms it plays together with.
window-measure-group-ask = { $room } is grouped with { $others }, and the noise would play in all of them. Take it out of the group for the measurement? It joins back when the measurement ends, also if you stop it. If it led the group, the other rooms join it again, but the music they played may not come back.
window-measure-ungroup-box = yes, take it out of the group and put it back after
window-measure-force-box = measure anyway
window-measure-play = play the noise
window-measure-null = test without a change
window-measure-null-tip = Plays the same noise but changes nothing. It shows from which frequency up a measurement here can be trusted. Nothing is saved.
# { $name } is what the microphone is called.
window-measure-mic = Microphone: { $name }. Putting in or taking out a headset changes it.
window-measure-explain-phone = First { $quiet } seconds of listening to the quiet room, then about { $noise } seconds of pink noise (a steady hiss) at volume { $volume }. Hold the phone where you sit and keep sonostune on the screen: if you leave it, the noise stops and your speaker is put back. The setting you picked is switched underneath; the volume, that setting and what was playing go back afterwards.
window-compare-title = compare newest with
window-compare-none = none
window-compare-room-only = the room itself (Trueplay off)
window-room-intro = The Sonos app never shows what Trueplay changed. This measures it: pink noise from the speaker, Trueplay switched on and off underneath, this computer's microphone listening from your seat.
window-room-intro-phone = The Sonos app never shows what Trueplay changed. This measures it: pink noise from the speaker, Trueplay switched on and off underneath, this phone's microphone listening from your seat.
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Shown with the next message.
window-chart-summary = { $bands ->
    [one] { $real } of { $bands } band changed for real. Measurement noise is ±{ $noise } dB.
   *[other] { $real } of { $bands } bands changed for real. Measurement noise is ±{ $noise } dB.
  }
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Said instead of the previous message when too few bands moved to rule out luck. Shown with the next message.
window-chart-summary-chance = { $bands ->
    [one] No clear change. { $real } of { $bands } band moved by more than the measurement noise (±{ $noise } dB), which is too few to rule out chance. Measure again: if the same band moves again, the change is real.
   *[other] No clear change. { $real } of { $bands } bands moved by more than the measurement noise (±{ $noise } dB), which is too few to rule out chance. Measure again: if the same bands move again, the change is real.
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

# The legend over the chart for a setting other than Trueplay. The window shows it in capitals. { $name } is the name of a setting. { $first } and { $second } are the two values.
window-plot-title-change = { $name } { $second } − { $first }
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

## Joining lists

# How a list of items is joined. { $head } is the items so far and { $tail } the next one: keep the comma or use your language's separator.
list-comma = { $head }, { $tail }
# Two items in a spoken list, for example "Mon and Fri".
list-and-two = { $first } and { $second }
# The last item of a spoken list of three or more. { $rest } is the items before it, already joined, for example "Mon, Wed" and { $last } is "Fri".
list-and-last = { $rest } and { $last }

## Domain texts: alarms, rules, libraries, tracks, profiles, sleep, sources and settings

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
alarm-plays-chosen = something other than the chime
# What plays while an alarm rings or is snoozed (the speaker holds its chime as an address, which is no text for a person).
now-alarm-chime = The alarm (the Sonos chime)

# Automatic profile rules (src/domain/auto.rs). tv, atmos, surround, stereo, music, line-in and any are words the person types: keep them as they are.
# { $text } is what was typed.
rule-trigger-unknown = '{ $text }' isn't something a rule can listen to. Use tv, atmos, surround, stereo, music, line-in or any.
# { $text } is what was typed. 22:00-07:00 is what to type: keep that form.
rule-times-unreadable = Couldn't read the times '{ $text }'. Write the start and the end in 24-hour time, like 22:00-07:00.
rule-times-same = The start and the end of '{ $text }' are the same time, so the rule would never or always apply. Pick two different times.
# Keep "tv 22:00-07:00 Late": it is what to type.
rule-needs-source = A rule needs a source and a profile, like: tv 22:00-07:00 Late
rule-needs-profile = This rule has no profile. Add the name of one, like: tv 22:00-07:00 Late (sonostune profiles lists them).
# Keep "any 06:55-07:30 +join Kitchen" and "+lead Kitchen, Office": they are what to type.
rule-needs-room = This rule has no room to join. Add the name of one, like: any 06:55-07:30 +join Kitchen
rule-needs-rooms = This rule has no rooms to group. Add the names, separated by commas, like: any 06:55-07:30 +lead Kitchen, Office
# +regroup is what to type. It goes with tv rules only.
rule-regroup-tv-only = +regroup only goes with a tv rule (not atmos, surround or stereo), because it is for the soundbar that Sonos takes out of its group when the TV starts. Use it like: tv Film +regroup
rule-regroup-last = Put +regroup at the end of the rule, like: tv Film +regroup
# +light and +lock are what to type, and so are on and off. { $word } is +light or +lock.
rule-switch-value = { $word } needs on or off after it, like: any 22:00-07:00 +light off
rule-extras-twice = { $word } is in this rule twice. Use each one once.
rule-extras-last = Put +light and +lock at the end of the rule, after the profile, like: tv Film +light off +lock on
rule-extras-no-group = +light and +lock can't go in the same rule as +join or +lead. Make a second rule for them, like: any 22:00-07:00 +light off
rule-join-tv = A tv, atmos, surround or stereo rule can't use +join: a room that joins a group loses the TV sound. Use +lead instead, so the other rooms join this one, like: tv +lead Kitchen
rule-no-tv = this speaker has no TV input
rule-no-line-in = this speaker has no line-in
# The rule in a sentence. { $trigger } is a key the program picks: tv, atmos, surround, stereo, music, line-in or any. Keep the keys. { $action } is what the rule does, made by the rule-action messages.
rule-says = { $trigger ->
    [tv] when the TV is on, { $action }
    [music] when music is playing, { $action }
    [line-in] when the line-in is playing, { $action }
    [atmos] when the TV sends Dolby Atmos, { $action }
    [surround] when the TV sends surround sound, { $action }
    [stereo] when the TV sends stereo, { $action }
   *[any] always, { $action }
  }
# The same with a time window. { $from } and { $to } are times like 22:00 and 07:00.
rule-says-window = { $trigger ->
    [tv] when the TV is on, between { $from } and { $to }, { $action }
    [music] when music is playing, between { $from } and { $to }, { $action }
    [line-in] when the line-in is playing, between { $from } and { $to }, { $action }
    [atmos] when the TV sends Dolby Atmos, between { $from } and { $to }, { $action }
    [surround] when the TV sends surround sound, between { $from } and { $to }, { $action }
    [stereo] when the TV sends stereo, between { $from } and { $to }, { $action }
   *[any] between { $from } and { $to }, { $action }
  }
# Why a rule is in charge now. It fills "switched to ... because ...", so it has no full stop. { $trigger } is a key the program picks: keep the keys.
rule-because = { $trigger ->
    [tv] the TV is on
    [music] music is playing
    [line-in] the line-in is playing
    [atmos] the TV sends Dolby Atmos
    [surround] the TV sends surround sound
    [stereo] the TV sends stereo
   *[any] a rule for any time says so
  }
rule-because-window = { $trigger ->
    [tv] the TV is on, between { $from } and { $to }
    [music] music is playing, between { $from } and { $to }
    [line-in] the line-in is playing, between { $from } and { $to }
    [atmos] the TV sends Dolby Atmos, between { $from } and { $to }
    [surround] the TV sends surround sound, between { $from } and { $to }
    [stereo] the TV sends stereo, between { $from } and { $to }
   *[any] it is between { $from } and { $to }
  }
# What a rule does, after "when the TV is on, ...". { $profile } is the name of a profile. { $room } is a room name. { $rooms } is a list of room names.
rule-action-profile = use { $profile }
rule-action-join = join the group of { $room }
rule-action-lead = lead a group with { $rooms }
# { $action } is one of the messages above.
rule-action-and-regroup = { $action }, and put the room back in its group when it ends
rule-action-regroup = put the room back in its group when it ends
# What a rule does with the status light and the button lock, after "when the TV is on, ...".
rule-action-light-on = turn the status light on
rule-action-light-off = turn the status light off
rule-action-lock-on = lock the buttons
rule-action-lock-off = unlock the buttons
# What a rule did, after the rule came into charge. Lower case: they are joined into one sentence, and the first letter is made a capital.
rule-did-light-on = turned the status light on
rule-did-light-off = turned the status light off
rule-did-lock-on = locked the buttons
rule-did-lock-off = unlocked the buttons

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
# { $name } is the name that was typed. Windows keeps names like nul, con, aux, prn, com1 and lpt1 for its own use.
profile-name-device = '{ $name }' is a name Windows keeps for itself, so a new profile can't have it, and one made here could not be moved to a Windows computer. Pick another name.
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

# The name of a session another app started on the speaker (src/domain/session.rs). { $app } is a key the program picks: keep the keys.
session-word = { $app ->
    [spotify] Spotify
    [airplay] AirPlay
   *[other] Music from another app
  }
# The question before something interrupts a session another app started. { $what } is the session-word text and { $room } a room name.
session-ask = { $what } is playing in { $room }, and sonostune can't put it back. If it is interrupted, you start it again in the app. If it does not start, choose the speaker again in that app. Go on?
# The same question for moving the music to another room, which may stop it.
session-ask-move = { $what } is playing in { $room }. Moving it may stop it, and then you start it again in the app. If it does not start, choose the speaker again in that app. Go on?
# For a script or a person who can't be asked. { $what } is the session-word text, { $room } a room name and { $flag } a command flag: keep it as it is.
session-refused = { $what } is playing in { $room }, and sonostune can't put it back, so nothing was changed. To go on anyway, run the same command again with { $flag }. Start it again in the app afterwards. If it does not start, choose the speaker again in that app.
# The same for moving the music to another room.
session-refused-move = { $what } is playing in { $room }. Moving it may stop it, so nothing was changed. To go on anyway, run the same command again with { $flag }. Start it again in the app if it stops. If it does not start, choose the speaker again in that app.
# One room in a list of rooms that play a session. { $what } is the session-word text and { $room } a room name, for example "Spotify in Den".
session-item = { $what } in { $room }
# { $items } is a list of session-item texts joined with "and". { $flag } is a command flag: keep it as it is.
session-refused-many = { $items } can't be put back by sonostune, so nothing was changed. To go on anyway, run the same command again with { $flag }. Start them again in the app afterwards. If it does not start, choose the speaker again in that app.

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
    [trueplay] Trueplay
    [surrounds] surround speakers
    [musicmode] music at the back
    [musicsurround] music surround level
    [delay] TV delay
    [crossover] sub crossover (Hz)
    [leftrear] left rear distance
    [rightrear] right rear distance
   *[tvvol] fixed TV volume
  }
# { $name } is the name of a setting. { $min } and { $max } are numbers. { $raw } is what was typed.
setting-level-bad = { $name } wants a number from { $min } to { $max }, got '{ $raw }'
setting-switch-bad = { $name } is on or off, got '{ $raw }'
# off, low, med, high and max are words the person types: keep them.
setting-speech-bad = speech enhancement is off | low | med | high | max, got '{ $raw }'
# ambient and full are words the person types: keep them.
setting-mode-bad = music at the back is ambient or full, got '{ $raw }'
# far, middle and near are words the person types: keep them. { $name } is the name of the setting. { $raw } is what was typed.
setting-distance-bad = { $name } is far (more than 3 m), middle (0.6 to 3 m) or near (less than 0.6 m), got '{ $raw }'
setting-tvvolume-bad = fixed TV volume wants a number from 0 to 100, or off, got '{ $raw }'
# A one-line report of a change, for example "sub -> +4". { $name } is the name of a setting and { $value } its new value.
setting-describe = { $name } -> { $value }
setting-needs-sub = this speaker has no sub connected
setting-needs-surrounds = this speaker has no surround speakers connected
setting-needs-height = this speaker has no height (up-firing) speakers
setting-needs-tv = this speaker has no TV input
setting-needs-amp = Only a Sonos Amp has this setting.
# { $name } is the name of a setting.
setting-not-said = this speaker did not give a usable value for { $name }. Try again in a moment, or use the Sonos app.
setting-not-tuned = This room has no Trueplay tuning yet. Tune it in the Sonos app first (Settings > System > the room > Trueplay). Trueplay tuning needs an iPhone or iPad.
# Where the speaker's sound comes from in a note about a run (src/domain/player.rs).
source-queue-label = queue
# A source's name as it reads after a word like "on", "to" or "was playing". { $kind } is a key the program picks (queue, radio or other): keep the keys. { $label } is the plain name. A language that needs an article puts it in the queue and radio parts ("the queue"); the other parts keep { $label }.
source-label-after = { $kind ->
    [queue] the queue
    [radio] the radio
   *[other] { $label }
  }

# A value of a setting, shown to a person. { $value } is a key the program picks: on, off, low, med, high, max, ambient, full, far, middle or near. Keep the keys.
setting-value = { $value ->
    [on] on
    [low] low
    [med] med
    [high] high
    [max] max
    [ambient] ambient
    [full] full
    [far] more than 3 m
    [middle] 0.6 to 3 m
    [near] less than 0.6 m
   *[off] off
  }

## Use cases: automatic profiles and everyday control

# Automatic profiles, the loop that runs them (src/app/auto.rs).
auto-unreachable = Couldn't reach the speaker, so automatic profiles are waiting. Check that it is on and on the same Wi-Fi. We keep trying.
# Said first, then the next message.
auto-rule-gone = That rule is gone.
auto-no-rule-fits = No rule fits any more.
auto-off-now = Automatic profiles are off.
# { $profile } is the name of a profile. { $why } is the reason.
auto-cant-switch = Can't switch to '{ $profile }': { $why } Remove that rule, or save a profile with that name.
auto-cant-hold = Can't switch to '{ $profile }': { $why }
auto-switch-failed = Couldn't switch to '{ $profile }': the speaker didn't take it. Check that it is on and on the same Wi-Fi.
auto-set-failed = Couldn't change the status light or the buttons: the speaker didn't take it. Check that it is on and on the same Wi-Fi.
# { $because } says why, for example "the TV is on, between 22:00 and 07:00".
auto-switched = Switched to '{ $profile }' by itself: { $because }. Undo puts the sound back.
# { $list } is what was done, made by the rule-did messages, for example "Turned the status light off and locked the buttons". { $because } is why the rule is in charge, made by the rule-because messages.
auto-set-switches = { $list } by itself: { $because }. Undo puts it back.
auto-nothing-to-set = This speaker has no status light or button lock the rule can set, so it changed nothing.
# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
auto-profile-unused = '{ $profile }' holds nothing that is used any more, so the rule did not switch to it: a profile no longer sets the volume, the status light or the touch lock. Save the profile again, or remove the rule.
# { $profile } is the name of a profile whose settings this speaker does not have.
auto-profile-unsupported = This speaker has none of the settings in '{ $profile }', so the rule did not switch to it. Save the profile again on this speaker, or remove the rule.
# The next two are the reason after "Can't switch to '...':" when a profile is held for a while.
auto-hold-unused = it holds nothing that is used any more: a profile no longer sets the volume, the status light or the touch lock. Save the profile again, then hold it.
auto-hold-unsupported = this speaker has none of the settings in it. Hold a profile that has settings this speaker has.
# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
auto-add-unused = Can't make that rule: '{ $profile }' holds nothing that is used any more, so switching to it would do nothing. A profile no longer sets the volume, the status light or the touch lock. Save the profile again first, or let the rule do something else as well, like the light or the lock.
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
auto-put-back-nothing = The automatic switch is over. It left no note of a change, so nothing was put back and the sound is as it is now.

# Rules that group rooms (src/app/rulegroup.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
# { $rule } is the rule in a sentence. { $why } is a whole sentence that says what is wrong.
auto-cant-group = Can't group for the rule '{ $rule }': { $why } Change or remove that rule.
auto-group-itself = a rule can't group { $room } with itself.
# { $wanted } is the name that was typed.
auto-group-several = two rooms are called '{ $wanted }'. Write the address or the id of the one you mean.
auto-group-leads = { $room } leads a group of its own, and moving it would take those rooms along. Take it out of its group first.
# { $room } and { $other } are room names.
auto-group-taken = { $room } is in a group that the rule of { $other } made, and it is still there. Two rules can't move the same room at once.
auto-group-busy = Another rule was moving rooms at the same moment. This rule tries again in a moment.
auto-group-failed = { $room } could not be grouped: the speaker didn't take it. Check that the rooms are on and on the same Wi-Fi.
# { $because } is why the rule is in charge, made by the rule-because messages.
auto-grouped = Grouped by itself: { $room } now plays together with { $rooms } ({ $because }). It is put back when the rule ends.
auto-group-already = { $room } already plays together as the rule says. Nothing changed.
auto-group-partly = Couldn't move { $rooms } into the group. They stay as they were.
auto-group-undone = The rule is over: the group is put back as it was before.
auto-group-theirs-alone = The group was left alone, because it changed since: { $room } plays on its own now.
auto-group-theirs = The group was left alone, because it changed since: { $room } plays together with { $rooms } now.
# { $hand } is whole sentences that say what to type to put the group back.
auto-group-final-left = Couldn't put the group back for { $room }. { $hand }
auto-group-keep-trying = Couldn't put the group back for { $room }. We keep trying; if it stays, check the Sonos app.
# Putting a room back in the group Sonos took it out of when the TV started. { $level } is the volume.
auto-regroup-theirs = { $room } plays together with { $rooms } now, so it was not put back in its old group.
auto-regrouped-follows = The TV is off: { $room } is back with { $other }, at volume { $level }.
auto-regrouped-leads = The TV is off: { $room } is back with { $rooms }, at volume { $level }.
auto-internal-error = sonostune hit an internal error. The sound was put back; start automatic profiles again.
# { $room } is the name of a room.
auto-already-running = Another sonostune is already looking after { $room }: it runs automatic profiles, or its window keeps a volume ceiling. Close it, then try again.
# { $room } is a room name. { $names } is the settings that were not put back, for example "sub and height". { $count } is how many.
# Said when the loop was stopped while a fade or an announcement still had the room, so nothing was written over it.
auto-lent-left = { $count ->
    [one] Stopped while a fade or an announcement still had { $room }, so { $names } was not put back.
   *[other] Stopped while a fade or an announcement still had { $room }, so { $names } were not put back.
  }
# { $room } is a room name. { $names } is the settings that were not put back. { $count } is how many. { $command } is a command to type: keep it exactly as it is.
# Said when the loop was stopped while a fade or an announcement still had the room. The note about the sound is kept.
auto-lent-kept = { $count ->
    [one] Stopped while a fade or an announcement still had { $room }, so { $names } was not put back yet. It is kept in a note, and goes back the next time sonostune starts, or when you type { $command }.
   *[other] Stopped while a fade or an announcement still had { $room }, so { $names } were not put back yet. They are kept in a note, and go back the next time sonostune starts, or when you type { $command }.
  }
# { $room } is a room name. Printed when Ctrl-C is pressed while a fade or an announcement still has the room.
cli-waiting-for-job = Waiting for the fade or announcement in { $room } to finish, then the sound is put back.
auto-busy-here = Something else in sonostune is using this room (a measurement, or putting the sound back). Wait a moment, then try again.
auto-cant-measure = Another sonostune is working with { $room } (automatic profiles, or a window that keeps a volume ceiling), and it would change the sound during the measurement. Close that one (Ctrl-C there, or close its window), then measure.
# The rules (add, remove, list). { $rule } is the rule in a sentence, made by the rule-says messages.
auto-rule-exists = That rule is already there: { $rule }.
# { $number } is the place of the rule in the list.
auto-rule-added = Added rule { $number }: { $rule }. Rules are tried in this order, and the first that fits wins.
auto-times-both = Fill in both times, like 22:00 and 07:00, or leave both empty to use the rule at any time.
# { $options } is the label of the row in the window that holds the rare choices of a rule. { $more } is a key the program picks: keep the keys (is-on when the form has that row, is-off when it has none).
auto-pick-profile = { $more ->
    [is-on] Pick a profile for the rule first, or choose 'no profile' and set something under '{ $options }'.
   *[is-off] Pick a profile for the rule first.
}
auto-pick-room = Type the name of the room first. Several rooms are separated by commas, like Kitchen, Office.
# { $checkbox } is the label of the box in the window. { $options } is the label of the row that holds the rare choices of a rule. { $more } is a key the program picks: keep the keys (is-on when the form has that row, is-off when it has none).
auto-keep-needs-regroup = { $more ->
    [is-on] A rule with no profile has to do something else. Pick a profile, tick '{ $checkbox }' for a TV rule, or set something under '{ $options }'.
   *[is-off] A rule with no profile has to do something else. Pick a profile or tick '{ $checkbox }' for a TV rule.
}
# { $service } is a command to type: keep it exactly as it is.
auto-switch-on = Automatic profiles are on. The rules switch the sound while sonostune is open. To keep them going without a window, install the background service with { $service }.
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
control-undo-changed-again = The sound was changed again after this. To undo the latest change, use Undo on the Sound screen.
control-undone = put back the sound from before the last change
control-undo-partly = Undo only partly worked
control-undo-then = Run sonostune undo again to try once more.
# { $name } is the name of a profile. { $count } is how many settings were set.
control-profile-applied = { $count ->
    [one] profile '{ $name }' applied ({ $count } setting)
   *[other] profile '{ $name }' applied ({ $count } settings)
  }
control-profile-partly = Profile '{ $name }' was only partly applied
# { $name } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
control-profile-unused = Profile '{ $name }' holds nothing that is used any more: a profile no longer sets the volume, the status light or the touch lock. Nothing was changed.
# { $name } is the name of a profile whose settings this speaker does not have.
control-profile-unsupported = This speaker has none of the settings in profile '{ $name }'. Nothing was changed.
control-profile-then = Run it again, or run sonostune undo to put the sound back.
control-no-profile = there's no profile called '{ $name }' (`sonostune profiles` lists them)
control-saved = saved the current sound as '{ $name }'
# { $name } is one of the four built-in profiles (film, music, late, party). { $command } is the command that puts the original back. { $was } is a fixed key: replaced when the profile already had your own sound, first when it did not. Keep the keys.
control-saved-built-in = { $was ->
    [replaced] '{ $name }' now has your own sound, and it replaced your earlier one.
   *[first] '{ $name }' now has your own sound.
} To get the original back, run { $command }.
# { $name } is one of the four built-in profiles. { $button } is the name of a button in the window. { $was } is a fixed key: replaced when the profile already had your own sound, first when it did not. Keep the keys.
control-saved-built-in-window = { $was ->
    [replaced] '{ $name }' now has your own sound, and it replaced your earlier one.
   *[first] '{ $name }' now has your own sound.
} To get the original back, press { $button } on the Sound page.
# { $name } is one of the four built-in profiles. Said when your own version was removed. The speaker was not touched.
control-original-back = '{ $name }' has its original sound again. Nothing on the speaker changed.
# { $name } is one of the four built-in profiles that you never changed.
control-already-original = '{ $name }' still has its original sound, so nothing was removed.
# { $name } is the name of a profile. Said when a profile you saved was removed. The speaker was not touched.
control-removed = Removed the profile '{ $name }'. Nothing on the speaker changed.
# { $name } is the name typed. { $saved } is the saved profile with the same letters in another case, spelled as it is saved.
control-remove-other-case = There is no saved profile called '{ $name }', but there is one called '{ $saved }'. Nothing was removed. Type the name exactly as it is saved, then try again.
# { $name } is the name of a profile.
control-remove-no-profile = There is no saved profile called '{ $name }', so nothing was removed. sonostune profiles lists the ones you saved.
# { $number } is the place of an automatic rule in the list. { $rule } says what the rule does.
control-remove-rule = rule { $number } ({ $rule })
# { $name } is the name of a profile. { $count } is how many automatic rules use it. { $rules } lists them, like: rule 2 (...) and rule 5 (...).
control-remove-in-use = { $count ->
    [one] The profile '{ $name }' is used by { $rules }, so it was not removed. Change or remove that rule first, then try again.
   *[other] The profile '{ $name }' is used by { $rules }, so it was not removed. Change or remove those rules first, then try again.
  }
control-no-tv-input = This speaker has no TV input, so there is nothing to switch back to. Pick a soundbar (an Arc, Beam or Ray, for example) with --room, or choose the source in the Sonos app.
control-source-tv = source -> TV
# { $room } is the room name. A speaker without a line-in (a cable socket) has nothing to switch to.
line-in-none = { $room } has no line-in, so there is nothing to switch to. Pick a speaker that has one (a Five or a Port, for example) with --room, or choose the source in the Sonos app.
# { $room } is the room that was asked for as the source of the line-in.
line-in-source-none = { $room } has no line-in, so its line-in can't play here. Nothing was changed. Pick a room that has one.
line-in-cant-check = Couldn't check { $room }, so nothing was changed. Check that it is on and on the same Wi-Fi, then try again.
# { $lead } is the room that leads the group. { $command } is a command to type: keep it exactly as it is.
line-in-follows = { $room } plays together with { $lead }, so the source is { $lead }'s. Nothing was changed. Switch it from there instead. Run: { $command }
line-in-follows-unnamed = { $room } plays together with another room, so the source is that room's. Nothing was changed. Switch it from the room that leads the group instead.
# { $why } is the reason the speaker gave. It is the last thing in the message.
line-in-refused = { $room } would not switch to the line-in. If the speaker took a while to answer, it may have switched anyway, so look at the room before you rely on it. Try again, or choose the source in the Sonos app. The speaker said: { $why }
# The next five say exactly what was put back. { $why } is the reason the speaker gave, and comes last.
line-in-not-started-back = { $room } switched to the line-in but could not start it. It was put back on what it had before, and it is stopped, as it was. Check that a cable is plugged in, then try again. The speaker said: { $why }
line-in-not-started-playing = { $room } switched to the line-in but could not start it. It was put back on what it played before, and it plays again. Check that a cable is plugged in, then try again. The speaker said: { $why }
line-in-not-started-stopped = { $room } switched to the line-in but could not start it. It was put back on what it played before, but it is stopped. Press play, or check that a cable is plugged in and try again. The speaker said: { $why }
line-in-not-started-track = { $room } switched to the line-in but could not start it. It was put back on its queue, but not on the track it was on, and it is stopped. Press play, or pick the track again. The speaker said: { $why }
line-in-not-started-stuck = { $room } switched to the line-in but could not start it. It could not be put back either, so it may still be on the line-in. Choose the source in the Sonos app. The speaker said: { $why }
line-in-source = source -> line-in
# { $room } is the room whose line-in plays.
line-in-source-from = source -> the line-in of { $room }
# { $name } is the name of a setting and { $why } the reason it could not be set.
control-write-failed = { $name }: { $why }
# { $partly } says what went partly wrong, { $failed } lists the settings that failed and { $then } says what to do.
control-partly = { $partly }: { $failed }. { $then }

## Volume of a group of rooms

# { $volume } is the level, 0 to 100. { $rooms } lists the rooms, for example "Kitchen, Den and Living".
volume-at-key-limit = volume stays at { $limit }, the most the volume keys may take it to
# Said by the media notification's volume keys when the file that holds the limit for the keys can't be read. Nothing was changed.
keys-limit-unreadable = The volume limit could not be read, so the volume keys changed nothing. Open sonostune, then switch the limit off or set it again.
# Said by the media notification and the volume keys when another speaker answers at the address of the one you picked.
player-unit-changed = Another speaker answers at this address now, so nothing was sent. Open sonostune and pick your speaker again.
# Said by the media notification and the volume keys when the window has not picked a speaker yet (for example after an update).
player-unit-unknown = The player does not know which speaker is yours yet, so nothing was sent. Open sonostune once and pick your speaker.
# Said by the volume keys outside the window when the speaker is not playing any more. The keys are the phone's own again.
keys-not-playing = The speaker is not playing, so the volume keys changed nothing. They are the phone's own again.
volume-still-moving = The volume is still being set. Wait a moment and try again.
volume-restarted = Volume changes hit a problem and were started again. Try once more.
volume-stopped = Volume changes stopped working. Close the window and open it again.
volume-group-set = volume -> { $volume } for the whole group ({ $rooms }), each room keeps its balance
volume-level-all-done = volume -> { $volume } in every room of the group ({ $rooms })
volume-level-all-partly = Not every room is at volume { $volume } yet
volume-level-all-then = Run the same command again to try once more, or run sonostune undo to put the volumes back.
# { $room } is the name of one room.
volume-room-set = volume -> { $volume } in { $room } only
volume-undo-room-gone = A room of the group isn't in the house any more, so its volume was left as it is
# { $room } is the name of one room.
volume-undo-room-moved = { $room } isn't in the group any more, so its volume was left as it is
volume-undo-cant-see-group = Couldn't tell which rooms play together right now, so no volumes were put back. Try again in a moment.
# { $rooms } lists the rooms that were put back, for example "Kitchen and Den". What follows is each room that was not, and why.
volume-undo-partly = Undo only partly worked. These rooms were put back: { $rooms }. These were not
volume-undo-partly-none = Undo didn't put any room back. These were not
# { $room } is the name of the room undo was run for.
volume-undo-left-group = { $room } doesn't play in the group it was in when the volume changed, so no volumes were put back. Put it back in that group first, or set the volumes by hand.
volume-undo-cant-see-rooms = Couldn't see which rooms are in the house, so their volumes were not put back. Check that the speakers are on, then run sonostune undo again.
# { $group } is the level of the whole group. { $rooms } lists each room with its level, for example "Kitchen 10, Den 20".
cli-volume-group = The whole group is at { $group }: { $rooms }.

## Domain texts: web links, notes about a run and comparisons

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

# { $why } says what is wrong with the setting in the note.
note-bad-measured = The setting the measurement switched doesn't make sense ({ $why })

note-no-measured = The note doesn't say which setting the measurement switched, or says it twice.
note-future = it is dated in the future, so it is not used
# What a note says the speaker had. The pieces are joined by the list-comma message. { $volume } is a number.
note-held-volume = the volume was { $volume }
# { $label } is a source, for example "TV" or a file name.
note-held-source = it was playing { $label }
# { $room } is the name of a room.
note-held-follows = it played with { $room }
# { $rooms } is a list of room names, for example "Den and Kitchen".
note-held-leads = { $rooms } played with it
# Said when a note about a group a rule made is only reported.
note-held-alone = it played on its own
# { $rooms } is a list of room names.
note-held-ruled = a rule had grouped it with { $rooms }
# { $name } is the name of a setting and { $value } the value it had.
note-held-setting = { $name } was { $value }
# What changed since a run, said when a note is only reported. { $now } is the volume now, { $used } the volume the run used and { $was } the volume before.
note-theirs-volume = the volume is { $now } (the measurement used { $used }, it was { $was })
# What changed since a run, said when a note is only reported. { $name } is the name of a setting. { $now } is its value now and { $was } what it was before the run.
note-theirs-setting = { $name } is { $now }, and it was { $was }
note-theirs-group-old = the room is not in its group, but the note is too old to rejoin it
# { $rooms } is a list of room names.
note-theirs-grouped = the room is grouped with { $rooms } now
note-theirs-alone = the room plays on its own now

# What a comparison of two measurements says (src/domain/compare.rs). One idea per line; the lines are shown one under the other.
compare-wobble-1 = A band is a slice of the sound, from low to high.
compare-wobble-2 = dB says how loud: 6 dB is clearly audible.
compare-wobble-3 = Wobble: how much a measurement differs from itself when nothing changes.
compare-wobble-4 = A band is marked when it differs by more than the wobble of both measurements together.
compare-wobble-5 = A difference smaller than the wobble can still be real.
compare-wobble-6 = With this many bands, one or two can be marked by chance.
compare-wobble-7 = Trust a change that shows up in three or more neighbouring bands, or again in a new measurement.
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
# Said after the changes of a comparison when too few bands changed to rule out luck: no three neighbours, none far beyond the noise, and no more than luck gives.
compare-chance-note = Too few bands changed to rule out chance. Measure again: if the same bands change again, the change is real.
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

## Use cases: alarms, comparing, groups, rooms, connecting, sleep, playing and the queue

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
# Said when the favourites on the speaker changed between showing them and making the alarm.
alarm-favourite-changed = The favourites changed on the speaker. Pick the favourite again, then add the alarm.
# Comparing two saved measurements (src/app/compare.rs). { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number.
compare-need-two = { $count ->
    [one] { $skips }There is { $count } saved Trueplay measurement, and comparing needs two. Make another one with: sonostune measure
   *[other] { $skips }There are { $count } saved Trueplay measurements, and comparing needs two. Make another one with: sonostune measure
  }

# { $name } is the name of a setting. { $command } is a command to type. Keep it exactly as it is.
compare-only-trueplay = Comparing only works on Trueplay measurements for now, and one of these measured { $name }. Give two Trueplay files to compare, or measure Trueplay again. To look at one measurement on its own, run: { $command }

# The software version of the speaker was not the same in two measurements. { $before } and { $after } are version names as the speaker gives them: keep them as they are.
compare-software-changed = The speaker's software changed between these two measurements, from { $before } to { $after }. Part of the difference may come from the update and not from the room.

# Said in the window when the speaker's software changed since the last measurement. { $before } and { $after } are version names as the speaker gives them: keep them as they are.
update-changed = The speaker's software changed from { $before } to { $after } since you last measured. If the sound feels different, measure again and compare. Nothing plays until you say so.

# Said before a measurement when the speaker's software changed since the last one. { $before } and { $after } are version names as the speaker gives them. { $command } is a command to type. Keep it exactly as it is.
cli-measure-update = The speaker's software changed from { $before } to { $after } since you last measured. This measurement shows how it sounds now. To see what the update changed, run this afterwards: { $command }

# Buttons under the message about a software update. The first opens the measure box (nothing plays yet), the second hides the message for this update.
window-update-measure = measure again
window-update-dismiss = ignore this update

# Said under the software update message when the choice "ignore this update" could not be kept, so the message may come back. { $why } is the reason, ending in a full stop or not.
update-dismiss-failed = Could not remember that you don't want this message, so it may show again. { $why }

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

# Moving the music to another room (src/app/move_music.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
move-say-which = Say which room the music should move to. Rooms: { $rooms }
move-itself = The music is in { $room } already. Pick another room, for example one of: { $rooms }
# { $wanted } is the room name that was typed.
move-no-other-room = There's no room called '{ $wanted }' here, and no other room to move the music to. Check that the other speakers are on and on the same Wi-Fi.
move-cant-check = Couldn't check how { $room } is set up, so nothing was moved. Check that it is on and on the same Wi-Fi, then try again.
# { $room } is a room that something else is changing right now, for example a measurement or a fade.
move-room-busy = { $room } is busy right now: a measurement, a fade, an announcement or automatic profiles are using it. So the music was not moved. Wait until that is finished, or turn automatic profiles off, then try again.
# { $room } is a room. { $why } is the reason from the computer, for example "disk full".
move-room-cant-lock = We couldn't get { $room } ready for the move ({ $why }), so the music was not moved. Check that the settings folder can be used, then try again.
# { $room } is a room that something cut short and left changed. { $command } is a command to type. Keep it exactly as it is.
move-note-pending = Something that was cut short has left { $room } changed, so the music was not moved. Put the room back first, then move the music. To put the room back, type: { $command }
move-target-cant-check = Couldn't check { $other }, so nothing was moved. Check that it is on and on the same Wi-Fi, then try again.
# { $lead } is the room that leads the group. { $command } is a command to type: keep it exactly as it is.
move-follows = { $room } plays together with { $lead }, so the music is { $lead }'s. Nothing was moved. Move it from there instead. Run: { $command }
move-nothing = Nothing is playing in { $room }, so there is nothing to move. Start some music, then try again.
move-tv = { $room } is playing the TV, and TV sound can't move to another room. Nothing was changed.
move-line-in = { $room } is playing from its line-in, and that sound can't move to another room. Nothing was changed.
# { $command } is a command to type: keep it exactly as it is.
move-target-grouped = { $other } plays together with other rooms, so the music can't go there without breaking that group. Nothing was changed. Take { $other } out of its group first (in the window: leave group), or run: { $command }
move-target-busy = { $other } is playing something already, and moving the music there would stop it. Nothing was changed. If nobody is listening there, pause it there first, then try again.
# { $why } is the reason from the speaker.
move-failed-back = Couldn't move the music to { $other } ({ $why }). Both rooms are as they were.
move-failed-stuck = Couldn't move the music to { $other } ({ $why }), and couldn't put the rooms back as they were. Check the Sonos app: look at { $other } first, to see whether it is still grouped with { $room } and how loud it is, then at { $room }.
# { $other } and { $room } are room names. Said only when we turned { $other } down.
move-turned-down = { $other } was turned down so it can't be louder than { $room }.
# { $why } is the reason from the speaker.
move-unknown = Asked { $room } to move the music to { $other }, but the speakers didn't say whether it worked ({ $why }). Nothing was put back, so we don't make it worse. Check the Sonos app: look at { $other } first, to see whether it plays the music, then at { $room }.
move-layout-odd = the speakers report a group we didn't expect
# { $other } is a room name.
move-target-tv = { $other } is set to the TV or a line-in. Joining would take that sound away, and it doesn't come back by itself. Nothing was changed. Switch { $other } to something else in the Sonos app, then try again.
# { $why } is the reason from the speaker. { $command } is a command to type: keep it exactly as it is.
move-done-volume = The music moved from { $room } to { $other }, but { $other }'s volume didn't change ({ $why }). It plays at volume { $volume }. To set it, run: { $command }
move-not-confirmed = the speakers didn't move the music
# { $volume } is the volume of { $other } now, a number from 0 to 100.
move-done = The music moved from { $room } to { $other }, at volume { $volume }.
# { $other } is a room name.
move-timed-out = The move didn't go through in time, so sonostune put the rooms back. If the music moved anyway, check { $other } first.
# { $room } is a room name. Both end the message about the move.
move-quiet = { $room } is quiet and plays on its own now.
move-quiet-maybe = { $room } should be quiet and plays on its own now. If it still plays, press pause there.
move-done-with = { $rooms } still plays together with { $other }.
# { $room } is a room name. Said when the person stopped the move before anything was changed.
move-stopped-nothing = You stopped the move before anything changed. The music is still in { $room }.
# { $room } and { $other } are room names. Said when the person stopped the move and both rooms were put back.
move-stopped-back = You stopped the move. The music is still in { $room }, and { $other } is as it was.
# Used as the reason in a sentence like "Couldn't move the music to Kitchen (you stopped it)".
move-stop-why = you stopped it
# Said after a move that finished although the person pressed stop: the music was already on its way.
move-stop-too-late = You stopped it when the music was already on its way, so the move was finished.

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
# One room in a list of rooms to pick from, when another room has the same name. { $room } is the room's name, { $address } its address.
rooms-listed-with-address = { $room } ({ $address })
# Said after a list of rooms when two of them have the same name.
rooms-same-name-note = Two rooms have the same name. Use the address of the one you mean.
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
connect-no-answer = no Sonos speaker answered at { $address }. Check the speaker is on and on the same network as this computer, and that the address is right (the Sonos app shows it under Settings > System > About My System). Then try again. If it keeps failing, allow sonostune in your firewall.
# Added after connect-no-answer on a Mac only, as its own sentences.
connect-no-answer-mac = Also check that sonostune may look around your network: System Settings > Privacy & Security > Local Network, then switch on sonostune (or the terminal app you started it from).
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
upnp-off = The speaker was found, but its UPnP setting (the setting that lets other apps on your network control the speaker) is off, so sonostune can't control it. To turn it on, open the Sonos app, go to Account, then Privacy & Security, switch UPnP on, then try again. Sonos advises leaving UPnP off for security, so you can switch it off again when you are done. The troubleshooting page explains what it does and what you give up: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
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

# Adding a favourite or a Sonos playlist to the queue (src/app/favourites.rs). { $title } is the name of the favourite. { $flag } is a command flag: keep it exactly as it is.
favourite-cant-queue = "{ $title }" is one stream (a radio station, a line-in or the TV, say), and a stream can't wait in the queue. Nothing was changed. Play it now instead: leave out { $flag }.
# { $room } is a room name. { $why } is the reason from the computer.
favourite-cant-see-playing = Couldn't see what plays in { $room }: { $why }. Nothing was added. Check the speaker is on and on the same network, then try again.
# { $room } is a room name. { $title } is the name of the favourite. { $how } is the fixed key command or window. { $flag } is a command flag, only used with command: keep it exactly as it is.
favourite-next-unreadable = Couldn't tell which track plays in { $room }, so "{ $title }" was not put right after it. Nothing was added. { $how ->
    [command] Use { $flag } to put it at the end of the queue.
   *[window] Choose "add to the queue" to put it at the end.
  }
# { $place } is the fixed key next (right after the track that plays now) or end. { $count } is a whole number of tracks. { $first } and { $last } are track numbers in the queue.
favourite-added = Added "{ $title }" to { $place ->
    [next] the queue in { $room }, right after the track that plays now
   *[end] the end of the queue in { $room }
  }: { $count ->
    [one] track number { $first }
   *[other] { $count } tracks, numbers { $first } to { $last }
  }. Nothing was started or stopped.
# The same when the queue could not be counted again afterwards. { $place } is the fixed key next or end.
favourite-added-uncounted = Added "{ $title }" to { $place ->
    [next] the queue in { $room }, right after the track that plays now
   *[end] the end of the queue in { $room }
  }. The speaker didn't say how many tracks that is. Nothing was started or stopped.
# Said after favourite-added when "play next" was asked and { $room } isn't playing from its queue.
favourite-added-not-playing = { $room } isn't playing from its queue (radio or the TV, say), so no track is next. It went to the end and won't play until you play the queue.
# Said when "play next" was asked and shuffle is on. { $count } is a whole number of tracks. No place is named: the speaker decides where they go.
favourite-added-shuffled = Added "{ $title }" to the queue in { $room }: { $count ->
    [one] 1 track
   *[other] { $count } tracks
  }. Shuffle is on, so they can come at any moment. Nothing was started or stopped.
# The same when the queue could not be counted again afterwards.
favourite-added-shuffled-uncounted = Added "{ $title }" to the queue in { $room }. Shuffle is on, so the tracks can come at any moment. The speaker didn't say how many tracks that is. Nothing was started or stopped.
# { $why } is a whole sentence about what went wrong.
favourite-add-nothing = "{ $title }" didn't go into the queue in { $room }: { $why } The queue is as it was, so you can try again.
# { $count } is a whole number of tracks the queue holds more than before.
favourite-add-some = The speaker gave an error while "{ $title }" went into the queue in { $room }: { $why } The queue now holds { $count ->
    [one] one more track
   *[other] { $count } more tracks
  } than before. That may be all of "{ $title }" or only part of it. Look at the queue before you try again, so it isn't added twice.
favourite-add-unsure = Can't tell if "{ $title }" went into the queue in { $room }: { $why } Look at the queue before you try again, so it isn't added twice.
# { $count } is the whole number of tracks the queue holds now.
favourite-add-unseen = The speaker said yes, but the queue in { $room } still holds { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }, so "{ $title }" may not have gone in. A list from a music service can take a moment to show. Look at the queue before you try again, so it isn't added twice.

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

## Measuring

# Measuring what Trueplay changed (src/app/measure.rs).
measure-stopped = Stopped before the end, so nothing was saved. Measure again whenever you like.
# { $min } and { $max } are whole numbers of rounds.
measure-bad-pairs = Measure { $min } to { $max } rounds, each with the setting at one value and then the other. The result compares the rounds with each other to know how far to trust it. Pick a number in that range, then try again.
# { $min } and { $max } are numbers of seconds.
measure-bad-secs = Each pass has to last { $min } to { $max } seconds to be measured reliably. Pick a time in that range, then try again.
measure-bad-waits = The waiting times have to be numbers from 0 to { $max } seconds. Pick values in that range, then try again.

# { $name } is the name of a setting. { $list } is a list of the words you type for the settings that can be measured. Keep the words.
measure-not-measurable = { $name } can't be measured. These can: { $list }. Pick one of them with --setting, then try again.

# { $name } is the name of a setting that is on or off.
measure-values-for-switch = { $name } is on or off, so there are no two values to give. Leave --values out, then try again.

# { $name } is a setting with levels. { $min } and { $max } are its lowest and highest level. { $example } is two numbers with a comma, to copy.
measure-values-needed = { $name } goes from { $min } to { $max }. Give the two values to compare with --values, for example --values { $example }. Then try again.

# { $raw } is what was typed. { $example } is two numbers with a comma, to copy.
measure-values-two = --values wants two numbers with a comma between them, for example --values { $example }. We got '{ $raw }'. Try again.

# { $name } is the name of a setting. { $value } is the value that was given. { $min } and { $max } are the lowest and highest level.
measure-value-range = { $name } goes from { $min } to { $max }, and { $value } is outside that. Pick values in that range, then try again.

# { $name } is the name of a setting. { $value } is the value both times.
measure-values-same = The two values are the same ({ $value }), so { $name } would not change anything. Give two different values, then try again.

# { $name } is the name of a setting.
measure-values-mixed-up = The two values for { $name } don't fit it. Pick other values, then try again.

# { $name } is the name of a setting. { $why } says what the speaker lacks, for example "this speaker has no sub connected".
measure-setting-missing = Can't measure { $name }: { $why }. Pick another setting, then try again.

# { $name } is the name of a setting.
measure-cant-read-setting = We couldn't read what { $name } is now, so we couldn't put it back afterwards, and nothing was changed. Try again in a moment, or check the speaker in the Sonos app.

# { $room } is a room name.
measure-cant-read-source = We can't read what { $room } is playing, so we don't start. Nothing was changed and no sound was made. Check that the speaker is on and on this network, then try again.
# { $room } is a room name. { $names } is a list of room names.
measure-grouped = { $room } is grouped with { $names }. Add --ungroup to take it out of the group for the measurement and put it back after, or run sonostune ungroup first. Then try again.
# { $command } is the command that turns the sound back on.
measure-muted = The speaker is muted. Tap muted in the window to turn the sound back on, or run { $command }, then try again.
# Said on the phone, which has no command line.
measure-muted-phone = The speaker is muted. Tap muted to turn the sound back on, then try again.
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
# { $label } is what played before, for example "TV" or a file name. { $kind } is a key the program picks (session, queue or other): keep the keys.
measure-not-back-source = { $kind ->
    [queue] The speaker is not back on { $label }. Switch it back in the Sonos app.
    [session] The speaker is not back on { $label }. Start it again in its app. If it does not start, choose the speaker again in that app.
   *[other] The speaker is not back on { $label }. Switch it back in the Sonos app.
  }

# { $label } is what played before, for example "TV" or a file name. { $kind } is a key the program picks (session, queue or other): keep the keys.
measure-still-noise = { $kind ->
    [queue] The speaker is still on the test noise. Switch it back to { $label } in the Sonos app.
    [session] The speaker is still on the test noise. Start { $label } again in its app. If it does not start, choose the speaker again in that app.
   *[other] The speaker is still on the test noise. Switch it back to { $label } in the Sonos app.
  }
# { $name } is the name of a setting. { $got } is how it is now and { $want } how it was.
measure-setting-differs = The { $name } setting is { $got }, and it was { $want }. Set it back to { $want }.
measure-volume-differs = The volume is { $got }, and it was { $want }. Set it back to { $want }.
# { $name } is the name of the setting the measurement switched.
measure-cant-read-after = We couldn't read the speaker afterwards, so we can't tell if the volume and { $name } are back. Check them in the Sonos app.

# { $name } is the name of the setting the measurement switched.
measure-cant-read-setting-after = We couldn't read { $name } afterwards, so we can't tell if it is back. Check it in the Sonos app.
# { $fixes } is what to do, one or more whole sentences.
measure-saved-speaker = The measurement is saved, but the speaker is not back the way it was. { $fixes }
measure-saved-group = The measurement is saved, but the group is not back. { $fixes }
measure-done-speaker = The measurement is done, but the speaker is not back the way it was. { $fixes }
measure-done-group = The measurement is done, but the group is not back. { $fixes }
# { $why } is a whole sentence saying what went wrong with the measurement.
measure-also-speaker = { $why } Also, the speaker is not back the way it was. { $fixes }
measure-only-group = { $why } { $fixes }
measure-no-start = The speaker never started playing the test noise. Check that it is on and on the same network as this device, that your firewall lets sonostune share files, then try again.
measure-cant-reach = The speaker never asked for the test noise, so it can't reach this device. This often happens on a guest network, or when the router keeps devices apart from each other (look for "client isolation" or "AP isolation" in its settings). Join the same Wi-Fi network as the speaker, switch that setting off if there is one, then try again.
measure-shown-same = as it is
# { $from } and { $to } are numbers of hertz: the ends of the trusted stretch. { $db } is the largest difference between repeats over it, in decibels.
measure-null-trusted = Nothing was changed, and the passes repeated steadily from { $from } Hz to { $to } Hz, within { $db } dB. In a real measurement, a change of more than that between those two frequencies can be trusted. Outside them, this microphone and this room are too noisy to tell. Your device may also smooth some changes out before sonostune hears them, so a small change can go unseen.
measure-null-none = The passes did not agree well enough anywhere to trust a result. Put the microphone where you sit, make the room quieter, and try again.

## Adapters: files, network, microphone, speaker, music servers and web

store-no-folder = sonostune can't find your home folder, so it has nowhere to keep its settings. Set the SONOSTUNE_CONFIG environment variable to a folder you can write to, then try again.

# { $folder } is the path of a folder. { $why } is the reason from the computer.
store-cant-create-folder = can't create the settings folder { $folder }: { $why }

# { $file } and { $folder } are paths. { $why } is the reason from the computer.
store-cant-save = can't save { $file }: { $why }. Check that you can write to { $folder } and that the disk isn't full, then try again.

# { $file } is a path. { $why } is the reason from the computer.
store-undo-unreadable = The saved sound to go back to can't be read ({ $file }: { $why }). Delete that file, then change a setting again to start a new undo step.

store-too-many-tunings = there are too many tuning files from the same second. Wait a moment and try again.

# { $file } is a file name or path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-read = can't read { $file }: { $why }. Check the file name ({ $command } shows the folder).

# { $file } is a file name or path. { $size } is a number of bytes. { $command } is a command to type. Keep it exactly as it is.
store-tuning-too-big = { $file } is too big to be a saved tuning ({ $size } bytes). Pick a file made by { $command }.

# { $file } is a file name or path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-read-pick = can't read { $file }: { $why }. Pick a file made by { $command }.

# { $file } is a file name or path. { $why } is a sentence saying what is wrong with the file. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-use = can't use { $file }: { $why } Pick a file made by { $command }.

# { $name } is the name of a profile. { $file } is a path. { $why } is the reason from the computer.
store-profile-cant-read = can't read the profile '{ $name }' ({ $file }: { $why }). Check that you can read that file, then try again.
# { $name } is one of the four built-in profiles. { $file } is a path. { $remove } and { $save } are commands.
store-own-damaged = Your own sound for '{ $name }' can't be read ({ $file }). Put the original back with { $remove }, or save your sound again with { $save }.
# { $name } is one of the four built-in profiles. { $button } is the name of a button on the Sound page. Said in the window and on the phone.
store-own-damaged-window = Your own sound for '{ $name }' can't be read. On the Sound page, press { $button }, or save your sound again.

# { $name } is the name of a profile. { $file } is a path. { $why } is the reason from the computer.
store-profile-cant-remove = can't remove the profile '{ $name }' ({ $file }: { $why }). Check that sonostune may change that file, then try again.

# { $file } is a path. { $why } is the reason from the computer.
store-cant-read-file = can't read { $file }: { $why }. Check that you can read that file, then try again.

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-pins-cant-read = can't read { $file } ({ $why }). Pins are skipped for now. Delete that file to pin your rooms again, or fix it: it is a plain text file with one room name per line.

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-not-found = the file or folder is not there

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-permission = this computer does not let sonostune use it

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-disk-full = the disk is full

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-busy = another program is using it

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-slow = it took too long

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-refused = it refused the connection

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-way = it is off, or can't be reached from this network

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-network = this computer is not on that network

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-cut-off = the connection was cut off

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-port-taken = another program is using the port

# A short reason, used inside other messages.
store-reason-too-big = it is too big

# A short reason, used inside other messages. { $size } is a number of bytes.
store-reason-too-big-size = it is too big ({ $size } bytes)

# { $file } is a path. { $size } is a number of bytes. Said when a file of ours has grown far past anything we wrote.
store-file-too-big = { $file } is too big ({ $size } bytes), so it was not read. Move it somewhere else or delete it, then try again.

# A short reason, used inside other messages.
store-reason-not-text = it is not text

# A short reason, used inside other messages.
store-reason-other-room = it is for another room

# A short reason, used inside other messages. Another sonostune held the list for too long.
store-reason-list-busy = another sonostune was using the list

# A short reason, used inside other messages. { $room } is the name of a room.
store-reason-bad-address = it names a room ({ $room }) at an address that isn't on this network

# { $file } is a path. { $why } is a short reason, for example "it is not text".
store-note-unusable = the note in { $file } can't be used: { $why }

store-note-too-big = the note about what was changed is too big to keep

# { $file } is a path. { $why } is the reason from the computer.
store-cant-remove = can't remove { $file }: { $why }

# { $file } is a file name. { $why } is the sentence saying what is wrong with it.
store-skipped = Skipped { $file }: { $why }

# { $file } is a path. { $command1 } and { $command2 } are commands to type. Keep them exactly as they are.
csv-not-a-file = { $file } isn't a file. Pick a measurement file ({ $command1 } shows the folder), or measure with: { $command2 }

# { $file } is a path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
csv-cant-read = can't read the measurement { $file }: { $why }. Check the file name ({ $command } shows the folder), then try again.

# { $file } is a path. { $mb } is a number of megabytes.
csv-too-big = { $file } is too big to be a sonostune measurement (over { $mb } MB). Pick another file.

# { $file } is a path. { $command } is a command to type. Keep it exactly as it is.
csv-not-text = { $file } isn't a sonostune measurement file (it isn't a text file). Pick another file, or measure again with: { $command }

# { $file } is a path. { $line } is a line number. { $command } is a command to type. Keep it exactly as it is.
csv-not-a-number = { $file } has something that isn't a number in line { $line } (the frequency, which must be above 0, or a level). Pick another file, or measure again with: { $command }

# { $file } is a path. { $hz } is a frequency. { $first } and { $line } are line numbers. { $command } is a command to type. Keep it exactly as it is.
csv-twice = { $file } has the same frequency ({ $hz } Hz) twice, in line { $first } and line { $line }. Pick another file, or measure again with: { $command }

# { $file } is a path. { $max } is a number.
csv-too-many-bands = { $file } has more than { $max } bands, which no sonostune measurement has. Pick another file.

# { $file } is a path. { $command } is a command to type. Keep it exactly as it is.
csv-no-bands = { $file } isn't a sonostune measurement: it has no bands in it. Pick another file, or measure again with: { $command }

# { $file } is a file name. { $command } is a command to type. Keep it exactly as it is.
csv-bad-setting = { $file } says which setting it measured, but we can't read that. Pick another file, or measure again with: { $command }

# { $host } is the address or name of a device.
net-cant-find = can't find { $host }

# { $file } is a path. { $why } is the reason from the computer.
lock-cant-open = can't open { $file }: { $why }. Check that you can write to that folder, then try again.

# { $file } is a path. { $why } is the reason from the computer.
lock-cant-lock = can't lock { $file }: { $why }

mic-none = no microphone found. Plug one in or pick one in your system's sound settings.

# The name shown for a microphone that has no name.
mic-name-fallback = microphone

# { $name } is the name of the microphone. { $why } is the reason from the computer.
mic-cant-use = can't use the microphone { $name }: { $why }

# { $name } is the name of the microphone. { $format } is a technical name of the sample format, for example I64.
mic-format = the microphone { $name } sends { $format } samples, which sonostune can't read. Pick another microphone in your system's sound settings, or set this one to 16-bit or 24-bit audio there, then try again.

# Said once on the error output when the computer's time zone can't be read.
clock-no-time-zone = sonostune couldn't read this computer's time zone, so times in automatic profiles and measurements use UTC. Check the time zone in your system settings.

# { $why } is the reason from the computer.
file-cant-random = couldn't get random numbers from the system to make a private address: { $why }

# { $why } is the reason from the computer.
file-cant-open-port = couldn't open a port to serve the file: { $why }

file-none = there are no files to serve

# { $file } is a path.
file-missing = can't find the file { $file }

# { $host } is the address or name of a device. { $why } is the reason from the computer.
net-no-route = this computer can't reach { $host }: { $why }

# { $tag } is the name of a field and { $action } the name of a request, both from the speaker's own language. Keep them exactly as they are.
upnp-reply-missing = no <{ $tag }> in the { $action } reply

upnp-no-layout = no room layout in the reply

upnp-address-changed = this computer's address changed

# { $method } is GET, SUBSCRIBE or similar. { $path } is an address on the device. { $code } is a number.
http-answered = { $method } { $path } answered HTTP { $code }

# Used inside other messages. { $action } is the device's own name for what it was asked, such as SetVolume. { $http } is a number.
http-action-failed = { $action } failed (HTTP { $http })

# The same when the device gave its own error number too: { $code }.
http-action-failed-code = { $action } failed (HTTP { $http }, UPnP { $code })

# { $why } is the reason from the computer.
discovery-cant-start = couldn't start looking for speakers on this network: { $why }

discovery-cant-start-bare = couldn't start looking for speakers on this network

# { $why } is the reason from the computer.
events-cant-open-port = couldn't open a port for the speaker's notices: { $why }

calibration-incomplete = this saved tuning doesn't have all three values (ID, coefficients and mode), so nothing is sent

# { $host } is the address or name of a device.
http-slow = { $host } took too long to answer. Check it is on and on the same network, then try again.

# { $host } is the address or name of a device.
http-too-much = { $host } sent far more than a speaker should. Check that address is a Sonos speaker, then try again.

# { $host } is the address or name of a device.
http-cut-off = { $host } stopped answering half way. Check it is on and on the same network, then try again.

http-bad-description = the device's description has an address we can't use. Check the device's settings, then try again.

# Said when the speaker answers no to listing its favourites and playlists.
speaker-cant-list = The speaker couldn't list its favourites and playlists. Check the Sonos app, then try again.

# Said when the speaker answers no to playing a favourite or a playlist.
speaker-cant-play = The speaker wouldn't play that. If it comes from a music service, open the Sonos app and check that you are still signed in to it, then try again.

server-find-slow = Looking for music servers took too long. Check that this computer is on your network and the servers are on, then try again.

# { $name } is the name of a music server.
server-gone = { $name } no longer has that folder. Go back and look again.

# { $name } is the name of a music server.
server-cant-list = { $name } wouldn't list that. Check that its media sharing is on, then try again.

# The name of a music server that has no name. { $host } is its address.
server-name-fallback = Music server at { $host }

speaker-button-wrong-state = The speaker can't do that with what's playing right now. Check the Sonos app, then try again.

speaker-button-no = The speaker said no to that button right now. Check the Sonos app, then try again.

speaker-cant-say-playing = The speaker couldn't say what it's playing right now. Check the Sonos app, then try again.

# { $what } is a key the program picks: read, empty, add, play or save. Keep the keys and translate only the text after them. { $why } is the reason the speaker gave.
speaker-queue-refused = { $what ->
    [read] The speaker said no to saying what is in its queue ({ $why }). Check the Sonos app, then try again.
    [empty] The speaker said no to emptying its queue ({ $why }). Check the Sonos app, then try again.
    [add] The speaker said no to adding songs to its queue ({ $why }). Check the Sonos app, then try again.
    [play] The speaker said no to playing that track ({ $why }). Check the Sonos app, then try again.
   *[save] The speaker said no to saving its queue as a playlist ({ $why }). Check the Sonos app, then try again.
  }

# { $what } is a key the program picks: read, switch, play or save. Keep the keys and translate only the text after them.
speaker-queue-no = { $what ->
    [read] The speaker said no to saying what is in its queue. Check the Sonos app, then try again.
    [switch] The speaker said no to switching to its queue. Check the Sonos app, then try again.
    [play] The speaker said no to playing that track. Check the Sonos app, then try again.
   *[save] The speaker said no to saving its queue as a playlist. Check the Sonos app, then try again.
  }

speaker-queue-edit-no = The speaker said no to that change to its queue. Look at the queue again, then try again. If it keeps failing, check the Sonos app.

# { $why } is a whole sentence. { $code } is the number of the error the speaker gave.
speaker-error-code = { $why } (the speaker answered with error { $code })

# { $setting } is the name of a setting, for example "sub".
speaker-no-setting = this speaker has no { $setting } setting

# { $setting } is the name of a setting. { $value } is the value it was asked to take.
speaker-cant-set = { $setting } can't be set to { $value }

web-stopped = That link stopped answering. Try again, or look for another stream link.

web-old-server = That station uses an old kind of radio server this check can't read yet. Look for another stream link for the station.

# What a web check says when it runs out of time.
web-slow = That link didn't answer in time. Check that this computer is online, then try again, or look for another stream link.

web-nothing-there = There is nothing at that link (404). Check it is copied whole, or look for the station's current stream link, then try again.

# { $code } is a number, for example 403.
web-denied = The site wouldn't let us in ({ $code }). Look for a stream link that doesn't need a login, then try again.

# { $code } is a number, for example 500.
web-site-error = The site answered with an error ({ $code }). Try again in a minute, or look for another stream link.

web-redirect = That link sends us somewhere we can't follow. Try the station's direct stream link.

# { $host } is the name of a web site. Said when a link on the internet points at a device on your own network or this computer.
web-private = { $host } leads to a device on your own network, and a link from the internet may not do that. If that device is yours, give its address or its network name directly, like http://192.168.1.20:8000/stream. Otherwise try the station's direct stream link.

# { $host } is the name of a web site.
web-host-not-found = Couldn't find { $host } on the internet. Check the link is copied right and that this computer is online, then try again.

# { $host } is the name of a web site.
web-not-safe = Couldn't make a safe connection to { $host }. Its security certificate may be wrong or out of date. Try the station's other stream link, or one that starts with http://.

# { $host } is the name of a web site. { $why } is the reason from the computer.
web-cant-open = Couldn't open { $host }: { $why }. Check the link is right and that this computer is online, then try again.

web-not-sound = That link answered, but not with a sound stream. Look for the station's stream link, or one that ends in .mp3, .aac or .m3u.

web-playlist-too-big = That playlist is far bigger than a list of stations. Look for the station's direct stream link instead.

speaker-cant-list-rooms = this speaker can't list the rooms

speaker-cant-identify = this speaker can't say who answers at an address

speaker-cant-change-rooms = this speaker can't change other rooms

speaker-cant-browse = this speaker can't list its music

# { $host } is the address or name of a device. { $why } is the reason from the computer.
net-cant-reach = can't reach { $host }: { $why }

# { $host } is the address or name of a device.
net-not-a-speaker = { $host } doesn't look like a Sonos speaker

## Use cases: music library, playback, playlists and loading the queue

library-no-server = No music server found on this network. If you have a NAS or a media server app, turn on media sharing in its settings (it may be called DLNA, UPnP or media server). Make sure it is on the same network as this computer, then try again.

# { $why } is the reason from the computer.
library-cant-look = Couldn't look for music servers: { $why }. Check this computer is on your network, then try again.

# { $server } is the name of a music server. { $why } is the reason from the computer.
library-cant-reach = Couldn't reach { $server }: { $why }. Check it is on and on the same network, then try again.

# { $server } is the name of a music server.
library-took-too-long = Reading the songs from { $server } took too long. Pick a smaller folder, such as one album, then try again.

# { $title } is the name of a folder. { $why } is a whole sentence.
library-in-folder = In { $title }: { $why }

# { $title } is the name of a folder. { $name } is the first part of what was typed. { $shown } is a whole number.
library-in-folder-cut = In { $title }: only the first { $shown } could be read, so "{ $name }" may be further down. Pick a smaller folder, or search for it if this is the Sonos library.

# { $title } is the name of a song. { $after } is the rest of the path the person typed.
library-is-a-song = "{ $title }" is a song, so there is nothing inside it. Leave off "{ $after }".

# { $title } is the name of a folder. { $command } is a command to type. Keep it exactly as it is.
library-no-songs = There are no songs in "{ $title }" that the speaker can play. Pick another folder: run { $command } to look around.

# { $title } is the name of a folder. { $note } is a whole sentence saying why some songs were left out. { $command } is a command to type. Keep it exactly as it is.
library-no-songs-elsewhere = There are no songs in "{ $title }" that the speaker can play. { $note } Pick another folder: run { $command } to look around.

# { $title } is the name of a song. { $room } is a room name.
library-done-playing = Playing { $title } in { $room }.

# { $count } is a whole number of songs. { $title } is the name of a folder. { $room } is a room name.
library-done-replaced = Put { $count ->
    [one] { $count } song
   *[other] { $count } songs
  } from "{ $title }" in the queue in { $room } and started it.

# { $count } is a whole number of songs. { $title } is the name of a folder. { $room } is a room name.
library-done-added = Added { $count ->
    [one] { $count } song
   *[other] { $count } songs
  } from "{ $title }" to the end of the queue in { $room }. What was playing carries on.

# { $count } is a whole number.
library-left-out = Left out: { $count ->
    [one] { $count } thing
   *[other] { $count } things
  } the speaker can't play (video or pictures).

# { $count } is a whole number of songs.
library-first-songs = That is the first { $count } songs: there are more than the speaker's queue should hold.

# { $title } is the name of a song. { $server } is the name of a music server.
library-wont-play = The speaker wouldn't play "{ $title }" from { $server }. Check that { $server } is on and that the speaker can reach it, then try again.

# { $room } is a room name. { $why } is the reason from the computer.
queue-cant-empty = Couldn't empty the queue in { $room }: { $why }

# { $title } is the name of a folder. { $room } is a room name. { $why } is a whole sentence about what went wrong.
library-queue-emptied = The queue in { $room } was emptied, but "{ $title }" didn't all go in: { $why } Play it again to fill the queue.

# { $title } is the name of a folder. { $room } is a room name. { $why } is a whole sentence about what went wrong.
library-add-partial = "{ $title }" didn't all go into the queue in { $room }: { $why } Part of it may have been added, so check the queue in the Sonos app.

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-artists = Artists

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-album-artists = Album artists

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-albums = Albums

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-genres = Genres

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-composers = Composers

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-tracks = Songs

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-playlists = Playlists

# { $room } is a room name. The name the music library of a speaker gets in the list next to music servers; people can pick it by a part of it.
speakerlib-name = Sonos library on { $room }

# { $room } is a room name.
speakerlib-missing = { $room } has no music library set up. To add one, open the Sonos app, go to Settings, then System, then Music Library, and add the folder that holds your music.

# { $room } is a room name.
speakerlib-updating = { $room } is still reading its music library, so the lists can be short for now. Try again in a few minutes.

# { $command } is a command to type.
speakerlib-search-here = Searching works from a group, such as Albums. It does not work at the top or inside one album or artist. Open a group first, for example: { $command }

# { $command } is a command to type.
speakerlib-search-empty = Say what to look for, for example: { $command }

speakerlib-search-long = That search is too long. Use fewer words.

# { $command } is a command to type.
speakerlib-search-again = This is already a list of search results. Search from the group instead, for example: { $command }

# { $server } is the name of a music server.
speakerlib-no-search = { $server } can't be searched from here. Open a folder and pick from the list.

# { $folder } is the name of a folder. { $words } is what was searched for.
speakerlib-search-title = { $folder }: results for "{ $words }"

# { $title } is the name of a group of the music library. { $command } is a command to type.
speakerlib-too-much = "{ $title }" is the whole list, far too much to play at once. Open it and pick one thing, or search it, for example: { $command }

# { $folder } is the name of a group of the music library. { $words } is what was searched for. { $command } is a command to type.
speakerlib-too-much-search = The results for "{ $words }" in { $folder } are far too many to play at once. Open the list and pick one thing, for example: { $command }

# { $server } is the name of a music server. { $command } is a command to type.
speakerlib-not-library = That isn't something in the music library of { $server }. Pick one from its list instead, for example: { $command }

# { $server } is the name of a music server. { $command } is a command to type.
speakerlib-not-a-song = That isn't a song in the music library of { $server }. Look at the list again, for example: { $command }

# { $title } is the name of a folder. { $room } is a room name.
library-done-replaced-whole = Put "{ $title }" in the queue in { $room } and started it.

# { $title } is the name of a folder. { $room } is a room name.
library-done-added-whole = Added "{ $title }" to the end of the queue in { $room }. What plays carries on.

playback-cant-reach = Couldn't reach the speaker. Check that it is on and on the same Wi-Fi, then try again.

# { $length } is a length of time, for example 3:45.
playback-past-end = That is past the end: this track is { $length } long. Try an earlier time.

# { $room } is a room name. { $flag } is a command line option with the room, for example --room "Den". Keep it exactly as it is.
playback-following = This room is playing what { $room } plays. Use { $flag } to control that room instead.

# { $flag } is a command line option. Keep it exactly as it is.
playback-following-other = This room is playing what another room plays. Use { $flag } to control that room instead.

playback-nothing = Nothing is playing. Start something first, then try again.

playback-use-tv = Use the TV remote or the Sonos app.

playback-use-line-in = Use the device that plays into the line-in (a cable plugged into the speaker), or the Sonos app.

playback-use-app = Use the Sonos app.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
# { $instead } is a whole sentence.
playback-no-pause = { $source ->
    [tv] The TV input
    [line-in] The line-in
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
    [queue] The queue
   *[spotify] Spotify
  } can't be paused or resumed from here. { $instead }

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-next = { $source ->
    [tv] The TV input
    [line-in] The line-in
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
    [queue] The queue
   *[spotify] Spotify
  } has no next track.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-previous = { $source ->
    [tv] The TV input
    [line-in] The line-in
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
    [queue] The queue
   *[spotify] Spotify
  } has no previous track.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-seek = { $source ->
    [tv] The TV input
    [line-in] The line-in
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
    [queue] The queue
   *[spotify] Spotify
  } can't jump to a time.

# { $file } is a path. { $why } is the reason from the computer.
playlist-cant-read = couldn't read the playlist { $file }: { $why }. Check the file is there and try again.

# { $file } is a path. { $size } is a number of bytes.
playlist-too-big = The playlist { $file } is too big to be a playlist ({ $size } bytes). Use a shorter list, or give the folder instead.

# { $file } is a path.
playlist-not-a-playlist = { $file } is not a folder or a playlist (.m3u or .m3u8). Give one of those, or use a single file with play.

# { $file } is a path. { $kinds } is a list of file types, for example mp3, flac.
playlist-no-songs-folder = No songs found in { $file } or the folders inside it. I looked for { $kinds } files. Pick a folder that has some.

# { $file } is a path. { $kinds } is a list of file types, for example mp3, flac.
playlist-no-songs-list = The playlist { $file } has no songs I can play. Check the paths in it are right: they start from the playlist's own folder, and I play { $kinds } files from this computer.

# { $folder } is a path. { $why } is the reason from the computer.
playlist-cant-open-folder = couldn't open the folder { $folder }: { $why }. Check it's there and you can read it.

playlist-last-track = This is the last track.

# { $number } is a track number.
playlist-retrying = The speaker didn't start track { $number }, trying again...

# { $number } and { $staying } are track numbers. { $name } is a file name.
playlist-missing = Track { $number } ({ $name }) isn't there any more, so it stays on track { $staying }.

# { $number } is the number of the track playing and { $of } how many there are. { $name } is its title.
playlist-started = playing { $number } of { $of }: { $name }

# { $count } is a whole number of tracks.
playlist-over-finished = Played { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }.

# { $count } is a whole number of tracks.
playlist-over-taken = Something else started playing on the speaker, so the list stopped. Played { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }.

# { $count } is a whole number of tracks.
playlist-over-quit = Stopped. Played { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }.

# { $count } is a whole number of tracks.
playlist-over-unchecked = Couldn't check the speaker, so it may still be playing. Check the Sonos app. Played { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }.

# { $why } is the reason from the speaker.
playlist-cant-start = couldn't start playing: { $why }. Check the speaker is on and on the same network, then try again.

playlist-none-played = none of the tracks could be played. Check the files are still there, then try again.

# { $name } is a file name.
playlist-none-played-named = none of the tracks could be played ({ $name } could not be read). Check the files are still there, then try again.

# { $count } is the number of tracks that played. { $why } is the reason from the computer.
playlist-lost = lost touch with the speaker after { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  } ({ $why }). Check it's on and on the same network, then play the list again.

# { $number } is a track number. { $name } is a file name. { $why } is what the speaker said.
playlist-track-failed = Couldn't start track { $number } ({ $name }). The speaker said: { $why }. Check the Sonos app, then play the list again.

# What the command line says once the queue is on its way.
load-keep-open = Keep sonostune running while the queue plays. Press q and Enter or Ctrl-C to stop serving.

# { $room } is a room name. { $count } is a whole number of tracks.
load-replaces = This replaces the queue in { $room } ({ $count ->
    [one] { $count } track
   *[other] { $count } tracks
  }).

# { $room } is a room name. { $why } is the reason from the computer.
load-cant-see = Couldn't see what is in the queue in { $room }: { $why }. Check the speaker is on and on the same network, then try again.

# { $room } is a room name. { $why } is the reason from the computer.
load-cant-check-group = Couldn't check whether { $room } plays together with another room: { $why }. Check the speaker is on and on the same network, then try again.

# { $room } is a room name. { $command } is a command to type. Keep it exactly as it is.
load-in-group = { $room } plays together with another room, so its queue belongs to the room that leads the group. Pick that room, or take this one out of the group with: { $command }

load-no-songs = There are no songs to put in the queue. Pick a folder or playlist with songs in it.

load-cant-share = Couldn't share every song with the speaker. Try again.

# { $room } is a room name. { $why } is the reason from the computer.
load-emptied = The queue in { $room } was emptied, but the songs didn't all go in: { $why }. Run the command again to fill it.

# { $room } is a room name. { $why } is the reason from the computer.
load-partial = Not every song went into the queue in { $room }: { $why }. Some may have been added, so check the queue in the Sonos app.

# { $room } is a room name. { $why } is the reason from the computer.
load-wont-start = The songs are in the queue in { $room }, but it wouldn't start: { $why }. Check the speaker is on, then run the command again.

# { $count } is a whole number of tracks. { $room } is a room name.
load-started-replace = Put { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  } in the queue in { $room } and started it.

# { $count } is a whole number of tracks. { $room } is a room name.
load-started-add = Added { $count ->
    [one] { $count } track
   *[other] { $count } tracks
  } to the end of the queue in { $room }. What was playing carries on.

# { $why } is the reason from the computer.
load-lost = lost touch with the speaker ({ $why }). Check it's on and on the same network, then run the command again. The songs won't play until you do.

# { $room } is a room name.
load-stopped = Stopped sharing your songs. What plays in { $room } was left alone. The songs are still in the queue, but won't play until you run the command again.

# Joined after other messages with a space.
load-gone = They are still in the queue, but won't play until you run the command again.

# { $room } is a room name. { $gone } is the sentence from load-gone.
load-over-taken = Something else started playing in { $room }, so we stopped sharing your songs. { $gone }

load-over-unchecked = Stopped sharing your songs. Couldn't check the speaker, so it may still be playing. Check the Sonos app.

# { $gone } is the sentence from load-gone.
load-over-replace = Stopped the music and stopped sharing your songs. { $gone }

# { $gone } is the sentence from load-gone.
load-over-add = Stopped sharing your songs. { $gone } What was playing was left alone.

## Tuning and audio formats

# { $url } is a web address. Keep it exactly as it is.
tuning-report = Please report this at { $url }

# { $count } is a whole number of bytes.
tuning-size-bytes = { $count ->
    [one] { $count } byte
   *[other] { $count } bytes
  }

# { $count } is a whole number of kilobytes.
tuning-size-kb = { $count } KB

# { $count } is a whole number of megabytes.
tuning-size-mb = { $count } MB

tuning-allow-mac = Allow incoming connections for sonostune in System Settings, Network, Firewall, then try again.

tuning-allow-other = A firewall may be blocking the speaker's notices. Allow incoming connections for sonostune, then try again.

# { $why } is the reason from the computer. { $allow } is a whole sentence.
tuning-cant-ask = couldn't ask the speaker for its notices: { $why }. { $allow }

# { $size } and { $max } are sizes, for example 3 KB. { $report } is a whole sentence.
tuning-notice-too-big = The speaker sent a notice of { $size }, more than the { $max } we accept. Nothing was saved. { $report }

# { $report } is a whole sentence.
tuning-notice-not-text = The speaker sent a notice that isn't text we can read. Nothing was saved. { $report }

# { $seconds } is a whole number. { $allow } is a whole sentence.
tuning-no-notice = The speaker sent no notice within { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
  }, so there is nothing to save. { $allow }

tuning-warn-no-tuning = The speaker's notice had no room tuning in it. The room may not be tuned, or this speaker doesn't report it. The names of what it did hold are saved, so we can see what was missing.

# { $part } is a key the program picks: ID, coefficients or mode. Keep the keys and translate only the text after them. Each says the part with its article, for example "the ID".
tuning-part = { $part ->
    [ID] the ID
    [coefficients] the coefficients
   *[mode] the mode
  }

tuning-warn-none-reported = The speaker reported none of the ID, coefficients or mode.

# { $has } and { $lacks } are lists of parts, each with its article, for example "the ID and the mode".
tuning-warn-incomplete = The speaker reported { $has }, but not { $lacks }. A copy without all three is incomplete.

# { $names } is a list of names from the speaker.
tuning-warn-unreadable = These parts of the notice had no value we could read: { $names }. They are left out of the list. Only the calibration values and the names of the other parts are saved.

# { $why } is the reason from the computer.
tuning-warn-no-status = Couldn't ask the speaker for its tuning status ({ $why }). The rest is saved.

# { $why } is the reason from the computer.
tuning-warn-no-about = Couldn't read the speaker's model and software version ({ $why }). The rest is saved.

# Two items joined, for example "a or b".
list-or-two = { $first } or { $second }

# Three or more items joined: { $rest } is the items before the last, already joined.
list-or-last = { $rest } or { $last }

# Said in the line shown after a save.
tuning-none-reported = none reported

tuning-yes = yes

# { $count } is a whole number.
tuning-characters = { $count ->
    [one] { $count } character
   *[other] { $count } characters
  }

# { $id }, { $coefficients } and { $mode } are values or the words for none reported.
tuning-summary = Calibration ID: { $id }. Coefficients: { $coefficients }. Mode: { $mode }.

# { $line } is a line from the file.
tuning-line-no-equals = a line without an "=" in it: { $line }.

# { $value } is what the file had.
tuning-time-bad = the saved time is not a number: { $value }.

# { $name } is the name of a value.
tuning-raw-orphan = a raw value for { $name } with no value before it.

# { $found } and { $wanted } are format numbers.
tuning-format-other = this file has format { $found }, and this sonostune reads format { $wanted }. Update sonostune and try again.

# { $command } is a command to type. Keep it exactly as it is.
tuning-format-none = this doesn't look like a file from { $command } (no format line).

# The saved file for a person to read. The lines below it are indented by the program.
tuning-describe-title = Saved room tuning

# { $value } is a date and time. Keep the spaces so the lines line up.
tuning-label-saved = saved      { $value }

# { $value } is a room name.
tuning-label-room = room       { $value }

# { $value } is the speaker model.
tuning-label-model = model      { $value }

# { $value } is the speaker software version.
tuning-label-software = software   { $value }

tuning-from-notice = From the speaker's notice

tuning-from-asking = From asking the speaker

# { $title } is the name of a group of values.
tuning-group-nothing = { $title }: nothing

# { $title } is the name of a group of values.
tuning-group-head = { $title }:

tuning-describe-footer = The file holds every value in full.

# { $head } is the start of a long value. { $count } is its length in characters.
tuning-cut = { $head }... ({ $count ->
    [one] { $count } character
   *[other] { $count } characters
  })

# { $role } is a key the program picks: main, sub, left-rear, right-rear, left or right. Keep the keys and translate only the text after them. Each is a label for one speaker, shown before a colon.
tuning-role = { $role ->
    [main] Main speaker
    [sub] Sub
    [left-rear] Left rear speaker
    [right-rear] Right rear speaker
    [left] Left speaker
   *[right] Right speaker
  }

# { $number } is a whole number. A label for a speaker bonded to the room whose place we could not tell, shown before a colon.
tuning-role-other = Other speaker { $number }

# { $speaker } is a label for one speaker.
tuning-watch-listening = { $speaker }: listening.

# { $speaker } is a label for one speaker.
tuning-watch-listening-again = { $speaker }: listening again.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-cant = { $speaker }: can't listen ({ $why }). The others carry on.

# { $speaker } is a label for one speaker. { $why } is the reason.
tuning-watch-lost = { $speaker }: lost the connection ({ $why }). Trying again.

# The reason given when a speaker stops sending notices without saying so.
tuning-watch-why-dropped = it stopped sending notices

# The reason given when the computer was asleep and the speakers were asked again.
tuning-watch-why-slept = the computer was asleep

# Why a speaker is not listened to: it turned the request away. Said inside a longer message.
tuning-watch-why-refuses = it does not let us listen

tuning-watch-ready = Now run Trueplay in the Sonos app. Press Ctrl-C here when it is done.

# { $time } is a length of time, for example 0:30:00.
tuning-watch-ready-for = Now run Trueplay in the Sonos app. This stops by itself after { $time }, or press Ctrl-C when it is done.

# { $speaker } is a label for one speaker.
tuning-watch-silent = { $speaker }: no notice yet. We keep listening.

# { $speaker } is a label for one speaker. { $name } is the name of a tuning value, keep it as it is. { $length } is how long the value is, for example 120 characters.
tuning-watch-value-new = { $speaker }: { $name } came in ({ $length }).

tuning-watch-value = { $speaker }: { $name } changed ({ $length }).

# { $speaker } is a label for one speaker. { $name } is the name of a tuning value, keep it as it is. { $length } is how long the value is.
tuning-watch-value-again = { $speaker }: { $name } went back to a value it had before ({ $length }).

# { $speaker } is a label for one speaker. { $names } is a list of names of tuning values, keep them as they are.
tuning-watch-status = { $speaker }: its answer about the tuning status has new or changed values: { $names }.

# { $speaker } is a label for one speaker. { $names } is a list of names the speaker used for the first time, keep them as they are.
tuning-watch-names = { $speaker }: its notices now hold parts it had not sent before: { $names }.

# { $speaker } is a label for one speaker. { $names } is a list of names of tuning values, keep them as they are.
tuning-watch-unreadable = { $speaker }: these tuning parts had no value we could read: { $names }.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-status-failed = { $speaker }: couldn't ask for its tuning status ({ $why }). We keep listening.

# { $speaker } is a label for one speaker. { $size } and { $max } are sizes, for example 3 KB. { $report } is a whole sentence.
tuning-watch-too-big = { $speaker }: a notice of { $size } was too big (we take up to { $max }). Nothing in it was kept. { $report }

# { $speaker } is a label for one speaker. { $report } is a whole sentence.
tuning-watch-not-text = { $speaker }: a notice without text we can read was turned away. Nothing in it was kept. { $report }

# { $speaker } is a label for one speaker. { $count } is a whole number.
tuning-watch-missed = { $count ->
    [one] { $speaker }: one notice got lost. We ask the speaker to send everything again.
   *[other] { $speaker }: { $count } notices got lost. We ask the speaker to send everything again.
  }

# { $speaker } is a label for one speaker.
tuning-watch-wont-listen = { $speaker }: does not let us listen, so we ask it for its status instead. We try to listen again now and then.

# { $speaker } is a label for one speaker. { $name } is the name of a part. { $length } is a length in characters.
tuning-watch-other = { $speaker }: { $name } came in, a part we do not keep the value of ({ $length }). Only its name and the length of its value are kept.

# { $speaker } is a label for one speaker. { $names } is a list of names.
tuning-watch-new-actions = { $speaker }: new calibration actions appeared in its service while we listened: { $names }.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-problem = { $speaker }: { $why }.

# { $problems } is a few short sentences, one for each speaker. { $allow } is a whole sentence.
tuning-watch-nobody = Couldn't listen to any speaker. { $problems } { $allow }

# { $seconds } is a whole number. { $allow } is a whole sentence.
tuning-watch-no-notice = No speaker sent a notice within { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
  }, so a Trueplay measurement would not be seen. { $allow }

# { $file } is a path. { $why } is the reason from the computer.
tuning-watch-cant-keep = Couldn't write to { $file }: { $why }.

# { $why } is a whole sentence.
tuning-watch-cant-write = { $why } We keep listening and keep what comes in, and try to write it again with each new value. Check that you can write there and that the disk isn't full.

# { $file } is a path.
tuning-watch-write-back = Writing to { $file } works again. Everything that waited is in it.

# Shown in place of the address of a speaker, which this command never shows.
tuning-watch-address-hidden = (address hidden)

# { $time } is a length of time, for example 0:12:05.
tuning-watch-stopped = Stopped after { $time }.

# { $time } is a length of time, for example 0:30:00.
tuning-watch-time-up = The time you set is up. Stopped after { $time }.

# { $speaker } is a label for one speaker. { $notices } and { $changes } are whole numbers.
tuning-watch-unit-got = { $speaker }: { $notices ->
    [one] 1 notice
   *[other] { $notices } notices
  }, { $changes ->
    [one] 1 tuning value came in
   *[other] { $changes } tuning values came in
  }.

# { $speaker } is a label for one speaker.
tuning-watch-unit-silent = { $speaker }: no notice came from it.

# { $speaker } is a label for one speaker. { $changes } is a whole number.
tuning-watch-unit-asked = { $changes ->
    [one] { $speaker }: does not let us listen, so we asked it for its status instead. 1 tuning value came in.
   *[other] { $speaker }: does not let us listen, so we asked it for its status instead. { $changes } tuning values came in.
  }

# { $speaker } is a label for one speaker. { $names } is a list of names. { $link } is a web address.
tuning-watch-unit-others = { $speaker }: parts we do not know came in: { $names }. Only their names and the length of their values are kept, not the values. Please tell us about them: { $link }

tuning-watch-got-tuning = Tuning values came in. They are kept exactly as the speakers sent them.

tuning-watch-got-nothing = No tuning values came in. Either Trueplay did not finish while we listened, or these speakers do not report a tuning this way. The names of what they did send are in the file, so we can see what was missing.

# { $file } is a path.
tuning-watch-file = Written to { $file }

format-no-input-connected = No input connected

format-stereo = Stereo

format-no-input = No input

format-no-audio = No audio

format-multichannel-pcm = Multichannel PCM 5.1

# { $code } is the speaker's own number for a format.
format-unknown = Unknown ({ $code })

## Measurement log lines and files

measure-mic-blocked = We heard only silence from the microphone, so it is probably blocked. On a Mac: System Settings > Privacy & Security > Microphone, then switch on sonostune (or the terminal app you started it from). On Windows: Settings > Privacy & security > Microphone, then allow desktop apps. Then try again.

# The quiet room was recorded for less time than asked: the microphone stopped or was unplugged.
measure-short-quiet = The microphone stopped listening before the quiet part was done, so the result would be meaningless. Check that the microphone is still connected, then try again.
# { $secs } is the length of a pass in seconds, { $rate } the microphone's sample rate in Hz, { $least } the shortest pass that works in seconds. { $flag } is an option: keep it as it is.
measure-pass-too-short = Each pass is { $secs } seconds, which is too short for this microphone (it listens at { $rate } Hz), so there would be nothing to measure. Use passes of at least { $least } seconds with { $flag }, then try again.

# A pass the microphone barely heard: the noise stopped, or the mic did.
measure-too-quiet = The microphone barely heard the test noise in one of the passes, so the result would be meaningless. Check that the speaker is playing and the microphone is not covered. The room may also be too noisy: switch off fans and other sounds, move the microphone closer to the speaker, then try again.

# The speaker still plays after it was asked to stop, so the quiet room would have sound in it. { $kind } is a key the program picks (tv, queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what plays, for session and other.
measure-wont-stop = { $kind ->
    [tv] The TV is still sending sound after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Turn the TV sound off or switch the TV off, then try again.
    [queue] The queue was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in the Sonos app, then try again.
    [line-in] The line-in was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Switch off what is plugged into the line-in, then try again.
    [radio] The radio was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in the Sonos app, then try again.
    [session] { $source } was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in that app, then try again.
    [other] What played ({ $source }) was still playing after the speaker was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in the Sonos app, then try again.
   *[unknown] The speaker was still playing after it was asked to stop, so the quiet room would have sound in it and the result would be meaningless. Pause it in the Sonos app, then try again.
  }

# { $name } is the name of the microphone. { $rate } is a number of hertz. { $db } is a level in dBFS.
measure-mic-works = the microphone works: { $name } at { $rate } Hz, room noise { $db } dBFS

# { $room } is a room name. { $why } is the reason from the computer.
measure-log-cant-ask-group = couldn't ask which rooms { $room } is grouped with: { $why }

# { $room } is a room name.
measure-log-leaving-group = taking { $room } out of its group for the measurement

# { $why } is the reason from the computer.
measure-log-note-stays = Couldn't remove the note about this measurement ({ $why }). It is looked at again at the next start, and finds nothing to put back.

# { $why } is the reason from the computer.
measure-log-open-mark = Couldn't update the note about this measurement ({ $why }). If putting things back stops halfway, the next start may take the changed setting for your own choice, so check it in the Sonos app afterwards.

# { $name } is the name of the microphone. { $rate } is a number of hertz.
measure-log-mic = mic: { $name } @ { $rate } Hz

# Said before the speaker is asked to stop what plays for the quiet room, so it only says what sonostune does afterwards. { $kind } is a key the program picks (tv, queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what plays, for session and other.
measure-log-stopping = { $kind ->
    [tv] stopping the TV sound for the quiet room (the TV input is started again afterwards)
    [queue] stopping the queue for the quiet room. sonostune does not start it again afterwards
    [line-in] stopping the line-in for the quiet room. sonostune does not start it again afterwards
    [radio] stopping the radio for the quiet room. sonostune does not start it again afterwards
    [session] stopping { $source } for the quiet room. sonostune can't start it again afterwards
    [other] stopping { $source } for the quiet room. sonostune does not start it again afterwards
   *[unknown] stopping what plays for the quiet room. sonostune does not start it again afterwards
  }

# Said after everything is put back, only when the speaker was seen to stop. { $kind } is a key the program picks (queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what played, for session and other.
measure-log-start-again = { $kind ->
    [queue] The queue is stopped. Start it again yourself, in the Sonos app.
    [line-in] The line-in is stopped. Start it again yourself, in the Sonos app.
    [radio] The radio is stopped. Start it again yourself, in the Sonos app.
    [session] { $source } is stopped. Start it again in its app. If it does not start, choose the speaker again in that app.
    [other] What played before ({ $source }) is stopped. Start it again yourself, in the Sonos app.
   *[unknown] What played before is stopped. Start it again yourself, in the Sonos app.
  }

# Said after everything is put back when the speaker was asked to stop but was not seen to, for example because it could not be read. { $kind } is a key the program picks (session or other): keep the keys. { $source } is the name of the app, for session.
measure-log-stop-unconfirmed = { $kind ->
    [session] The speaker was asked to stop { $source }, but sonostune could not check that it did. If it is stopped, start it again in its app. If it does not start, choose the speaker again in that app.
   *[other] The speaker was asked to stop what played, but sonostune could not check that it did. If it is stopped, start it again yourself, in the Sonos app.
  }

# Said after everything is put back, only when the speaker was seen to stop, and the source is not back (the error that follows says what to do). { $kind } is a key the program picks (queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what played, for session and other.
measure-log-stopped = { $kind ->
    [queue] The queue is stopped.
    [line-in] The line-in is stopped.
    [radio] The radio is stopped.
    [session] { $source } is stopped.
    [other] What played before ({ $source }) is stopped.
   *[unknown] What played before is stopped.
  }

# Said after everything is put back when the speaker was asked to stop but was not seen to, and the source is not back (the error that follows says what to do). { $kind } is a key the program picks (session or other): keep the keys. { $source } is the name of the app, for session.
measure-log-stop-unchecked = { $kind ->
    [session] The speaker was asked to stop { $source }, but sonostune could not check that it did.
   *[other] The speaker was asked to stop what played, but sonostune could not check that it did.
  }

# { $secs } is a number of seconds.
measure-log-silence = listening to the room for { $secs } s (silence)

# { $db } is a level in dBFS.
measure-log-noise = room noise { $db } dBFS

# { $n } is the number of this pass and { $total } how many there are. { $name } is the name of the setting and { $state } the value it has in this pass.
measure-log-pass = pass { $n }/{ $total } { $name } { $state }, listening

# { $name } is the name of the setting and { $state } the value it had in this pass. { $db } is a level in dBFS.
measure-log-heard = pass { $n }/{ $total } { $name } { $state }  heard { $db } dBFS

# { $what } is the name of a setting, or the volume. { $value } is the value.
measure-item-ok = { $what } { $value }

# { $what } is the name of a setting, or the volume. { $got } and { $want } are values.
measure-item-not-restored = { $what } NOT restored (is { $got }, was { $want })

# { $what } is the name of a setting, or the volume.
measure-item-unverified = { $what } unverified (couldn't read the speaker)

# { $why } is the reason from the computer.
measure-source-not-restored = NOT restored ({ $why })

# { $label } is the name of a source.
measure-source-still = NOT restored (still on { $label })

# { $label } is the name of a source.
measure-source-unverified = { $label } (unverified: couldn't read it back)

# The line in the log after everything is put back. { $setting } and { $volume } are short phrases made by the measure-item messages. { $source } says what was playing.
measure-put-back = put back: { $setting }, { $volume }, source { $source }

# As measure-put-back, with { $group } saying what happened to the group.
measure-put-back-group = put back: { $setting }, { $volume }, source { $source }, { $group }

measure-group-not-restored = group NOT restored

## JSON errors

# Said in --json output.
json-cant-write = Couldn't write the answer as JSON.

# Said in --json output. Keep --json as it is.
json-run-again = Run the command again without --json.

# Said in --json output when the command line can't be read.
json-cant-read-command = Couldn't read that command.

# Said in --json output. Keep the commands and --help as they are.
json-see-help = Run sonostune --help to see the commands, or sonostune COMMAND --help for one of them.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused = --json doesn't work with { $command }.

# { $command } is the name of a command. Keep it exactly as it is. The commands listed at the end are command names: keep them as they are.
json-refused-advice = { $command } keeps running or asks questions, so run it without --json. These commands do work with --json: rooms, status, now, volume and the other settings, profiles, favourites, playlists, queue, library, alarm, auto list, sleep, compare, and play with a favourite, a Sonos playlist or a web link.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-once-advice = { $command } prints its answer as text and has no JSON form, so run it without --json.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-without-yes = { $command } asks a question, and --json never asks.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-without-yes-advice = Add --yes to go ahead without the question. Run { $command } without --json first if you want to read what it warns about.

# Said in --json output when the speaker does not report a setting.
json-speaker-no-say = The speaker doesn't say.

## Spectrum

spectrum-no-audio = there is no audio in that file. Try an MP3, FLAC, WAV or M4A file.

spectrum-cant-read = couldn't read any audio from that file. Try an MP3, FLAC, WAV or M4A file.

spectrum-too-short = that file is too short to show a spectrum

# { $file } is a path. { $rate } is a number of hertz, { $secs } a number of seconds and { $bands } a number of bands.
spectrum-header = spectrum of { $file }: { $rate } Hz, the first { $secs } s, { $bands } bands

## The command line

# Said when nothing answers on the network. The lines that start with { "  * " } are a list: keep each as its own line. { "  * " } is a bullet with two spaces before it.
connect-none-found = { connect-none-found-short }
    { connect-none-found-details }

# The short sentence the window shows when nothing answers on the network. The checklist is behind a "details" header.
connect-none-found-short = We could not find a Sonos speaker on this network.

# The checklist that follows connect-none-found-short. The lines that start with { "  * " } are a list: keep each as its own line. { "  * " } is a bullet with two spaces before it.
connect-none-found-details =
    { "  * " }Is the speaker plugged in and on?
    { "  * " }Is this computer on the same Wi-Fi or cable network as the speaker? A guest network or a VPN keeps them apart.
    { "  * " }Does sonostune have permission to look around your network? On a Mac, this is a privacy setting: System Settings > Privacy & Security > Local Network (or allow the terminal app you started it from).
    { "  * " }Is a firewall in the way? On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall (with ufw: sudo ufw allow from 192.168.1.0/24, using your own network).
    { "  * " }Or give the speaker's address, for example 192.168.1.20. The Sonos app shows it under Settings > System > About My System.
    Then try again.

## On a phone

# Said when a search found nothing and Wi-Fi is switched off on the phone.
find-phone-wifi-off = Wi-Fi is switched off on this phone, so it can't see your speakers. Switch Wi-Fi on and join the same network as your speakers, then try again.

# Said when a search found nothing and the phone is not joined to a Wi-Fi network.
find-phone-no-wifi = This phone is not on Wi-Fi, so it can't see your speakers. Mobile data can't reach them. Join the same Wi-Fi network as your speakers, then try again.

# Said when a search found nothing on a phone where Android 17 or newer keeps sonostune off the home network until the person allows it.
find-phone-no-local-network = Android is not letting sonostune reach devices on your home network, so it can't see your speakers. Open the phone's settings, allow Nearby devices (local network) for sonostune, then try again.

# Said when a search found nothing and a VPN is on.
find-phone-vpn = A VPN is on, and it can hide your speakers from this phone. Switch the VPN off, or allow it to reach devices on your home network, then try again.

# Said when a search found nothing and the phone is on Wi-Fi with no VPN. The guest network and the router are guesses, so they say "might".
find-phone-none = We could not find a Sonos speaker on this Wi-Fi. Check the speaker is plugged in and on. This phone might be on a guest network, or your router might keep devices apart (some routers call this "client isolation" or "AP isolation"). Join your main Wi-Fi network, or type the speaker's address (the Sonos app shows it under Settings, System, About My System), then try again.

# Said when a search found nothing and the phone can't say what it is connected to. It does not claim the phone is on Wi-Fi.
find-phone-unknown = We could not find a Sonos speaker. Check the speaker is plugged in and on, and that this phone is on the same Wi-Fi network as the speaker, with no VPN on. A guest network might keep them apart, and so might a router that keeps devices apart (some routers call this "client isolation" or "AP isolation"). You can also type the speaker's address (the Sonos app shows it under Settings, System, About My System), then try again.

# { $command } is a command to type. Keep it exactly as it is.
cli-address-tip = To use an address: { $command }

# { $command1 } and { $command2 } are commands to type. Keep them exactly as they are.
cli-no-window = This copy of sonostune was built without its window. Try `{ $command1 }`, or `{ $command2 }` for every command.

# { $name } is a room name.
cli-recover-nothing = Nothing is waiting to be put back for { $name }.

cli-recover-busy = Another sonostune is using this room right now. Wait for it to finish or stop it, then try again.

# Said when there is more than one room. The lines after it are commands.
cli-pick-head = There's more than one room. Pick the one to control (sonostune remembers it):

# { $command } is a command to type. Keep it exactly as it is.
cli-pick-tail = Or add --room to a single command, for example: { $command }

# Shown after a room in the list of rooms.
cli-room-pinned = pinned

# Shown after a room in the list of rooms.
cli-room-in-use = in use

# { $command } is a command to type. Keep it exactly as it is.
cli-rooms-pick = pick one with: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-rooms-pin = put the rooms you use most at the top with: { $command }

# { $room } is a room name. { $address } is its address.
cli-now-controls = sonostune now controls { $room } ({ $address })

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-settings = settings     { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-profiles = profiles     { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-measurements = measurements { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-tuning = room tuning  { $path }

cli-paths-footer = Everything sonostune keeps is in that one folder. Delete it to start over.

# { $variable } is the name of an environment variable. Keep it exactly as it is.
cli-paths-none = There is no settings folder, because sonostune can't find your home folder. Set the { $variable } environment variable to a folder you can write to, and it will keep everything there.

# { $room } is a room name.
cli-watch-start = watching the TV audio format on { $room }. Ctrl-C stops it.

# { $time } is how long it has been, for example 0:00:05. { $format } is the name of an audio format.
cli-watch-line = after { $time }  { $format }

# { $room } is a room name.
cli-events-start = watching { $room } for changes. Ctrl-C stops it.

# { $time } is how long it has been, for example 0:00:05. { $what } says what changed.
cli-events-line = after { $time }  { $what }

cli-events-stopping = stopping, one moment

cli-events-quitting = quitting at once

# { $value } is a number from 0 to 100.
cli-events-volume = volume { $value }

cli-events-muted = muted

cli-events-unmuted = sound back on

# { $state } is a key the program picks: playing, paused, stopped or starting. Keep the keys and translate only the text after them.
cli-events-state = { $state ->
    [playing] now playing
    [paused] paused
    [stopped] stopped
   *[starting] starting
  }

# { $track } is the title and the artist of the track, for example "Song - Band".
cli-events-track = track: { $track }

cli-events-track-none = no track

# { $source } is the name of a source of sound, for example TV or radio.
cli-events-source = source: { $source }

# { $rooms } is a list of room names.
cli-events-group = plays together with { $rooms }

cli-events-group-none = plays on its own

# { $format } is the name of an audio format.
cli-events-format = TV audio format: { $format }

# { $what } says how one thing is when it starts, for example "volume 20".
cli-events-initial = now: { $what }

events-unreachable = The speaker has stopped answering. sonostune keeps trying and will say when it is back. Check that the speaker is on and on the same network.
events-reachable = The speaker answers again.

# Said next to a profile you saved yourself.
cli-profile-saved = saved by you
# { $name } is one of the four built-in profiles. Said next to it in the list when you saved your own sound in it.
cli-profile-changed = your own sound. sonostune remove { $name } puts the original back

# { $apply } and { $save } are commands to type. Keep them exactly as they are.
cli-profiles-hint = apply one with: { $apply }    save your own: { $save }

# { $leader } is a room name.
cli-plays-with = plays together with { $leader }

cli-cant-see-rooms = Couldn't see the other rooms. Check that the speaker is on and on the same Wi-Fi, then try again.

# { $room } is a room name.
cli-tuning-asking = Asking { $room } for its room tuning. Nothing on the speaker is changed.

# { $file } is a path.
cli-tuning-saved = Saved to { $file }

# { $room } is a room name.
cli-tuning-watch-start = Listening to { $room } and the speakers bonded to it. Nothing on them is changed and they make no sound.

# { $room } is a room name. { $why } is the reason from the computer.
cli-tuning-watch-no-bonded = Couldn't read which speakers are bonded to { $room } ({ $why }). Listening to its main speaker only.

# { $copy } is a path.
cli-tuning-watch-unsaved-copy = Part of what came in could not be written to the watch file. We saved it in { $copy } instead. Keep that file.

cli-tuning-watch-unsaved-shown = Part of what came in could not be saved in a file. It is shown below, so nothing is lost. Copy it to a safe place.

# { $title } is the name of what plays. { $room } is a room name.
cli-playing-on = playing { $title } on { $room }

# { $room } is a room name.
cli-speaking-on = speaking on { $room }

# --favourite and --playlist are options: keep them as they are.
cli-say-what-to-play = Say what to play: a file, a folder, a web link, or --favourite or --playlist with a name.

# { $flags } is a list of command line options, for example --queue, --add. Keep them as they are. { $count } is how many.
cli-link-only = { $flags } only { $count ->
    [one] works
   *[other] work
  } with files and folders from this computer. Drop { $count ->
    [one] it
   *[other] them
  }, or play a file instead.

# { $command } is a command to type. Keep it exactly as it is.
cli-web-hint = The speaker plays it from the internet, so you can close this window. To stop it: { $command }.

# --add, --yes and --queue are options: keep them as they are.
cli-add-no-yes = --add never asks, so --yes isn't needed. Drop --yes, or use --queue to replace the queue.

# --timing, --queue and --add are options: keep them as they are.
cli-timing-queue = --timing only works with one song played on its own. Drop --timing, or drop --queue and --add.

# Options are kept as they are.
cli-yes-needs = --yes goes with --queue, --favourite or --playlist, to replace the queue without asking. Add one of those, or drop --yes.
# --next is an option, keep it as it is. { $example } is a command to type, keep it exactly. { $add } is an option.
cli-next-needs = { $flag } goes with --favourite or --playlist, to put one of them in the queue to play next. For example: { $example }. For a file or a folder, { $add } puts it at the end of the queue.

# Options are kept as they are.
cli-timing-one = --timing only works with one song. Drop --timing, or give a single file.

# Options are kept as they are.
cli-shuffle-needs = --shuffle needs a folder or a playlist (.m3u or .m3u8). Give one of those, or drop --shuffle to play this one file.

cli-keep-open = Keep this window open while it plays. Ctrl-C stops it.

cli-timing-never = the speaker hadn't asked for the file after 6 seconds

# { $ms } is a number of milliseconds.
cli-timing-ms = the speaker started fetching after { $ms } ms

# { $name } is a file name. { $url } is a web address.
cli-sharing = sharing { $name } at { $url }

cli-share-warning = Anyone on this network can play that address while this runs. Ctrl-C stops it.

# { $example } is a command to type. Keep it exactly as it is.
cli-compare-two = Give two files, the one from before and then the one from after, or none to compare the newest two. Example: { $example }

# Said in --json output after a bug.
cli-bug = sonostune stopped because of a bug.

# { $url } is a web address. Keep it exactly as it is.
cli-bug-advice = Run the command again without --json to see more, and report it at { $url } if it keeps happening.

# Said in --json output. Keep --json as it is.
cli-json-needs-command = --json needs a command.

# { $command } is a command to type. Keep it exactly as it is.
cli-json-needs-command-advice = Say what to show, for example: { $command }

# Keep --json as it is.
cli-json-not-that = --json doesn't work with that command

# Keep --json and auto as they are.
cli-json-not-auto = --json doesn't work with auto on its own

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-album = album

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-artist = artist

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-playlist = playlist

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-genre = genre

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-composer = composer

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-folder = folder

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-radio = radio

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-song = song

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-music = music

# { $one } and { $two } are commands to type. Keep them exactly as they are.
cli-servers-hint = Look inside one with its number or its name: { $one }  or  { $two }

# { $details } is the title, then the artist and the length, apart by two spaces.
cli-music-song = song  { $details }

# { $command } is a command to type. Keep it exactly as it is.
cli-music-play-it = Play it with: { $command }

# Keep --add and --play as they are.
cli-music-or-add = Or put it at the end of the queue: use --add instead of --play.

# { $title } is the name of a folder.
cli-music-empty = { $title } is empty.

# { $folder } is the name of the folder that was searched. { $words } is what was searched for.
cli-music-search-none = Nothing found for "{ $words }" in { $folder }. Try other words.

# { $count } is a whole number.
cli-items-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
  }

# { $shown } and { $total } are whole numbers.
cli-music-truncated = Showing the first { $shown } of { $total }.

# { $command } is a command to type.
cli-music-try-search = The list is longer than what is shown here. To find one thing, search it, for example: { $command }

# { $command } is a command to type.
cli-music-search-open = Open one by its id: { $command }

# { $command } is a command to type.
cli-music-search-play = Play the first one with: { $command }

# { $count } is a whole number.
cli-music-skipped = Left out: { $count ->
    [one] { $count } thing
   *[other] { $count } things
  } that aren't songs (video or pictures).

# { $command } is a command to type. Keep it exactly as it is.
cli-music-open = Open one with its number or its name: { $command }

# { $command } is a command to type. Keep it exactly as it is. --add is an option.
cli-music-play-all = Play all of this: { $command }  (or --add to put it at the end of the queue)

# { $command } is a command to type. Keep it exactly as it is. --id is an option.
cli-library-say-what = Say what to play: a path inside the server, like Music/Beatles/1, or --id with a folder's id. Run { $command } to look around.

cli-queue-changed-asking = The queue changed while we asked. Run the command again.

# { $server } is the name of a music server.
cli-fetches = The speaker fetches the songs from { $server } itself, so you can close sonostune now.

# { $command } is a command to type. Keep it exactly as it is.
cli-no-favourites = No Sonos favourites yet. Add one in the Sonos app, then run { $command } again.

# { $command } is a command to type. Keep it exactly as it is.
cli-no-playlists = No Sonos playlists yet. Add one in the Sonos app, then run { $command } again.

# { $one } and { $two } are commands to type. Keep them exactly as they are.
cli-entries-hint = Play one with its number or its name: { $one }  or  { $two }

# The answer to "no" to a question.
cli-nothing-changed = Nothing changed.

cli-alarms-none = No alarms.

# { $command } is a command to type. Keep it exactly as it is.
cli-alarms-add = Add one with: { $command }

# Shown in the list of alarms for an alarm that is on. Keep it short.
cli-alarm-on = on

# Shown in the list of alarms for an alarm that is off. Keep it short.
cli-alarm-off = off

# { $volume } is a number from 0 to 100. Starts with a comma, because it follows what the alarm plays.
cli-alarm-volume = , volume { $volume }

# { $room } is a room name.
cli-alarm-in = in { $room }

# { $count } is a whole number of alarms.
cli-alarms-unreadable = { $count ->
    [one] 1 alarm couldn't be read here. Use the Sonos app to see it.
   *[other] { $count } alarms couldn't be read here. Use the Sonos app to see them.
  }

# { $command } is a command to type. Keep it exactly as it is.
cli-alarms-footer = Times are the speaker's own clock. Change one with: { $command }

# { $example } is a command to type. Keep it exactly as it is.
cli-queue-name = Give the playlist a name, like: { $example }

# { $room } is a room name.
cli-queue-already-empty = The queue in { $room } is already empty.

# { $room } is a room name.
cli-queue-is-empty = The queue in { $room } is empty.

# { $command } is a command to type. Keep it exactly as it is.
cli-queue-put-songs = Put songs in it with: { $command }

# { $room } is a room name. { $tracks } is a number of tracks, for example 12 tracks.
cli-queue-head = Queue in { $room }: { $tracks }

# The marker ">" is put before the track that plays.
cli-queue-marker = > is playing.

# { $command } is a command to type. Keep it exactly as it is.
cli-queue-change = Change it with: { $command }

cli-seek-negative = Use a time from the start of the track, like 1:23.

# { $text } is what the person typed.
cli-seek-unreadable = Couldn't read "{ $text }" as a time. Use seconds (83) or minutes and seconds (1:23).

# Said after the number of tracks when the list is played in random order.
cli-shuffled = (shuffled)

# { $count } is a whole number of tracks. { $room } is a room name.
cli-list-to-play = { $count ->
    [one] 1 track
   *[other] { $count } tracks
  } to play on { $room }

# { $count } is a whole number of tracks. { $together } is a whole sentence naming the rooms that play.
cli-list-to-play-group = { $count ->
    [one] 1 track
   *[other] { $count } tracks
  } to play. { $together }

# { $count } is a whole number of tracks. { $room } is a room name.
cli-queue-to-load = { $count ->
    [one] 1 track
   *[other] { $count } tracks
  } for the queue in { $room }

# n, p and q are keys the person types: keep them. Ctrl-C is a key combination: keep it.
cli-list-help = Type n and Enter for the next track, p for the previous one, q to stop. Ctrl-C stops it too. Keep this window open while it plays.

# n, p and q are keys the person types: keep them.
cli-list-help-short = Type n for the next track, p for the previous one, q to stop.

# q is a key the person types: keep it.
cli-queue-help = Type q and Enter to stop sharing your songs. Skip tracks in the Sonos app.

# --yes and -y are options: keep them as they are.
cli-needs-yes = This needs a yes, and there is no one here to ask. Add --yes (or -y). sonostune doesn't read answers from a pipe.

# Said after what the command would do. --json, --yes and -y are options: keep them as they are.
cli-json-needs-yes = sonostune doesn't ask questions with --json, so nothing was changed. To go on, add --yes (or -y).

# { $command } is a command to type. Keep it exactly as it is.
cli-say-what = say what? Add some words, for example: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-say-failed = The voice on this computer couldn't turn that text into speech. Try shorter words, or record the message as an audio file and play it with: { $command }

cli-no-temp-folder = couldn't make a temporary folder

# --yes is an option: keep it as it is.
cli-ask-first = Measuring plays loud noise, and nobody is here to say that is fine. Add --yes to say it is, then try again.

cli-listening-3 = listening for 3 seconds (nothing plays)

cli-no-saved-measurements = there are no saved measurements yet

# --secs is an option: keep it. { $min } and { $max } are numbers.
cli-bad-secs = --secs takes { $min } to { $max } seconds. Pick a number in that range, then try again.

# --pairs is an option: keep it. { $min } and { $max } are numbers.
cli-bad-pairs = --pairs takes { $min } to { $max } (the result needs at least { $min } to check itself). Pick a number in that range, then try again.

# --force is an option: keep it.
cli-measure-force = (to measure anyway, add --force)

# Said on two lines. { $secs } and { $noise } are numbers of seconds. { $room } is a room name. { $vol } is a volume.
cli-measure-intro = This listens to the quiet room for { $secs } seconds, then plays pink noise (a steady hiss) through
    { $room } for about { $noise } seconds at volume { $vol }.

# { $kind } is a key the program picks: switch or levels. Keep the keys. { $name } is the name of a setting. { $first } and { $second } are the two values it is switched between.
cli-measure-switching = { $kind ->
    [levels] While it plays, { $name } is switched between { $first } and { $second }, and this computer's microphone listens.
   *[switch] While it plays, { $name } is switched on and off, and this computer's microphone listens.
  }

# { $room } is a room name. { $names } is a list of room names.
cli-measure-grouped = { $room } is grouped with { $names }. It leaves the group for the measurement and joins back at the end, also if you stop it. If it led the group, the other rooms join it again, but the music they played may not come back.

# { $name } is the name of the setting the measurement switches.
cli-measure-restores = The volume, { $name } and the source are put back at the end. Put the computer where you sit and keep the room quiet.

# Ctrl-C is a key combination: keep it. A space is added after it.
cli-measure-enter = Press Enter to start, or Ctrl-C to cancel:

# { $command } is a command to type. Keep it exactly as it is.
cli-measure-join-menu = Use the join menu in the window or { $command } to put the rooms back together.

# { $room } is a room name. { $how } is a whole sentence saying how to join it again.
cli-measure-out-of-group = { $room } may still be out of its group. { $how }

cli-measure-stopping = stopping and putting your settings back, one moment

# Ctrl-C is a key combination: keep it.
cli-measure-waiting = still putting your settings back. Press Ctrl-C once more to quit without that.

cli-measure-quitting = quitting without putting the settings back

# { $why } is the reason from the computer.
cli-measure-no-ctrlc = Couldn't set up Ctrl-C, so the measurement couldn't promise to put the speaker back, and didn't start ({ $why }). Try again, or use the window.

# { $why } is the reason from the computer.
cli-auto-no-ctrlc = Couldn't set up Ctrl-C, so automatic profiles couldn't promise to put the sound back, and didn't start ({ $why }). Try again, or use the window.

cli-auto-stopping = stopping and putting the sound back, one moment

# Ctrl-C is a key combination: keep it.
cli-auto-waiting = still putting the sound back. Press Ctrl-C once more to quit without that.

cli-auto-quitting = quitting without putting the sound back

# { $command } is a command to type. Keep it exactly as it is.
cli-auto-none = No rules yet. Add one, for example: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-auto-none-run = There are no rules yet. Add one first, for example: { $command }

# { $run } and { $remove } are commands to type. Keep them exactly as they are.
cli-auto-list-footer = The first rule that fits wins. Run { $run } to use them. Remove one with { $remove }.

# { $room } is a room name.
cli-auto-header = Automatic profiles for { $room }. The rules, first to last:

# Ctrl-C is a key combination: keep it.
cli-auto-intro = Each switch is printed here. Ctrl-C stops it and puts the sound back as it was before the first switch.

# { $setting } is the fixed word for a setting, for example sub. { $value } is its value, for example on or 4. Neither changes with the language.
cli-get-value = { $setting } is { $value }

# { $setting } is the fixed word for a setting, for example sub.
cli-get-unknown = { $setting }: the speaker doesn't say

# { $said } is a whole sentence. { $command } is a command to type. Keep it exactly as it is.
cli-undo-hint = { $said }   ({ $command } puts it back)

# A short label on the left of the lines of the status and now screens. { $name } is a key the program picks: volume, bass, treble, sub, surround, height, surrounds, music-mode, music-surround, delay, crossover, left-rear, right-rear, loudness, night, speech, light, lock, trueplay, tv-input, playing, source, title, artist, album, time, state, controls or art. Keep the keys and translate only the text after them. Keep each label under 10 characters if you can.
cli-label = { $name ->
    [surrounds] surrounds
    [music-mode] music at back
    [music-surround] music level
    [delay] TV delay
    [crossover] crossover
    [left-rear] left rear
    [right-rear] right rear
    [volume] volume
    [bass] bass
    [treble] treble
    [sub] sub
    [surround] surround
    [height] height
    [loudness] loudness
    [night] night
    [speech] speech
    [light] light
    [lock] lock
    [trueplay] trueplay
    [tv-input] tv input
    [playing] playing
    [source] source
    [title] title
    [artist] artist
    [album] album
    [time] time
    [state] state
    [battery] battery
    [controls] controls
   *[art] art
  }

# Shown after the volume when the speaker is muted.
cli-muted = (muted)

# Shown as what is playing when nothing is.
cli-nothing = nothing

# Shown after what is playing. { $state } is a key the program picks: paused, stopped or transitioning. Keep the keys and translate only the text after them. { $raw } is the speaker's own word for any other state.
cli-transport = { $state ->
    [paused] (paused)
    [stopped] (stopped)
    [transitioning] (transitioning)
   *[other] ({ $raw })
  }

# Shown after "state" on the now screen. { $state } is a key the program picks: playing, paused, stopped or starting. Keep the keys and translate only the text after them.
cli-play-state = { $state ->
    [playing] playing
    [paused] paused
    [stopped] stopped
   *[starting] starting
  }

# Shown after "controls" on the now screen when no button works.
cli-no-controls = none for this source

# The title of the compare screen. Said in capital letters.
cli-compare-title = WHAT CHANGED BETWEEN TWO MEASUREMENTS

# { $when } is a number from the measurement file.
cli-compare-unnamed = measurement { $when }

# { $name } is a file name. Keep the spaces so the lines line up.
cli-compare-before = before  { $name }

# { $name } is a file name. Keep the spaces so the lines line up.
cli-compare-after = after   { $name }

# Said after a band that got louder.
cli-compare-louder = louder

# Said after a band that got quieter.
cli-compare-quieter = quieter

# { $db } is a number of decibels.
cli-compare-wobble = (wobble ±{ $db })

# { $before } and { $after } are volumes.
cli-compare-volumes = They were measured at volume { $before } and { $after }.

# { $command } is a command to type. Keep it exactly as it is.
cli-compare-explain = Run { $command } for what the numbers mean.

# The title of the chart. Said in capital letters.
cli-curve-title = WHAT TRUEPLAY CHANGED IN YOUR ROOM

# The title of the chart for a setting other than Trueplay. { $kind } is a key the program picks: switch or levels. Keep the keys. { $name } is the name of a setting. { $first } and { $second } are the two values.
cli-curve-title-change = { $kind ->
    [levels] What { $name } at { $second } instead of { $first } changed in your room
   *[switch] What switching { $name } on changed in your room
  }

# { $db } is a number of decibels. The signs ◀ │ ▶ and ~ are drawn in the chart: keep them.
cli-curve-legend = cut ◀ │ ▶ boost, up to { $db } dB, ~ means within the measurement's own noise

# Said after a band the microphone barely heard.
cli-curve-quiet = too quiet to tell

# { $changed } and { $total } are numbers of bands. { $db } is a number of decibels.
cli-curve-summary = { $changed } of { $total } bands changed by more than the measurement's own noise (±{ $db } dB, from playing the same setting twice)
# { $changed } and { $total } are numbers of bands. { $db } is a number of decibels. Said instead of the line above when too few bands moved to rule out luck.
cli-curve-summary-chance = No clear change: { $changed } of { $total } bands moved by more than the measurement's own noise (±{ $db } dB), which is too few to rule out chance. Measure again: if the same bands move again, the change is real.

# { $db } is a number of decibels with a sign.
cli-curve-overall = overall level change { $db } dB

cli-curve-overall-note = (left out of the chart so you see the shape)

# { $pairs } is a number of pairs. { $secs } is a number of seconds. { $vol } is a volume. { $mic } is the name of the microphone. { $rate } is a number of hertz.
cli-curve-run = { $pairs ->
    [one] 1 pair
   *[other] { $pairs } pairs
  } of { $secs } s at volume { $vol }, microphone: { $mic } at { $rate } Hz

# { $file } is a path.
cli-curve-numbers = the numbers: { $file }

# Shown as the Trueplay state on the status screen when the room has no tuning.
cli-not-tuned = not tuned

## More short texts for the use cases and adapters

# { $room } is a room name.
playback-paused = paused { $room }

# { $room } is a room name.
playback-resumed = playing on { $room }

# { $room } is a room name.
playback-next = next track on { $room }

# { $room } is a room name.
playback-previous = previous track on { $room }

# { $time } is a time, for example 1:23. { $room } is a room name.
playback-seeked = jumped to { $time } on { $room }

# { $said } is a short answer without a full stop. { $room } is a room name.
playback-with-leader = { $said }. { $room } plays together with it.

# { $room } is a room name.
playmode-shuffle-on = shuffle is on in { $room }

# { $room } is a room name.
playmode-shuffle-off = shuffle is off in { $room }

# { $repeat } is a key the program picks: off, all or one. Keep the keys and translate only the text after them. { $room } is a room name.
playmode-repeat = { $repeat ->
    [off] repeat is off
    [all] repeat is on for the whole queue
   *[one] repeat is on for the same track
  } in { $room }

# { $room } is a room name.
playmode-crossfade-on = crossfade is on in { $room }

# { $room } is a room name.
playmode-crossfade-off = crossfade is off in { $room }

# { $source } is a key the program picks: tv, line-in, radio, file, stream or spotify. Keep the keys and translate only the text after them.
playmode-not-here = { $source ->
    [tv] The TV input
    [line-in] The line-in
    [radio] Radio
    [file] A file from this computer
    [stream] An internet stream
   *[spotify] Spotify
  } has no queue, so it has no shuffle, repeat or crossfade. Start something from the queue (a playlist or an album), then try again.

# { $command } is a command to type. Keep it exactly as it is.
playmode-no-queue = There is nothing in the queue to shuffle or repeat. Put songs in the queue first (run { $command } to see it), then try again.

playmode-following = This room plays what another room plays, and that room didn't answer. Check that it is on and on your network, then try again.

# { $word } is the speaker's own name for its play mode. Keep it exactly as it is.
playmode-odd = The speaker is in a play mode sonostune doesn't know ({ $word }), so it leaves shuffle and repeat alone. Change them in the Sonos app instead.

playmode-refused = The speaker said no. Shuffle, repeat and crossfade only work while the speaker's own queue plays. Start a playlist or an album from the queue, then try again.

playmode-stuck = The speaker said yes but nothing changed. Check the Sonos app, then try again.

# { $word } is what was typed after the command, { $command } is the command to type again. Keep { $command } as it is.
playmode-bad-switch = Couldn't read "{ $word }". Type on or off, for example: { $command } on
# { $word } is what was typed after the command, { $command } is the command to type again. Keep { $command } as it is.
playmode-bad-repeat = Couldn't read "{ $word }". Type off, all or one, for example: { $command } all

# { $room } is a room name.
playmode-not-back = { $room } is back on its queue, but shuffle, repeat or crossfade may not be as they were. Check them and set them again.

# Said after a move that failed or was not confirmed, when the play modes could not be put back or checked.
playmode-move-check = Shuffle, repeat or crossfade may have changed during the move. Check them once you know which room has the music and the rooms are right, and change what is wrong.

playmode-recover-check = Shuffle, repeat and crossfade may be different from before. Check them and set them again.

events-closed = closed while subscribing

events-no-id = the speaker gave no subscription id

events-slow = the speaker took too long to answer

speaker-not-in-layout = this speaker is not in the room layout

speaker-other-not-in-layout = that speaker is not in the room layout

# The name shown for a folder or song that has no name.
server-no-name = (no name)

file-too-many-headers = too many headers

# { $why } is the reason from the computer.
mic-error = microphone error: { $why }

## Check my system

# The report from "Check my system". It is shown to the person first and copied only when they choose. { $version } is the version of sonostune and { $system } is the kind of computer, for example macos, windows or linux.
check-intro = This report was made by sonostune { $version } on { $system }. It leaves out account details, serial numbers, hardware ids and the last part of every network address.
# { $count } is how many rooms were found. A home theatre or a stereo pair is one room. Keep the keys one and other.
check-count-rooms = { $count ->
    [one] We see one room.
   *[other] We see { $count } rooms.
  }
# Said after check-count-rooms when the rooms have more speakers than there are rooms. { $units } is how many speakers they have, always 2 or more, and { $rooms } how many rooms. Keep the keys one and other.
check-count-units = { $rooms ->
    [one] It has { $units } speakers.
   *[other] Together they have { $units } speakers.
  }
# { $count } is how many speakers answered the search but would not describe themselves. Keep the keys one and other.
check-count-unread = { $count ->
    [one] We could not read one speaker.
   *[other] We could not read { $count } speakers.
  }
check-none-seen = We see no speakers.
# The line over each room. { $number } is its place in the list and { $room } its name.
check-speaker-named = Room { $number }: { $room }
# The same for a speaker that answered the search but would not describe itself, so it has no room name.
check-speaker-unnamed = Speaker { $number }, which we could not read
# { $model } is the speaker's model, for example Sonos Arc.
check-model = Model: { $model }
# { $software } is the speaker's software version.
check-software = Software version: { $software }
# { $address } is the speaker's network address with its last part hidden, for example 192.168.1.x.
check-address = Address: { $address }
# Put in the place of an address or an id that is left out of the report.
check-address-hidden = (hidden)
check-id-hidden = (hidden)
check-control-yes = Takes commands: yes.
check-control-upnp-off = Takes commands: no. Its UPnP setting is off, so it turns every command away. The troubleshooting page says what that setting is and where to switch it on: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
check-control-no = Takes commands: no. It did not answer. Check that it is on and on the same network as this computer, then run the check again.
check-reach-yes = Can send to this computer: yes. Live updates and notices can get through.
check-reach-no = Can send to this computer: no. A firewall on this computer may be blocking it. Allow sonostune in your firewall, then run the check again.
check-reach-failed = Can send to this computer: we could not check. Run the check again.
check-reach-not-checked = Can send to this computer: not checked, because it does not take commands.
# Connection of a speaker. { $signal } is a fixed key: good, fair or weak. Keep the keys.
check-connection-wifi-signal = { $signal ->
    [good] Connection: Wi-Fi. The signal is good.
    [fair] Connection: Wi-Fi. The signal is fair.
   *[weak] Connection: Wi-Fi. The signal is weak. Moving the speaker or the router closer together may help.
  }
check-connection-wifi = Connection: Wi-Fi.
check-connection-cable = Connection: network cable.
# Said of the left speaker of a stereo pair when the other speaker is connected in a different way. { $this } is a fixed key for how this speaker is connected: wifi or cable. Keep the keys.
check-pair-differs = { $this ->
    [wifi] The other speaker of this pair is on a network cable and this one is on Wi-Fi. If the sound drops out, put both on the same kind of connection.
   *[cable] The other speaker of this pair is on Wi-Fi and this one is on a network cable. If the sound drops out, put both on the same kind of connection.
  }
# The setup is the rooms, stereo pairs, surround speakers and subs.
check-setup-first = We have kept a note of your rooms, pairs, subs and surround speakers. The next check says if they change.
# { $when } is a date and time, for example 2026-12-09 19:30:00. It is the last time the setup was as it was before.
check-setup-changed = Your setup has changed. It was last as before on { $when }. This is what is different:
# { $room } is a room name. Each of the next messages is one list item.
check-setup-room-gone = { $room } is not there any more. Check that it is on and connected to your network.
check-setup-room-new = { $room } is new.
# Names a room when two rooms have the same name and sit on one network. { $room } is the room's name, { $last } the last number of its address.
check-setup-room-ending = { $room } (address ending in { $last })
# Names a room that is gone when another room has the same name. { $room } is the room's name, { $address } the address it had when it was last seen.
check-setup-room-last-known = { $room } (last known address { $address })
check-setup-pair-gone = The stereo pair in { $room } has come apart. Check both speakers, and put them together again in the Sonos app.
check-setup-pair-new = { $room } is now a stereo pair.
check-setup-surrounds-gone = The surround speakers of { $room } are gone. Check that they are plugged in and on.
check-setup-surrounds-new = { $room } has surround speakers now. If you saved a Trueplay tuning for it before, run Trueplay again in the Sonos app, because the old one may not fit with them.
check-setup-sub-gone = The sub of { $room } is gone. Check that it is plugged in and on.
check-setup-sub-new = { $room } has a sub now.
# { $rooms } is the names of the rooms whose UPnP setting is off, for example "Den and Attic".
check-setup-upnp-off = We did not compare your setup, because the UPnP setting of { $rooms } is off. Switch it on in the Sonos app and run the check again. The troubleshooting page says where: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
check-setup-not-compared = We did not compare your setup with the last check, because a speaker did not answer. Run the check again when every speaker is on.
# { $why } is the reason, a whole sentence that says what to do.
check-setup-not-kept = We could not keep a note of your setup for the next check. { $why }

check-pair-stereo = Part of a stereo pair.
check-pair-sub = Has a sub.
check-pair-surrounds = Has surround speakers.
# { $rooms } is the names of the other rooms in the same group, for example "Kitchen and Den".
check-pair-group = Plays together with { $rooms }.
# { $job } is a key the program picks: front, front-left, front-right, left-rear, right-rear, rears, sub, pair-left, pair-right or unknown. Keep the keys and translate only the text after them. Each is a label for one speaker's job in its room, shown before a colon. "front" is a speaker that plays both the left and the right of the front, such as a soundbar. "unknown" is a job we have no name for.
layout-job = { $job ->
    [front] Front speaker, left and right
    [front-left] Front speaker, left only
    [front-right] Front speaker, right only
    [left-rear] Left rear speaker
    [right-rear] Right rear speaker
    [rears] Rear speakers, left and right
    [sub] Sub
    [pair-left] Left speaker of the pair
    [pair-right] Right speaker of the pair
   *[unknown] A job sonostune doesn't know
  }
# Heading over the list of speakers in a room, in the system check. Each speaker follows on its own line.
check-layout-heading = What each speaker does in this room:
# { $title } is a label for one speaker's job. { $model } is the speaker's model name, for example "Sonos Sub".
check-layout-seat = { $title }: { $model }
# { $title } is a label for one speaker's job. Said when the speaker did not tell its model.
check-layout-no-model = { $title }: a Sonos speaker
# { $title } is a label for one speaker's job. Said when the room's own map names this speaker but the room's layout does not list it. Something about the room changed, or the speaker was taken out of it.
check-layout-missing = { $title }: not found now. Check that it is still part of this room in the Sonos app, then run the check again.
# { $title } is a label for one speaker's job. Said when the room's layout lists this speaker with an address but it does not answer there. It may be off, unplugged or out of reach.
check-layout-silent = { $title }: it does not answer. Check that it is plugged in and on the same network, then run the check again.
# Said when the room's layout could not be read from the network at that moment. Nothing is known about the speakers of the room.
check-layout-not-read = What each speaker does in this room could not be read just now, so nothing is said about it. Run the check again in a minute.
# Said when the speaker's list of who plays what could not be understood.
check-layout-unreadable = What each speaker does in this room could not be read. Run the check again in a minute. If it stays like this, copy this report into your question for help.
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made, for example 2026-12-09 19:30:00. Said before the list of what is different from the backup.
check-layout-compared = Compared with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }:
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made. Said when a room with more than one speaker matches the backup.
check-layout-same = The speakers do the same jobs as in { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }.
# The same as the message above, for a speaker that is alone in its room. { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them.
check-layout-same-alone = This speaker does the same job as in { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }.
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made. Said when the backup could not be read. { $command } is a command to type: keep it exactly as it is.
check-backup-unreadable = We did not compare your speakers with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because it could not be read. It may be damaged, or made by a newer sonostune. Make a new backup with { $command }, then run the check again.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when no speaker was found or none answered, so nothing was compared.
check-backup-no-answer = We did not compare your speakers with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because no speaker answered. Check that your speakers are on and on the same network as this computer, then run the check again.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when speakers were found but none takes commands (for example their UPnP setting is off). The advice for each speaker is in the report above this line.
check-backup-no-commands = We did not compare your speakers with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because none of the speakers we found takes commands. Follow the advice above for each speaker, then run the check again.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when none of the rooms the check sees is in the backup.
check-backup-no-rooms = We did not compare your speakers with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because none of the rooms we see now is in it. Check that it is the backup of this house.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when the backup does not say who plays which job. { $command } is a command to type: keep it exactly as it is.
check-backup-no-layout = We did not compare your speakers with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because it does not say which speaker does which job. Make a new backup with { $command }, and the next check can compare.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker that takes no commands when the other rooms were compared with the backup. The advice for the speaker is above this line.
check-room-not-compared = This speaker was not compared with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because it takes no commands. Follow the advice above, then run the check again.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker that answers when other rooms were compared but the backup does not say who plays which job in this room. { $command } is a command to type: keep it exactly as it is.
check-room-no-layout = This speaker was not compared with { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, because the backup does not say which speaker does which job in this room. Make a new backup with { $command }, and the next check can compare.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker when other rooms were compared but this speaker's room is not in the backup at all. { $command } is a command to type: keep it exactly as it is.
check-room-not-in-backup = The room of this speaker is not in { $known ->
    [both] your backup { $file } from { $when }
    [file] your backup { $file }
    [when] your backup from { $when }
   *[none] your backup
  }, so there was nothing to compare it with. To include this room next time, make a new backup with { $command }.
# { $title } is a label for one speaker's job. Said about a speaker that is in the backup but is not part of the room's layout now.
layout-diff-gone = { $title }: it was part of this room in the backup. It is not part of it now. Check first that it is plugged in and on. If you did not take it out on purpose, add it to the room again in the Sonos app.
# { $title } is a label for one speaker's job. Said about a speaker that is part of the room now but was not in the backup.
layout-diff-added = { $title }: this speaker was not part of this room in the backup.
# { $kind } is a key the program picks: rears, pair, front or other. Keep the keys and translate only the text after them. Said when two speakers traded jobs since the backup.
layout-diff-swapped = { $kind ->
    [rears] The left and the right rear speaker have swapped places since the backup.
    [pair] The left and the right speaker of the pair have swapped places since the backup.
    [front] The left and the right front speaker have swapped places since the backup.
   *[other] Two speakers have swapped jobs since the backup.
  } If that is not what you want, swap them back in the Sonos app.
# { $was } and { $now } are labels for one speaker's job, before and now.
layout-diff-changed = A speaker that was "{ $was }" in the backup is now "{ $now }".
check-file-server = Playing a file from this computer was not tried, because that makes a sound on the speaker. To try it on the command line, run { $command } when you are ready for the noise.
check-tried-heading = What we tried:
check-tried-search = We asked every device on the network which ones are Sonos speakers, and listened for 3 seconds.
# { $count } is how many network connections of this computer we asked from. { $sources } is their addresses with the last part hidden. Keep the keys one and other.
check-tried-sources = { $count ->
    [one] We asked from { $count } network connection on this computer: { $sources }.
   *[other] We asked from { $count } network connections on this computer: { $sources }.
  }
check-tried-sources-unknown = We could not read the list of network connections on this computer, so we asked from the ones the system picked.
check-tried-failed = The search could not start on this computer. Check that sonostune is allowed to use the network, then run the check again.
check-tried-nothing-answered = No Sonos speaker answered.
# { $count } is how many Sonos speakers answered the search but could not be used. Keep the keys one and other.
check-tried-answered = { $count ->
    [one] One Sonos speaker answered, but we could not use it.
   *[other] { $count } Sonos speakers answered, but we could not use them.
  }
check-vpn = A VPN may be on. A VPN keeps this computer apart from the speakers. Turn it off and run the check again.
check-hints-heading = What to check:
# The five hints that follow are list items. The part { "  * " } is a bullet with two spaces before it: keep it at the start.
check-hint-on = { "  * " }Is the speaker plugged in and on?
check-hint-network = { "  * " }Is this computer on the same Wi-Fi or cable network as the speaker? A guest network or a VPN keeps them apart.
check-hint-mac = { "  * " }On a Mac, does sonostune have permission to look around your network? This is a privacy setting: System Settings > Privacy & Security > Local Network (or allow the terminal app you started it from).
check-hint-firewall = { "  * " }Is a firewall in the way? On Windows, choose Allow when Windows asks, or allow sonostune under Windows Security > Firewall & network protection > Allow an app through firewall. On Linux, allow traffic from your home network in your firewall.
# { $command } is a command to type. Keep it exactly as it is.
check-hint-address = { "  * " }Or give the speaker's address, for example 192.168.1.20. The Sonos app shows it under Settings > System > About My System. In a terminal, run { $command }. In the window, choose "back" and type the address in the box under the problem.

# The title of the window page that shows the report.
window-check-title = Check my system
window-check-working = Looking at your speakers. This takes a few seconds.
window-check-hint = This is what would be copied. Nothing leaves this computer until you choose "copy report".
window-check-copy = copy report
# The button under the stats for nerds, and what is said when the clipboard did not take them. The report above them has a copy button of its own.
window-check-nerds-copy = copy stats
window-check-nerds-not-copied = The stats could not be copied. Tap "copy stats" to try again.
window-check-copied = Copied. Paste it where you are asking for help.
window-check-back = back
window-check-open = check my system
window-check-open-tip = See what sonostune can find, and copy a report to ask for help.
# Shown when the check could not finish, for example because its thread stopped.
window-check-failed = The check did not finish. Choose "back", then try "check my system" again.

# { $command } is a command to type. Keep it exactly as it is.
cli-check-tip = Not sure what is wrong? Run { $command } to see what we tried. It makes a report you can copy, with no account details or full addresses in it.
cli-check-working = Looking at your speakers. This takes a few seconds.

## The phone's widget and quick settings tile (android/src/bridge.rs)

# Said when the widget or the tile is used before a room was ever picked in the app.
widget-no-speaker = No room picked yet. Open sonostune once and pick a room, then try again.

# The widget sent a command this version doesn't know. A bug, so the advice is to update.
widget-unknown-command = The widget asked for something sonostune doesn't know. Update sonostune and try again.

# { $name } is the name of a setting, for example "volume".
control-cant-toggle = { $name } has no on and off switch to flip.

# { $room } is the name of the room the app kept as the last one used.
widget-room-changed = The speaker that answers where { $room } used to be is another room now. Open sonostune and pick your room again.

# Said when the widget or the tile pressed Play but the room was already playing, so nothing was sent.
widget-already-playing = It is already playing, so nothing was sent.

# Said when the widget or the tile pressed Pause but the room was not playing, so nothing was sent.
widget-not-playing = It is not playing, so nothing was paused.

# { $limit } is the level, 1 to 100, that the person set as the most the phone's volume keys may reach.
widget-at-limit = The volume is at the limit you set for the volume keys ({ $limit }). Raise the limit or switch it off in the sonostune app to go louder.

# { $name } is the name of a setting, for example "night sound". Said when a widget button would switch it on but it is on already.
widget-already-on = { $name } is already on, so nothing was changed.

# { $name } is the name of a setting, for example "night sound". Said when a widget button would switch it off but it is off already.
widget-already-off = { $name } is already off, so nothing was changed.

# Said when a room plays together with another, a button needs the state of the room that leads, and that room didn't answer. Nothing was sent.
playback-leader-unreadable = Couldn't read the room that leads the group, so nothing was sent. Check that it is on and on the same Wi-Fi, then try again.

## Use cases: clock rules with the app closed (src/app/clock.rs, #88)

clock-nothing = Nothing to do for the clock rules right now.
clock-past = That rule's time is over, so nothing was changed.
clock-away = Couldn't reach the speaker, so a clock rule did not run. It is kept. Open sonostune at home to apply it now or skip it.
# Said to the phone app when it asks for a minute of the day that does not exist. This should not happen in practice.
clock-bad-minute = That is not a time of day. Open sonostune again and try again.
clock-busy = Another sonostune is using this room, so a clock rule did not run. It is kept. Open sonostune to apply it now or skip it.
# { $why } is the reason.
clock-cant-keep = We couldn't keep a note of this: { $why } Free some space on the phone, then open sonostune.
clock-cant-read = Couldn't read what the clock rules did: { $why } Nothing was changed.
clock-skipped = Skipped. That rule runs again at its next time.
# { $time } is a time like 21:00. { $rule } is a rule in words.
clock-missed-away = At { $time } the speaker was out of reach, so this did not run: { $rule }
clock-missed-busy = At { $time } another sonostune was using the room, so this did not run: { $rule }

## The window: clock rules on a phone

window-clock-title = Clock rules
window-clock-where = Clock rules run by themselves while the phone is at home, even with the app closed. Sonostune running on a computer or as the background service is the other way.
window-clock-only = Only rules with a time and no source (any) run with the app closed. Rules for the TV or music need the app open, or a computer.
window-clock-exact = The phone runs them on the minute.
window-clock-late = "Alarms & reminders" is off for sonostune, so a rule can run up to an hour late. Switch it on in the phone's settings to run them on the minute.
window-clock-none = No clock rules yet. Add one below.
window-clock-add = add clock rule
window-clock-add-tip = Switches to the profile between the two times, every day, and puts the sound back at the end.
window-clock-need-times = Fill in both times, like 21:00 and 23:00.
window-clock-missed = Missed while the phone was away
window-clock-apply-now = apply now
window-clock-skip = skip
window-clock-over = Its time is over.
window-clock-dismiss = got it

# The one room of the demo, a made-up speaker.
demo-room-name = Demo room
# Said at the top of every command in the demo (sonostune --demo).
demo-banner = DEMO: a made-up speaker. Nothing is sent to a real speaker and nothing is saved.
# Said when something in the demo tries to reach the network.
demo-no-network = The demo never uses the network. Close it and start sonostune without --demo to use your speaker.
# { $name } is a setting, for example "sub".
demo-not-on-this-speaker = The demo speaker has no { $name }, like some real ones. Try another setting.
demo-no-sound = The demo plays no sound. Start sonostune without --demo to play on your speaker.
demo-one-room = The demo has only one room, so there is nothing to group.
# { $command } is a command to type, for example "sonostune --demo status".
demo-not-here = That is not in the demo. Try { $command }. Start sonostune without --demo for everything else.
# Said under the made-up result of "sonostune --demo measure".
demo-measure-note = This result is made up. Nothing played and no microphone was used. A real measurement on your speaker looks like this, with your own numbers.
# The heading of the made-up result in the demo.
demo-measure-title = A MADE-UP MEASUREMENT (DEMO)

# The name of the microphone in the made-up result of the demo.
demo-mic-name = Demo microphone

# Said when an alarm of the demo can't be found.
demo-no-alarm = That alarm is not in the demo any more. Look at the list again.

# Said in the window while the demo makes up a measurement.
demo-measure-working = Making up a measurement. Nothing plays and nothing listens.

# Said when the demo's made-up measurement is stopped.
demo-measure-stopped = Stopped. Nothing was played. Press the button again to see the made-up result.

# Said in the demo when a test without a change is asked for: the demo plays and listens to nothing.
demo-no-null-test = The demo plays no noise and has no microphone, so a test without a change has nothing to show. Use it on your own speaker.

# Shown at the top of every screen of the demo window.
window-demo-banner = DEMO: a made-up speaker. Nothing is searched or sent, and nothing is saved. Close the window to leave the demo.
# Said on the "no speaker found" screen, above the button that starts the demo.
window-try-demo-intro = No speaker yet? You can look around on a made-up one first.
# The button on the "no speaker found" screen that starts the demo.
window-try-demo = try it without a speaker
# What the button says when the pointer rests on it.
window-try-demo-tip = Opens the window on a made-up speaker. Nothing is searched or sent, and nothing is saved. Close the window to leave the demo.

# Said in the demo when there is nothing in the queue to play, or the TV is the source.
demo-nothing-queued = There is nothing queued to do that with. Press play on a song in the queue, or switch to the queue first.

# Said in the demo when the queue changed since the window last looked.
demo-queue-changed = The queue changed in the meantime. Look at the list again, then try once more.

# Said in the demo when a track number is not in the queue.
demo-no-such-track = That song is not in the queue. Look at the list again, then try once more.

# Said in the demo when --room was given: the demo has one room.
demo-room-ignored = The demo has one room, so --room is ignored.

# Watch for speakers that drop off (sonostune check --watch).
# { $count } is how many speakers. { $every } is how many seconds between looks. { $zone } is the time zone as an offset from UTC, for example UTC+01:00.
dropoff-start = { $count ->
    [one] Watching one speaker. It is asked every { $every } seconds. Nothing changes and nothing plays. Press Ctrl-C to stop and see the summary. Press it twice to quit without the summary. Times are local, { $zone }.
   *[other] Watching { $count } speakers. Each is asked every { $every } seconds. Nothing changes and nothing plays. Press Ctrl-C to stop and see the summary. Press it twice to quit without the summary. Times are local, { $zone }.
  }
# { $command } is a command to type. Keep it exactly as it is.
dropoff-none = No speaker answered, so there is nothing to watch. Make sure the speakers are on and on the same network as this computer, then try again. To see what we tried, run { $command }.
# Said when Ctrl-C can't be caught. { $why } is the reason.
dropoff-no-ctrlc = Could not set up Ctrl-C to stop the watch ({ $why }). Nothing was started. Try again from a new terminal window.
# The name of a speaker that did not give one.
dropoff-unnamed = A speaker
# { $count } is a whole number.
dropoff-hours = { $count ->
    [one] { $count } hour
   *[other] { $count } hours
  }
dropoff-minutes = { $count ->
    [one] { $count } minute
   *[other] { $count } minutes
  }
dropoff-seconds = { $count ->
    [one] { $count } second
   *[other] { $count } seconds
  }
# { $room } is a room name. { $time } is a date and time. { $link } is a key the program picks: wifi, cable or unknown. Keep the keys.
dropoff-gone = { $link ->
    [wifi] { $room } stopped answering at { $time }. It is on Wi-Fi.
    [cable] { $room } stopped answering at { $time }. It is on a cable.
   *[unknown] { $room } stopped answering at { $time }.
  }
# { $from } and { $to } are dates and times. { $length } is how long, for example 3 minutes 30 seconds.
dropoff-back = { $link ->
    [wifi] { $room } is back at { $to }. It was gone from { $from }, for { $length }. It is on Wi-Fi.
    [cable] { $room } is back at { $to }. It was gone from { $from }, for { $length }. It is on a cable.
   *[unknown] { $room } is back at { $to }. It was gone from { $from }, for { $length }.
  }
# { $version } is the sonostune version and { $system } the operating system.
dropoff-intro = This summary was made by sonostune { $version } on { $system }. It has no account details, serial numbers, hardware ids or network addresses in it.
dropoff-span = { $count ->
    [one] Watched one speaker from { $from } to { $to } ({ $length }), asking every { $every } seconds:
   *[other] Watched { $count } speakers from { $from } to { $to } ({ $length }), asking every { $every } seconds:
  }
dropoff-quiet = Every speaker answered the whole time.
dropoff-gaps = { $count ->
    [one] One speaker stopped answering once:
   *[other] A speaker stopped answering { $count } times:
  }
dropoff-gap = { $link ->
    [wifi] { $room }: gone from { $from } to { $to } ({ $length }), on Wi-Fi.
    [cable] { $room }: gone from { $from } to { $to } ({ $length }), on a cable.
   *[unknown] { $room }: gone from { $from } to { $to } ({ $length }).
  }
dropoff-gap-open = { $link ->
    [wifi] { $room }: gone since { $from } and still not answering when the watch ended ({ $length }), on Wi-Fi.
    [cable] { $room }: gone since { $from } and still not answering when the watch ended ({ $length }), on a cable.
   *[unknown] { $room }: gone since { $from } and still not answering when the watch ended ({ $length }).
  }
# This computer went to sleep or was switched off for a while. { $from } and { $to } are dates and times.
dropoff-pause = This computer was asleep or switched off from { $from } to { $to } ({ $length }). Nothing was watched then.
# { $count } is how many missed answers in a row. { $every } is how many seconds between looks.
dropoff-note = A speaker only counts as gone after it misses { $count } answers in a row, and the times are good to about { $every } seconds. Times are the clock on this computer.
# { $count } is how many speakers. { $list } is their addresses with the last part hidden, for example 192.168.1.x.
dropoff-not-watched = { $count ->
    [one] One speaker answered the search but not our question, so it is not watched: { $list }. Run the watch again when it is back.
   *[other] { $count } speakers answered the search but not our question, so they are not watched: { $list }. Run the watch again when they are back.
  }
# Added to a gap when this computer went to sleep in the middle of it.
dropoff-gap-slept = (this computer slept during this gap)
# Added when every watched speaker was gone at the same time.
dropoff-together = Every speaker was gone at the same time. That points to this computer or the router, not to the speakers.

## Sharing a profile as a text (src/domain/share.rs, src/app/share.rs)

share-not-ours = That text isn't a sonostune profile. Copy the whole text that starts with sonostune1: and try again.
share-newer = That profile was made by a newer sonostune. Update sonostune, then try again.
share-too-long = That text is too long to be a profile. Copy just the profile text, from sonostune1: to the end, and try again.
share-damaged = That profile text is damaged or cut short. Ask for it again and copy all of it, then try again.
share-empty = That profile has no sound settings in it. Ask for a new copy and try again.
# { $name } is the name of a profile.
share-nothing-to-share = There is nothing in '{ $name }' to share.
share-needs-name = That profile has no name sonostune can use. Give it one and import it again (with --name on the command line, or the name box in the window).
share-name-taken = You already have a profile called '{ $name }'. Import it again under another name (with --name on the command line, or the name box in the window).
# { $command } is the command that applies the profile.
share-imported = Saved '{ $name }'. It sets { $sets }. Apply it with: { $command }
# { $sets } is a list like "bass 2, sub 4". { $skipped } is a list of settings this room doesn't have (the same kind of list). { $command } is the command that applies the profile.
share-imported-skipped = Saved '{ $name }'. It sets { $sets }. Left out, because this room doesn't have them: { $skipped }. Apply it with: { $command }
# { $command } is the command that applies the profile.
share-imported-unchecked = Saved '{ $name }'. It sets { $sets }. The room couldn't be checked, so it's not known what it leaves out. Settings a speaker doesn't have are skipped when you apply it. Apply it with: { $command }
# { $room } is the room that was typed. { $command } is the command that applies the profile.
share-imported-no-room = Saved '{ $name }'. It sets { $sets }. No room called { $room } was found, so nothing was checked. Check the name with: sonostune rooms. Apply it with: { $command }
share-imported-nothing = Saved '{ $name }'. This room has none of its settings, so applying it changes nothing here. Try it on a room that has them.
qr-too-long = That profile is too long to fit in a code. Send its text instead.

window-share-title = share a profile (copies its text and shows a code)
window-phone-share-title = Share a profile
window-share-tip = Copy this profile as a text you can send to someone
# { $name } is the name of a profile.
window-share-copied = Copied '{ $name }'. Paste it into a message, or into sonostune on another computer or phone.
window-share-paste-hint = paste a shared profile
window-share-name-hint = name (if you want another)
window-share-import = import
# { $name } is the name of a profile.
cli-share-qr = Scan this with the phone's camera. On a phone with the sonostune app for Android, it opens sonostune and asks before it saves '{ $name }'. Nothing changes on a speaker.
# Said when the terminal has no colours, so the code is drawn light on dark.
cli-share-qr-dark = The code is drawn for a terminal with a dark background. If yours is light, it may not scan: use a dark one, or send the text.
# { $name } is the name of a profile.
window-share-code = Scan this code with the phone's camera to save '{ $name }'. It needs the sonostune app for Android on the phone, which asks before it saves.
window-share-code-small = There is no room here to draw the code big enough for a phone to read. Make the window wider, or send the text.
# What a screen reader says for the picture of the code.
window-share-code-label = code of the shared profile, for a phone to scan

## Pausing every room, and starting them again

# { $rooms } is a list of room names, for example "Kitchen and Den".
everywhere-paused = Paused { $rooms }.

# { $rooms } is a list of room names.
everywhere-tv-left = Left alone, because a TV can't be paused: { $rooms }.

# { $rooms } is a list of room names.
everywhere-no-pause-left = Left alone, because what plays there can't be paused: { $rooms }.

# { $rooms } is a list of room names.
everywhere-resumed = Playing again on { $rooms }.

# { $rooms } is a list of room names.
everywhere-changed = Left alone because someone started or changed it since: { $rooms }.

everywhere-nothing = Nothing is playing, so there is nothing to pause.

# { $command } is a command to type.
everywhere-resume-nothing = I haven't paused anything, so there is nothing to resume. Run { $command } first.

# { $room } is a room name.
everywhere-cant-reach = Couldn't reach { $room }, so it may still be playing. Check that it is on and on the same network, then try again.

# { $room } is a room name.
everywhere-cant-reach-resume = Couldn't reach { $room } to start it again. Check that it is on and on the same network, then try again.

# { $room } is a room name. { $why } is what the speaker said, in words.
everywhere-room-failed = { $room }: { $why }

# { $room } is a room name.
everywhere-internal = Something went wrong inside sonostune while working on { $room }. Check it in the Sonos app, then try again.

# { $why } is a short reason from the computer.
everywhere-cant-remember = Paused, but couldn't keep a note of which rooms, so resume won't know them ({ $why }). Start those rooms again from the Sonos app or the window.

# { $why } is a short reason from the computer.
everywhere-cant-forget = Started again, but couldn't update the note of paused rooms ({ $why }). Running resume again is safe: rooms that already play are left alone.

everywhere-some-failed = Not every room was paused. Check the rooms named above, then run it again.

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-paused-cant-read = can't read { $file } ({ $why }). Resume can't tell which rooms were paused. Delete that file, then start those rooms from the Sonos app or the window.

window-pause-everywhere-tip = Pauses every room that is playing. Rooms that play the TV are left alone.
window-resume-everywhere-tip = Starts again the rooms that "pause everywhere" paused. A room you started or changed since is left alone.

everywhere-some-failed-resume = Not every room was started again. Check the rooms named above, then run it again.

cli-all-and-room = --all means every room, so it can't be used with --room. Leave one of them out.

## Why a speaker that plays Atmos is not getting it (src/app/atmos.rs)
## Each line is one sentence. The causes are things to check, in the order people usually find them.

atmos-why-stereo = The TV is sending plain stereo, so the speaker can't play Atmos.
atmos-why-multi-pcm = The TV is sending surround as PCM, which has no Atmos in it.
atmos-why-dolby = The TV is sending Dolby sound without Atmos.
atmos-why-dts = The TV is sending DTS, which is a different format from Atmos.
atmos-fix-stereo-tv = In the TV's sound settings, set the digital or HDMI output to Dolby, Auto or Pass-through. PCM or Stereo means plain stereo.
atmos-fix-multi-pcm-tv = In the TV's sound settings, set the digital or HDMI output to Dolby, Auto or Pass-through, so the TV hands the sound on as it is.
atmos-fix-dolby-tv = In the TV's sound settings, set the digital or HDMI output to Auto or Pass-through. Some TVs turn Atmos into plain Dolby Digital.
atmos-fix-dts-tv = In the TV app or on the player, pick a Dolby or Atmos audio track if there is one. Atmos is Dolby's format, and DTS never carries it.
atmos-fix-cable = Plug the speaker into the TV's HDMI port marked eARC (or ARC), with a cable made for it. Atmos from the TV's own apps needs eARC or ARC, not optical.
atmos-fix-app = In the app you are watching, look for an audio setting and choose Dolby Atmos, or surround, instead of stereo.
atmos-fix-content = Not everything has Atmos. Try a film or show that says Dolby Atmos on it.
atmos-why-no-atmos = This speaker doesn't play Atmos, so there is nothing to explain.
atmos-why-no-tv-input = This speaker has no TV input, so there is nothing to explain.
atmos-why-best = The TV is already sending Atmos, the best this speaker plays.
atmos-why-quiet = The TV is not sending sound right now. Play something on the TV, then try again.
atmos-why-cant-tell = We can't tell whether this speaker plays Atmos. Check the speaker's model name in the Sonos app. Arc, Arc SL, Arc Ultra, Beam (Gen 2) and Era 300 play Atmos.
atmos-why-not-tv = The speaker is not playing the TV right now, so there is nothing to explain. Switch it to the TV, then try again.
atmos-why-unknown-format = The TV is sending a format we don't know, so we can't say why there is no Atmos.

# Announcing something and putting the music back (src/app/announce.rs, src/adapters/voice.rs).
# { $room } is a room name. Said when an announcement ended before it finished.
recover-ended-announce = Last time an announcement in { $room } ended before it finished (sonostune was closed or the computer lost power).

# { $room } is a room name and { $level } a number from 0 to 100. Made for the list of what was put back.
recover-item-announce-volume = volume in { $room } { $level }

# Said in the list of what was left alone because it changed since: the music of a room.
recover-item-announce-source = what was playing

# { $what } is the kind of music that played, for example "Radio". A note never keeps the speaker's own description of the music, so it can't start it again.
recover-announce-start-by-hand = { $what } was playing before the announcement. sonostune does not keep what was playing, because it can hold account details, so it can't start it again. Only the TV, the line-in and the queue are selected again, and they may stay stopped. Start it again in the Sonos app. If it is music from an app like Spotify and it does not start, choose the speaker again in that app.

# { $what } is the kind of music that played, for example "Radio". A note never keeps the speaker's own description of the music, so it can't start it again. { $now } is the plain name of where the speaker is now, for example "TV" or "queue". { $kind } is a key the program picks (tv, line-in, queue, radio or any other): keep the keys.
recover-measure-start-by-hand = { $what } was playing before the measurement. sonostune does not keep what was playing, because it can hold account details, so it can't start it again. Only the TV, the line-in and the queue are selected again, and they may stay stopped. { $kind ->
    [tv] The speaker is now set to { $now }.
    [line-in] The speaker is now set to { $now }.
    [queue] The speaker is now set to { $now }.
    [radio] The speaker is now set to { $now }.
   *[other] The speaker is now set to { $now }.
  } Start it again in the Sonos app. If it is music from an app like Spotify and it does not start, choose the speaker again in that app.

# Said after a measurement was cut short, when nothing of ours is left to put back and the speaker is not playing: the music may have been stopped for the quiet part of the measurement. It follows the sentence that says the measurement ended early, so it does not say that again.
recover-measure-stopped = If music was playing, it was stopped for the quiet part, and it stays stopped. Start it again yourself, in the Sonos app. If it is music from an app like Spotify, start it in that app. If it does not start, choose the speaker again in that app.

# Said after a measurement was cut short during the noise, when the speaker is on its source again but it is not started. { $kind } is a key the program picks (queue, line-in, radio, or any other): keep the keys.
recover-measure-source-stopped = { $kind ->
    [queue] The queue is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.
    [line-in] The line-in is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.
    [radio] The radio is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.
   *[other] What played before is selected again, but it is not started. If it was playing, start it again yourself, in the Sonos app.
  }

# { $room } is a room name and { $volume } a number. Part of what a note says the speaker had.
note-held-announce-volume = the volume in { $room } was { $volume }

note-held-announce = an announcement was playing

# { $room } is a room name. { $now } and { $was } are volumes.
note-theirs-announce-volume = the volume in { $room } is { $now } (it was { $was })

note-bad-announce-volume = a volume in the note is not between 0 and 100, so it is not used

note-bad-announce-source = the note holds a source that we would not have kept, so it is not used

speaker-cant-pick-track = this speaker can't go to a track of its queue

# { $room } is a room name.
announce-cant-tell-group = Couldn't tell which rooms play together with { $room }, so it was skipped. Try again in a moment.

# { $room } is a room name.
announce-busy = Another sonostune is busy with { $room } and did not make room for the announcement. Wait until it is done, then try again.

# { $room } is a room name. Said when something in this very sonostune has the room and does not make room (a measurement, or a profile held for a while).
announce-busy-here = { $room } is busy with a measurement or a profile held for a while in this sonostune. Wait until it is done, then try again.

# { $room } is a room name and { $why } the reason from the computer.
announce-cant-lock = Couldn't get { $room } ready ({ $why }). Try again, and check that the settings folder can be written to.

# { $said } is a message about the speaker not being back.
announce-pending = { $said } Sort that out first, then announce again.

# { $room } is a room name.
announce-cant-read = Couldn't read what { $room } is playing, so nothing was announced. Check that the speaker is on and on this network, then try again.

# { $why } is the reason from the computer.
announce-cant-serve = Couldn't share the sound from this computer ({ $why }). Check your firewall and your network, then try again.

# { $room } is a room name and { $why } the reason the speaker gave.
announce-refused = { $room } wouldn't play the announcement ({ $why }). Check the Sonos app, then try again.

# { $room } is a room name and { $firewall } says what to check on this computer.
announce-silent = { $room } never asked for the announcement. { $firewall }

# { $room } is a room name and { $seconds } a number of seconds.
announce-too-long = The announcement in { $room } ran longer than { $seconds } seconds, so we stopped it.

# { $room } is a room name.
announce-internal = Something went wrong inside sonostune while announcing in { $room }. We put the speaker back as well as we could. Check it in the Sonos app.

# { $room } is a room name and { $level } the volume the announcement plays at.
announce-capped = { $room } has a volume limit, so the announcement played at { $level }.

# { $room } is a room name and { $why } the reason from the computer.
announce-ceiling-unread = Couldn't read the volume limit of { $room } ({ $why }), so nothing was played. Check the settings folder, then try again.

# { $room } is a room name.
announce-volume-unread = Couldn't read the volume of { $room }, so nothing was played. We can't promise it is not louder than you asked. Check the room in the Sonos app, then try again.

# { $room } is a room name.
fade-volume-fixed = The volume of { $room } is fixed, so a fade can't change it. Nothing was changed. In the Sonos app, open the settings of { $room } and set its volume to variable, then try again.
# { $room } is a room name.
ceiling-volume-fixed = The volume of { $room } is fixed, so a ceiling can't keep it down. Nothing was changed. In the Sonos app, open the settings of { $room } and set its volume to variable, then try again.
# { $room } is a room name. { $flag } is a command line flag: keep it exactly as it is.
announce-volume-fixed = The volume of { $room } is fixed, so the announcement can't be played at the volume you asked for. Nothing was played. In the Sonos app, open the settings of { $room } and set its volume to variable, or leave out { $flag }, then try again.
# Said in the window instead of the volume slider, when the volume of the room is fixed.
window-volume-fixed = The volume of this room is fixed, so there is no slider. To change that, open the Sonos app and look in the settings of this room.

# Said when a change of the volume is asked for and the volume of the room is fixed.
volume-fixed = The volume of this room is fixed, so it can't be changed. In the Sonos app, open the settings of this room and set its volume to variable, then try again.
# Said in the window instead of the sliders of a group when the volume of every room in it is fixed.
window-volume-fixed-group = The volume of every room in this group is fixed, so there is no slider. To change that, open the Sonos app and look in the settings of the rooms.
# Said in the window next to a room of a group whose volume is fixed, in place of its slider.
window-volume-room-fixed = volume fixed

# { $why } is the reason from the computer.
announce-note-stays = Everything is back, but the note about the announcement could not be removed ({ $why }). It is harmless: the next command clears it.

# { $rooms } is a list of room names.
announce-heard = Announced in { $rooms }.

announce-back = Everything is back as it was.

# { $room } is a room name, { $got } the volume it has and { $want } the volume it had.
announce-not-back-volume = The volume in { $room } is { $got }, not { $want }. Set it back in the Sonos app.

# { $room } is a room name.
announce-cant-check-volume = Couldn't check the volume of { $room }. Look at it in the Sonos app.

# { $room } is a room name.
announce-changed = Someone started something else in { $room } while the announcement played, so we left it alone.

# { $room } is a room name, { $label } what it played and { $why } the reason from the speaker.
announce-not-back-source = { $room } did not go back to { $label } ({ $why }). Start it again in the Sonos app. If it is music from an app like Spotify and it does not start, choose the speaker again in that app.

# { $room } is a room name.
announce-still-ours = { $room } still holds the announcement. Press stop, then start your music in the Sonos app.

# { $room } is a room name.
announce-cant-check-source = Couldn't check what { $room } plays now. Look at it in the Sonos app.

cli-announce-stopping = Stopping, and putting everything back. One moment.

# { $command } is a command to type. Keep it exactly as it is.
cli-announce-quitting = Quitting at once. If the speaker is not as it was, run: { $command }

cli-move-stopping = Stopping. If the music is already on its way, the move is finished first. One moment.

# Ctrl-C is a key combination: keep it.
cli-move-waiting = Still putting the rooms back. Press Ctrl-C once more to quit without that.

cli-move-quitting = Quitting at once. The move may be half done, so check both rooms in the Sonos app.

# { $why } is the reason from the computer.
cli-move-no-ctrlc = Couldn't set up Ctrl-C, so the move couldn't promise to put the rooms back, and didn't start ({ $why }). Try again, or use the window.

cli-announce-stopped = Stopped early. Everything was put back.

# { $command } is a command to install a voice and { $play } a command to play a recording. Keep both exactly as they are.
voice-missing-linux = No voice program was found. Install one, for example: { $command }. Or record the message as an audio file and play it with: { $play }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-windows = Windows didn't start its voice. Check that PowerShell works and that a voice is installed under Settings, Time and language, Speech. Or record the message as an audio file and play it with: { $command }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-mac = The Mac's say command didn't start. Record the message as an audio file and play it with: { $command }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-other = This computer has no voice we can use. Record the message as an audio file and play it with: { $command }

# { $why } is the reason from the computer.
voice-no-folder = Couldn't make a place for the spoken message ({ $why }). Check that this computer has free space, then try again.

# { $max } is a number of characters.
announce-message-too-long = That message is too long to say. Keep it under { $max } characters, or record it as an audio file and use: sonostune announce message.mp3

announce-some-failed = Not everything went as planned. Read the lines above, then try again.

# { $var } is the name of an environment variable. Keep it exactly as it is.
net-guard = The network is switched off because { $var } is set, so nothing was sent to any speaker. Remove it to use sonostune normally.

## Volume ceiling (src/app/ceiling.rs)

# { $raw } is what the person typed.
ceiling-bad = '{ $raw }' is not a volume ceiling. Type a number from 1 to 100, or off to take the ceiling away.
# { $room } is a room name. { $level } is the ceiling. { $command } is a command to type: keep it exactly as it is.
# { $service } is a command to type: keep it exactly as it is.
ceiling-set = The volume in { $room } will not stay above { $level }. This only works while sonostune is running: leave the window open, run { $command } and leave it running, or install the background service with { $service }.
# { $volume } is the volume now. { $level } is the ceiling.
ceiling-set-above = It is at { $volume } now and comes down to { $level } as soon as sonostune is looking.
# { $room } is a room name.
ceiling-off = The ceiling for { $room } is off. The speaker is left as it is.
ceiling-none-here = { $room } had no ceiling, so nothing changed.
# { $room } is a room name. { $max } is how many rooms at most. { $list_command } and { $command } are commands to type: keep them exactly as they are.
ceiling-too-many = No ceiling was set for { $room }: { $max } rooms have one already, and that is the most sonostune keeps. To see which rooms have one, type { $list_command }. Take one away in one of those rooms (type { $command } there), then try again.
# { $command } is a command to type: keep it exactly as it is.
ceiling-none-set = No room has a ceiling. To set one, type { $command }.
# One room in the list of ceilings: { $room } is a room name, { $level } is its ceiling.
ceiling-item = { $room } at { $level }
# { $list } is the rooms with their ceilings. { $command } is a command to type: keep it exactly as it is.
# { $service } is a command to type: keep it exactly as it is.
ceiling-list = Ceilings: { $list }. They only work while sonostune is running: leave the window open, run { $command } and leave it running, or install the background service with { $service }.
# { $room } is a room name.
ceiling-room-missing = Can't find { $room } on the network, so its ceiling is not kept for now. Check that the speaker is on.
ceiling-cant-see-rooms = Can't see the other rooms, so their ceilings are not kept for now. Check that the speakers are on and on the same network.
# { $room } is a room name. { $why } is the reason from the speaker.
ceiling-cant-check = Couldn't keep the ceiling for { $room } ({ $why }). It is tried again in a moment.
# { $room } is a room name. { $level } is its ceiling.
ceiling-not-taken = { $room } did not come down to { $level }. It is tried again in a moment. If it keeps happening, check the volume limit in the Sonos app.
# { $room } is a room name. { $from } is how loud it was, { $to } is what it was turned down to.
ceiling-pulled = Turned { $room } down from { $from } to { $to }, its ceiling.
# { $word } is the word that starts the part of a rule, keep it exactly as it is.
rule-ceiling-value = { $word } needs a volume from 1 to 100, for example { $word } 30.
# { $level } is the highest volume the rule allows.
rule-action-ceiling = keep the volume at { $level } or lower
# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-ceilings-cant-read = can't read { $file } ({ $why }). The volume ceilings are not kept until it can be read. Delete that file, then set the ceilings again.
# { $room } is a room name. { $ceiling } is its ceiling. { $volume } is the volume a measurement needs. { $command } is a command to type: keep it exactly as it is.
measure-over-ceiling = The ceiling for { $room } is { $ceiling }, and a measurement needs { $volume }. Nothing was played. To measure anyway, run { $command }, measure, then set the ceiling again.

# Shown when "sonostune ceiling watch" starts, after the list of ceilings.
cli-ceiling-intro = Each time a room is turned down it is printed here. Ctrl-C stops it. Stopping changes nothing on the speaker.
# Shown when "sonostune ceiling watch" is run before any ceiling is set. { $command } is a command to type: keep it exactly as it is.
cli-ceiling-none-run = No room has a ceiling yet, so there is nothing to keep. Set one first, for example { $command }.
# Shown when Ctrl-C is pressed during "sonostune ceiling watch".
cli-ceiling-stopping = stopping

# Window: the switch for a room's volume ceiling, and its hover help.
window-ceiling = volume ceiling
window-ceiling-tip = The volume in this room is turned down when it goes above this level, whoever raised it. It works while this window is open, whether the automatic profiles are on or off, and while sonostune runs on a computer or as the background service. With sonostune closed and no service, nothing keeps it. Off means no ceiling, and turning it off changes nothing on the speaker.
# Said on the phone, which has no background service.
window-ceiling-tip-phone = The volume in this room is turned down when it goes above this level, whoever raised it. It works while sonostune is open. With sonostune closed, nothing keeps it. Off means no ceiling, and turning it off changes nothing on the speaker.
## Back up the whole system and put it back (src/app/backup.rs)
## { $command } is a command to type. Keep it exactly as it is.

backup-not-ours = That file isn't a sonostune backup. Pick the file that { $command } made, or make a new backup with it.
backup-newer = That backup was made by a newer sonostune. Update sonostune, then try again.
backup-too-big = That file is too big to be a sonostune backup. Pick the right file, or make a new backup.
backup-damaged-line = That backup file is damaged near line { $line }. Use another copy of it, or make a new backup.
backup-cut-short = That backup file was cut short. Use another copy of it, or make a new backup.
backup-file-exists = There is already a file called { $file }. Pick another name, or delete that file first.
# { $why } is the reason from the computer, for example "disk full".
backup-cant-write = Couldn't write { $file } ({ $why }). Check that the folder exists and that you can write in it, then try again.
# { $why } is the reason from the computer, for example "no such file".
backup-cant-read = Couldn't read { $file } ({ $why }). Check the name, then try again.
backup-no-rooms = No room could be read, so there is nothing to back up. Check that the speakers are on and on this network, then try again.
backup-room-unread = { $room } could not be read, so it is not in the backup. Check that it is on, then make the backup again.
# { $room } is a room name. Said when a backup is made and the room's list of who plays what could not be read, so the backup does not have it for this room.
backup-layout-unread = { $room }: which speaker does which job could not be read just now, so the backup does not have it for this room. Check that the speakers of the room are on, then make the backup again if you want the check to compare this room.
backup-groups-unread = The groups could not be read, so they are not in the backup. A restore leaves groups as they are.
backup-profile-unread = The profile '{ $name }' could not be read, so it is not in the backup.
backup-alarms-odd = Alarms that could not be read, or that have a schedule sonostune doesn't know, are left out of the backup: { $count }.
backup-alarms-unread = The alarms could not be read, so they are not in the backup.
backup-pins-unread = The pinned rooms could not be read, so they are not in the backup.
backup-rules-unread = The automatic rules could not be read, so they are not in the backup.
# { $max } is a number, the most rules a backup can hold.
backup-rules-too-many = There are more than { $max } automatic rules, and a backup can't hold that many, so none of them are in it. Remove rules you don't need and make the backup again.
# { $command } is a command to type. Keep it exactly as it is.
backup-saved = Saved { $file }: { $rooms ->
    [one] { $rooms } room
   *[other] { $rooms } rooms
  }, { $profiles ->
    [one] { $profiles } profile
   *[other] { $profiles } profiles
  } and { $alarms ->
    [one] { $alarms } alarm
   *[other] { $alarms } alarms
  }. Put it back with: { $command }
backup-some-missing = The backup was saved, but not everything could be read (see above). Fix that, then make a new backup.

# One setting of one room. { $from } and { $to } are the old and the new value.
backup-line-set = { $room }: { $name } from { $from } to { $to }
# A setting of one room that is off now and stays off, but the backup kept another level for it (speech enhancement keeps
# one while it is off). { $name } is the setting.
backup-line-speech-level = { $room }: { $name } stays off, and gets back the level the backup kept
# { $summary } is one alarm in words: its time, days, volume and room.
backup-line-alarm = Add the alarm: { $summary }
# { $summary } is one alarm in words. { $plays } is what it played, for example a playlist name.
backup-line-alarm-chime = Add the alarm: { $summary }. It played { $plays }, which a backup doesn't keep, so it will play the Sonos chime. Set its music again in the Sonos app.
backup-line-profile-add = Add the profile '{ $name }'
backup-line-profile-replace = Replace the profile '{ $name }' with the saved one
# { $name } is one of the four built-in profiles.
backup-line-own-add = Give '{ $name }' your own sound from the backup
backup-line-own-replace = Replace your own sound for '{ $name }' with the one in the backup
# { $rooms } is a list of room names.
backup-line-pins = Pinned rooms become: { $rooms }
backup-none = none
# The rules themselves are listed under this line.
backup-line-rules = Automatic rules: put back { $count } (you have { $old } now)
# Said when the backup had automatic profiles on and they are off now. A restore never changes that switch.
backup-rules-were-on = The backup had automatic profiles on. The switch is left as it is now. Turn them on yourself if you want them.
# { $room } is a room name. Said in the preview and after a restore when the speakers of a room do not do the same jobs as in the backup. The differences follow, one line each.
backup-layout-differs = In { $room }, the speakers are not set up the way they were in the backup. A restore never changes how speakers are set up, so this stays as it is.
backup-nothing-else-to-change = Nothing else is put back.
backup-line-join = { $room } joins { $lead }
backup-line-leave = { $room } leaves its group and plays on its own
# { $settings } is a list of setting names.
backup-left-out = { $room }: left out, because this room doesn't have them: { $settings }.
backup-skip-gone = { $room }: not on the network now, so nothing is put back there. Switch it on, then run restore again.
backup-skip-replaced = { $room }: a room with this name is there, but it is a different speaker, so nothing is put back there.
# { $was } and { $now } are model names.
backup-skip-model = { $room }: the backup is of a { $was }, but it is a { $now } now, so nothing is put back there.
backup-skip-unreadable = { $room }: could not be read, so nothing is put back there. Check that it is on, then run restore again.
backup-alarms-present = Alarms that are already there are left alone: { $count }.
backup-alarm-unplaced = The alarm at { $time } in { $room } is not put back, because that room is not.
backup-nothing-to-change = Everything is already as it is in the backup. Nothing to change.
backup-no-tuning = Trueplay tuning is not part of a backup, because it can't be written back. If a room needs it, run Trueplay again in the Sonos app.
backup-plays-unknown = other music
backup-alarms-unchecked = The alarms could not be checked, so none are put back. Try again in a moment.
backup-profile-unchecked = The profile '{ $name }' could not be checked, so it is left alone.
# { $name } is the name of a profile in the backup. Windows keeps names like nul, con, aux, prn, com1 and lpt1 for its own use.
backup-profile-windows = The profile '{ $name }' is left out. Windows keeps that name for itself, so this computer can't make a profile with it. Everything else in the backup is put back.
backup-pins-unchecked = The pinned rooms could not be checked, so they are left alone.
backup-rules-unchecked = The automatic rules could not be checked, so they are left alone.
# { $name } is the name of a scene.
backup-scene-unread = The scene '{ $name }' could not be kept whole, so it is not in the backup. Its name, a room or the title of its music is too long or has a character that can't be saved.
# { $why } says what is wrong with the list of scenes and what to do.
backup-scenes-unread = The scenes could not be read, so they are not in the backup. { $why }
# { $why } says what is wrong with the list of scenes and what to do.
backup-scenes-unchecked = The scenes you have now could not be checked, so they are left alone. { $why }
# { $max } is a number, the most scenes there can be.
backup-scenes-full = With the scenes from the backup you would have more than { $max } scenes. They are left alone. Remove scenes you don't need and put the backup back again.
# { $kb } is a number, the most kilobytes the list of scenes can take.
backup-scenes-big = With the scenes from the backup the list of scenes would be bigger than { $kb } KB, which is the most it can be. They are left alone. Remove scenes you don't need and put the backup back again.
# { $name } is the name of a scene.
backup-scene-changed-since = The scene '{ $name }' was saved or changed after you looked at the changes, so it is not replaced. Put the backup back again to see the new list.
# { $name } is the name of a scene.
backup-scene-gone-since = The scene '{ $name }' was deleted after you looked at the changes, so it is not put back. Put the backup back again to see the new list.
# { $added } and { $changed } are numbers of scenes. The names are listed under this line.
backup-line-scenes = Scenes: add { $added }, replace { $changed }
# { $scene } is what a scene from the backup does: its name, its rooms with their volumes, and its sound profile and favourite. There is no scene with this name here now.
backup-detail-scene-added = New here: { $scene }
# { $scene } is what the scene you have now does, with its name. The one from the backup replaces it.
backup-detail-scene-now = You have now: { $scene }
# { $scene } is what the scene from the backup does, with its name. It replaces the one you have now.
backup-detail-scene-changed = Replaced by the one in the backup: { $scene }
# { $names } is a list of scene names. A restore never removes a scene.
backup-detail-scenes-stay = Left as they are: { $names }
backup-groups-unchecked = { $room }: its group could not be checked, so it is left alone.
backup-group-lead-missing = { $room }: the room it played with is not put back, so its group is left alone.
backup-group-lead-moves = { $room }: its group is left alone for now, because { $lead } has to join another room first. Run restore again afterwards.

backup-restored = Done. Changes written: { $count }.
backup-room-changed = The rooms are not the ones the preview was made for. Run restore again to see what it would do now.
# { $step } is one step in words. { $why } is what the speaker or the computer said.
backup-step-failed = { $step } failed ({ $why })
# { $step } is the step that failed, with the reason.
backup-failed = Stopped halfway: { $step }.
# { $step } is why the restore stopped. Shown instead of backup-failed when nothing was written at all.
backup-failed-untouched = Stopped before anything was changed: { $step }.
# { $steps } is a list of steps.
backup-failed-put-back = Written, then put back as they were: { $steps }.
# { $steps } is a list of steps.
backup-failed-stuck = Written and not put back, so check these by hand: { $steps }.
# { $step } is the step that added the alarm, in words. { $list } and { $remove } are commands to type. Keep them exactly as they are.
backup-alarm-no-number = The alarm was added and sonostune can't take it away by itself, because the speaker did not say its number ({ $step }). Remove it in the Sonos app, or find its number with { $list } and run { $remove }.
# { $steps } is a list of steps.
backup-failed-not-done = Not tried: { $steps }.
# { $command } is a command to type. Keep it exactly as it is.
backup-failed-next = Fix the problem, then run { $command } again. What is already right is left alone.
backup-and-more = and { $count } more
backup-room-measuring = { $room } is being measured, so what it reads now may be temporary. Make the backup again when the measurement has ended.
# { $room } is a room name. Said when a backup is made while a fade of the volume runs in that room.
backup-room-fading = The volume on { $room } is being faded, so what it reads now is temporary. Make the backup again when the fade has ended.

# { $room } is a room name.
backup-room-announcing = { $room } is playing an announcement, so its volume and source may be temporary. Make the backup again when the announcement has ended.
# A heading over the automatic rules you have now, which a restore replaces. The rule lines follow it.
backup-detail-rules-now = Your rules now, which are replaced:
# A heading over the automatic rules in the backup. The rule lines follow it.
backup-detail-rules-from = Rules from the backup:
# { $sets } is a list of settings with their values, from the profile you have now.
backup-detail-sets-now = It has now: { $sets }.
# { $sets } is a list of settings with their values, from the backup.
backup-detail-sets = From the backup: { $sets }.
# A profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. A profile no longer uses those.
backup-detail-sets-now-unused = It has now: nothing that is used any more.
backup-detail-sets-unused = Nothing in it is used any more (a profile no longer sets the volume, the status light or the touch lock).
backup-join-may-skip = A room is not joined to a room that is playing when you say yes, because joining would start sound there. It is named afterwards, with what to type to join it yourself.
# { $command } is a command to type. Keep it exactly as it is.
backup-nothing-restorable = None of the rooms in this backup can be used, so nothing was put back, not even the profiles and rules. Switch the speakers on and check that they are on this network (run { $command } to see them), then run restore again.
backup-stopped = You stopped the restore.
# Said when a measurement started while a restore was running. The speakers belong to the measurement then.
backup-blocked = A measurement started, so the restore stopped.
# Said when the person left the app (the phone) while a restore ran. Like backup-blocked, for another reason.
backup-left = You left the app, so the restore stopped.
# { $room } is a room that automatic profiles changed and have not put back yet.
backup-rules-running = Automatic profiles have changed the sound of { $room } and have not put it back yet. Turn automatic profiles off, wait until the sound is back, then put the backup back.
# { $room } is a room that something else is changing right now, for example a measurement or a fade.
backup-room-busy = { $room } is busy right now: a measurement, a fade, an announcement or automatic profiles are using it. So nothing was put back. Wait until that is finished, or turn automatic profiles off, then put the backup back.
# { $room } is a room. { $why } is the reason from the computer, for example "disk full".
backup-room-cant-lock = We couldn't get { $room } ready for the restore ({ $why }), so nothing was put back. Check that the settings folder can be used, then try again.
# { $room } is a room that something changed and did not put back. { $command } is a command to type. Keep it exactly as it is.
backup-note-pending = Something that was cut short has left { $room } changed. Put the room back first, then put the backup back. To put the room back, type: { $command }
# { $command } is a command to type. Keep it exactly as it is.
backup-join-skipped = { $room } was not joined to { $lead } because { $lead }'s group is playing, or the speakers could not say whether it is. Join it yourself with: { $command }

cli-restore-ask = Put these back? Type yes to go ahead:
cli-restore-cancelled = Nothing was changed.
# { $name } is the name of a profile. The person types yes to go ahead: keep the word yes as it is.
cli-remove-ask = Remove the profile '{ $name }'? You can't get it back. Type yes to go ahead:
# { $name } is one of the four built-in profiles. The person types yes to go ahead: keep the word yes as it is.
cli-remove-original-ask = Put the original '{ $name }' back? Your own version is gone then. Type yes to go ahead:
cli-remove-cancelled = Nothing was changed.
# { $why } is the reason from the computer.
cli-restore-no-ctrlc = Couldn't set up Ctrl-C, so a restore couldn't promise to put things back if you stopped it, and didn't start ({ $why }). Try again, or use the window.
cli-restore-stopping = Stopping. Anything already written is put back. If you press Ctrl-C again while things are being put back, it waits until they are all back, so the rooms are not left half changed.
cli-restore-still-putting-back = Still putting things back. Please wait: leaving now would leave the rooms half changed.
cli-backup-and-room = A backup covers every room, so --room can't be used with it. Leave it out.

window-backup = back up
window-backup-tip = Save every room's settings, your profiles, alarms, pinned rooms, automatic rules and scenes in one file, in a folder you pick
window-put-back = restore a backup
window-put-back-tip = Put a backup file back. You see what would change first, and nothing changes until you say yes.
window-backup-title = Pick the folder for the backup
window-put-back-title = Pick a backup file
# The first lines of the backup page on the computer: what a backup is.
window-backup-computer-intro = A backup is one file with the settings of every room, your profiles, alarms, pinned rooms, automatic rules and scenes. You pick the folder. A backup made on another device works here too, and the other way round.

# Window: the choice of language, kept in the settings. The names of the languages themselves ("English", "Nederlands") are not messages.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-language-auto = { $device ->
    [computer] this computer's language
    [tablet] same as the tablet
   *[phone] same as the phone
  }
# { $language } is the name of a language written in that language, for example "Nederlands". Said after picking one in the window.
window-language-restart = Saved. Close sonostune and open it again to read it in { $language }.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-language-restart-auto = { $device ->
    [computer] Saved. Close sonostune and open it again to use the language of this computer.
    [tablet] Saved. Close sonostune and open it again to use the language of this tablet.
   *[phone] Saved. Close sonostune and open it again to use the language of this phone.
  }
# The line on the language page of the computer's window.
window-language-hint = Pick the language. It takes effect the next time sonostune starts.
window-restore-title = Put this back?
window-restore-yes = put back
window-restore-no = cancel
window-restore-measuring = A measurement is running, so nothing was put back. Wait until it ends, then try again.
window-restore-closing = The window is closing, so nothing was put back. Wait for the window to close, then open it again and try then.
window-restore-working = Putting the backup back. Please wait.
window-restore-blocks-measuring = A restore is running, so the measurement did not start. Wait until it ends, then try again.
# { $off } is the words the automatic profiles section shows when it is off (window-auto-not-switching).
window-restore-rules-on = Nothing was put back. Automatic profiles are on, or still putting the sound back. Switch them off in the automatic profiles section until it says "{ $off }", wait a few seconds for the sound to come back, then try again.

## History of what played (src/domain/history.rs, src/app/history.rs)

# What was played. { $shape } is a key the program picks: keep the keys. { $title }, { $artist } and { $album } come from the music. For radio, { $album } is the station's name.
history-what = { $shape ->
    [by-album] { $title } by { $artist }, from { $album }
    [by] { $title } by { $artist }
    [radio-song] { $title } by { $artist }, on { $album }
    [radio-title] { $title }, on { $album }
    [radio-station] { $title } (radio)
   *[plain] { $title }
  }
# One line of the history. { $time } is a date and a time like 2026-12-08 21:14, { $room } a room name, { $what } what was played.
history-line = { $time } { $room }: { $what }
# { $command } is a command to type.
# { $service } is a command to type: keep it exactly as it is.
history-now-on = The history is on. sonostune keeps what plays, with the room and the time, on this computer only. It only sees what plays while sonostune is running: keep the window open, run { $command }, or install the background service with { $service }.
# { $command } is a command to type.
history-now-off = The history is off. Nothing new is kept. What was kept stays until you empty it with { $command }.
# { $count } is a number.
history-cleared = { $count ->
    [one] The history is empty now. One entry was removed.
   *[other] The history is empty now. { $count } entries were removed.
  }
# Said when the history was not added to because another copy of sonostune was using it. Nothing is lost for good: the next song is kept as usual.
history-busy-adding = A song was not added to the history, because another copy of sonostune was using it just then. You don't need to do anything: sonostune keeps the next song as usual.
# Said when the history was not emptied because another copy of sonostune was using it. Nothing was emptied.
history-busy-emptying = The history was not emptied, because another copy of sonostune was using it just then. Nothing was removed. Wait a moment and try again.
# { $query } is the words the person looked for.
history-no-match = Nothing in the history matches "{ $query }". Try fewer words, or leave the words out to see everything.
# { $command } is a command to type.
# { $service } is a command to type: keep it exactly as it is.
history-empty-on = Nothing has been kept yet. The history only sees what plays while sonostune is running: keep the window open, run { $command }, or install the background service with { $service }.
# { $command } is a command to type.
history-empty-off = The history is off, so nothing has been kept. Turn it on with { $command }.
# { $shown } and { $total } are numbers. { $flag } is an option to type.
history-more = Showing the newest { $shown } of { $total }. Add { $flag } with a bigger number to see more, or 0 to see all.
# { $command } is a command to type.
history-export-nothing = There is nothing to export yet, because the history is empty. Turn it on with { $command }, let some music play, then try again.
# { $count } is a number. { $file } is a path.
history-exported = { $count ->
    [one] Saved one entry to { $file }. A spreadsheet program can open it.
   *[other] Saved { $count } entries to { $file }. A spreadsheet program can open it.
  }
# { $file } is a path.
history-export-exists = { $file } is already there, so nothing was saved. Pick another file name, or move that file first.
# { $file } is a path. { $why } is the reason from the computer.
history-export-cant = can't save { $file } ({ $why }). Pick a folder you can write to, then try again.
# { $file } is a path. { $why } is a short reason, for example "it is too big". { $command } is a command to type.
store-history-cant-read = can't read { $file } ({ $why }). Run { $command } to empty the history and start again, or delete that file.
# { $command } is a command to type.
cli-history-record-off = The history is off, so nothing would be kept. Turn it on with { $command }, then run this again.
# { $room } is a room name.
cli-history-recording = Keeping what plays in { $room }. Press Ctrl-C to stop.

window-history = history
window-history-reading = reading the history
window-history-on = Keep a history of what plays
window-history-on-tip = Keeps the title, artist, album, room and time of each song, on this computer only. Nothing is sent anywhere. It only sees what plays while this window is open or the background service runs.
window-history-search = search
window-history-search-tip = Type some words, such as a song, an artist or a room. Every word has to match.
window-history-empty-off = The history is off. Switch it on above, and what plays from then on is kept here.
window-history-empty-on = Nothing has been kept yet. What plays while this window is open or the background service runs is kept here.
window-history-no-match = Nothing matches. Try fewer words.
# { $shown } and { $total } are numbers.
window-history-more = Showing the newest { $shown } of { $total }. Use "search" to narrow it down.
window-history-clear = empty the history
window-history-clear-sure = Empty it for good?
window-history-clear-yes = yes, empty it
window-history-clear-no = keep it

## The phone's microphone (src/app/phone_mic.rs, #38)

mic-phone-reason = To measure the room, sonostune listens to the noise with your phone's microphone. It listens only while a measurement runs, and keeps no recording.
mic-phone-allow = allow the microphone
mic-phone-denied = You did not allow the microphone, so sonostune can't measure the room. Everything else still works. You can allow it now.
mic-phone-blocked = The microphone is switched off for sonostune, so it can't measure the room. Everything else still works. To switch it on: open the phone's Settings, then Apps, then sonostune, then Permissions, then Microphone, and choose "While using the app". Then come back here.
mic-phone-open-settings = open the settings
mic-phone-waiting = Waiting for your answer on the phone's screen.
# { $kind } is a key the program picks: builtin, headset, usb or other. Keep the keys.
mic-phone-kind = { $kind ->
    [builtin] the phone's own microphone
    [headset] the microphone of your headset
    [usb] a USB microphone
   *[other] a microphone
  }
# { $what } is the kind of microphone and { $product } the name the phone gives it.
mic-phone-named = { $what } ({ $product })

# Shown in the demo window where the favourites and the music servers would be.
window-demo-no-music = Favourites and music servers are not in the demo. Your own speaker has them.

# Shown in the demo window where the favourites would be, while the switch "Expert settings" is off (the music servers are not there then).
window-demo-no-favourites = Favourites are not in the demo. Your own speaker has them.

# Said in the demo when pausing every room is asked for: the demo has one room.
demo-no-everywhere = The demo has one room, so there is nothing to pause everywhere. Use the pause button on the song.

# --- what another app shared (the phone's share menu)

# Said when something was shared that is not an audio file or a link.
incoming-nothing = sonostune can play audio files and links to audio, like a radio stream. Share one of those and try again.
# Said when shared text has no web link in it.
incoming-no-link = There is no web link in what you shared. sonostune plays audio files and links to audio, like a radio stream. Share one of those and try again.
# { $site } is the name of a website, for example open.spotify.com.
incoming-service = Links from { $site } open a page or an app, not a sound that sonostune can send to the speaker. sonostune plays audio files and direct links to audio, like a radio stream. Open that music in the Sonos app instead, or share one of those.
# The name given to a shared audio file that came without a name.
incoming-file-name = shared audio
incoming-file-gone = sonostune can't read that file any more. Share it again from the other app and try again.
# Said when reading a shared file failed half way, after the song that was playing from this phone was let go.
incoming-read-failed = sonostune couldn't finish reading that file, so the song that was playing from this phone may stop. Share the file again and try again.
# { $mb } is a whole number of megabytes.
incoming-too-big = That file is too big to play this way. The most sonostune takes is { $mb } MB. Share a smaller file, or play it from the Sonos app.
incoming-title = Play what you shared?
# { $what } is the name of a file, or the website of a link. { $room } is the name of a room.
incoming-question = Play { $what } in { $room }?
incoming-play = play here
incoming-other-room = choose another room
# { $what } is the name of a file, or the website of a link.
incoming-pick = You shared { $what }. Pick the room to play it in.
incoming-profile-title = Save this profile?
# { $name } is the name of a profile. { $room } is the name of a room.
incoming-profile-question = Save the profile { $name }? It is only saved. Nothing changes on { $room }.
incoming-profile-save = save it
# { $name } is the name of a profile.
incoming-profile-pick = You scanned the profile { $name }. Open a room to save it. Nothing changes on the speaker.
incoming-profile-name = a shared profile

## Fading the volume (src/domain/fade.rs, src/app/fade.rs)

# How long a fade takes. 10m, 1h, 1h30m and 90 are what to type: keep them. { $text } is what was typed.
fade-unreadable = Couldn't read "{ $text }" as a length of time. Use something like 10m, 1h, 1h30m or 90 (minutes).
fade-too-short = A fade needs at least 1 minute. Use something like 10m, 1h, 1h30m or 90 (minutes).
fade-too-long = The longest fade is 3 hours. Use something like 10m, 1h, 1h30m or 90 (minutes).
# { $room } is a room name.
fade-busy = Another sonostune is already working with { $room } and did not make room for the fade. Wait until it is done, then try again.
# { $room } is a room name. Said when something in this very sonostune has the room and does not make room (a measurement, or a profile held for a while).
fade-busy-here = { $room } is busy with a measurement or a profile held for a while in this sonostune. Wait until it is done, then try again.
fade-already-quiet = The volume on { $room } is 0, so there is nothing to fade out. Turn the volume up, then try again.
# { $room } is a room name. Said when a fade out is asked for and no music plays.
fade-nothing-playing = Nothing is playing on { $room }, so there is nothing to fade out. Start the music, then try again.
# { $room } is a room name. Said when a fade in may only run on music that plays, and no music plays.
fade-not-playing = Nothing is playing on { $room }, so the fade did not start. The volume was not changed.
fade-bad-target = The volume to fade up to must be between 1 and 100. When the volume on { $room } is 0, say how loud it should get, for example with --to 25.
# { $room } is a room name. { $was } and { $to } are volumes (numbers).
fade-in-playing = Music is already playing on { $room } at volume { $was }, which is not quieter than { $to }. A fade in is for starting quietly. Pause the music first, or give a louder volume with --to.
# { $room } is a room name. { $to } and { $was } are volumes (numbers). { $length } is a time, made by the sleep-left messages.
fade-start-in = Fading the volume on { $room } up to { $to } over { $length }. Keep sonostune open until it is done. The volume was { $was }; it goes back to that if the fade is stopped.
# { $room } is a room name. { $from } and { $to } are volumes (numbers). { $length } is a time, made by the sleep-left messages.
fade-start-in-playing = Fading the volume on { $room } up from { $from } to { $to } over { $length }. Keep sonostune open until it is done. If the fade is stopped, the volume stays where it got to.
# { $room } is a room name. { $length } is a time, made by the sleep-left messages. { $was } is a volume (a number).
fade-start-out = Fading the volume on { $room } down over { $length }, then pausing. Keep sonostune open until it is done. The volume was { $was }; it goes back to that when the fade ends.
# Said when the speaker stopped answering. The reason from the speaker is not shown. The end of the fade says what to do.
fade-log-failed = The fade ran into a problem and is stopping.
fade-log-note-stays = Couldn't remove the note about the fade ({ $why }). The next start of sonostune will look at it and put things right.
# { $room } is a room name. { $to } is a volume (a number).
fade-done-in = The volume on { $room } is now { $to }. The fade is done.
# { $room } is a room name. { $was } is a volume (a number).
fade-done-out = { $room } faded out and paused. The volume is back at { $was }, ready for next time.
# { $room } is a room name.
fade-done-out-playing = { $room } faded out, but the music might still be playing, so the volume stays at 0. Pause the music in the Sonos app, then turn the volume up again.
# { $room } is a room name. { $was } is a volume (a number).
fade-stopped = The fade on { $room } was stopped. The volume is back at { $was }.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-stopped-left = { $now ->
    [unknown] The fade on { $room } was stopped. The volume could not be read, so check it in the Sonos app.
   *[other] The fade on { $room } was stopped. The volume is left at { $now }, where the fade got to.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-stopped-limit = The fade on { $room } was stopped. The volume is left at { $now }, the volume limit of this room.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-by-hand = { $now ->
    [unknown] The volume on { $room } was changed while it faded, so the fade stopped. The volume could not be read, so check it in the Sonos app.
   *[other] The volume on { $room } was changed while it faded, so the fade stopped and left it at { $now }.
  }
# { $room } is a room name.
fade-failed = The fade on { $room } stopped because the speaker didn't answer.
# { $room } is a room name. { $was } is a volume (a number).
fade-failed-back = The fade on { $room } stopped because the speaker didn't answer. The volume is back at { $was }.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-failed-left = { $now ->
    [unknown] The fade on { $room } stopped because the speaker didn't answer. The volume could not be read, so check it in the Sonos app.
   *[other] The fade on { $room } stopped because the speaker didn't answer. The volume is left at { $now }, where the fade got to.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-failed-limit = The fade on { $room } stopped because the speaker didn't answer. The volume is left at { $now }, the volume limit of this room.
# { $room } is a room name.
fade-internal = Something went wrong inside sonostune, so the fade on { $room } stopped. Try again, and if it happens again, restart sonostune.
# { $room } is a room name. { $was } is a volume (a number).
fade-internal-back = Something went wrong inside sonostune, so the fade on { $room } stopped. The volume is back at { $was }. Try again, and if it happens again, restart sonostune.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-internal-left = { $now ->
    [unknown] Something went wrong inside sonostune, so the fade on { $room } stopped. The volume could not be read, so check it in the Sonos app. Try again, and if it happens again, restart sonostune.
   *[other] Something went wrong inside sonostune, so the fade on { $room } stopped. The volume is left at { $now }, where the fade got to. Try again, and if it happens again, restart sonostune.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-internal-limit = Something went wrong inside sonostune, so the fade on { $room } stopped. The volume is left at { $now }, the volume limit of this room. Try again, and if it happens again, restart sonostune.
# { $room } is a room name. { $now } is the volume now (a number), or the key unknown when it could not be read. Keep the key unknown. { $was } is the volume it should be. { $command } is a command, shown as it is.
fade-not-back = { $now ->
    [unknown] The volume on { $room } could not be read, and it should be { $was }. Check that the speaker is on and on the same Wi-Fi, then run: { $command }
   *[other] The volume on { $room } is { $now }, not { $was }. Check that the speaker is on and on the same Wi-Fi, then run: { $command }
  }
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown. { $command } is a command, shown as it is.
fade-music-left = { $now ->
    [unknown] The fade on { $room } stopped, but the music might still be playing, and the volume could not be read. Pause the music in the Sonos app, then run: { $command }
   *[other] The fade on { $room } stopped, but the music might still be playing, so the volume is left at { $now }. Pause the music in the Sonos app, then run: { $command }
  }
# { $room } is a room name. Said after a fade out that could not pause the music, when the volume was turned by hand.
fade-pause-music = The music on { $room } might still be playing. Pause it in the Sonos app.
# What a killed fade left. { $room } is a room name.
recover-ended-fade = Last time a fade of the volume on { $room } ended before it finished (sonostune was closed or the computer lost power).
# { $before }, { $low } and { $high } are numbers.
note-bad-fade = it holds volumes outside 0 to 100 or in the wrong order ({ $before }, { $low } and { $high }), so it is not used

# Said when Ctrl-C is pressed during a fade. Ctrl-C is a key combination: keep it.
cli-fade-stopping = stopping and putting the volume back, one moment
# Said on the second Ctrl-C. Ctrl-C is a key combination: keep it.
cli-fade-waiting = still putting the volume back. Press Ctrl-C once more to quit without that.
# Said on the third Ctrl-C. { $command } is a command, shown as it is.
cli-fade-quitting = quitting without putting the volume back. It is put back the next time you start sonostune, or run: { $command }
# { $why } is the reason from the computer.
cli-fade-no-ctrlc = Couldn't set up Ctrl-C, so the fade couldn't promise to put the volume back, and didn't start ({ $why }). Try again, or use the window.

# The window's menu. { $time } is a time, made by the sleep-left messages.
window-fade-out = fade out over { $time }
# { $time } is a time, made by the sleep-left messages. Fades up to the volume the room has now, from quiet.
window-fade-in = fade in to the volume the room has now, over { $time }
# The name of the row of fade out lengths on the computer's Sleep tab. The lengths (5 min, 15 min) are buttons after it.
window-fade-out-row = Fade out over
# The name of the row of fade in lengths on the computer's Sleep tab. The lengths are buttons after it.
window-fade-in-row = Fade in to the volume the room has now, over
# Under the row of fade in lengths on the computer's and the tablet's Sleep tab, while that row is greyed out because music plays.
window-fade-in-why = Pause the music first: a fade in starts quietly.
# { $command } is a command to type: keep it as it is. Shown when the fade in menu is greyed out because music is playing.
window-fade-in-hover = A fade in starts quietly and fades up to the volume the room has now. Pause the music first, then try again.
# { $room } is a room name. { $command } is a command to type: keep it as it is. Said in the window when a fade in is asked for while music plays.
window-fade-in-playing = Music is already playing on { $room }. A fade in starts quietly, so pause the music first, then try again.
# { $room } is a room name. Said in the window when there is no volume to fade up to.
window-fade-bad-target = The volume on { $room } is 0, so there is nothing to fade up to. Turn the volume up, then try again.
# The button that stops a fade that runs. It puts the volume back.
window-fade-stop = stop the fade
# { $time } is a time, made by the sleep-left messages. Shown while a fade runs, beside the stop button.
window-fade-left = { $time } left
# Shown when the pointer rests on the fade's time left or its stop button.
window-fade-stop-hover = Closing the window stops the fade and puts the volume back.
# Said when the window or a command can't run a fade in the demo.
window-fade-demo = Fades are not in the demo. Start sonostune without --demo to try one.

# { $room } is a room name and { $level } a volume from 0 to 100.
announce-volume-failed = Couldn't set the volume of { $room } to { $level }, and it is louder than that now, so nothing was played. Check the room in the Sonos app, then try again.

# { $room } is a room name. { $level } is the volume it has now. { $was } is the volume it had before the announcement, which its volume limit now holds back.
announce-volume-limited = { $room } is at volume { $level } now, not { $was } as before, because of its volume limit.

# { $room } is a room name and { $got } the volume it has now.
announce-volume-theirs = The volume of { $room } was changed while the announcement played, so we left it at { $got }.

# { $room } is a room name.
announce-internal-room = Something went wrong while putting { $room } back. Check it in the Sonos app.

# { $room } is a room name.
announce-leader-missing = Couldn't find the room that leads the group of { $room }, so it did not hear the announcement. Try again in a moment.

voice-stopped = Stopped before the message was ready. Nothing was played.

# The phone has no text to speech voice, found when a message was to be read out.
voice-phone-missing = This phone has no text to speech voice to read a message with. Install one from your app store (Speech Services by Google is a common one), then try again. Nothing was played.

# { $language } is the name of a language, such as Nederlands.
voice-phone-no-data = The phone's voice has no voice data for { $language } yet. In Settings, search for "text to speech", open the voice's settings and install the voice data, then try again. Nothing was played.

# { $language } is the name of a language, such as Nederlands.
voice-phone-no-language = The phone's voice can't read { $language }. In Settings, search for "text to speech" and install a voice for it, or pick another language for sonostune under More, Language. Nothing was played.

voice-phone-failed = The phone's voice couldn't make the message. In Settings, search for "text to speech" and press the button that plays an example. If that stays silent, fix it there, then try again. Nothing was played.

# { $room } is a room name. { $level } is the ceiling. Said in the window, which keeps the ceiling while it is open.
ceiling-set-window = The volume in { $room } will not stay above { $level } while this window is open or the background service runs, whether the automatic profiles are on or off. With both closed, nothing keeps it.
# { $room } is a room name. { $level } is the ceiling. Said on the phone, which has no background service.
ceiling-set-phone = The volume in { $room } will not stay above { $level } while sonostune is open. With it closed, nothing keeps it.
# { $file } is a path. { $number } is a line number in it.
store-ceilings-bad-line = Line { $number } of { $file } isn't a ceiling. It should be a volume from 1 to 100, the room's id and its name. Fix that line, or delete the file and set the ceilings again.
# { $file } is a path. { $max } is how many rooms at most.
store-ceilings-too-many = { $file } holds more than { $max } ceilings, which is more than sonostune keeps. Delete the ceilings of rooms you no longer use from that file, or delete the file and set the ceilings again.
# { $why } is the reason the ceilings could not be read, with what to do.
auto-volume-kept = The volume stays as it is, because the volume ceilings can't be read. { $why }
# { $room } is a room name.
cli-ceiling-already-running = Another sonostune is already looking after { $room }, and it keeps the ceilings too. Close it, then try again.

# { $asked } is the volume that was asked for. { $level } is the volume the alarm got. { $room } is a room name.
alarm-volume-capped = The alarm was asked for volume { $asked }, but { $room } has a volume ceiling of { $level }, so it rings at { $level }.

## The picture of a measurement

# The key to the filled square on the picture of a measurement: a band that really changed.
picture-real = real change

# The key to the hollow square on the picture: a band whose change is within the measurement's own noise.
picture-noise = within the noise

# The unit of the up and down scale on the picture.
picture-axis-db = dB

# The line at the bottom of the picture that anyone can post.
picture-footer = Made with sonostune

# { $file } is the file the picture was saved to.
picture-saved = Saved the picture to { $file }.

# { $example } is a file name that ends in .png.
picture-needs-png = The picture has to be a .png file. Give it a name that ends in .png, for example { $example }, and try again.

# { $file } is the file that could not be written. { $why } is the reason, as the computer says it.
picture-write-failed = Could not save the picture to { $file }: { $why }. Check that the folder exists and that you may write there, then try again.

# The button under a measurement's chart that saves it as a picture to share.
window-measure-picture = save as picture

# Said when the mouse is over the picture button.
window-measure-picture-tip = Save this chart as a picture with the date and what was compared. Your room's name and your microphone's name are not in it.

# { $file } is a file that is already there. The picture is not written over it.
picture-exists = There is already a file at { $file }, and it was left as it is. Pick another name for the picture, or delete that file, and try again.

# Said in the demo when a backup is asked for: the demo has no real rooms.
demo-no-backup = The demo has no real rooms, so there is nothing to back up or put back. Your own speakers can do it.

## A suggestion from a measurement (src/domain/suggest.rs, src/app/suggest.rs)

# { $db } is a whole number of dB, { $hz } a frequency in Hz, { $name } the setting (the sub, bass or treble) and { $value } the level to try, for example -2.
suggest-bass-louder = At the spot where you measured, the bass is { $db } dB louder than the rest of the sound around { $hz } Hz. This is only a suggestion: try { $name } { $value }, then measure again.
suggest-bass-quieter = At the spot where you measured, the bass is { $db } dB quieter than the rest of the sound around { $hz } Hz. This is only a suggestion: try { $name } { $value }, then measure again.
suggest-treble-louder = At the spot where you measured, the treble is { $db } dB louder than the rest of the sound around { $hz } Hz. This is only a suggestion: try { $name } { $value }, then measure again.
suggest-treble-quieter = At the spot where you measured, the treble is { $db } dB quieter than the rest of the sound around { $hz } Hz. This is only a suggestion: try { $name } { $value }, then measure again.
# { $wobble } is a number of dB: how much the measurement differs from itself.
suggest-confidence = The measurement differs from itself by about { $wobble } dB at that one spot, and this is more than that. It only knows that spot: the sound can be different a step away, so listen where you sit. Rooms are rarely flat, so it may also be how you like it.
suggest-flat = Nothing in this measurement stands out clearly enough to act on. A difference smaller than the measurement's own wobble (how much it differs from itself when nothing changes) is left out. There is nothing to try.
suggest-noisy = This measurement is too noisy to suggest anything.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-other-louder = The sound is { $db } dB louder than the rest around { $hz } Hz, but no setting on this speaker moves that part of the sound, so there is nothing to try.
suggest-other-quieter = The sound is { $db } dB quieter than the rest around { $hz } Hz, but no setting on this speaker moves that part of the sound, so there is nothing to try.
# { $name } is a setting (the sub, bass or treble) and { $value } the level it is at.
suggest-at-limit = The setting "{ $name }" is already at { $value }, as far as it goes that way, so there is nothing more to try there.
# { $name } is the setting that was measured.
suggest-changed = The setting "{ $name }" was changed after this measurement, so it no longer describes the speaker.
# { $command } is a command to type, keep it as it is.
suggest-none-saved = There is no saved measurement yet. Measuring plays a test sound in the room and listens with a microphone. Make one with: { $command }
# { $skips } is lines about files that were skipped, each ending with a new line, or nothing.
suggest-skipped = { $skips }A newer measurement could not be read, so a suggestion from an older one could be wrong.
# { $name } is the setting that was suggested to be changed.
suggest-moved = The setting "{ $name }" was changed since the suggestion was made, so nothing was changed. Ask for the suggestion again.
# { $change } is what was changed, for example "sub -> -2". { $command } is a command to type, keep it as it is.
suggest-tried = Tried it: { $change }. Measure again to see what it did. To take it back, type: { $command }
# { $command } is a command to type, keep it as it is.
cli-suggest-try = To try it, type: { $command }
cli-suggest-title = A SUGGESTION FROM YOUR LAST MEASUREMENT
# The button under a suggestion in the window, and what it says after it was pressed.
window-suggest-try = try it
# { $change } is what was changed, for example "sub -> 0".
window-suggest-tried = Tried it: { $change }. Measure again to see what changed, or press undo to take it back.
suggest-old = This measurement is from an older version of sonostune and does not say where the sub, bass and treble were, so a suggestion from it could be wrong.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-dip = The sound is { $db } dB quieter than the rest around { $hz } Hz at the spot where you measured. A narrow dip like this is usually the room, and more bass barely fills it, so the dials are left alone. Try moving the speaker or your seat a little, then measure again.
suggest-rolloff = The top of the sound is { $db } dB quieter than the rest, most of all around { $hz } Hz. That can be the microphone and not your room, so the treble dial is left alone. Check with another microphone before you change anything.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-bright = The top of the sound is { $db } dB louder than the rest, most of all around { $hz } Hz. That can be the microphone and not your room, so the treble dial is left alone. Check with another microphone before you change anything.
# The line under the chart in the window when a measurement has nothing to suggest.
window-suggest-none = Nothing to suggest from this measurement.
# { $room } is the name of the room.
suggest-other-room = None of the saved measurements was made in { $room }. Measurements from older versions do not say which room they were made in.

# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-peak = The sound is { $db } dB louder than the rest around { $hz } Hz at the spot where you measured. A narrow peak in the bass like this is often a room effect that is there at this seat and gone a step away, so the dials are left alone. Try the measurement from another seat, or moving the speaker a little, then measure again.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-low-rolloff = The low bass is { $db } dB quieter than the rest of the sound, around { $hz } Hz and below. Many microphones, especially in laptops and phones, do not pick up low bass well, so this may be the microphone and not your room. The sub and bass dials are left alone. Check with another microphone before you change anything.
# { $command } is a command to type, keep it as it is.
suggest-measure-again = Measure again, in a quiet room with the microphone at your seat: { $command }
# { $button } is the name of the measure button in the window.
suggest-measure-again-window = Measure again with the "{ $button }" button, in a quiet room with the microphone at your seat.
# { $days } is a whole number of days. Keep the keys one and other.
suggest-age = { $days ->
    [one] This measurement is { $days } day old. Rooms and settings change, so it may no longer fit.
   *[other] This measurement is { $days } days old. Rooms and settings change, so it may no longer fit.
  }

# The sub helper (src/app/subfit.rs): it steps the sub through a few levels and says which is flattest.
# { $room } is a room name.
subfit-no-sub = { $room } has no Sonos Sub, so there is no sub level to compare. Add a sub to the room in the Sonos app, then try again.

# { $max_range } and { $max_step } are numbers.
subfit-bad-range = How far to go from the sub's level is a whole number from 1 to { $max_range }, and the step is a whole number from 1 to { $max_step } that is not more than that. Pick numbers in those ranges, then try again.

# { $now } is the sub level now, like +4.
subfit-nothing-to-try = The sub is at { $now }, and no other level fits between -15 and +15 with that step. Pick a smaller step, then try again.

# Said on two lines. { $room } is a room name. { $now } is the sub level now. { $levels } is a list of the other levels it will be tried at. { $noise } is a number of seconds. { $vol } is a volume.
subfit-intro = The sub in { $room } is at { $now }. This plays pink noise (a steady hiss) and tries it at { $levels }, for about { $noise } seconds of noise in all at volume { $vol }.
    The sub goes back to { $now } at the end unless you pick a result. Put the computer where you sit and keep the room quiet.

# { $n } and { $total } are round numbers. { $level } and { $now } are sub levels like +4.
subfit-round = Round { $n } of { $total }: the sub at { $level }, against { $now }.

# { $level } is a sub level like +4. A column heading, short.
subfit-column = sub { $level }

# { $level } is a sub level like +4. A column heading, short: the level the sub is at now.
subfit-column-now = sub { $level } (now)

# The label of the row that says how uneven each column is, in dB. Short.
subfit-uneven-label = uneven

# { $from } and { $to } are frequencies in Hz.
subfit-heading = How even the sound is from { $from } to { $to } Hz for each sub level, in dB, with the average of those bands taken out. The number after the plus or minus is how far to trust it. The last row is how uneven each level is: lower is flatter.

# { $level } is a sub level like +4. { $from } and { $to } are frequencies in Hz. { $better } is a number of dB.
subfit-winner = The sub at { $level } is the flattest between { $from } and { $to } Hz. It is { $better } dB smoother than the next best.

# { $level } is a sub level like +4.
subfit-winner-now = The sub is already at the flattest level, { $level }. Nothing to change.

# { $flag } is an option: keep it as it is.
subfit-no-winner = No clear winner. The sub levels differ by less than this measurement can tell apart. Trust your ears, or measure again with more rounds ({ $flag }).
# { $low } and { $high } are sub levels, for example "+2". Said when the flattest level depends on how much the microphone is taken to roll off in the bass.
subfit-mic-may-explain = No clear winner. Which level looks flattest depends on how much the microphone rolls off in the bass, and a computer or phone microphone can explain that. The flattest level lies somewhere between { $low } and { $high }. More rounds will not change that, so trust your ears.

# { $from } and { $to } are frequencies in Hz. { $flag } is an option: keep it as it is.
subfit-too-few = The microphone did not hear enough of { $from } to { $to } Hz to judge. Move the microphone closer to the sub, or measure a little louder ({ $flag }), then try again.

# { $level } is the level that came out flattest, like +4. { $now } is the level the sub is at now.
subfit-ask = Set the sub to { $level }? Type y and press Enter to set it. Anything else leaves it at { $now }.

# { $now } is a sub level like +4.
subfit-left = The sub is at { $now }, where it was.

# { $level } is a sub level like +4. { $command } is a command: keep it as it is.
subfit-hint = To set the sub to { $level }, run { $command }.

# { $level } is a sub level like +4.
subfit-set = The sub is now at { $level }.

# { $level } is a sub level like +4. { $command } is a command: keep it as it is. { $why } is the reason, which ends the message.
subfit-set-failed = Could not set the sub to { $level }. Set it yourself with { $command }. The reason: { $why }

# { $now } is a sub level like +4: what the speaker said it is at.
subfit-set-reads-other = the speaker says it is at { $now }

# --- a profile for a while (src/app/hold.rs)

# { $text } is what the person typed.
hold-unreadable = Couldn't read "{ $text }" as a length of time. Type it like 30m, 2h or 1h30m.
hold-too-short = That is too short. Use at least 1 minute, for example 30m.
# { $hours } is the longest a profile can be held, a whole number made from the program's own limit.
hold-too-long = { $hours ->
    [one] That is too long: a profile can be held for { $hours } hour at most. Use a shorter time, for example 2h.
   *[other] That is too long: a profile can be held for { $hours } hours at most. Use a shorter time, for example 2h.
  }
# { $profile } is the name of the profile, { $left } how long it stays on, made by the sleep-left messages.
hold-on = '{ $profile }' is on for { $left }. Then the sound from before comes back. Anything you change yourself meanwhile stays as you set it.
hold-time-up = Time is up.
hold-stopped = Stopped.
# { $profile } is the name of the profile.
hold-back = The sound from before '{ $profile }' is back. Anything you changed yourself meanwhile was left as you set it.
hold-internal-error = sonostune hit an internal error. The sound was put back as far as it could be. Check it with sonostune status.
# { $why } is the reason from the computer.
hold-no-ctrlc = Couldn't set up Ctrl-C, so the profile couldn't promise to put the sound back, and didn't start ({ $why }). Try again, or use the window.
# Ctrl-C is a key combination: keep it.
cli-hold-intro = Keep sonostune open until then: it puts the sound back when the time is up. Ctrl-C ends it now and puts the sound back.
cli-hold-stopping = ending now and putting the sound back, one moment
cli-hold-waiting = still putting the sound back. Press Ctrl-C once more to quit without that.
cli-hold-quitting = quitting without putting the sound back
window-hold-title = for a while
# The link beside the Save this sound button on the computer's Sound tab: it opens the length and the profile for a hold.
window-hold-switch = Switch for a while
window-hold-needs-open = sonostune has to stay open for the sound to come back
window-hold-start = which profile
window-hold-length = how long
# { $profile } is the name of the profile, { $left } the time left, made by the sleep-left messages.
window-hold-running = '{ $profile }' is on, { $left } left
window-hold-end = end now
window-hold-ending = Putting the sound back.
window-hold-tip = Switch to the profile above for this long, then put the sound from before back. A setting you change yourself meanwhile stays as you set it.

# The demo has made-up rooms, so a profile can't be held there.
demo-no-hold = The demo can't wait for hours. Leave out --for to try the profile now.

# { $command } is a command to type: keep it exactly as it is. Said after a scene ran in the demo.
demo-scene-no-undo = In the demo every run starts again from the made-up room, so there is nothing to take back later. On your own speaker, { $command } takes a scene back.

## Blind listening test (src/app/blind.rs, #130)
# { $min } and { $max } are numbers.
blind-bad-rounds = The number of rounds goes from { $min } to { $max }. Pick a number in that range, then try again.
# { $rounds } is the number of rounds asked for. { $min } and { $max } are the fewest and the most rounds.
blind-too-few-rounds = { $rounds ->
    [one] { $rounds } round is too few: with so few, even every answer going the same way can happen by luck, so the test could not tell you anything. Pick a number from { $min } to { $max }, then try again.
   *[other] { $rounds } rounds are too few: with so few, even every answer going the same way can happen by luck, so the test could not tell you anything. Pick a number from { $min } to { $max }, then try again.
  }
# { $name } is the name of a setting. { $list } is a list of the names of the settings that can be compared. { $command } and { $help } are commands to copy.
blind-not-able = { $name } can't be compared this way. These can: { $list }. Pick one of them, for example { $command }. The words to type are in { $help }. Then try again.
# { $name } is a setting that is on or off.
blind-values-for-switch = { $name } is on or off, so there are no two values to give. Leave them out, then try again.
# { $name } is a setting with levels. { $min } and { $max } are its lowest and highest level. { $command } is a command to copy.
blind-values-needed = { $name } goes from { $min } to { $max }. Give the two levels to compare, for example { $command }. Then try again.
# { $raw } is what was typed. { $command } is a command to copy.
blind-values-two = We need two numbers to compare, for example { $command }. We got '{ $raw }'. Try again.
# { $name } is the name of a setting. { $why } says what the speaker lacks, for example "this speaker has no sub connected".
blind-setting-missing = Can't compare { $name }: { $why }. Pick another setting, then try again.
# { $name } is the name of a setting.
blind-cant-read = We couldn't read what { $name } is now, so we couldn't put it back afterwards, and nothing was changed. Try again in a moment, or check the speaker in the Sonos app.
# { $command } is the command that turns the sound back on.
blind-muted = The speaker is muted, so you couldn't hear a difference. Tap muted in the window to turn the sound back on, or run { $command }, then try again.
# Said on the phone, which has no command line.
blind-muted-phone = The speaker is muted, so you couldn't hear a difference. Tap muted to turn the sound back on, then try again.
# { $room } is a room name.
blind-nothing-playing = Nothing is playing in { $room }. Start some music first, then try again. sonostune starts nothing for this test, it only changes the setting while your music plays.
blind-busy-here = Something else in sonostune is using this room (a measurement, automatic profiles, or putting the sound back). Wait a moment, then try again.
# { $room } is a room name.
blind-busy-elsewhere = Another sonostune is using { $room }. Close it, then try again.
# { $said } is a message about the speaker not being back.
blind-pending = { $said } Sort that out first, then try again.
blind-stopped-early = Stopped before it started. Nothing was changed.
# { $why } is the reason from the computer.
blind-note-stays = The note about this test could not be removed ({ $why }). It is harmless, and sonostune clears it at the next start.
blind-internal = sonostune hit an internal error during the listening test.
# { $name } is a setting. { $want } is the value it should have, for example "+2".
blind-not-verified = We couldn't check that { $name } is back to { $want }. Look in the Sonos app and set it by hand if it is not.
# { $name } is a setting. { $got } is what it is now and { $want } what it should be, for example "+2".
blind-not-back = { $name } is { $got } and should be { $want }. Set it back in the Sonos app. The next sonostune command also tries again.
# { $round } is the number of the round. { $a } and { $b } are the values that were behind A and B, for example "+2" or "on".
# { $pick } is a key the program picks: a, b or same. Keep the keys.
blind-round = Round { $round }: A was { $a } and B was { $b }. { $pick ->
    [a] You liked A.
    [b] You liked B.
   *[same] You heard no difference.
  }
# { $first } and { $second } are the two values, for example "off" and "on". The votes are numbers.
blind-tally = Votes for { $first }: { $first_votes }. Votes for { $second }: { $second_votes }. No difference heard: { $same }.
# { $name } is a setting. { $value } is the value that got more votes.
blind-winner = You preferred { $name } at { $value }.
blind-no-winner-stopped = You stopped early, so there is no winner.
blind-no-winner-tie = It was a tie, so there is no winner.
# { $votes } is the number of votes for the value that got more, { $of } the number of votes for either value, { $value } that value. Said when that many votes are too few to rule out luck.
blind-no-preference = { $of ->
    [one] No clear preference. { $votes } of { $of } vote went to { $value }, which is too few to rule out luck. Run the test again, or trust your ears.
   *[other] No clear preference. { $votes } of { $of } votes went to { $value }, which is too few to rule out luck. Run the test again, or trust your ears.
  }
# { $name } is a setting. { $value } is what it is now and { $was } what it was. { $command } is a command to copy.
blind-is-kept = { $name } stays at { $value }. To go back to { $was }, run { $command }.
# { $name } is a setting and { $was } the value it is back to.
blind-is-back = { $name } is back to { $was }.

## Blind listening test, command line (src/ui/cli.rs, #130)
# { $name } is the name of a setting, { $room } a room name, { $rounds } a number.
cli-blind-intro = Listening test for { $name } in { $room }: { $rounds } rounds. Keep your music playing. In each round you hear A, then B, and say which you like better. We only say which was which at the end.
# { $name } is the name of a setting and { $value } what it is now, for example "on" or "+2".
cli-blind-restores = { $name } goes back to { $value } when you are done, unless you choose to keep the winner.
# { $round } and { $rounds } are numbers.
cli-blind-round = Round { $round } of { $rounds }
# { $label } is the letter A or B.
cli-blind-listen = Listen to { $label }, then press Enter. Type q to stop.
# The letters are what you type. Keep them.
cli-blind-pick = Which sounded better? Type a or b. Type s if you heard no difference, r to hear them again, or q to stop.
# The letters are what you type. Keep them.
cli-blind-bad-answer = Type a, b, s, r or q.
# { $name } is the name of a setting. { $value } is the winner and { $was } what it was before, for example "on" or "+2". The word yes is what you type. Keep it.
cli-blind-keep-ask = Keep { $name } at { $value }? Type yes to keep it, or press Enter to put it back to { $was }.
cli-blind-stopping = stopping and putting your setting back, one moment
# Ctrl-C is a key combination: keep it.
cli-blind-waiting = still putting your setting back. Press Ctrl-C once more to quit without that.
cli-blind-quitting = quitting without putting the setting back. Run sonostune recover to put it back.
# { $why } is the reason from the computer.
cli-blind-no-ctrlc = Couldn't set up Ctrl-C, so the test couldn't promise to put your setting back, and didn't start ({ $why }). Try again.

## Blind listening test, review fixes (#130)
# { $why } is the reason from the computer.
blind-no-note = We couldn't save the note that lets sonostune put your setting back after a crash ({ $why }). So we didn't start, and nothing was changed. Check that the settings folder can be written to, then try again.
cli-blind-silent = The music stopped, so the test is paused. Start your music again, then press Enter to carry on, or type q to stop.

## Seats: measuring more than one seat and comparing them

# { $max } is a whole number of characters. { $command } is a command to type. Keep it exactly as it is.
seat-bad-name = A seat name needs between 1 and { $max } characters. Pick a short name, for example: { $command }

# { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number of seats. { $command } is a command to type. Keep it exactly as it is.
seats-need-two = { $count ->
    [one] { $skips }There is { $count } seat measured, and a comparison needs two. Move the microphone to the next seat and run: { $command }
   *[other] { $skips }There are { $count } seats measured, and a comparison needs two. Move the microphone to the next seat and run: { $command }
  }

# { $count } is a whole number of seats.
seats-other-room = { $count ->
    [one] { $count } seat was measured in another room and is left out.
   *[other] { $count } seats were measured in another room and are left out.
  }

seats-none-differ = The seats sound alike. No band differs by more than the measurements' own wobble, so we can't tell the seats apart.
seats-cant-judge = These files are from an older version and have no noise check, so nothing could be judged. Measure the seats again to compare them.

# { $count } is a whole number of bands.
seats-too-quiet = { $count ->
    [one] { $count } band was too quiet to judge in at least one pair of seats. Measure again with the room as quiet as you can.
   *[other] { $count } bands were too quiet to judge in at least one pair of seats. Measure again with the room as quiet as you can.
  }

# { $from } and { $to } are frequencies in Hz, as numbers. { $louder } and { $quieter } are seat names. { $db } is a number of dB.
seats-widest = The seats differ most between { $from } and { $to } Hz: { $louder } is { $db } dB louder than { $quieter } there.
# { $hz } is a frequency in Hz, as a number. { $louder } and { $quieter } are seat names. { $db } is a number of dB.
seats-widest-one = The seats differ most around { $hz } Hz: { $louder } is { $db } dB louder than { $quieter } there.

# The title of the seat screen. Said in capital letters.
cli-seats-title = THE SEATS, SIDE BY SIDE
# { $name } is the name of a seat. { $vol } is the volume, a number. { $file } is the name of the saved file.
cli-seats-line = { $name } was measured at volume { $vol } ({ $file }).
# Above the table of bands. The levels are in dB, with the overall loudness of each seat taken out.
cli-seats-table = Only the bands where the seats differ by more than the wobble are listed. Levels are in dB.
# { $seat } is the name of a seat.
cli-measure-seat = Put the microphone at { $seat }, where you would sit. The result is saved under that name.
# { $seat } is the name of a seat. { $next } and { $compare } are commands to type. Keep them exactly as they are.
cli-measure-seat-saved = Saved as the seat { $seat }. For another seat, move the microphone and run { $next }. To compare the seats, run { $compare }.

# Said when the seats were not all measured with the same microphone.
seats-different-mic = These seats were not measured with the same microphone, so a difference between them may come from the microphone and not from the seat. Measure the seats again with one microphone.
# Said when the seats were measured with different speaker software.
seats-different-software = These seats were measured with different speaker software, so a difference between them may come from an update and not from the seat. Measure the seats again to be sure.
seats-no-bands = These seats have no bands in common, so there is nothing to compare. Measure the seats again with the same settings.

## Profiles from the app icon and from an NFC tag (src/app/tag.rs)

# Said when a tag is tapped that is not one sonostune wrote, or one that is damaged. Nothing was changed.
tag-not-ours = This is not a sonostune tag, or it can't be read, so nothing was changed. Write the tag again from the Profiles section of the sonostune app.

# { $profile } is the name of a profile. Said when a tag or an icon shortcut asks for a profile that is not on this phone. Nothing was changed.
tag-no-profile = There is no profile called { $profile } on this phone, so nothing was changed. Save it in the sonostune app, or write the tag again with a profile you have.

# { $room } is the room name the tag holds. Said when it is not one of the rooms the app knows.
tag-room-unknown = sonostune doesn't know a room called { $room }, so nothing was changed. Open sonostune once so it can find your rooms, or write the tag again.

# { $room } is the name of a room. Said when the room did not answer.
tag-room-unreachable = Couldn't reach { $room }, so nothing was changed. Check that it is on and on the same Wi-Fi as your phone, then tap the tag again.

# Writing a tag, in the window of the phone's app.
window-tag-title = Write a profile to an NFC tag
window-tag-tip = Write this profile to a tag. Tapping the tag later switches the room to it.
window-tag-hint = The tag holds only the name of this room and the name of the profile. Tapping it switches the room, even when sonostune is closed.
# { $room } is the name of a room, { $profile } the name of a profile.
window-tag-waiting = Hold the back of your phone against the tag for { $profile } in { $room }. Keep it still until this says it is done.
# { $room } is the name of a room, { $profile } the name of a profile.
window-tag-done = Done. Tapping this tag switches { $room } to { $profile }.
window-tag-too-small = That tag is too small. Use a bigger one, for example an NTAG215, and try again.
window-tag-locked = That tag is locked, so nothing was written. Use a blank tag.
window-tag-failed = The tag could not be written. Hold your phone still against it and try again.
window-tag-off = NFC is switched off. Turn it on in your phone's settings, then try again.
window-tag-cancel = cancel

# Said when the room's name or the profile's name is too long to put on a tag.
window-tag-name-too-long = That room or profile name is too long for a tag. Use a shorter name, then try again.
# Said when the tag already holds something that is not from sonostune. Nothing was written.
window-tag-occupied = That tag holds something else, or sonostune can't see that it is empty, so nothing was written. Use a blank NTAG, or a tag you wrote with sonostune.

# Soft alarms (src/app/soft.rs) and the sleep timer with a fade (src/app/sleep.rs).
# { $length } and { $time } are times, made by the sleep-left messages.
sleep-fade-too-long = The fade ({ $length }) has to be shorter than the sleep timer ({ $time }). Use a shorter fade, or a longer timer.
# { $room } is a room name. { $length } and { $start } are times, made by the sleep-left messages.
sleep-fade-plan = The volume on { $room } fades down over the last { $length }, starting in { $start }. Keep sonostune open until then. If it is closed, the sleep timer still stops the music, but without the fade.
# { $room } is a room name. { $command } is a command, shown as it is.
sleep-fade-stopped-waiting = Stopped waiting. The volume on { $room } was not changed and there will be no fade. The sleep timer still stops the music when it ends. To cancel the timer, run: { $command }
# { $room } is a room name.
sleep-fade-timer-gone = The sleep timer on { $room } was cancelled, so there is no fade. The volume was not changed.
# { $room } is a room name.
sleep-fade-timer-changed = The sleep timer on { $room } was changed while sonostune waited, so there is no fade. The timer as it is now still applies, and the volume was not changed.
# { $room } is a room name.
sleep-fade-nothing-playing = Nothing is playing on { $room }, so there is no fade. The volume was not changed. The sleep timer is still set.
# { $room } is a room name. { $why } is the reason, a whole sentence.
sleep-fade-not-run = The fade on { $room } did not start, so the volume was not changed. The sleep timer still stops the music, but without the fade. { $why }
# { $room } is a room name.
sleep-fade-timer-still = The sleep timer on { $room } is still set and stops the music when it ends.
# Said when --fade is used without a time to fade over. { $command } is a command, shown as it is.
cli-sleep-fade-needs-time = A fade goes with a sleep time. Give the time first, for example: { $command }
# { $command } is a command, shown as it is.
soft-nowhere-to-keep = Sonostune has no settings folder to keep soft alarms in, so it can't make one. Make sure sonostune may write to its settings folder, then try again. To see where it is, run: { $command }
# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-soft-cant-read = can't read { $file } ({ $why }). Soft alarms are not brought up until that is fixed. Delete that file and make the soft alarms again.
# { $least } is a volume (a number). { $room } is a room name.
soft-volume-low = A soft alarm needs a volume of { $least } or more, so it has somewhere to climb to. A volume ceiling on { $room } counts too. Pick a louder volume with --volume, or lift the ceiling.
# { $start } is a volume (a number).
soft-no-number = The speaker did not say which number the alarm got, so sonostune can't bring it up. It rings at volume { $start }, softer than you asked for. Set its volume in the Sonos app.
# { $why } is the reason from the computer.
soft-not-kept = The alarm was not made, because sonostune couldn't keep the soft alarm ({ $why }). Make sure sonostune may write to its settings folder, then try again.
# { $why } is the reason from the computer. { $id } is the number of an alarm. { $command } is a command, shown as it is.
soft-not-kept-alarm-stays = Sonostune couldn't keep the soft alarm ({ $why }), and the alarm it made (number { $id }) could not be taken away again. It rings at a lower volume than you asked for. To remove it, run: { $command }
# The alarm was taken away again because another sonostune held the list of soft alarms for too long.
soft-list-busy = The alarm was not made, because another copy of sonostune was changing the list of soft alarms just then. Wait a moment and try again.
# { $asked } is the volume that was asked for. { $level } is the volume the alarm climbs to. { $room } is a room name.
soft-capped = { $room } has a volume ceiling of { $level }, so the alarm climbs to { $level } and not to { $asked }.
# { $to } and { $start } are volumes (numbers). { $length } is a time, made by the sleep-left messages. { $command } is a command, shown as it is.
# { $service } is a command to type: keep it exactly as it is.
soft-added = It starts at volume { $start } and climbs to { $to } over { $length } while sonostune runs: keep the window open, install the background service ({ $service }) or leave { $command } running. Without one of them the alarm still rings, but only at volume { $start }.
# { $why } is the reason from the computer.
soft-log-cant-read = Couldn't read the soft alarms, so none was brought up ({ $why }).
# { $room } is a room name. { $why } is the reason, a whole sentence.
soft-log-not-run = A soft alarm started in { $room }, but it was not brought up. { $why }
# { $room } is a room name.
cli-soft-header = Watching { $room } for soft alarms. Leave sonostune open. When an alarm starts, the volume climbs to the one you chose. Press Ctrl-C to stop.
# { $room } is a room name. { $command } is a command, shown as it is.
cli-soft-none = No soft alarm is set up in { $room }. Make one with: { $command }
# { $why } is the reason from the computer.
soft-log-cant-ask = Couldn't ask the speaker about its alarms or its clock, so no soft alarm was brought up ({ $why }).
# Said when the speaker did not tell what time it is.
soft-log-no-clock = The speaker did not say what time it is, so sonostune can't tell if an alarm is ringing and no soft alarm was brought up.
# { $room } is a room name.
sleep-fade-computer-slept = This computer went to sleep while sonostune waited, so the fade did not start on time and there is no fade. The volume on { $room } was not changed. The sleep timer on the speaker is not affected by this.
# { $room } is a room name. Said when an alarm started over music that was already playing.
soft-log-interrupted = An alarm started in { $room } while music was playing at the alarm's own volume, so sonostune could not tell that it rang and left the volume alone.

# --- say something or play a sound in the rooms

window-announce-text-hint = Your message
window-announce-say = say it
# Shown on the greyed out say button when no words are typed yet.
window-announce-say-tip = Type what the speaker should say first.
window-announce-sound = play a sound
window-announce-sound-tip = Pick a sound file from this computer, like a doorbell.
window-announce-here = this room
window-announce-everywhere = every room
window-announce-own-volume = own volume
window-announce-volume-tip = Play the announcement at its own volume. A room with a volume limit stays under it.
window-announce-room-volume = plays at the room's volume
window-announce-stop = stop
window-announce-working = Playing. The music comes back when it is done.
window-announce-stopping = Stopping and putting the music back.
window-announce-stopped = Stopped.
window-announce-declined = Nothing was changed.
window-announce-crashed = Something went wrong inside sonostune while announcing. Check the volume and the music in the Sonos app.

# Said under the greyed out "say it" buttons, when a restore is open or running.
window-announce-wait-restore = Waiting for the restore to finish.
# Said under the greyed out "say it" buttons, when a profile is held for a while.
window-announce-wait-held = A profile is held for a while and changes the sound. Try again when that ends.
# Said under the greyed out "say it" buttons, when a fade changes the volume.
window-announce-wait-fade = A fade is changing the volume. Try again when the fade ends.

# Said next to the volume, the fade and the profile buttons while an announcement plays and the room is put back afterwards.
window-announcing-hold = The volume and profiles are locked while the announcement plays. They come back when it ends.

# A clock rule that starts a favourite (#207).
# { $word } is +play, keep it exactly as it is.
rule-play-name = { $word } needs the name of a favourite after it, like: any 07:00-09:00 { $word } "Morning radio". The name can't have a quote mark in it or start with a plus sign. Put { $word } after the profile or +lead, and put +volume, +light, +lock or +ceiling after the name.
# { $word } is +volume and { $play } is +play, keep them exactly as they are.
rule-volume-needs-play = { $word } only goes with { $play }, like: any 07:00-09:00 { $play } "Morning radio" { $word } 15
# { $word } is +play, keep it exactly as it is.
rule-play-clock-only = { $word } only works in a rule that has a time and no source, like: any 07:00-09:00 { $word } "Morning radio". A rule that follows the TV or the music can't start other music.
# { $word } is +play, keep it exactly as it is.
rule-play-join = { $word } can't go in the same rule as +join. Use +lead, so this room plays the music and the other rooms join it, like: any 07:00-09:00 +lead Kitchen { $word } "Morning radio"
# { $name } is the name of a Sonos favourite. Follows "when ..., " in a rule.
rule-action-play = start { $name }
# { $name } is the name of a Sonos favourite and { $level } a volume from 1 to 100.
rule-action-play-volume = start { $name } at volume { $level }
# { $name } is the name of a favourite, { $room } a room, { $because } is why the rule is in charge.
auto-play-started = Started { $name } in { $room } ({ $because }). It is paused when the rule ends, if it is still playing.
# { $volume } is the volume the music started at, never above the room's ceiling.
auto-play-started-volume = Started { $name } in { $room } at volume { $volume } ({ $because }). It is paused when the rule ends, if it is still playing.
# { $room } is a room name and { $name } the name of a favourite.
auto-play-busy = { $room } is already playing, so { $name } was not started.
# { $name } is the name the rule asks for and { $command } is a command to type.
auto-play-missing = There is no favourite called { $name }, so nothing was started. See the names with { $command }, or fix the rule.
# { $name } is the name of a favourite.
auto-play-queue = { $name } is a playlist or an album. A rule can only start a station or a single song, because a playlist would replace what is in the queue. Nothing was started. Pick another favourite, or play this one by hand.
# { $why } is a whole sentence with the reason.
auto-play-list-failed = Couldn't read the favourites, so nothing was started. { $why } Check that the speaker is on.
# { $name } is the name of a favourite, { $room } a room, { $why } a whole sentence with the reason.
auto-play-failed = { $name } would not start in { $room }. { $why } Check that the speaker is on.
# Said when a rule ends and the music it started is paused.
auto-play-paused = The rule is over: the music it started is paused.
# Said when a rule ends and what plays is not what the rule started.
auto-play-theirs = The music was left alone, because it changed since the rule started it.
# { $why } is a whole sentence with the reason.
auto-play-pause-failed = The rule is over, but the music it started could not be paused. { $why } We try again in a few seconds.
# { $command } is a command to type.
auto-play-final-left = The rule is over, but the music it started is still playing. Pause it in the window or the Sonos app, or run { $command }.
# Part of what a note says the speaker had, joined by the list-comma message.
note-held-music = music a rule started was playing
# The note holds a digest that is not one we write, so it is not used.
note-bad-music = the note holds music we would not have kept, so it is not used
# The label before the name of a favourite that a rule with a time starts.
window-auto-play = start the favourite
# Hint in the box for the name of a favourite. Leave it empty for no music.
window-auto-play-hint = Morning radio
# Hint in the box for the volume the music starts at, 1 to 100. Leave it empty to keep the volume.
window-auto-play-volume-hint = volume
# Said when the music at the end of a rule is not what the rule started, so the volume is not raised.
auto-play-volume-stays = The volume stays where it is, so it does not get louder under music you chose.
# In the list of what was left alone because it changed since: the music a rule started.
recover-item-music = the music

# { $word } is +days, keep it exactly as it is.
rule-days-value = { $word } needs days after it, like: any 06:57-08:00 +lead Kitchen { $word } weekdays, or { $word } mon,wed,fri
# { $rule } is the rule in a sentence, made by the rule-says messages. { $days } says which days, like "Mon to Fri".
rule-says-days = { $rule }, but only on { $days }
# { $room } is a room name.
alarm-with-itself = { $room } is the room the alarm is in. Name the other rooms that should ring with it.
# { $room } is a room name.
alarm-with-comma = The room '{ $room }' has a comma in its name, so it can't be used here. Rename it in the Sonos app, then try again.
# --with is a flag: keep it exactly as it is.
alarm-with-none = --with needs the names of other rooms, like: --with Kitchen, Bathroom
# --days is a flag: keep it exactly as it is.
alarm-with-once = An alarm that rings once can't bring other rooms in, because the grouping repeats every week. Add --days daily, --days weekdays or --days mon,wed,fri.
# --with and --soft are flags: keep them exactly as they are.
alarm-with-soft = --with and --soft can't be used together yet. Pick one for this alarm.
# { $why } is the reason from the computer.
alarm-with-not-kept = The alarm was not made, because sonostune couldn't keep the grouping ({ $why }). Make sure sonostune may write to its settings folder, then try again.
# { $why } is the reason from the computer. { $command } is a command, shown as it is.
alarm-with-not-kept-alarm-stays = Sonostune couldn't keep the grouping ({ $why }), and the alarm it made could not be taken away again. It rings in its own room only. To see it, run: { $command }
# The alarm was taken away again because another sonostune held the rules file for too long.
alarm-with-list-busy = The alarm was not made, because another copy of sonostune was changing the rules just then. Wait a moment and try again.
# { $command } is a command, shown as it is.
alarm-with-runs = The rooms only join while sonostune runs the rules, so keep { $command } running on a computer that stays on. If it isn't running, the alarm only rings in the rooms that happen to be grouped with it then.
# { $room } is the room of the alarm.
alarm-with-service = If you use the background service instead, it runs the rules only for the room you picked last, so the other rooms join only while { $room } is that room.
# { $command } is a command, shown as it is.
alarm-with-hidden = Another rule covers the same time, and the first rule that fits wins, so the rooms may not join. See the order with: { $command }
# { $command } is a command, shown as it is.
alarm-with-rule-stays = The grouping could not be removed. It is a rule: see your rules with { $command } and remove it there.
# Said after an alarm is removed.
alarm-with-rule-removed = The grouping is removed too.
# { $rooms } is a list of room names. It follows an alarm in the list.
cli-alarm-also = also in { $rooms }
# It follows an alarm in the list: the alarm rings in whichever rooms are grouped with its room.
cli-alarm-also-grouped = also in the rooms grouped with it
# { $rooms } is a list of room names. It sits under an alarm in the window.
window-alarm-also = Also rings in { $rooms }
# Under an alarm in the window: the speaker's switch is on, so it rings in whichever rooms are grouped with its room.
window-alarm-also-grouped = Also rings in the rooms grouped with it
# The hover text of the room menu in the add row.
window-alarm-with-tip = Pick other rooms that ring with the new alarm. They join this room a few minutes before it and go back to their own groups afterwards. That only happens while sonostune runs the rules.
# Said in the add row when a soft start and other rooms are both asked for, and as the hover text of the one that is switched off while the other is on.
window-alarm-soft-or-rooms = A soft start and other rooms can't be used together yet. Untick one of them.
# { $rooms } is a list of room names. { $room } is a room name. { $minutes } is a number of minutes.
alarm-with-added = { $minutes ->
    [one] It also rings in { $rooms }. { $minutes } minute before it starts, they join { $room }, and afterwards they go back to their own groups.
   *[other] It also rings in { $rooms }. { $minutes } minutes before it starts, they join { $room }, and afterwards they go back to their own groups.
  }

# { $rule } is the rule in a sentence, made by the rule-says messages. It is a rule that is switched off.
rule-says-off = { $rule } (switched off)
# { $on } is a key the program picks: is-on or is-off. Keep the keys.
alarm-with-rule-switched = { $on ->
    [is-on] The grouping is switched on again.
   *[is-off] The grouping is switched off too, so the rooms won't join.
  }
# { $on } is a key the program picks: is-on or is-off. Keep the keys. { $command } is a command, shown as it is.
alarm-with-rule-not-switched = { $on ->
    [is-on] The grouping could not be switched on, so the rooms won't join. See your rules with: { $command }
   *[is-off] The grouping could not be switched off, so the rooms still join at that time. See your rules with { $command } and remove or change it there.
  }

# { $word } is +alarm, keep it exactly as it is.
rule-alarm-value = { $word } needs the number of an alarm after it, like: { $word } 12. Only the command alarm add --with writes it, so you rarely need it.
# Said when the speaker did not say which number the new alarm got, so no rule was made for the other rooms. { $command } is a command, shown as it is.
alarm-with-no-id = The speaker did not say which number the alarm got, so sonostune did not add the rule that groups the other rooms. The alarm rings in this room. Remove it with { $command } and try again, or group the rooms yourself with a rule (see sonostune auto add).
# Said under a command line that has --with before the time. --with and the example are commands: keep them exactly as they are.
cli-with-last = --with takes every word after it as a room, so put it last, after the time and the other options, like: sonostune alarm add 07:00 --days weekdays --with Kitchen, Bathroom

## Window: blind test, sub helper and seats (#203)
window-section-seats = seats
window-seats-what = the same room at different seats
# Said when fewer than two seats are measured. There is no command in it.
window-seats-few = To compare seats, measure at least two. Press "measure the room", type a name for the seat in the box, sit where you listen and measure. Then move to the next seat, give that seat another name and measure again.
# { $name } is the name of a seat. { $vol } is the volume the noise played at, a number. { $when } is the date and time of the measurement.
window-seats-line = { $name } was measured at volume { $vol }, { $when }.
# Button: read the saved seats again.
window-seats-again = look again
# Label of the box where a seat is named, like sofa.
window-measure-seat = seat
# Grey example inside the empty box where a seat is named. A short name like sofa.
window-measure-seat-hint = sofa
window-measure-seat-tip = Name the place you measure at, for example sofa, to compare the seats afterwards under "seats". Leave it empty for an ordinary measurement.
# { $max } is a whole number of characters.
window-measure-seat-bad = A seat name has 1 to { $max } characters. Pick a short name, like sofa, or leave the box empty.
# Button: step the sub through a few levels and measure each.
window-subfit-button = find the best sub level
window-subfit-tip = Plays the noise at a few sub levels, one after the other, and says which one blends best with the bar. The sub goes back to where it was at the end.
# Heading above the chart of the sub at each level.
window-subfit-title = the sub at each level
window-subfit-chart = Each line is the sound across the bass at one sub level, with its average taken out. The flatter the line, the better the sub and the bar blend.
# Said when no sub level is clearly the flattest. There is no option to type in it.
window-subfit-no-winner = No clear winner. The sub levels differ by less than this measurement can tell apart. Trust your ears, or run the helper again with the room as quiet as you can.
window-subfit-too-few = The microphone did not hear enough of the bass to judge. Move the computer closer to the sub, or turn the volume up a little, then try again.
# Button: set the sub to the level that came out best. { $level } is a sub level like +4.
window-subfit-use = use this level ({ $level })
# Button: keep the sub as it is and hide the result.
window-subfit-leave = leave the sub as it is
# { $was } is the sub level the helper started at. { $now } is the level it is at now.
window-subfit-moved = The sub was at { $was } when the helper started and is at { $now } now, so the result no longer fits. Run the helper again.
# { $was } is a sub level like +4: where the sub is again.
window-subfit-done = The sub helper is done and the sub is back at { $was }. Nothing is changed until you press "use this level".
# { $level } is a sub level like +4. { $why } is the reason, which ends the message.
window-subfit-set-failed = Could not set the sub to { $level }. Set it with the sub slider in the window. The reason: { $why }
window-subfit-lost = The part that sets the sub stopped without an answer. Look at the sub slider to see where it is, and set it by hand if it is wrong.
window-subfit-demo = The demo has no microphone, so the sub helper has nothing to listen with. Connect to a real speaker to try it.
window-section-blind = blind test
window-blind-what = which sounds better, without knowing which is which
# Button: open the questions before a blind listening test starts.
window-blind-open = set up a blind test
# Heading of the box that asks before the test starts.
window-blind-title = this switches your sound while you listen
# { $name } is the name of a setting. { $rounds } is a number of rounds. { $was } is what the setting is now, for example "on" or "+2".
window-blind-explain = Your music keeps playing and sonostune switches { $name } between two values. In each of { $rounds } rounds you hear A, then B, as often as you like, and say which you prefer. It plays nothing itself, so start your music first. Only at the end do you see which was which. { $name } goes back to { $was } when you finish or stop, unless you keep the winner.
# Label before the settings to compare.
window-blind-pick = compare
# Label before the number of rounds.
window-blind-rounds = rounds
# Button: start the blind test.
window-blind-start = start the test
window-blind-busy = Something else is using this room (a measurement, or putting the sound back). Wait until it is done, then try again.
# Shown while the test gets ready.
window-blind-starting = starting the test
# { $round } and { $rounds } are numbers of rounds.
window-blind-round-listen = Round { $round } of { $rounds }. Press A and B to listen to each, as often as you like.
# { $round } and { $rounds } are numbers of rounds.
window-blind-round-pick = Round { $round } of { $rounds }. Which sounded better? Press "I like this one" while it plays, or switch again to compare.
# Button: the first of two things to listen to. Keep it short, one letter.
window-blind-a = A
# Button: the second of two things to listen to. Keep it short, one letter.
window-blind-b = B
# Button: you prefer what plays now.
window-blind-like = I like this one
# Button: you hear no difference between A and B.
window-blind-same = no difference
# Button: stop the test and put the setting back.
window-blind-stop = stop the test
window-blind-silent = The music stopped, so the test is paused. Start your music again, then press the button to carry on, or stop the test.
# Button: the music plays again, carry on with the test.
window-blind-resume = carry on
# Shown while the test stops and puts the setting back.
window-blind-ending = putting your setting back, one moment
# Shown at the top of the blind test's result on the phone when the text is large, because the buttons to choose are below the screen.
window-blind-answers-below = The buttons to choose are under the results. Scroll down.
# Button: keep the winner. { $value } is the winning value, for example "on" or "+2".
window-blind-keep = keep { $value }
# Button: put the setting back. { $was } is what it was, for example "on" or "+2".
window-blind-putback = put it back to { $was }
# Button: the test found no winner; close the question.
window-blind-ok = ok
# Button: hide the result of the last test.
window-blind-close = close
# { $name } is a setting. { $value } is what it is now and { $was } what it was.
window-blind-kept = { $name } stays at { $value }. To go back to { $was }, press undo.
window-blind-lost = The listening test stopped without an answer. Your setting may still be switched. Look at it in sonostune and set it back by hand, then try again.
# Said on a button that is off because a blind listening test has the room.
window-measure-blind-busy = A blind test is using this room. Finish or stop it first, then try again.

# { $to } and { $start } are volumes (numbers). { $length } is a time, made by the sleep-left messages. Said in the window after a soft alarm is made.
soft-added-window = It starts at volume { $start } and climbs to { $to } over { $length }, but only while this window is open or the background service runs. Without them the alarm still rings, but only at volume { $start }, softer than you asked for.
# { $to } and { $start } are volumes (numbers). { $length } is a time. Said on the phone, which has no background service.
soft-added-phone = It starts at volume { $start } and climbs to { $to } over { $length }, but only while sonostune is open. If it is closed, the alarm still rings, but only at volume { $start }, softer than you asked for.
# The choice next to the add button for a soft alarm. { $time } is a time, made by the sleep-left messages.
window-alarm-soft = start soft, over { $time }
# Shown under the alarm row while the soft choice is on.
window-alarm-soft-note = A soft alarm starts quiet and climbs to its volume, but only while sonostune is open or the background service runs. Without them, the alarm still rings, but only at its start volume, softer than you asked for.
# Said on the phone, which has no background service.
window-alarm-soft-note-phone = A soft alarm starts quiet and climbs to its volume, but only while sonostune is open. If it is closed, the alarm still rings, but only at its start volume, softer than you asked for.
# The choice in the sleep menu. { $time } is a time, made by the sleep-left messages.
window-sleep-fade = fade out over the last { $time }
# Shown when the pointer rests on the sleep fade choice.
window-sleep-fade-tip = The fade only runs while sonostune is open. If you close it, the sleep timer still stops the music, but without the fade.
# Shown beside the stop button while a sleep timer with a fade waits for its fade.
window-sleep-fade-waiting = fades out at the end
# Shown when the pointer rests on the stop button of a sleep timer with a fade.
window-sleep-fade-stop-hover = Stopping this, or closing the window, ends the fade. The sleep timer on the speaker stays and still stops the music.
# The label of the box for a rule's volume ceiling, in the rule form.
window-auto-ceiling = volume ceiling
# Hint in the ceiling box. Leave it empty for no ceiling.
window-auto-ceiling-hint = none
# Shown when the pointer rests on the ceiling box.
window-auto-ceiling-tip = While this rule fits, a volume above this number, 1 to 100, is turned down. This only happens while sonostune runs. Leave it empty for no ceiling.
# Said in the window when a sleep timer with a fade is stopped while it waits for the fade.
window-sleep-fade-stopped = The fade was stopped. The sleep timer on the speaker stays and still stops the music, without the fade.
# Said in the window when a time is picked with the fade choice on while a fade by hand runs.
window-sleep-fade-skipped = A fade is running, so the sleep timer was set without its fade. Stop the fade, then pick the time again to get both.
# Shown when the pointer rests on the sleep fade choice while it is greyed out.
window-sleep-fade-busy = A fade is already running or waiting. Stop it first, then try again.
# Shown beside the stop button while the volume of a sleep timer with a fade is going down, in the last part of the timer.
window-sleep-fade-now = fading out now
# Shown in the window when the part that brings soft alarms up crashed. It does not start again until the window is opened again.
window-soft-climb-stopped = A soft alarm stopped climbing because of a problem inside sonostune. Close and open the window again to start it. Until then a soft alarm rings at its quiet start volume.

# The newest-version check (src/app/version.rs, #211). { $current } is the version the person runs and { $latest } the newest published one, like 0.5.0.
version-newer = A newer version of sonostune is out: { $latest }. You have { $current }.
# Said when this is the newest version. { $current } is the version, like 0.4.0.
version-same = You have the newest version of sonostune, { $current }.
# Said when the person runs a version that is newer than the newest published one, for example a test build.
version-ahead = You have version { $current }. The newest published version is { $latest }, so yours is a newer test build and there is nothing to update.
# The title above what is new in a version. { $latest } is the version, like 0.5.0.
version-notes-title = What is new in { $latest }:
# Where to download. { $url } is a web address, kept as it is.
version-page = You can download it from { $url }.
# Said with the download page: the program only shows the page and changes nothing on this computer.
version-do-it-yourself = sonostune does not download or install anything. Open the page, download the file for your computer and put it where the old one was.
# Said when the published version could not be read as a version number. { $tag } is what GitHub sent, { $url } is the page to look at.
version-unreadable = GitHub sent the version "{ $tag }", which sonostune can't compare with yours. Open { $url } to see the newest version yourself.
# Said when GitHub could not be reached.
version-offline = sonostune could not reach GitHub to look for a new version. Check that this computer is online, then try again.
# Said when GitHub answered with an error. { $code } is the number it sent, like 503.
version-github-busy = GitHub is not answering right now (it said { $code }). Wait a few minutes, then try again.
# Said when GitHub's answer was not what the program expected. { $url } is the page to look at.
version-github-odd = GitHub's answer was not what sonostune expected. Try again later, or open { $url } to look yourself.
# Said by "sonostune version". { $version } is the version, like 0.4.0.
version-line = sonostune { $version }
# A hint under the version. { $command } is the command to type, kept as it is.
version-check-hint = To see if a newer version is out, run { $command }.
# The window's footer: the button that asks GitHub for the newest version, and its hover text.
window-check-version = Check for a new version
window-check-version-tip = Asks GitHub once, only when you press it. Nothing is downloaded or installed.
window-version-asking = Asking GitHub, one moment.
# Opens the web page where the newest version is downloaded.
window-version-open = Open the download page
# Said in the window when the question could not be finished, so the button works again.
window-version-failed = Something went wrong while asking GitHub. Press the button to try again.
# Said when GitHub has no release to show (answer 404). { $url } is the page to look at.
version-no-release = GitHub says there is no release to show yet. Try again later, or open { $url } to look yourself.
# Said when GitHub asks to be asked less often (answer 403 or 429).
version-github-wait = GitHub asks to wait a while before asking again. Try again in about an hour.
# Said when GitHub did not answer in time.
version-timeout = GitHub did not answer in time. Check that this computer is online, then try again.

# The background service (#199). { $command } is a command to type: keep it exactly as it is.
service-install-done = The background service is installed and running. It starts every time you sign in, and keeps your rules, volume ceilings and soft alarms going when sonostune is closed, and the history when it is on. To take it away, type: { $command }
# { $command } is a command to type: keep it exactly as it is.
service-install-already = The background service is already installed, so nothing was changed. To take it away, type: { $command }
# { $command } is a command to type: keep it exactly as it is.
service-install-moved = The background service was set up for another copy of sonostune. It now starts this one, and it is running. To take it away, type: { $command }
service-remove-none = The background service is not installed, so there is nothing to remove.
# { $command } is a command to type: keep it exactly as it is.
service-remove-done = The background service is stopped and removed. Rules, ceilings and soft alarms work only while sonostune is open again. To install it again, type: { $command }
service-status-running = The background service is running. It keeps your rules, volume ceilings and soft alarms going, and the history when it is on.
# { $command } is a command to type: keep it exactly as it is.
service-status-by-hand = The background service is running, but it was started by hand and stops when that terminal closes. To start it at every sign-in, type: { $command }
# { $command } is a command to type: keep it exactly as it is.
service-status-running-moved = The background service is running, but the one that starts at sign-in points to another copy of sonostune. To point it here, type: { $command }
service-status-off = The background service is installed but not running right now. It starts the next time you sign in.
# { $command } is a command to type: keep it exactly as it is.
service-status-moved = The background service is installed, but it points to another copy of sonostune (the app may have moved). To point it here, type: { $command }
# { $command } is a command to type: keep it exactly as it is.
service-status-none = The background service is not installed, so rules, ceilings and soft alarms stop when sonostune closes. To install it, type: { $command }
# { $minutes } is how many minutes of the pause are left. { $command } is a command to type: keep it exactly as it is.
service-status-paused = { $minutes ->
    [one] It is paused for one more minute. To end the pause now, type: { $command }
   *[other] It is paused for { $minutes } more minutes. To end the pause now, type: { $command }
  }
# One line in the window, shown while a background service runs.
service-window-running = The background service runs: rules, ceilings and soft alarms keep going when this window is closed.
# One line in the window, shown while no background service runs. { $command } is a command to type: keep it exactly as it is.
service-window-off = The background service is off: rules, ceilings and soft alarms stop when this window closes. To keep them going, type: { $command }
# { $most } is the longest pause in minutes.
service-pause-length = A pause takes 1 to { $most } minutes. Try a number of minutes in that range.
# { $minutes } is the length of the pause in minutes. { $command } is a command to type: keep it exactly as it is.
service-pause-done = { $minutes ->
    [one] The background service is paused for one minute. It lets go of the rooms and puts the sound back. To end the pause sooner, type: { $command }
   *[other] The background service is paused for { $minutes } minutes. It lets go of the rooms and puts the sound back. To end the pause sooner, type: { $command }
  }
service-resume-done = The pause is over. The background service takes the rooms again.
service-resume-none = The background service was not paused, so nothing changed.
# { $room } is a room name. { $command } is a command to type: keep it exactly as it is.
service-keeps-room = The background service already looks after { $room }, so nothing was started here. It keeps the rules and ceilings going and reads them again when they change. To use the room yourself for a while, type: { $command }
service-already-running = The background service is already running on this computer. Only one runs at a time.
service-no-rooms = The background service does not know your speakers yet. Open the window once, or type any sonostune command, so that it learns your rooms. It looks again every few seconds.
# { $room } is a room name. { $said } is what happened there, as a sentence.
service-room-said = { $room }: { $said }
# { $room } is a room name. { $remove } and { $install } are commands to type: keep them exactly as they are.
service-worker-fell = Something went wrong with the soft alarms or the history in { $room }, and they stopped. The rules and ceilings keep going. To start them again, type { $remove }, then { $install }.
service-run-header = The background service is running. It keeps rules, volume ceilings, soft alarms and the history going for your rooms. Press Ctrl-C to end it.
service-run-stopping = Stopping the background service and putting the sound back.
service-cant-find-program = Couldn't find out where sonostune is. Start it by its full path, then try again.
# { $file } is a file. { $why } is the reason from the computer, for example "disk full".
service-cant-write = Couldn't write { $file } ({ $why }). Check that you may write there, then try again.
# { $file } is a file. { $why } is the reason from the computer.
service-cant-remove = Couldn't remove { $file } ({ $why }). Check that you may change it, then try again.
# { $program } is the name of a program of the system. { $why } is the reason from the computer.
service-cant-run = Couldn't run { $program } ({ $why }). Check that it works on this computer, then try again.
# { $program } is the name of a program of the system. { $said } is what it said. { $command } is a command to type: keep it exactly as it is.
service-system-said = { $program } did not accept it: { $said } Try again, or type { $command } to see where things stand.
service-no-home = Couldn't find your home folder, so the background service can't be installed. Check that you are signed in as a normal user, then try again.
# { $command } is a command to type: keep it exactly as it is.
service-unsupported = The background service can't be installed on this system. Keep sonostune open, or run it by hand: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-install-repaired = The background service was installed, but not loaded, so it was not running. It is loaded now. To take it away, type: { $command }

service-remove-killed = It did not stop in time, so it was ended by force.

# { $command } is a command to type: keep it exactly as it is.
service-status-unloaded = The background service is installed, but not loaded, so it is not running. To load it, type: { $command }

# { $room } is the name of the room the rules follow (the one used last).
service-status-room = The rules follow { $room }.

# One line in the window, shown while a background service runs. { $room } is the room the rules follow.
service-window-running-room = The background service runs: rules, ceilings and soft alarms keep going when this window is closed. The rules follow { $room }.

# Said in the window when the background service has the room. { $room } is a room name.
service-keeps-room-window = The background service looks after { $room }, so the rules and ceilings keep going and this window leaves them to it.

# Said after service-remove-killed when every room was fine.
service-remove-killed-clean = Nothing needed putting back.
# Said after the service ended by itself when a note was still left in a room. The lines of what was put back follow.
service-remove-left = It stopped, but it had not put everything back by itself. Here is what was done now:

service-bad-path = The place where sonostune is kept has a line break or another control character in its name, so it can't be set up to start at sign-in. Move sonostune to a folder with a plain name, then try again.

# { $command } is a command to type: keep it exactly as it is.
service-install-unsteady-volume = Careful: sonostune is on a disk image or an outside drive. When that is ejected, the service stops working. Move sonostune somewhere permanent (the Applications folder, for example), then type { $command } again.

# { $command } is a command to type: keep it exactly as it is.
service-install-unsteady-downloads = Careful: sonostune is in the Downloads folder. If it is moved or cleaned out, the service stops working. Move sonostune somewhere permanent (the Applications folder, for example), then type { $command } again.

# { $command } is a command to type: keep it exactly as it is.
service-install-unsteady-build = Careful: sonostune is in a build folder. A new build replaces it, and then the service stops working. Copy sonostune somewhere permanent, then type { $command } again.

# Said once when a job (a measurement, a restore, a move) waits for the background service to let go of a room.
service-asking = Asking the background service to make room. One moment.

# The service looks at who answers at a room's address before it changes anything (#244). { $room } is a room name.
guard-other-speaker = Another speaker answers where { $room } used to be, so nothing is changed there.
# { $room } is a room name.
guard-not-confirmed = { $room } did not say which speaker it is, so nothing is changed there for now.
# { $room } is a room name.
guard-room-not-found = Sonostune could not check which speaker { $room } is, so nothing is changed there. Check that it is on and on the same Wi-Fi.
# { $room } is a room name. { $command } is a command to type: keep it exactly as it is.
recover-other-speaker = Sonostune changed the sound in { $room } and stopped before it was put back. Another speaker answers where { $room } used to be, so nothing was put back. What it changed is kept, and it is put back as soon as { $room } answers there again. Open the sonostune window, or type { $command }, so that sonostune finds { $room } again.
# { $room } is a room name. { $command } is a command to type: keep it exactly as it is.
service-moved = Another speaker answers where { $room } used to be, so the background service changes nothing there. It looks for { $room } by itself. If that does not work, open the sonostune window, or type { $command }.
# What the background service could not put back, shown until a person has seen it. { $room } is a room name.
# { $age } is a length of time made by the recover-age messages, for example "3 days". { $held } says what was changed, for example "sub was 4".
service-left-old = { $room }: sonostune changed the sound { $age } ago, and could not put it back. It had changed: { $held }. That is too long ago to put anything back by itself, so { $room } stays as it is. Open the Sonos app and set { $room } the way you want it.
# { $room } is a room name.
service-left-unusable = { $room }: sonostune had saved what it changed, but that could not be read, so nothing was put back. If the sound in { $room } is not how you left it, open the Sonos app and check it.
# { $room } is a room name. { $command } is a command to type: keep it exactly as it is.
service-left-moved = { $room }: another speaker answers where { $room } used to be, and sonostune could not find where { $room } is now. The background service changes nothing there until it does. Open the sonostune window, or type { $command }, so that it looks for your rooms again. If sonostune had changed the sound in { $room }, check it in the Sonos app.
# The title above the list of what the background service needs a person to look at (what it could not put back, a room it could not find). In the window and in the status.
service-left-title = The background service needs you to look at this:
# In the status, below the list. It is shown once.
service-left-once = This is shown once. It is gone the next time you look.
# The button in the window that takes one of these away.
window-service-left-ok = Got it
# { $room } is a room name.
recover-left-not-kept = Sonostune could not save a message for you about { $room }. The disk may be full, or sonostune may not be allowed to write in its settings folder. Free some space or check the rights of that folder. Sonostune keeps what it found and tries again by itself.
# { $room } is a room name. The message could not be kept only because another sonostune was using the list at that moment.
recover-left-busy = Sonostune could not save a message for you about { $room } just now, because another sonostune was using the list. Nothing is lost. Sonostune keeps what it found and tries again by itself in a moment. If this keeps happening, close the other sonostune windows and commands.
# Shown in the window when pressing the Got it button did not work.
service-left-not-cleared = Sonostune could not take that message away, so it stays. Try again in a moment. If it keeps failing, check that sonostune may write in its settings folder.
# Playing, when nothing plays: the title.
window-play-idle = Nothing is playing
# Playing, when nothing plays: what to do.
window-play-idle-hint = Start a favourite or play something from the Sonos app. It shows up here.
# Playing, while the TV is the source: the title in place of a song.
window-play-tv = TV sound
# Said under the room name on Playing after a profile was applied. { $name } is the name of the profile. Undo stands beside it.
window-profile-changed = Sound changed to { $name }.
# Playing, when the speaker went away: the action next to the sentence that says so.
window-lost-choose = Choose another room
# Playing, when the speaker went away while a measurement or a listening test runs: said after the sentence that the speaker can't be reached.
window-lost-measuring = Leaving this room stops the measurement or test that is running. sonostune then tries to put the sound back. If it still can't reach the speaker, choose this room again later and it tries again.
# Playing, on the TV page: opens what to check when the TV sends no sound or less than it could.
window-tv-check = No sound? What to check

## The phone's pages under More (#284)

# The names over the three groups of rows in More on the phone. Short: they are labels.
window-phone-group-speaker = speaker

window-phone-group-app = this app

window-phone-group-measure = measure

# The switch at the end of the list in More that shows the extra features. Off until a person turns it on. Short: it is a label.
window-expert-title = Expert settings

# The line under the switch "Expert settings": what the switch brings up on this device. { $parts } is the list of those parts, already joined, each one a message of its own.
window-expert-help = Shown when this is on: { $parts }.

# Three or more parts joined, with the comma before "and". { $rest } is the parts before the last one, already joined.
window-expert-list-last = { $rest }, and { $last }

# The parts the switch "Expert settings" brings up. Each one is an action that finishes the line under the switch, and is joined with the others.
window-expert-item-measure = measuring the room
window-expert-item-play-files = playing a file, a folder or a link
window-expert-item-play-link = playing a link
window-expert-item-music = using the music library
window-expert-item-share = sharing a profile
window-expert-item-nfc = writing a profile to an NFC tag
window-expert-item-light = setting the status light in a rule
window-expert-item-lock = setting the button lock in a rule

# The title over the box where a person pastes a profile that somebody sent them. It stays with the switch "Expert settings" off.
window-import-title = Use a profile somebody sent you

# The word at the right of the Alarms row in More. { $count } is how many alarms are on.
window-phone-more-alarms-on = { $count ->
    [0] All off
   *[other] { $count } on
  }

# The word at the right of the Alarms row in More when the speaker has no alarms at all.
window-phone-more-alarms-none = None

# The word at the right of the Automatic profiles row in More. { $count } is how many rules there are.
window-phone-more-rules = { $count ->
    [one] { $count } rule
   *[other] { $count } rules
  }

# The name of the page that measures the room, and of its row in More. Short: it is a label.
window-phone-measure = measure the room

# The name of the page where the language is chosen, and of its row in More. Short: it is a label.
window-phone-language = language

window-phone-language-tip = Choose the language of sonostune.

# The name of the page that says a message out loud in the room, and of its row in More. Short: it is a label.
window-phone-say = say something

window-phone-say-tip = Let the speaker say a message out loud, then bring the music back.

# The way back at the top of the seats page and the blind test page: the name for a screen reader.
window-phone-back-to-measure = Back to Measure the room

# What a screen reader hears for the Remove beside an alarm. { $time } is the time of the alarm, like 07:30.
window-phone-alarm-remove-about = Remove the alarm at { $time }

# The title of the question before an alarm is removed.
window-phone-alarm-remove-title = Remove this alarm?

# The question before an alarm is removed. { $alarm } is its time and days, like 07:30, weekdays.
window-phone-alarm-remove-question = Remove the alarm of { $alarm }? You can't get it back.

# The name over the form for a new alarm on the phone, and the names of its fields. Short: they are labels.
window-phone-alarm-new = new alarm

window-phone-alarm-time = time

# What a screen reader says for the box where the time of a new alarm is typed (on the computer, where the box has no label beside it).
window-alarm-time-name = Time of the new alarm

window-phone-alarm-days = days

window-phone-alarm-plays = what plays

window-phone-alarm-with = also rings in

# The favourites page on the phone when the speaker has none.
window-phone-favourites-none = No favourites yet. Add some in the Sonos app, then come back.

# What a screen reader hears for the Play beside a favourite. { $title } is the name of the favourite.
window-phone-favourite-play-about = Play { $title }

# The small actions under a favourite that can wait in the queue (a playlist, an album, a song). Short: they are labels.
window-play-next = play next
window-add-to-queue = add to the queue
# { $title } is the name of a favourite.
window-play-next-tip = Puts { $title } in the queue to play next. With shuffle on, the speaker decides when. Nothing is started or stopped.
window-add-to-queue-tip = Puts { $title } at the end of the queue. Nothing is started or stopped.
# What a screen reader hears for the small actions beside a favourite. { $title } is the name of the favourite.
window-phone-favourite-next-about = Play { $title } next
window-phone-favourite-add-about = Add { $title } to the end of the queue

# The quiet word beside Play on a favourite that can wait in the queue. It opens play next and add to the queue under the favourite. One short word.
window-favourite-queue = queue
# { $title } is the name of a favourite.
window-favourite-queue-tip = Shows play next and add to the queue for { $title }.
# What a screen reader hears for that word. { $title } is the name of the favourite.
window-phone-favourite-queue-about = Queue options for { $title }
# Under the open actions of a favourite while it is being put in the queue. { $title } is the name of the favourite.
window-favourite-adding = Adding { $title } to the queue.

# The name over the list of automatic rules on the phone. Short: it is a label.
window-phone-auto-rules = rules

# The automatic profiles tab of the computer's window when there are no rules yet. The form for a new rule is under the list.
window-auto-no-rules-yet = No rules yet. Pick what to listen to and a profile under new rule, and press add rule.

# The automatic profiles page on the phone when there are no rules and this device can't make clock rules. On a computer this is a window narrower than the form needs.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-auto-none = { $device ->
    [computer] No rules yet. To add a rule for the TV or for music, make the window wider.
    [tablet] No rules yet. To add a rule for the TV or for music, make the window wider.
   *[phone] No rules yet. Rules for the TV and for music are made in the window on a computer.
}

# A rule of the automatic profiles that this speaker can never fire. { $rule } is the rule in words.
window-phone-auto-rule-never = { $rule } (never fires)

# What a screen reader hears for the Remove beside a clock rule. { $rule } is the rule in words.
window-phone-auto-remove-about = Remove the rule { $rule }

# The title of the question before a clock rule is removed.
window-phone-auto-remove-title = Remove this rule?

# The question before a clock rule is removed. { $rule } is the rule in words.
window-phone-auto-remove-question = Remove the rule { $rule }? You can't get it back.

# What a screen reader hears for the Apply now beside a clock rule that did not run. { $rule } is the rule in words.
window-phone-clock-apply-about = Apply the rule { $rule } now

# What a screen reader hears for the Got it beside a clock rule that did not run and is over. { $rule } is the rule in words.
window-phone-clock-dismiss-about = Got it, the rule { $rule } is over

# The name over the form for a new clock rule on the phone, and the names of its two time fields. Short: they are labels.
window-phone-clock-new = new clock rule

window-phone-clock-from = from

window-phone-clock-to = to

# The line on the language page of the phone.
window-phone-language-hint = Pick the language. It takes effect the next time sonostune starts. To start it again, close the app (swipe it away in your recent apps) and open it again.

# The check page on the phone when the check did not finish.
window-phone-check-failed = The check did not finish. Go back, then open Check my system again.

# The line over the report on the check page.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-check-hint = { $device ->
    [computer] This is what would be copied. Nothing leaves this computer until you choose "copy report".
    [tablet] This is what would be copied. Nothing leaves this tablet until you choose "copy report".
   *[phone] This is what would be copied. Nothing leaves this phone until you choose "copy report".
  }

# The first line of the say something page on the phone: this plays out loud. { $room } is the name of the room.
window-phone-say-loud-here = This plays out loud in { $room }.

# The same, when every room is picked.
window-phone-say-loud-everywhere = This plays out loud in every room.

# The line under it: what to type, and that the music comes back.
window-phone-say-hint = Type what the speaker should say. Nothing plays until you press "say it". The music comes back afterwards.

# The name over the choice between this room and every room. Short: it is a label.
window-phone-say-where = where

# The say something page on a device that has no voice to read a message with.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-say-no-voice = { $device ->
    [computer] This computer has no voice program sonostune can use, so "say it" stays off. Record your message as an audio file and choose "play a sound" to play it. Nothing is played or changed until you do.
    [tablet] This tablet has no voice to read a message with. Install a text to speech app from your app store (Speech Services by Google is a common one) and this page works. Nothing here plays or changes.
   *[phone] This phone has no voice to read a message with. Install a text to speech app from your app store (Speech Services by Google is a common one) and this page works. Nothing here plays or changes.
  }

# The seats page and the blind test page in the demo, which has no measurements and plays no test.
window-phone-demo-no-measuring = The demo has no measurements and no blind test. With a real speaker, they are here.

# The question on the phone before a favourite replaces the queue. { $notice } is a whole sentence that says what is replaced. { $title } is the name of the favourite.
window-phone-replace-question = { $notice } Play { $title } now?

# Said when the rule a person asked to remove is no longer in the list, or has changed since the question.
auto-rule-changed = That rule is not in the list any more, or it changed, so nothing was removed. Look at the list and try again.
# Said when a rule could not be added or removed, or the rules not switched on or off: another copy held the file.
auto-rules-busy = Nothing was changed, because another copy of sonostune was changing the rules just then. Wait a moment and try again.

# The check report on a phone. The same lines as the computer's report, said for a phone: no terminal, no Mac privacy setting, no firewall.
check-file-server-phone = Playing a file from this phone was not tried, because that makes a sound on the speaker.
check-control-no-phone = Takes commands: no. It did not answer. Check that it is on and on the same Wi-Fi network as this phone, then run the check again.
check-reach-yes-phone = Can send to this phone: yes. Live updates and notices can get through.
check-reach-no-phone = Can send to this phone: no. A VPN, or a guest network that keeps devices apart, may be blocking it. Switch the VPN off or join your home network, then run the check again.
check-reach-failed-phone = Can send to this phone: we could not check. Run the check again.
check-reach-not-checked-phone = Can send to this phone: not checked, because it does not take commands.
# { $count } is how many network connections of this phone we asked from. { $sources } is their addresses with the last part hidden. Keep the keys one and other.
check-tried-sources-phone = { $count ->
    [one] We asked from { $count } network connection on this phone: { $sources }.
   *[other] We asked from { $count } network connections on this phone: { $sources }.
  }
check-tried-sources-unknown-phone = We could not read the list of network connections on this phone, so we asked from the ones the system picked.
check-tried-failed-phone = The search could not start on this phone. Check that sonostune is allowed to use the network, then run the check again.
check-vpn-phone = A VPN may be on. A VPN keeps this phone apart from the speakers. Turn it off and run the check again.
check-hint-network-phone = { "  * " }Is this phone on the same Wi-Fi network as the speaker? Mobile data can't reach it, and a guest network or a VPN keeps them apart.
check-hint-address-phone = { "  * " }Or give the speaker's address, for example 192.168.1.20. The Sonos app shows it under Settings > System > About My System. In sonostune, choose "back" and type the address in the box under the problem.

# The line at the top of the favourites page of the phone. { $room } is the room's name. A radio station plays at once and changes no queue; a playlist or an album replaces the queue, and asks first when the queue has songs.
window-phone-favourites-intro = Play starts a favourite in { $room } right away. A playlist or an album replaces the queue, and asks first when the queue has songs. Queue opens play next and add to the queue, which leave what plays alone.
# The heading over the Sonos playlists on the favourites page. Sonos is a name: keep it.
window-section-playlists = Sonos playlists
# Shown when the Sonos playlists can't be read but the favourites can.
# { $button } is the name of the button that reads the list again, in the words of the page (window-phone-favourites-reload).
window-playlists-cant-read = can't read the Sonos playlists right now. Press '{ $button }' to try again.
# A quiet line under the favourites while the Sonos playlists are read for the first time.
window-playlists-reading = reading the Sonos playlists

# The line at the top of More, under the sentence that the speaker can't be reached, while it can't be. The rows that need the speaker are dimmed until it is back.
window-phone-more-lost = The dimmed rows work again when the speaker is back.

# The line of a running blind test on the phone. { $round } is the round, { $rounds } how many there are.
window-phone-blind-round = Round { $round } of { $rounds }. Press A or B to hear it, then say which you like.

# The button on the favourites page of the phone that reads the list from the speaker again.
window-phone-favourites-reload = Read the list again

## Turning the sound off and on

mute-done-on = The sound is off.
mute-done-off = The sound is back on.
# { $rooms } lists the rooms of the group, for example "Kitchen, Den and Living".
mute-group-on = The sound is off in every room of the group ({ $rooms }).
# { $rooms } lists the rooms of the group, for example "Kitchen, Den and Living".
mute-group-off = The sound is back on in every room of the group ({ $rooms }).
# { $why } is the reason from the speaker.
mute-failed-on = Couldn't turn the sound off ({ $why }). Check that the speaker is on and on your network, then try again.
# { $why } is the reason from the speaker.
mute-failed-off = Couldn't turn the sound back on ({ $why }). Check that the speaker is on and on your network, then try again. If it keeps failing, use the Sonos app.
# The name a screen reader says for the muted word, which is a button that turns the sound back on.
window-unmute-name = Turn the sound back on
# The same, for a room that plays in a group: the button turns the sound on in every room of the group.
window-unmute-name-group = Turn the sound back on in every room of the group

# --- shuffle, repeat, crossfade and mute in the player
# The name of the shuffle button in the player.
window-shuffle = shuffle
# The tip on the shuffle button, which a screen reader also says. { $state } is a key the program picks: is-on or is-off. Keep the keys.
window-shuffle-tip = { $state ->
    [is-on] Shuffle is on. Press to turn it off.
   *[is-off] Shuffle is off. Press to turn it on.
  }
# The name of the repeat button in the player.
window-repeat = repeat
# The tip on the repeat button, which a screen reader also says. { $repeat } is a key the program picks: off, all or one. Keep the keys.
window-repeat-tip = { $repeat ->
    [off] Repeat is off. Press to repeat the whole queue.
    [all] Repeat is on for the whole queue. Press to repeat this track.
   *[one] Repeat is on for this track. Press to turn repeat off.
  }
# The tip on a shuffle or repeat button that can't be pressed, because the speaker is in a play mode sonostune does not know.
window-modes-odd = The speaker is in a play mode sonostune leaves alone. Change shuffle and repeat in the Sonos app.
# The name of the crossfade switch above the queue.
window-crossfade = crossfade
# The tip on the crossfade switch.
window-crossfade-tip = Fades one track into the next.
# The name a screen reader says for the button next to the volume that turns the sound off.
window-mute-name = Turn the sound off
# The same, for a room that plays in a group: the button turns the sound off in every room of the group.
window-mute-name-group = Turn the sound off in every room of the group
# The name a screen reader says for the same button while the room is muted: it says where things are and what a press does.
window-mute-button-on = The sound is off. Press to turn it on.
# The same, for a room that plays in a group.
window-mute-button-on-group = The sound is off in every room of the group. Press to turn it on.

# --- the menu after a long press in a text box on a phone
window-text-cut = Cut
window-text-copy = Copy
window-text-paste = Paste
window-text-select-all = Select all

# --- when the phone's clipboard would not take a copy, or has no text to paste
# Shown in the menu of a text box after Copy or Cut did not reach the phone's clipboard. The text stays in the box.
window-text-not-copied = Could not copy. Nothing was cut. Try again.
# Shown in the menu of a text box after Paste when the clipboard holds no text (it is empty, or holds a picture or a file).
window-text-no-paste = There is no text on the clipboard to paste.
# Shown under the copy button of the system check when the phone's clipboard would not take the report.
window-check-not-copied = The report could not be copied. Tap "copy report" to try again.
# { $name } is the name of a profile. Shown when the phone's clipboard would not take the shared profile.
window-share-not-copied = Could not copy '{ $name }'. Tap its share button to try again.

# The names of the tabs of the computer's window. Short: they sit in one row.
window-tab-sound = Sound
window-tab-queue = Queue
window-tab-favourites = Favourites
window-tab-alarms = Alarms
window-tab-sleep = Sleep
window-tab-automatic = Automatic
window-tab-rooms = Rooms
window-tab-more = More
# The button at the end of the row of tabs when not all tabs fit. It opens a menu with the tabs that did not fit.
window-tabs-more = More tabs
# The menu that opens under the room's name in the player of the computer's window.
window-room-menu-switch = Switch room
window-room-menu-rooms = Rooms and groups
window-room-menu-pause = Pause everywhere
window-room-menu-resume = Resume what I paused
# The small label above the profile buttons in the computer's player. Shown in capitals.
window-profile-label = profile

## Backup and restore on the phone (#280)

# The name of the backup page, and of its row in More. Short: it is a label.
window-phone-backup = backup

# The hover text of its row in More.
window-phone-backup-tip = Save a backup of your speakers' settings, or put one back.

# The first lines of the backup page: what a backup is, and that it works on the computer too.
window-phone-backup-intro = A backup is one file with the settings of every room, your profiles, alarms, pinned rooms, automatic rules and scenes. You choose where it goes. A backup made here also works on the computer, and the other way round.

# The button that saves a backup. Short: it is a label.
window-phone-backup-save = save a backup

# Under that button.
window-phone-backup-save-note = Opens your phone's own file picker, where you choose the folder. Nothing on a speaker changes. Use a new name for each backup: saving over an older file can lose it if the phone stops in the middle.

# The button that puts a backup back. Short: it is a label.
window-phone-backup-open = put a backup back

# Under that button.
window-phone-backup-open-note = Opens the file picker to choose a backup. You see what would change first, and nothing changes until you say yes.

# Said while the rooms are read for a backup, before the file picker opens.
window-phone-backup-making = Reading the rooms for the backup. The file picker opens next.

# Said while the file picker to save is open.
window-phone-backup-waiting-save = Waiting for you to pick a place for the file. Nothing is saved until you do.

# Said while the file picker to choose a backup is open.
window-phone-backup-waiting-open = Waiting for you to pick a file. Nothing changes until you say yes.

# Said while the chosen file and the rooms are read, before the question.
window-phone-backup-reading = Reading the file and the rooms. Nothing changes yet.

# Said when a backup was saved. { $rooms }, { $profiles } and { $alarms } are how many of each are in it.
phone-backup-saved = Saved: { $rooms ->
    [one] { $rooms } room
   *[other] { $rooms } rooms
  }, { $profiles ->
    [one] { $profiles } profile
   *[other] { $profiles } profiles
  } and { $alarms ->
    [one] { $alarms } alarm
   *[other] { $alarms } alarms
  }. Put it back from this page, or from the computer.

# Said while the backup is being put back.
window-phone-backup-working = Putting the backup back. Please wait and keep the app open.

# Over the list of what putting the backup back would change.
window-phone-backup-ask = This is what putting the backup back would change. Nothing has changed yet.
# Under the box with what putting the backup back would change, when the list is longer than the box (phone and computer).
window-backup-list-longer = The list is longer than this box. Scroll in it to see every change.

# The answer yes under that list. Short: it is a label.
window-phone-backup-yes = put it back

# The answer no under that list. Short: it is a label.
window-phone-backup-no = cancel

# Said when the file picker could not be opened. Nothing was saved or changed.
phone-backup-no-picker = This phone has no file picker that sonostune can open, so nothing was saved or changed. Check that the phone's Files app is switched on, then try again.

# Said when the person left the file picker to save without choosing a place.
phone-backup-not-saved = Nothing was saved. Tap "save a backup" to try again.

# Said when the person left the file picker to choose a backup without choosing.
phone-backup-not-changed = Nothing was changed.

# Said when a backup could not be written whole and nothing is left: a new file made for it was deleted again.
phone-backup-save-failed = The backup was not saved, and nothing was left behind. Pick another place or free some space on the phone, then try again.

# Said when a backup could not be written into a file that already held something, and that file is as it was.
phone-backup-save-kept = The backup was not saved. The file you picked is as it was. Pick another name or free some space on the phone, then try again.

# Said when a backup could not be written into a file that already held something, and that file could not be put back whole.
phone-backup-save-damaged = The backup was not saved, and the file you picked may be damaged. It held something before: check it before you use it, and save under another name.

# Said when the file the person picked already holds something that is too big, or could not be read, so nothing was written to it.
phone-backup-save-refused = Nothing was saved and no speaker was changed. The place or file you picked cannot be used safely, for example because the file already holds something that is too big or could not be read. A new, empty file may have been made there: delete it if you see it. Pick another name or another place.

# Said when a backup could not be written and a new, empty or half written file could not be deleted.
phone-backup-save-left-over = The backup was not saved. An empty or half written file may be left at the place you picked. Delete it if you see it, then try again.

# Said when the place the person picked took too long to answer while the backup was written.
phone-backup-save-timed-out = The place you picked took too long to answer, so the backup was not saved. A file there may be empty or damaged. Check it before you use it, or pick another place.

# Said when the chosen file could not be read.
phone-backup-unreadable = The phone could not read that file. Pick it again, or pick another file.

# Said when the phone could not say where the file picker request stands. Nothing is known about a save, so the person is told to look.
phone-backup-no-answer = The phone did not say how it went. No speaker was changed. If you were saving, look at the place you picked: a file there may be missing or empty. Then try again.

# Said when the file picker answered after the app had been ended and started again: the phone's answer has nothing to go with.
phone-backup-lost = The app was closed while the file picker was open, so nothing was saved and nothing was changed. Start again.

# Said when the chosen file is empty.
phone-backup-empty = That file is empty, so it is not a backup. Pick the backup you saved, or save a new one.

# Said when the chosen file is not a backup of ours.
phone-backup-not-ours = That file isn't a sonostune backup. Pick the file you saved with "save a backup", or save a new one.

# Said when the person left the page or the app while the question was open, so the question went away.
window-phone-backup-left = You left before you said yes, so nothing was changed. Pick the file again.

# --- the small remote in the menu bar and the tray (sonostune tray)

# The line under the room's name in the icon's menu when nothing plays.
tray-nothing = Nothing is playing

# The same, when the room plays the sound of the TV.
tray-tv = Playing the TV sound

# The same, for music that has no title. { $source } is the kind of source, such as radio or an internet stream.
tray-source = Playing: { $source }

# The line under the room's name when the song is paused. { $title } is the song.
tray-track-paused = Paused: { $title }

# The line under the song's title: who made it. { $artist } is the artist.
tray-track-artist = by { $artist }

# The menu item that starts the music again.
tray-play = Play

# The menu item that pauses the music.
tray-pause = Pause

# The menu line that shows how loud it is. { $volume } is a number from 0 to 100.
tray-volume = Volume: { $volume }

# The menu line shown instead of the volume buttons when the room's volume is fixed.
tray-volume-fixed = The volume of this room is fixed.

# The second menu line under the fixed volume line: why there are no buttons.
tray-volume-fixed-why = It can't be changed here.

# The menu item that raises the volume a little.
tray-louder = Louder

# The menu item that lowers the volume a little.
tray-softer = Softer

# The volume list in the icon's menu: the level the room is at now, shown but not clickable. { $level } is a number from 0 to 100.
tray-level-current = { $level } (now)

# The menu part that lists the profiles to apply.
tray-profiles = Profiles

# The menu part that lists the rooms, shown only when there is more than one.
tray-rooms = Room to control

# A room in that list that is the one controlled now. { $room } is the room's name.
tray-room-current = { $room } (in use)

# The menu item that opens the big sonostune window.
tray-open = Open the window

# The menu item that removes the icon. The music and the rules carry on.
tray-quit = Close this icon

# The first line of the menu after a click that failed. { $why } says what went wrong, as a sentence.
tray-failed = That didn't work: { $why }

# The menu line shown while the first look for a speaker runs.
tray-looking = Looking for your speaker

# The menu line over the rooms when there are several and none was chosen yet.
tray-pick = Pick a room to control

# The menu line when the room does not answer. { $room } is the room's name.
tray-silent = { $room } does not answer.

# Menu line under a room that does not answer, and under "no speaker found": what to check.
tray-check = Check that it is on and on this network.

# Menu line under a room that does not answer: that it is tried again without a click.
tray-tries-again = This tries again by itself.

# The menu line when no speaker was found at all.
tray-no-room = No speaker found.

# Menu line under "no speaker found": that the search is repeated without a click.
tray-looks-again = This looks again by itself.

# Said when a room picked from the menu is not known any more.
tray-room-gone = That room is not in your list any more. Open the window to look for your rooms again.

# Said in the menu when the button that opens the window could not start it. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
tray-window-failed = The window did not start ({ $why }). Start it yourself with: { $command }

# Menu line, for a while, when "Open the window" is clicked and a window is open already.
tray-window-open = The window is open already. Look for it on your screen.

# Printed when a second icon was asked for. Only one runs at a time.
tray-already-running = The icon is already on. Look for it in the menu bar or the tray.

# Printed on Linux when nothing on the desktop can show a tray icon. { $command } is a command to type: keep it exactly as it is.
tray-no-tray = Your desktop shows no tray icons. On GNOME, install the AppIndicator extension ("AppIndicator and KStatusNotifierItem Support"), sign out and in again, then type { $command } again.

# Printed when the icon could not start. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
tray-cant-show = The icon could not be shown ({ $why }). Check that you are signed in to a desktop, then type { $command } again.

# Said after the small remote was set to start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-on-done = The small remote will start every time you sign in. It does not start now. To start it now, type: { $command }

# Said when the small remote was set to start at sign-in already.
tray-login-on-already = The small remote already starts when you sign in, so nothing was changed.

# Said when the sign-in item of the small remote pointed to another copy of sonostune and now points to this one.
tray-login-on-moved = The sign-in item of the small remote pointed to another copy of sonostune (the app may have moved). It now starts this one.

# Said when the sign-in item of the small remote was there but switched off in the desktop's list of startup programs (Linux only), and is switched on again.
tray-login-on-repaired = The sign-in item of the small remote was there, but your desktop had it switched off in its list of startup programs. It is switched on again.

# Said after the small remote was set not to start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-off-done = The small remote does not start at sign-in any more. An icon that is on now stays until you close it. To switch this on again, type: { $command }

# Said when the small remote did not start at sign-in already.
tray-login-off-none = The small remote did not start at sign-in, so nothing was changed.

# Added when sonostune is in a place that can go away. { $command } is a command to type: keep it exactly as it is.
tray-login-unsteady = Careful: sonostune is in a place that can go away (a disk image, the Downloads folder or the folder it was built in). Move it somewhere permanent, such as the Applications folder, then type { $command } again.

# What `tray login` says when the small remote does not start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-status-off = The small remote does not start when you sign in. To start it then, type: { $command }

# What `tray login` says when the small remote starts at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-status-on = The small remote starts when you sign in. To stop that, type: { $command }

# What `tray login` says when the sign-in item starts another copy of sonostune. { $command } is a command to type: keep it exactly as it is.
tray-login-status-moved = The small remote starts at sign-in, but from another copy of sonostune (the app may have moved). To start this copy instead, type: { $command }

# What `tray login` says when the sign-in item is there but switched off in the desktop's list of startup programs (Linux only). { $command } is a command to type: keep it exactly as it is.
tray-login-status-idle = The sign-in item of the small remote is there, but your desktop has it switched off in its list of startup programs. To switch it on, type: { $command }

# Printed to the terminal when the Mac could not be told to open the window when sonostune is opened from the Dock or Finder. The icon goes on without it.
tray-reopen-failed = Opening sonostune from the Dock or Finder will not open the window while only the icon runs.

# The small remote's menu: the line with a tick that switches the keyboard's media keys (play, pause, next, previous) on or off.
tray-keys = Media keys

# The small remote's menu: pauses every room that plays, whichever room the icon controls. Shown when more than one room is known.
tray-pause-everywhere = Pause everywhere

# The small remote's menu: starts again the rooms "pause everywhere" paused. Shown while some wait for it.
tray-resume-everywhere = Resume what I paused

# The small remote's menu, under the media keys line when the system would not give them to us. { $why } is the system's reason.
media-keys-refused = The media keys can't be used. The icon works as before, without them. To try again, switch the media keys off and on. The system says: { $why }

# The reason shown when the system gave no reason of its own.
media-keys-no-reason = Your system did not say why.

# The reason shown when the place for the media keys closed after it was taken, or another program took its name (Linux).
media-keys-gone = Your computer closed the place for the media keys, or another program took it. The maker has not tested this on Linux yet.

# The reason shown when there is no session bus, which Linux needs for the media keys (a plain SSH login has none).
media-keys-no-bus = The media keys only work when you are logged in on the desktop of this computer itself. A login from another computer does not work. Log in on the desktop and try again. The maker has not tested this on Linux yet.

# What the system's "now playing" place shows on the line under the title, when the track has no album. { $room } is the name of the room that plays.
media-keys-room = Playing in { $room }

# What the system's "now playing" place shows on the line under the title. { $album } is the album, { $room } the name of the room that plays.
media-keys-album-room = { $album } in { $room }

# Said after `sonostune tray keys on` and by the window's switch. { $command } is a command to type: keep it exactly as it is.
media-keys-on-done = The media keys are on. While the small remote runs, the play, pause, next and previous keys on your keyboard control your Sonos room. sonostune then holds the place where your computer shows what plays, so these keys may stop reaching the music player you used before (Spotify or Music, for example) until you switch this off. To switch it off, type: { $command }

# Said after `sonostune tray keys on` when it was on already.
media-keys-on-already = The media keys were on already, so nothing was changed.

# Said after `sonostune tray keys off` and by the window's switch. { $command } is a command to type: keep it exactly as it is.
media-keys-off-done = The media keys are off. A small remote that runs gives the place back in a moment, so another player can use the keys again. To switch them on again, type: { $command }

# Said after `sonostune tray keys off` when it was off already.
media-keys-off-none = The media keys were off already, so nothing was changed.

# What `sonostune tray keys` says when the media keys are on. { $command } is a command to type: keep it exactly as it is.
media-keys-status-on = The media keys are on. While the small remote runs, the play, pause, next and previous keys control your Sonos room. To switch them off, type: { $command }

# What `sonostune tray keys` says when the media keys are off. { $command } is a command to type: keep it exactly as it is.
media-keys-status-off = The media keys are off. To switch them on, type: { $command }

# Added to the status when the media keys are on but the small remote does not run. { $command } is a command to type: keep it exactly as it is.
media-keys-icon-off = The small remote does not run, so the keys do nothing yet. To start it, type: { $command }

# Said in the window after the media keys switch is turned on. { $switch } is the name of that switch.
media-keys-on-done-window = The media keys are on. While the small remote runs, the play, pause, next and previous keys on your keyboard control your Sonos room. sonostune then holds the place where your computer shows what plays, so these keys may stop reaching the music player you used before (Spotify or Music, for example) until you switch this off. To switch it off, use the switch '{ $switch }'.

# Said in the window after the media keys switch is turned off. { $switch } is the name of that switch.
media-keys-off-done-window = The media keys are off. A small remote that runs gives the place back in a moment, so another player can use the keys again. To switch them on again, use the switch '{ $switch }'.

# Said in the window after the media keys are switched on when the small remote does not run. { $button } is the name of the button that starts it.
media-keys-icon-off-window = The small remote does not run, so the keys do nothing yet. To start it, press { $button }.

# Window, More tab: the switch for the keyboard's media keys, under the small remote's button.
window-more-keys = Use the media keys with the small remote

# Window, More tab: under that switch.
window-more-keys-about = The play, pause, next and previous keys on your keyboard then control your Sonos room, while the small remote runs. sonostune holds the place where your computer shows what plays, so these keys may stop reaching the music player you used before (Spotify or Music, for example) meanwhile. Off until you switch it on.

# Window, More tab: the name over the button that starts the small remote.
window-more-remote = Small remote

# Window, More tab: one sentence under that name.
window-more-remote-about = A small icon in the menu bar or the tray that shows what plays and has play, pause, volume and your profiles, with this window closed.

# Window, More tab: the button that starts the small remote.
window-more-remote-start = Start the small remote

# Said in the window after the button was pressed.
window-more-remote-started = The small remote is on. Look for its icon in the menu bar or the tray.

# Window, More tab, on Windows only: said when the icon shows. Windows may put it behind the little arrow in the tray.
window-more-remote-started-windows = The small remote is on. On Windows its icon may be behind the little arrow in the tray. Drag it onto the bar to keep it in view.

# Said in the window when the small remote was on already.
window-more-remote-already = The small remote is already on. Look for its icon in the menu bar or the tray.

# Said in the window when it could not start the small remote. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
window-more-remote-failed = The small remote did not start ({ $why }). Start it yourself with: { $command }

# Window, More tab: said at once when the button is pressed, while the icon starts.
window-more-remote-starting = Starting the small remote. Its icon shows in a moment.

# Window, More tab: said when this desktop shows no tray icons. The button is the one on this page.
window-more-remote-no-tray = Your desktop shows no tray icons. On GNOME, install the AppIndicator extension ("AppIndicator and KStatusNotifierItem Support"), sign out and in again, then press the button again.

# Window, More tab: said when the icon program ended before the icon showed. { $command } is a command to type: keep it exactly as it is.
window-more-remote-ended = The small remote closed again before its icon showed. To see why, type this in a terminal: { $command }

# Window, More tab: said when the icon program runs but its icon did not show in a few seconds.
window-more-remote-slow = The small remote is running but its icon has not shown yet. Wait a moment and look in the menu bar or the tray. If it stays away, press the button again.

# Window, More tab: the switch that makes the small remote start when the person signs in.
window-more-login = Start the small remote when I sign in

# Window, More tab: under the switch when the sign-in item starts another copy of sonostune.
window-more-login-moved = The sign-in item starts sonostune from another place. The app may have moved. Press Repair to start this copy instead.

# Window, More tab: under the switch when the sign-in item is there but switched off in the desktop's list of startup programs (Linux only).
window-more-login-idle = The sign-in item is there, but your desktop has it switched off in its list of startup programs. Press Repair to switch it on.

# Window, More tab: the button that makes a sign-in item that is not right work again.
window-more-login-repair = Repair

# Window, More tab: said after the switch for starting the small remote at sign-in was turned on. { $button } is the name of the button that starts it: keep it as the window shows it.
window-more-login-on-done = The small remote will start every time you sign in. It does not start now. To start it now, press { $button }.

# Window, More tab: said after the switch for starting the small remote at sign-in was turned off.
window-more-login-off-done = The small remote does not start at sign-in any more. An icon that is on now stays until you close it.

# Window, More tab: added when sonostune is in a place that can go away.
window-more-login-unsteady = Careful: sonostune is in a place that can go away (a disk image, the Downloads folder or the folder it was built in). Move it somewhere permanent, such as the Applications folder, then switch this off and on again.

# Window, More tab: under the switch when the window could not look at the sign-in item. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
window-more-login-unknown = The window could not check whether the small remote starts at sign-in ({ $why }). To check it yourself, type: { $command }

# Said when sonostune cannot start another copy of itself. { $why } is the reason.
launch-cant-find-program = sonostune could not find its own program file ({ $why }). Start it yourself from a terminal.

# The same, when the start itself failed. { $why } is the reason.
launch-cant-start = sonostune could not start it ({ $why }). Start it yourself from a terminal.

# The battery of a portable speaker (a Move or a Roam). { $percent } is a number from 0 to 100. { $power } is a fixed key: charging, on-battery or unknown. Keep the keys.
battery-level = { $power ->
    [charging] { $percent } percent, charging
    [on-battery] { $percent } percent, not charging
   *[unknown] { $percent } percent
  }

# What is shown for the battery of a portable speaker that did not answer this time. It is not a fault: a Move that sleeps often does not answer.
battery-unknown = not known right now

# A line in the check report about one speaker. { $percent } is a number from 0 to 100.
check-battery-low = Battery: { $percent } percent and not charging. Charge it soon.

# Added to a room in the list of rooms when it has a battery. { $words } is a whole message about the battery, such as "64 percent, charging".
cli-room-battery = battery: { $words }

# A label on the card of a room with a battery (a Move or a Roam). { $words } is a whole message about the battery, such as "64 percent, charging".
window-battery = battery: { $words }

# The label on the card of a room whose battery is low and not charging, so a phone shows it too. { $words } is a whole message about the battery, such as "9 percent, not charging".
window-battery-low = battery low: { $words }

# What the pointer rests on when the battery is low and the speaker is not charging.
window-battery-low-tip = The battery is low and the speaker is not charging. Charge it soon.

# { $text } is what was typed after --length.
alarm-length-unreadable = Couldn't read "{ $text }" as a length. Use something like 30m, 1h or 1h30m.

# Said for a length of zero after --length.
alarm-length-zero = An alarm has to ring for at least a minute. Use something like 30m or 1h.

# Said for a length of a whole day or more after --length.
alarm-length-long = An alarm can ring for less than a day. Use something like 30m or 1h.

# { $text } is what was typed after alarm snooze.
alarm-snooze-unreadable = Couldn't read "{ $text }" as a snooze time. Use something like 10m, from 1 minute to 1 hour.

# Said for a snooze that is zero or longer than an hour.
alarm-snooze-range = A snooze can last from 1 minute to 1 hour. Use something like 10m.

# Said when alarm edit names nothing to change. The example is a command: keep it as it is.
alarm-edit-nothing = Say what to change: a new time, or --days, --volume, --play, --chime, --length, --soft or --with. For example: sonostune alarm edit 14 07:45

# Said when an alarm was removed while a person was changing it.
alarm-edit-gone = This alarm is gone: it was removed while you were changing it. Nothing was written. Look at the list, and add it again if you still want it.

# Said when an alarm was changed somewhere else (in the Sonos app, say) while a person was changing it.
alarm-edit-changed = This alarm was changed somewhere else, in the Sonos app for example, while you were changing it. Nothing was written, so that change is not lost. Look at the alarm as it is now, then make your change again.

# { $id } is the number of an alarm. { $summary } says when and what it plays now.
alarm-edit-edited = Changed alarm { $id }: { $summary }.

# { $id } is the number of an alarm.
alarm-edit-same = Alarm { $id } is already like that. Nothing was changed.

# Said after a change to an alarm that is switched off. { $command } is a command, shown as it is.
alarm-edit-is-off = The alarm is off, so it will not ring. Turn it on with: { $command }

# The same, said in the window.
alarm-edit-is-off-window = The alarm is off, so it will not ring. Switch it on in the list.

# { $level } is the volume the alarm rings at now.
alarm-edit-not-soft = The alarm no longer starts soft. It rings at volume { $level }.

# { $room } is the room the alarm is in. { $command } is a command, shown as it is.
alarm-edit-from-its-room = A soft start and other rooms belong to the room the alarm is in, { $room }. Make this change for that room: { $command }

# { $id } is the number of an alarm.
alarm-edit-move-linked = Alarm { $id } starts soft or rings in other rooms, and that belongs to the room it is in, so it can't be moved. Remove it and add it again in the other room.

# { $id } is the number of an alarm. { $rooms } are the rooms that ring with it. --no-with is an option: keep it as it is.
alarm-edit-with-once = Alarm { $id } also rings in { $rooms }, and an alarm that rings once, or on days we can't read, can't bring other rooms in. Pick days that repeat, or add --no-with so it rings in this room only.

# Said when a soft start is asked for on an alarm whose volume can't be read. --volume is an option: keep it as it is.
alarm-edit-soft-needs-volume = The volume of this alarm can't be read, so sonostune can't tell where a soft start should climb to. Add --volume, for example --volume 30.

# { $why } is the reason from the computer.
alarm-edit-soft-unreadable = Couldn't read the soft alarms ({ $why }), so nothing was changed. Make sure sonostune may read its settings folder, then try again.

# { $why } is the reason from the computer.
alarm-edit-rules-unreadable = Couldn't read the rules ({ $why }), so nothing was changed: this alarm may ring in other rooms, and their grouping would be left at the old time. Make sure sonostune may read its settings folder, then try again.

# { $why } is the reason from the computer.
alarm-edit-not-kept = Nothing was changed, because sonostune couldn't keep the soft start or the grouping ({ $why }). Make sure sonostune may write to its settings folder, then try again.

# Said when another sonostune held a list for too long.
alarm-edit-busy = Nothing was changed, because another copy of sonostune was changing the same list just then. Wait a moment and try again.

# { $id } is the number of an alarm. { $command } is a command, shown as it is.
alarm-edit-unsure = The speaker did not answer, so we can't tell if it took the change to alarm { $id }. Look with: { $command } Then make the same change again: it also puts the soft start and the other rooms right.

# { $id } is the number of an alarm. { $why } is the reason from the computer. { $command } is a command, shown as it is.
alarm-edit-out-of-step = The soft start or the grouping of alarm { $id } could not be put back as it was ({ $why }), so they may not match the alarm. Make the same change again when the speaker answers, which puts them right, or look with: { $command }

# Said when the speaker answers no to a snooze.
alarm-snooze-cant = The speaker said no to the snooze. To quiet the alarm, pause the speaker or run sonostune pause.

# { $room } is the room that was asked.
alarm-snooze-nothing = No alarm is ringing in { $room } right now, so there is nothing to snooze.

# { $id } is the number of an alarm. { $time } is when it rings. { $length } is how long the snooze lasts, like 10 min.
alarm-snooze-done = Snoozed alarm { $id } ({ $time }) for { $length }.

# { $length } is how long the snooze lasts, like 10 min.
alarm-snooze-done-unknown = Snoozed the alarm that was ringing for { $length }.

# { $at } is a time on the speaker's own clock, like 07:19.
alarm-snooze-again = It rings again at about { $at }, by the speaker's own clock.

# { $start } is the volume a soft alarm starts at.
alarm-snooze-soft = This is a soft alarm: it may come back at its start volume, { $start }, and it does not climb again, because the climb only follows the first ring. Turn it up by hand if you need to.

# { $rooms } are the rooms that ring with the alarm.
alarm-snooze-with = { $rooms } joined for this alarm. They stay with it until the time the alarm is set to ring for is over. A snooze that ends after that rings in this room only.

# Window, Alarms: the button that opens the form to change an alarm.
window-alarm-edit = edit

# Window, Alarms: what the edit button of an alarm does.
window-alarm-edit-tip = Change the time, days, music or rooms of this alarm.

# Window, Alarms: the heading of the form while an alarm is being changed. { $alarm } is its time and days.
window-alarm-editing = change the alarm of { $alarm }

# Window, Alarms: the button that writes the changes to the alarm.
window-alarm-save = save changes

# Window, Alarms: what the save button does.
window-alarm-save-tip = Changes this alarm on the speaker. It keeps everything you did not change.

# Window, Alarms: the button that closes the form without changing the alarm.
window-alarm-cancel = cancel

# Window, Alarms: a choice that keeps what the alarm has now, in a menu of days or music. { $what } says what that is.
window-alarm-keep = as it is now: { $what }

# Window, Alarms: said under the form when the alarm plays something that is not the chime or one of the favourites.
window-alarm-keep-note = This alarm plays something that is not one of your favourites. It stays as it is unless you pick something else.

# Window, Alarms: the button for the alarm that rings now. { $time } is how long, like 10 min.
window-alarm-snooze = snooze { $time }

# Window, Alarms: what the snooze button does.
window-alarm-snooze-tip = Quiets the alarm that is ringing and rings again after a while.

# Window, Alarms: said for the alarm that rings now.
window-alarm-ringing = ringing now

# Window, Alarms: what a screen reader says for the edit button of an alarm. { $time } is the alarm's time.
window-alarm-edit-about = Change the alarm at { $time }

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-scenes-cant-read = can't read { $file } ({ $why }). Your scenes are not used until it can be read. Delete that file, then save the scenes again.

# { $file } is a path. { $number } is a line number in it.
store-scenes-bad-line = Line { $number } of { $file } isn't something sonostune wrote, so the scenes are left as they are. Fix that line, or delete the file and save the scenes again.

# { $file } is a path.
store-scenes-newer = { $file } was written by a newer sonostune, so the scenes are left as they are. Update sonostune to use them.

# Said when a scene's name can't be used. { $name } is what was typed. { $most } is the most characters a name may have.
scene-name-bad = '{ $name }' can't be the name of a scene. Use 1 to { $most } characters, for example "Dinner".

# { $most } is how many scenes can be kept. { $command } is a command to type: keep it exactly as it is.
scene-too-many = There are already { $most } scenes. Remove one you don't use with { $command }.

# Said when the scenes would not fit in their file.
scene-too-big = The scenes would not fit in their file. Remove one you don't use.

# { $most } is how many rooms a scene can hold.
scene-too-many-rooms = A scene holds at most { $most } rooms.

# One room of a scene in a list. { $room } is a room name. { $level } is its volume.
scene-room-at = { $room } at { $level }

# One room of a scene in a list, when its volume is fixed. { $room } is a room name.
scene-room-fixed = { $room } (volume fixed)

# What a scene holds. { $name } is the scene's name. { $count } is how many rooms it has. { $rooms } is a list of rooms with their volumes.
scene-describe = { $count ->
    [one] { $name }: { $rooms }.
   *[other] { $name }: { $rooms } play together.
  }

# Said after what a scene holds. { $profile } is the name of a sound profile.
scene-describe-profile = Sound profile: { $profile }.

# Said after what a scene holds. { $favourite } is the title of a Sonos favourite.
scene-describe-favourite = Favourite: { $favourite }.

# { $name } is what was typed. { $command } is a command to type: keep it exactly as it is.
scene-none-saved = There is no scene called '{ $name }', and none are saved yet. Save one with { $command }.

# { $name } is what was typed. { $scenes } is a list of the scenes there are.
scene-none-called = There is no scene called '{ $name }'. Scenes: { $scenes }

# { $name } is the name of a scene.
scene-removed = Removed the scene '{ $name }'. Nothing on the speakers changed.

# { $room } is a room name.
scene-cant-see-rooms = Couldn't work out which rooms there are, or how { $room } is grouped. Check that the speakers are on and on the same Wi-Fi, then try again.

# { $room } is a room name. { $why } is the reason from the speaker.
scene-cant-read-volume = Couldn't read the volume of { $room } ({ $why }). Check that it is on and on the same Wi-Fi, then try again.

# { $name } is the scene's name. { $sound } and { $profile } are options to type: keep them exactly as they are.
scene-sound-name = The profile that { $sound } saves would be called '{ $name }', and that name can't be used for a profile. Pick another name for the scene, or use { $profile } with a profile you have.

# { $name } is the scene's name. { $sound } and { $profile } are options to type: keep them exactly as they are.
scene-sound-exists = There is already a profile called '{ $name }', and { $sound } would replace it. Use { $profile } to use that profile, or pick another name for the scene.

# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. { $option } is an option to type: keep it exactly as it is.
scene-save-profile-unused = The profile '{ $profile }' holds nothing that is used any more: a profile no longer sets the volume, the status light or the touch lock. The scene was not saved. Save the profile again, or leave { $option } out.

# { $why } is the reason from the speaker.
scene-cant-read-favourites = Couldn't read the favourites ({ $why }). Check that the room is on and on the same Wi-Fi, then try again.

# A scene's favourite was removed from the speaker's list. { $title } is its title. { $name } is the scene's name.
scene-favourite-gone = The favourite '{ $title }' is not in your Sonos favourites any more, so the scene '{ $name }' can't start it. Nothing was changed. Add it again in the Sonos app, or save the scene again with other music.

# Two favourites have the title a scene keeps. { $title } is that title. { $name } is the scene's name.
scene-favourite-twice = More than one of your Sonos favourites is called '{ $title }', so the scene '{ $name }' can't tell which one to start. Nothing was changed. Rename one of them in the Sonos app, then try again.

# { $description } is what the scene holds, as one or two sentences. { $command } is a command to type: keep it exactly as it is.
scene-saved = Saved. { $description } To run it, type { $command }.

# { $description } is what the scene holds, as one or two sentences.
scene-replaced = Replaced the scene that had this name. { $description }

# Said before the lines of what a scene would do. { $name } is the scene's name.
scene-plan-head = Running { $name } would do this:

# { $room } is a room name. { $level } is a volume.
scene-plan-volume = { $room } goes to volume { $level }.

# { $room } is a room name. { $level } is the volume it goes to. { $asked } is the volume the scene has.
scene-plan-volume-limited = { $room } goes to volume { $level }, not { $asked }, because of its volume limit.

# { $room } is a room name. Said when a room's volume can't be changed.
scene-fixed = { $room } has a fixed volume, so its volume is left alone.

# { $profile } is the name of a sound profile. { $rooms } is a list of room names.
scene-plan-profile = The sound profile { $profile } is applied to { $rooms }.

# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. Said in the plan and in the answer of a run.
scene-profile-unused = The sound profile '{ $profile }' holds nothing that is used any more, so the scene leaves the sound as it is: a profile no longer sets the volume, the status light or the touch lock. Save the profile again to use it in this scene.

# { $profile } is the name of a sound profile. { $count } is how many rooms. { $rooms } is a list of room names whose speakers have none of the settings in it.
scene-profile-unsupported = { $count ->
    [one] { $rooms } has none of the settings in the sound profile '{ $profile }', so the scene leaves its sound as it is.
   *[other] { $rooms } have none of the settings in the sound profile '{ $profile }', so the scene leaves their sound as it is.
  }

# { $room } is a room name.
scene-plan-leaves = { $room } leaves the group it plays in now.

# { $count } is how many rooms join. { $rooms } is a list of room names. { $lead } is the room that leads the group.
scene-plan-joins = { $count ->
    [one] { $rooms } joins { $lead }.
   *[other] { $rooms } join { $lead }.
  }

# { $lead } is the room that leads the group.
scene-plan-together = The rooms already play together with { $lead }.

# { $title } is the title of a favourite. { $room } is a room name.
scene-plan-favourite = { $title } starts in { $room }.

# { $name } is the scene's name. { $count } is how many rooms are missing. { $rooms } is a list of room names. Nothing was changed.
scene-rooms-gone = { $count ->
    [one] Can't run { $name }. This room isn't on the network: { $rooms }. Switch it on, or save the scene again without it.
   *[other] Can't run { $name }. These rooms aren't on the network: { $rooms }. Switch them on, or save the scene again without them.
  }

# { $name } is the scene's name. { $count } is how many rooms did not answer. { $rooms } is a list of room names. Nothing was changed.
scene-rooms-silent = { $count ->
    [one] Can't run { $name }. This room didn't answer: { $rooms }. Check that it is on and on the same Wi-Fi, then try again.
   *[other] Can't run { $name }. These rooms didn't answer: { $rooms }. Check that they are on and on the same Wi-Fi, then try again.
  }

# { $room } is a room name. { $others } is a list of the rooms that play under it. { $command } is a command to type: keep it exactly as it is. Nothing was changed.
scene-room-leads = { $room } leads a group with { $others }, and the scene would take that group apart. Nothing was changed. To take { $room } out of that group first, type { $command }, then run the scene again.

# { $count } is how many rooms show the TV. { $rooms } is a list of room names. { $command } is a command to type: keep it exactly as it is.
scene-tv = { $count ->
    [one] { $rooms } shows the TV. Joining a group switches the TV sound off in that room. Nothing was changed. To go ahead anyway, type { $command }.
   *[other] { $rooms } show the TV. Joining a group switches the TV sound off in those rooms. Nothing was changed. To go ahead anyway, type { $command }.
  }

# { $name } is the scene's name.
scene-on = Scene { $name } is on.

# { $name } is the scene's name.
scene-partly-on = Scene { $name } is only partly on.

# { $command } is a command to type: keep it exactly as it is.
scene-undo-hint = To take it back, type { $command }. That puts back the volumes, the sound and the groups. It can't stop music that started or bring back what played before.

# { $why } is the reason.
scene-no-undo = Nothing was changed, because the scene could not keep a way back ({ $why }). Check that the settings folder can be written to, then try again.

# Nothing was changed. Another copy of the program holds the lock on the way back of a scene.
scene-no-undo-busy = Nothing was changed. Another copy of sonostune is busy with a scene right now. Try again in a moment.

# { $why } is the reason. The run itself was done.
scene-undo-maybe-more = The way back of this scene could not be updated after the run ({ $why }). Undo may list changes that never happened. That is safe: it only puts back what is still as the scene left it.

# { $room } is a room name. { $name } is the name of a scene. { $command } is a command to type: keep it exactly as it is.
scene-undo-elsewhere = There is nothing to undo for { $room }, but the scene { $name } can be taken back from another room. Type { $command }.

# { $room } is a room name. Nothing was changed.
scene-room-busy = { $room } is busy with something else, such as a measurement, an alarm that fades in or a profile that is held. Nothing was changed. Try again when it is done.

# Another rule or scene is moving rooms. Nothing was changed.
scene-grouping-busy = Another rule or scene is moving rooms right now. Nothing was changed. Try again in a moment.

# { $why } is the reason. Nothing was changed.
scene-cant-lock = Couldn't make sure nothing else is changing these rooms ({ $why }). Nothing was changed. Check that the settings folder can be written to, then try again.

# Said when the scene or its way back changed while the program got ready. Nothing was changed.
scene-changed = The scene changed while sonostune was getting ready. Nothing was changed. Try again.

# { $room } is a room name. { $level } is a volume.
scene-did-volume = { $room } is now at volume { $level }.

# { $room } is a room name. { $level } is the volume it was set to. { $asked } is the volume the scene has.
scene-did-volume-limited = { $room } is now at volume { $level }, not { $asked }, because of its volume limit.

# { $room } is a room name. { $why } is the reason from the speaker.
scene-failed-volume = Couldn't set the volume of { $room } ({ $why }).

# { $room } is a room name. { $now } is the volume it reads now. { $to } is the volume it was set to.
scene-failed-volume-stayed = The volume of { $room } stayed at { $now } when it was set to { $to }.

# { $count } is how many rooms. { $rooms } is a list of room names.
scene-volumes-not-set = { $count ->
    [one] The volume of { $rooms } was not set.
   *[other] The volumes of { $rooms } were not set.
  }

# A part of a scene that was not done, in a list: the sound profile.
scene-step-sound = the sound profile

# A part of a scene that was not done, in a list: putting the rooms together.
scene-step-group = putting the rooms together

# A part of a scene that was not done, in a list: the music.
scene-step-music = the music

# { $steps } is a list of what was not done. { $why } is a sentence that says why and what to do.
scene-not-tried = Not done: { $steps }. { $why }

# Said after the volumes that could not be set. A whole sentence follows it: `scene-why-undo` or `scene-why-unchanged`.
scene-why-volumes = They wait until every volume is set. Run the scene again.

# Said after the music that was not started. A whole sentence follows it: `scene-why-undo` or `scene-why-unchanged`.
scene-why-group = The music only starts when every room has joined. Run the scene again.

# { $command } is a command to type: keep it exactly as it is. Said only when this run changed something.
scene-why-undo = To put back what changed, type { $command }.

# Said when this run changed nothing, so there is no undo to offer.
scene-why-unchanged = Nothing was changed.

# { $room } is a room name. { $profile } is the name of a sound profile.
scene-did-sound = { $room } now has the sound profile { $profile }.

# { $room } is a room name. { $profile } is a profile name. { $why } is the reason.
scene-failed-sound = Couldn't apply the sound profile { $profile } to { $room } ({ $why }).

# { $room } is a room name.
scene-did-left = { $room } left its old group.

# { $room } is a room name. { $why } is the reason.
scene-failed-leave = Couldn't take { $room } out of its old group ({ $why }).

# { $room } and { $lead } are room names.
scene-did-joined = { $room } now plays together with { $lead }.

# { $room } and { $lead } are room names. { $why } is the reason.
scene-failed-join = { $room } did not join { $lead } ({ $why }).

# { $count } is how many rooms. { $rooms } is a list of room names.
scene-not-joined = { $count ->
    [one] { $rooms } was not asked to join, because the first room could not leave its old group.
   *[other] { $rooms } were not asked to join, because the first room could not leave its old group.
  }

# { $title } is the title of a favourite. { $room } is a room name.
scene-did-started = { $title } is playing in { $room }.

# { $title } is the title of a favourite. { $room } is a room name. { $flag } is an option to type: keep it exactly as it is.
scene-queue-asks = { $title } was not started. It would replace the songs in the queue of { $room }. To allow that, run the scene again with { $flag }.

# { $title } is the title of a favourite. { $room } is a room name. { $why } is the reason.
scene-failed-start = Couldn't start { $title } in { $room } ({ $why }).

# { $name } is the scene's name.
scene-undone = Scene { $name } is taken back.

# { $name } is the scene's name.
scene-undone-partly = Scene { $name } is only partly taken back.

# Said when taking a scene back found the rooms already as they were.
scene-undo-nothing = Nothing needed to change: the rooms are already as they were.

# { $room } is a room name.
scene-undo-gone = { $room } is not on the network now, so it is left as it is.

# { $room } is a room name. { $level } is a volume.
scene-undo-volume = { $room } is back at volume { $level }.

# { $room } is a room name. { $level } is the volume it went back to. { $was } is the volume it had before the scene, which its volume limit now holds back.
scene-undo-volume-limited = { $room } is back at volume { $level }, not { $was }, because of its volume limit.

# { $room } is a room name. { $level } is the volume it should go back to. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-volume = Couldn't put the volume of { $room } back ({ $why }). Type { $command } to try this room again, or set the volume to { $level } yourself.

# { $room } is a room name. { $level } is the volume it has now.
scene-undo-volume-moved = The volume of { $room } was changed since, so it stays at { $level }.

# { $room } is a room name.
scene-undo-sound = The sound of { $room } is back as it was.

# { $room } is a room name. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-sound = Couldn't put the sound of { $room } back ({ $why }). Type { $command } to try this room again, or change the sound yourself.

# { $room } is a room name.
scene-undo-sound-moved = The sound of { $room } was changed since, so it is left as it is.

# { $room } is a room name.
scene-undo-group = { $room } is back where it was.

# { $room } is a room name. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-group = Couldn't put { $room } back in its group ({ $why }). Type { $command } to try this room again, or put it back in its group yourself.

# { $room } is a room name.
scene-undo-group-moved = { $room } was moved to another group since, so it stays there.

# { $room } is a room name.
scene-undo-lead-busy = Other rooms still play together with { $room }, so it stays where it is.

# { $count } is how many rooms. { $rooms } is a list of room names. Said after a scene that was saved again with other rooms.
scene-undo-lost-group = { $count ->
    [one] { $rooms } was in an earlier run of this scene but is not in it now, so undo can't put its group back.
   *[other] { $rooms } were in an earlier run of this scene but are not in it now, so undo can't put their groups back.
  }

# { $title } is the title of a favourite.
scene-undo-music = { $title } keeps playing. Undo can't stop it or bring back what played before. Pause it if you don't want it.

# { $command } is a command to type: keep it exactly as it is.
cli-scene-none = There are no scenes yet. Save one with { $command }.

# { $run } and { $save } are commands to type: keep them exactly as they are.
cli-scene-list-hint = Run one with { $run }. Save the rooms as they are now with { $save }.

# { $name } is the name of a scene. The person types yes to go ahead: keep the word yes as it is.
cli-scene-remove-ask = Remove the scene '{ $name }'? You can't get it back. Type yes to go ahead:

# { $count } is how many rooms. { $rooms } is a list of room names that play now. Said when a room that already plays gets a higher volume: it is heard at once.
scene-plan-loud = { $count ->
    [one] { $rooms } already plays, so it gets louder at once when its volume is set.
   *[other] { $rooms } already play, so they get louder at once when their volumes are set.
  }

# { $count } is how many rooms. { $rooms } is a list of room names that are muted.
scene-plan-muted = { $count ->
    [one] { $rooms } is muted and stays muted. Its volume is set, and you hear it when you unmute the room.
   *[other] { $rooms } are muted and stay muted. Their volumes are set, and you hear them when you unmute the rooms.
  }

# { $room } is a room name. Said after the volume of a muted room was set.
scene-left-muted = { $room } is muted, so it stays muted. Its volume is set.

# { $room } is the first room of the scene. { $others } is a list of rooms that play with it and are not in the scene. { $command } is one or more commands to type: keep them exactly as they are. Nothing was changed.
scene-lead-has-others = { $room } leads { $others }, which are not in the scene, and the scene's music would play there too. Nothing was changed. To take them out of the group first, type { $command }, then run the scene again.

# { $room } is the first room of the scene. { $title } is the title of a favourite. { $command } is a command to type: keep it exactly as it is. Nothing was changed.
scene-tv-lead = { $room } shows the TV, and { $title } would replace that. Nothing was changed. To go ahead anyway, type { $command }.

# What a scene holds, without its name. { $count } is how many rooms it has. { $rooms } is a list of rooms with their volumes.
scene-holds = { $count ->
    [one] { $rooms }.
   *[other] { $rooms } play together.
  }

# Window: a scene that was picked is not in the list any more. { $name } is its name.
window-scene-gone = The scene '{ $name }' is not there any more. Look at the list of scenes again.

# Window: the favourite picked for a scene was removed from the speaker's list before Save.
window-scene-save-favourite-gone = The music you picked is not in your Sonos favourites any more. The scene was not saved. Pick something else, then save again.

# Window: saving this room's sound for a scene can't use the name of the scene. { $name } is the scene's name.
window-scene-sound-name = This room's sound can't be saved under the name '{ $name }', because that name can't be used for a profile. Pick another name for the scene, or choose a profile you have.

# Window: a profile with the scene's name is already there. { $name } is the scene's name.
window-scene-sound-exists = There is already a profile called '{ $name }', and saving this room's sound would replace it. Pick another name for the scene, or choose that profile.

# Window: same, for a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. { $profile } is the profile's name.
window-scene-save-profile-unused = The profile '{ $profile }' holds nothing that is used any more: a profile no longer sets the volume, the status light or the touch lock. The scene was not saved. Save the profile again, or choose no profile for the scene.

# Window: the list of scenes is full. { $most } is how many scenes can be kept.
window-scene-too-many = There are already { $most } scenes. Remove one you don't use first.

# Window: said when a scene would take rooms that show the TV into a group and nothing was asked first. { $count } is how many rooms. { $rooms } is a list of room names. Nothing was changed.
window-scene-stop-tv = { $count ->
    [one] { $rooms } shows the TV. Joining a group switches the TV sound off in that room. Nothing was changed. Run the scene again and say yes to go ahead.
   *[other] { $rooms } show the TV. Joining a group switches the TV sound off in those rooms. Nothing was changed. Run the scene again and say yes to go ahead.
  }

# Window: the first room shows the TV and the scene's favourite would replace it. { $room } is a room name. { $title } is the title of a favourite. Nothing was changed.
window-scene-stop-tv-lead = { $room } shows the TV, and { $title } would replace that. Nothing was changed. Run the scene again and say yes to go ahead.

# Window: a room of the scene leads other rooms that are not in it. { $room } is a room name. { $others } is a list of room names. Nothing was changed.
window-scene-stop-room-leads = { $room } leads a group with { $others }, and the scene would take that group apart. Nothing was changed. To take { $room } out of that group first, take it out of the group on the Rooms page, then run the scene again.

# Window: the first room of the scene leads other rooms that are not in it. { $room } is a room name. { $others } is a list of room names. Nothing was changed.
window-scene-stop-lead-has-others = { $room } leads { $others }, which are not in the scene, and the scene's music would play there too. Nothing was changed. To take them out of the group first, take each of them out of the group on the Rooms page, then run the scene again.

# Window: the last line after a scene ran, when Undo is offered.
window-scene-undo-hint = Undo puts back the volumes, the sound and the groups. It can't stop music that started or bring back what played before.

# Window: said when a scene stopped halfway and changed something. Whole sentence.
window-scene-why-undo = Use Undo to put back what changed.

# Window: nothing was changed. Another program holds the lock on the way back of a scene.
window-scene-no-undo-busy = Nothing was changed. Another program is busy with a scene right now. Try again in a moment.

# Window: the scene or its way back changed while the app got ready. Nothing was changed.
window-scene-changed = The scene changed while it was getting ready. Nothing was changed. Try again.

# Window: the favourite was not started because it would replace the queue. { $title } is the title of a favourite. { $room } is a room name.
window-scene-queue-asks = { $title } was not started. It would replace the songs in the queue of { $room }. Run the scene again and say yes to allow that.

# Window: the favourite was not started because the queue changed after the yes. { $title } is the title of a favourite. { $room } is a room name. { $count } is how many songs the queue holds now. The rest of the scene was done.
window-scene-queue-changed = { $count ->
    [one] { $title } was not started. The queue of { $room } changed after you said yes and holds { $count } song now, so nothing was removed. The rest of the scene is done. Run the scene again to be asked about it.
   *[other] { $title } was not started. The queue of { $room } changed after you said yes and holds { $count } songs now, so nothing was removed. The rest of the scene is done. Run the scene again to be asked about it.
  }

# Window: said to the next room when a scene, or a save that would replace one, needed a yes and the page was gone. Nothing was changed.
window-scene-not-run = This was not done: it needed a yes first, and you had already chosen another room. Nothing was changed. Do it again if you still want it.

# Window: taking a scene back, a volume could not be put back. { $room } is a room name. { $level } is the volume it should have. { $why } is the reason.
window-scene-undo-failed-volume = Couldn't put the volume of { $room } back ({ $why }). Use Undo to try this room again, or set the volume to { $level } yourself.

# Window: taking a scene back, the sound could not be put back. { $room } is a room name. { $why } is the reason.
window-scene-undo-failed-sound = Couldn't put the sound of { $room } back ({ $why }). Use Undo to try this room again, or change the sound yourself.

# Window: taking a scene back, a room could not be put back in its group. { $room } is a room name. { $why } is the reason.
window-scene-undo-failed-group = Couldn't put { $room } back in its group ({ $why }). Use Undo to try this room again, or put it back in its group yourself.

# Window: the list of scenes was written by a newer version of the app.
window-scenes-newer = Your scenes were saved by a newer version of this app, so they are left as they are. Update the app to use them.

# Window: the list of scenes can't be read.
window-scenes-damaged = Your scenes can't be read, so none are shown and nothing is saved over them. How to fix or remove the list is on https://github.com/nijkampr/sonostune/blob/main/docs/scenes.md#your-files

# Window: part of the question before a scene runs. { $count } is how many rooms. { $rooms } is a list of room names.
window-scene-ask-tv = { $count ->
    [one] { $rooms } shows the TV. Joining a group switches the TV sound off in that room.
   *[other] { $rooms } show the TV. Joining a group switches the TV sound off in those rooms.
  }

# Window: part of the question before a scene runs. { $room } is a room name. { $title } is the title of a favourite.
window-scene-ask-tv-lead = { $room } shows the TV, and { $title } would replace that.

# Window: part of the question before a scene runs. { $title } is the title of a favourite. { $room } is a room name. { $count } is how many songs are in its queue.
window-scene-ask-queue = { $count ->
    [one] { $title } would replace the song in the queue of { $room }. It can't be brought back.
   *[other] { $title } would replace the { $count } songs in the queue of { $room }. They can't be brought back.
  }

# Window: the demo does not keep scenes.
window-scene-demo-no-save = The demo doesn't save or remove scenes. On your own speakers you can.

# Window: said after a scene was saved. { $description } is what the scene holds, as one or two sentences.
window-scene-saved = Saved. { $description } Use Run to start it.

# Window: the heading over the scenes on the Rooms page.
window-scenes-title = Scenes

# Window: under the heading of the scenes.
window-scenes-intro = A scene puts rooms together at the volumes you choose, with a sound and some music if you like. One tap runs it.

# Window: there are no scenes yet.
window-scenes-none = You have no scenes yet. Save the rooms as they play now with the form below.

# Window: while the list of scenes is read.
window-scenes-reading = reading your scenes

# Window: the button that runs a scene.
window-scene-run = Run

# Window: what a screen reader says for the Run button of a scene. { $name } is the scene's name.
window-scene-run-about = Run the scene { $name }

# Window: what a screen reader says for the Remove button of a scene. { $name } is the scene's name.
window-scene-remove-about = Remove the scene { $name }

# Window: said while a scene runs. { $name } is the scene's name.
window-scene-running = Running { $name }

# Window: said while the last scene is taken back.
window-scene-undoing = Putting back what the last scene changed

# Window: said while a scene is saved. { $name } is the scene's name.
window-scene-saving = Saving { $name }

# Window: said while a scene is removed. { $name } is the scene's name.
window-scene-removing = Removing { $name }

# Window: what a screen reader says for the Undo button after a scene.
window-scene-undo-about = Undo the last scene

# Window: the hover text of Undo after a scene.
window-scene-undo-tip = Put back the volumes, the sound and the groups from before the scene.

# Window: the title of the question before a scene runs.
window-scene-run-title = Run this scene?

# Window: the question before a scene runs. { $said } is one or two sentences about what would happen. { $name } is the scene's name.
window-scene-run-question = { $said } Run '{ $name }' anyway?

# Window: the answer that runs the scene.
window-scene-run-yes = Run it

# Window: the answer that leaves everything as it is.
window-scene-run-no = Don't run it

# Window: the title of the question before a scene is removed.
window-scene-remove-title = Remove this scene?

# Window: the question before a scene is removed. { $name } is the scene's name.
window-scene-remove-question = Remove the scene '{ $name }'? You can't get it back. Nothing changes on your speakers.

# Window: the title of the question before a scene is replaced.
window-scene-replace-title = Replace this scene?

# Window: the question before a scene is replaced by the rooms as they are now. { $name } is the scene's name.
window-scene-replace-question = There is already a scene called '{ $name }'. Replace it with these rooms? The old one can't be brought back.

# Window: the answer that replaces the scene.
window-scene-replace-yes = Replace it

# Window: the answer that keeps the old scene.
window-scene-replace-no = Keep the old one

# Window: the heading of the form that saves a scene.
window-scene-save-heading = Save these rooms as a scene

# Window: under the heading of the form that saves a scene.
window-scene-save-note = This keeps the group this room plays in and how loud each room is now. A room that plays alone makes a scene with one room.

# Window: the hint in the box for the name of a scene.
window-scene-name-hint = Name

# Window: the name of the choice of what a scene does with the sound.
window-scene-sound-label = Sound

# Window: a choice: the scene leaves the sound as it is.
window-scene-sound-as-is = As it is

# Window: a choice: the scene keeps the sound of this room.
window-scene-sound-this-room = This room's sound

# Window: a choice: the scene uses a sound profile.
window-scene-sound-profile = A profile

# Window: the name of the choice of a sound profile for a scene.
window-scene-profile-label = Profile

# Window: the name of the choice of a favourite that a scene starts.
window-scene-favourite-label = Music to start

# Window: the choice of no music.
window-scene-favourite-none = None

# Window: the favourites could not be read.
window-scene-favourites-unread = The favourites could not be read, so a scene can't start one now.

# Window: the button that saves a scene.
window-scene-save = Save scene

# Window: said when Save scene is pressed with no name.
window-scene-save-no-name = Give the scene a name first.

# Window: the action that removes a scene from the list.
window-scene-remove = Remove

# Window: while the favourites for the form are read.
window-scene-reading-options = reading the favourites

## Gathering rooms into one group, and taking a group apart (src/app/gather.rs)

# { $room } is the room you control.
gather-no-other = There is no other room to group { $room } with. Check that the other speakers are on and on the same Wi-Fi.

# { $count } is how many rooms. { $rooms } is a list of room names. { $lead } is the room that leads the group.
gather-joined = { $count ->
    [one] { $rooms } joined { $lead }.
   *[other] { $rooms } joined { $lead }.
  }

# { $count } is how many rooms. { $rooms } is a list of room names. { $lead } is the room that leads the group.
gather-already = { $count ->
    [one] { $rooms } already plays together with { $lead }, so it was not joined again.
   *[other] { $rooms } already play together with { $lead }, so they were not joined again.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-busy = { $count ->
    [one] { $rooms } is busy with something else, such as a measurement or a profile that is held, so it was left out. Try again when it is done.
   *[other] { $rooms } are busy with something else, such as a measurement or a profile that is held, so they were left out. Try again when they are done.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-unreadable = { $count ->
    [one] Couldn't see what { $rooms } is playing, so it was left out. Joining could stop its music or end another app's session.
   *[other] Couldn't see what { $rooms } are playing, so they were left out. Joining could stop their music or end another app's session.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-tv = { $count ->
    [one] { $rooms } is set to the TV. Joining would switch the TV sound off there, so it was left out.
   *[other] { $rooms } are set to the TV. Joining would switch the TV sound off there, so they were left out.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-line-in = { $count ->
    [one] { $rooms } plays from its line-in. Joining would stop that sound, so it was left out.
   *[other] { $rooms } play from their line-in. Joining would stop that sound, so they were left out.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-playing = { $count ->
    [one] { $rooms } is playing something, and joining would stop it, so it was left out.
   *[other] { $rooms } are playing something, and joining would stop it, so they were left out.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-session = { $count ->
    [one] { $rooms } holds a session from another app (the Spotify app or AirPlay). Joining would end it and stop its music, and sonostune can't put it back, so it was left out.
   *[other] { $rooms } hold a session from another app (the Spotify app or AirPlay). Joining would end it and stop its music, and sonostune can't put it back, so they were left out.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-in-group = { $count ->
    [one] { $rooms } plays together with other rooms already, and joining would take it out of that group, so it was left out.
   *[other] { $rooms } play together with other rooms already, and joining would take them out of those groups, so they were left out.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names. { $command } is a command to type: keep it exactly as it is.
gather-left-leads = { $count ->
    [one] { $rooms } leads other rooms, and joining would break up that group, so it was left out. To take a room out of its group first, run for example: { $command }
   *[other] { $rooms } lead other rooms, and joining would break up those groups, so they were left out. To take a room out of its group first, run for example: { $command }
  }

# { $room } is the room that was left out. { $command } is a command to type: keep it exactly as it is.
gather-left-cut-short = Something that was cut short has left { $room } changed, so it was left out. To put the room back, type: { $command }

# { $rooms } is a list of room names, only the ones the option brings. { $flag } is an option to type: keep it exactly as it is.
gather-anyway-hint = To join { $rooms } anyway, run the same command with { $flag }.

# { $room } is the room that did not join. { $lead } is the room that leads the group. { $why } is the reason from the speaker.
gather-failed = Couldn't join { $room } to { $lead } ({ $why }). Run the same command again to try once more.

# { $why } is the reason from the speaker or the computer.
gather-unsure = Couldn't be sure that { $room } joined { $lead } ({ $why }). Check the Sonos app.

# { $rooms } is a list of room names. Said when Ctrl-C came before every room was tried.
gather-not-tried = Stopped before { $rooms } could join. Run the same command again to go on.

# { $room } is a room name. { $ungroup } and { $tv } are commands to type: keep them exactly as they are.
gather-tv-gone = { $room }'s TV sound is off while it is grouped. To get it back, run { $ungroup } and then { $tv }.

gather-group-unknown = Couldn't read how the rooms are grouped now. Check the Sonos app.

gather-some-failed = Not every room joined. Check the rooms named above.

# { $room } is a room that something cut short and left changed. { $command } is a command to type: keep it exactly as it is.
gather-note-pending = Something that was cut short has left { $room } changed, so no room was joined. Put the room back first. To put the room back, type: { $command }

# { $count } is how many rooms left. { $rooms } is a list of room names. { $lead } is the room that keeps the music.
gather-ungrouped = { $count ->
    [one] { $rooms } now plays on its own. { $lead } keeps the music.
   *[other] { $rooms } now play on their own. { $lead } keeps the music.
  }

# { $why } is the reason from the speaker.
gather-leave-failed = Couldn't take { $room } out of the group ({ $why }). Run the same command again to try once more.

# { $why } is the reason from the speaker or the computer.
gather-leave-unsure = Couldn't be sure that { $room } left the group ({ $why }). Check the Sonos app.

# { $rooms } is a list of room names. Said when Ctrl-C came before every room was tried.
gather-leave-not-tried = Stopped before { $rooms } could leave. Run the same command again to go on.

# { $count } is how many rooms. { $rooms } is a list of room names.
gather-stays-busy = { $count ->
    [one] { $rooms } is busy with something else, such as a measurement or a profile that is held, so it stays in the group. Try again when it is done.
   *[other] { $rooms } are busy with something else, such as a measurement or a profile that is held, so they stay in the group. Try again when they are done.
  }

# { $room } is the room that stays. { $command } is a command to type: keep it exactly as it is.
gather-stays-cut-short = Something that was cut short has left { $room } changed, so it stays in the group. To put the room back, type: { $command }

# { $lead } is the room that leads the group. { $rooms } is a list of room names.
gather-still-with = { $lead } still plays together with { $rooms }.

gather-leave-some-failed = Not every room left the group. Check the rooms named above.

# { $command } is a command to type: keep it exactly as it is.
gather-here-no-rooms = { $here } needs the names of the rooms that should join, for example: { $command }

# { $all } is an option to type: keep it exactly as it is.
gather-all-with-rooms = { $all } means every room, so it can't be used with room names. Leave one of them out.

gather-here-and-all = { $here } and { $all } can't be used together. Use { $here } with room names, or { $all } alone.

# { $command } is a command to type: keep it exactly as it is.
gather-needs-here = group takes one room. To bring more rooms to this room, run for example: { $command }

gather-anyway-alone = { $anyway } only goes with { $here } or { $all }.

# { $command } is a command to type: keep it exactly as it is.
gather-group-which = Say which room this room should join, or use { $here } or { $all }. For example: { $command }

cli-gather-stopping = Stopping after the room that is changing now. Rooms that already changed stay as they are. One moment.

cli-gather-quitting = Quitting at once. A room may be half done, so check the group in the Sonos app.

# Ctrl-C is a key combination: keep it. { $why } is the reason from the computer.
cli-gather-no-ctrlc = Couldn't set up Ctrl-C ({ $why }), so nothing was changed. Try again.

## Several rooms at once on the Rooms page of the window and the phone (src/app/gather_window.rs, src/ui/gui/phone_rooms.rs)

# The action on the Rooms page that opens a list of the other rooms, each with a switch. The ... means it opens a list.
window-rooms-gather = Bring rooms here...

# Under the action: what it does, said before you tap.
window-rooms-gather-note = Switch on the rooms that should play together with this room. They play what this room plays. If a room would lose something by joining, such as its own music or its group, you are asked first. A room that is busy, leads other rooms or was left changed by something that was cut short stays out, and the answer says why.

# Said over the switches when some rooms play together with this room already. { $rooms } is a list of room names.
window-rooms-gather-already = Already playing here: { $rooms }.

# The button under the switches. { $count } is how many rooms are switched on.
window-rooms-do-gather = { $count ->
    [one] Bring this room here
   *[other] Bring { $count } rooms here
  }

# The same button while no room is switched on: it can't be pressed yet.
window-rooms-do-gather-none = Switch on the rooms to bring

# The action that lets every room of a group of three or more play on its own, and what it does.
window-rooms-dissolve = Let every room play on its own
window-rooms-dissolve-note = Every room of this group plays on its own again. The room that leads the group keeps the music. A room that is busy with something else stays in the group.
window-dissolve-tip = Every room of the group plays on its own again.

# Said at the top of the Rooms page while the action just tapped runs.
window-rooms-working-dissolve = Taking the group apart...

# The question after rooms were left out that could still join, if the person says yes. The sentences under it say what each room loses.
window-gather-offer-title = Bring them anyway?

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-playing = { $count ->
    [one] { $rooms } plays something of its own. If it joins, that stops.
   *[other] { $rooms } play something of their own. If they join, that stops.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-tv = { $count ->
    [one] { $rooms } is set to the TV. If it joins, the TV sound goes off there.
   *[other] { $rooms } are set to the TV. If they join, the TV sound goes off there.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-line-in = { $count ->
    [one] { $rooms } plays from its line-in. If it joins, that sound stops.
   *[other] { $rooms } play from their line-in. If they join, that sound stops.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-session = { $count ->
    [one] { $rooms } holds a session from another app (the Spotify app or AirPlay). If it joins, the session ends, any music from it stops, and sonostune can't put it back.
   *[other] { $rooms } hold a session from another app (the Spotify app or AirPlay). If they join, the sessions end, any music from them stops, and sonostune can't put them back.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-unreadable = { $count ->
    [one] Couldn't see what { $rooms } is playing. If it joins, whatever it plays stops. If it holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.
   *[other] Couldn't see what { $rooms } are playing. If they join, whatever they play stops. If one of them holds a session from another app (the Spotify app or AirPlay), sonostune can't put that back.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-in-group = { $count ->
    [one] { $rooms } plays together with other rooms already. If it joins, it leaves that group.
   *[other] { $rooms } play together with other rooms already. If they join, they leave those groups.
  }

# The two answers to the question. { $count } is how many rooms would join.
window-gather-offer-yes = { $count ->
    [one] Bring this room anyway
   *[other] Bring these rooms anyway
  }
window-gather-offer-no = No, leave them out

# What the answer says, in words for the window and the phone: no command to type. { $room } is a room name, { $lead } the room that leads the group, { $why } the reason from the speaker.
window-gather-failed = Couldn't join { $room } to { $lead } ({ $why }). Bring it again to try once more.

# { $rooms } is a list of room names. Said when the person stopped before every room was tried.
window-gather-not-tried = Stopped before { $rooms } could join. Bring them again to go on.

# { $room } is a room name. { $button } is the name of a button on the Rooms page: keep it exactly as it is.
window-gather-tv-gone = { $room }'s TV sound is off while it is grouped. To get it back, choose { $room } on the Rooms page and tap { $button }. Then choose TV in the Sonos app.

# { $room } is the room that was left out.
window-gather-left-cut-short = Something that was cut short has left { $room } changed, so it was left out. Choose { $room } on the Rooms page: it is put back when it opens. Then bring it again.

# { $count } is how many rooms were left out. { $rooms } is a list of room names. { $button } is the name of a button on the Rooms page: keep it exactly as it is.
window-gather-left-leads = { $count ->
    [one] { $rooms } leads other rooms, and joining would break up that group, so it was left out. To take it out of its group first, choose it on the Rooms page and tap { $button }.
   *[other] { $rooms } lead other rooms, and joining would break up those groups, so they were left out. To take them out of their groups first, choose each on the Rooms page and tap { $button }.
  }

# { $room } is the room that something cut short left changed. Nothing was changed.
window-gather-note-pending = Something that was cut short has left { $room } changed, so nothing was changed. Choose { $room } on the Rooms page: it is put back when it opens. Then try again.

# Nothing was changed: a room that was picked is gone from the network.
window-gather-room-gone = One of the rooms you picked can't be found now, so nothing was changed. Wait a moment for the list to update, then pick the rooms again.

# { $room } is the room that stays in the group. { $why } is the reason from the speaker.
window-gather-leave-failed = Couldn't take { $room } out of the group ({ $why }). Try again.

# { $rooms } is a list of room names. Said when the person stopped before every room was tried.
window-gather-leave-not-tried = Stopped before { $rooms } could leave. Do it again to go on.

# { $room } is the room that stays in the group.
window-gather-stays-cut-short = Something that was cut short has left { $room } changed, so it stays in the group. Choose { $room } on the Rooms page: it is put back when it opens.

# The songs inside a Sonos playlist (`sonostune playlists 2`, and Look inside in the window). { $title } is the playlist's name.
# { $title } is a favourite from a music service: the speaker doesn't keep its songs.
inside-not-sonos = "{ $title }" comes from a music service, so the speaker doesn't know which songs are in it. Play it to hear it, or open it in the music service's own app.

# { $title } is the playlist's name. { $next } is what to do, a whole sentence. Said when the speaker's list no longer has it.
inside-gone = The Sonos playlist "{ $title }" is not on the speaker any more. { $next }

# { $title } is the playlist's name. { $why } is the reason from the speaker.
inside-cant-read = Couldn't read the songs in "{ $title }" ({ $why }). Try again in a moment.

# { $title } is the playlist's name.
inside-slow = The speaker took too long to answer about "{ $title }". Check that it is on and on the same network, then try again.

# { $title } is the playlist's name. Nobody sees this: the person went to another page, so the read was stopped.
inside-stopped = Stopped looking inside "{ $title }".

# { $title } is the playlist's name.
inside-empty = "{ $title }" has no songs in it. Add songs in the Sonos app, then look again.

# The name shown for a song the speaker lists without a title.
inside-untitled = (no title)

# { $title } is the playlist's name. { $count } is how many songs are shown.
inside-heading = { $count ->
    [one] One song in "{ $title }":
   *[other] { $count } songs in "{ $title }":
  }

# { $shown } is how many songs are shown. { $total } is how many the playlist holds.
inside-first-part = { $shown ->
    [one] Showing the first song of { $total }. Open the Sonos app to see the rest.
   *[other] Showing the first { $shown } of { $total } songs. Open the Sonos app to see the rest.
  }

# { $shown } is how many songs are shown. The speaker did not say how many the playlist holds, so there may be more.
inside-first-part-unknown = { $shown ->
    [one] Showing the first song. There may be more: open the Sonos app to see the rest.
   *[other] Showing the first { $shown } songs. There may be more: open the Sonos app to see the rest.
  }

# { $count } is how many entries the speaker listed without the details needed to show them.
inside-left-out = { $count ->
    [one] One entry is left out because the speaker gave no details for it.
   *[other] { $count } entries are left out because the speaker gave no details for them.
  }

window-inside-look = Look inside
# { $title } is a favourite or playlist name.
window-inside-look-about = Look inside { $title }
# { $title } is a favourite or playlist name.
window-inside-look-tip = Shows the songs in { $title }. Nothing changes and nothing plays.
# { $title } is a playlist name. A quiet line while the songs are read.
window-inside-reading = reading the songs in { $title }
window-inside-close = Close the list
# { $title } is a playlist name.
window-inside-close-about = Close the songs in { $title }
# { $number } is the place of the song in the playlist. { $title } is the song's title.
window-inside-song = { $number }. { $title }
window-filter-hint = filter by name
window-filter-tip = Type part of a name to show only the favourites and playlists that have it in their name. Capital letters and accents don't matter.
# { $query } is what the person typed.
window-filter-none = Nothing has "{ $query }" in its name.
window-filter-clear = Clear the filter

# { $command } is the command to run again. The second sentence of inside-gone on the command line.
inside-gone-next-command = Run { $command } again to see what is there now.
# { $button } is the name of the button that reads the lists again. The second sentence of inside-gone in the window.
inside-gone-next-window = Press '{ $button }' to see what is there now.
# { $shown } is how many songs were read, { $total } how many the speaker says there are. The speaker gave no more songs than these.
inside-short = The speaker stopped after { $shown } of { $total } songs. Try again in a moment, or open the Sonos app to see the rest.
# { $shown } is how many songs were read, { $total } how many the speaker says there are. A later part could not be read.
inside-failed-later = Showing { $shown } of { $total } songs. The rest couldn't be read. Try again in a moment.
# { $shown } is how many songs were read. The speaker did not say how many there are, so there may be more. A later part could not be read.
inside-failed-later-unknown = Showing { $shown } songs. The rest couldn't be read, and there may be more. Try again in a moment.
window-inside-more = Show more songs
# { $title } is a playlist name.
window-inside-more-about = Show more songs from { $title }
# { $shown } is how many songs are on the page now, { $total } how many were read.
window-inside-shown = { $shown } of { $total } songs shown

## Deleting a Sonos playlist (src/app/playlist_edit.rs)

# { $name } is the name of a Sonos playlist.
playlist-delete-ask = This deletes the Sonos playlist "{ $name }". It can't be put back.
# { $name } is the name of a Sonos playlist.
playlist-deleted = Deleted the Sonos playlist "{ $name }".
# { $name } is the name of a Sonos playlist. { $command } is a command to type.
playlist-changed = The playlists changed since you looked, and "{ $name }" is not there as it was. Nothing was deleted. Run { $command } to look again, then retry.
# { $name } is the name of what was picked. It is not a Sonos playlist, for example a favourite or a playlist from a music service.
playlist-not-sonos = "{ $name }" is not a Sonos playlist, so sonostune won't delete it. Nothing was changed. Playlists from a music service are removed in that service's own app.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The speaker said yes, but the list read back still has it.
playlist-still-there = The speaker said yes, but "{ $name }" is still in its list. Run { $command } to see if it is gone, then try again if it is not.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The speaker said yes, but the list could not be read afterwards.
playlist-unconfirmed = The speaker said yes, but sonostune could not read the list afterwards, so it can't say that "{ $name }" is gone. Run { $command } to check.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The answer to the delete never came, and the list could not be read either.
playlist-no-answer = The speaker did not answer and its list could not be read, so sonostune can't say if "{ $name }" is gone. Run { $command } to check.
# { $name } is the name of a Sonos playlist. The answer to the delete never came, and the list still has the playlist.
playlist-not-deleted = The speaker did not answer, and "{ $name }" is still in its list, so it was not deleted. Try again.
# { $query } is what was typed. { $command } is a command to type.
playlist-delete-whole-name = "{ $query }" is only part of a name. To delete a playlist, give its whole name or its number. Run { $command } to see them.
# { $query } is the number that was typed, { $name } the playlist that has this number, { $number } the number of the playlist that is called { $query }.
playlist-delete-number-or-name = "{ $query }" is the number of "{ $name }", and another playlist is called "{ $query }". Nothing was deleted. To delete "{ $name }", give its name. To delete the one called "{ $query }", give its number: { $number }.
speaker-cant-edit-playlists = this speaker can't change its playlists
# { $command } is a command to type.
speaker-playlist-delete-no = The speaker said no to deleting that playlist. Run { $command } to see if it is still there, then try again.

## Deleting a Sonos playlist in the window (src/ui/gui/favourites.rs)

# The action under the open Queue word of a Sonos playlist (not of a favourite or a service's playlist). It asks first.
window-playlist-delete = Delete playlist
# { $title } is a playlist name. What a screen reader hears for the action.
window-playlist-delete-about = Delete the playlist { $title }
# { $title } is a playlist name.
window-playlist-delete-tip = Deletes the Sonos playlist { $title } from the speaker. You are asked first. It can't be put back.
# The title of the question before a Sonos playlist is deleted.
window-playlist-delete-title = Delete the playlist?
# The answer that deletes it.
window-playlist-delete-yes = Delete
# The answer that leaves the playlist as it is, the safe one. On the phone it comes first; on the computer Delete is left of it.
window-playlist-delete-keep = Keep
# { $title } is a playlist name. A quiet line in the open row while the speaker deletes it.
window-playlist-deleting = Deleting { $title }.
# { $title } is a playlist name. The list was read again before the delete and the playlist was not there as it was shown.
window-playlist-delete-changed = The playlists changed since you looked, and "{ $title }" is not there as it was. Nothing was deleted. The list is read again.
# { $title } is a playlist name. The speaker said no.
window-playlist-delete-no = The speaker said no to deleting "{ $title }", so nothing was changed. Try again in a moment.
# { $title } is a playlist name. { $button } is the name of the button that reads the list again (window-phone-favourites-reload). The speaker said yes but the list still has it.
window-playlist-delete-still-there = The speaker said yes, but "{ $title }" is still in its list. Press '{ $button }' to check, then try again if it is still there.
# { $title } is a playlist name. The answer got lost and the list still has the playlist.
window-playlist-delete-lost = The speaker did not answer, and "{ $title }" is still in its list, so it was not deleted. Try again.
# { $title } is a playlist name. The speaker said yes but the list could not be read afterwards. The page reads it again.
window-playlist-delete-cant-tell = The speaker said yes, but its list could not be read afterwards, so it can't be said that "{ $title }" is gone. The list is read again. If the playlist is still there, try again.
# { $title } is a playlist name. The answer got lost and the list could not be read either. The page reads it again.
window-playlist-delete-cant-tell-no-answer = The speaker did not answer and its list could not be read, so it can't be said if "{ $title }" is gone. The list is read again. If the playlist is still there, try again.
# { $title } is a playlist name. { $why } is the reason. The delete did not start, so nothing was changed.
window-playlist-delete-failed = Couldn't delete "{ $title }" ({ $why }). Nothing was changed. Try again in a moment.
# The demo has no real playlists. Nothing was sent.
window-playlist-delete-demo = The demo has no real playlists, so nothing is deleted. Start sonostune without --demo to delete one on your speaker.

# The heading of the stats for nerds report.
nerds-title = Stats for nerds
# The first line of the report when the speakers counted no errors.
nerds-verdict-clean = No errors seen.
# { $list } is a list of speakers, each named by room, job and model, that had errors or dropped packets between the two looks.
nerds-verdict-errors = Errors seen on { $list }.
# { $list } is a list of speakers, each named by room, job and model, whose answers did not all come. They had no errors or drops.
nerds-verdict-missed = Some answers did not come from { $list }.
# { $errors } and { $missed } are lists of speakers, each named by room, job and model: those with errors or drops, and those whose answers did not all come.
nerds-verdict-errors-and-missed = Errors seen on { $errors }. Answers also did not come from { $missed }.
# The first line when no errors were seen on the speakers we could read, and some rooms could not be read at all (the next line says how many).
nerds-verdict-partly-rooms = We saw no errors on the speakers we could read.
# { $rooms } is a whole number: how many rooms could not be read, so their speakers are not in the report.
nerds-rooms-unread = { $rooms ->
    [one] One room could not be read, so it is not in this report. Make sure its speakers are on, then try again.
   *[other] { $rooms } rooms could not be read, so they are not in this report. Make sure their speakers are on, then try again.
  }
# Said under the first line when errors or missed answers are named there and some speakers gave no count of errors. { $list } is a list of speakers, each named by room, job and model.
nerds-also-not-checked = We could not check { $list } for errors.
# { $list } is a list of speakers, each named by room, job and model, that gave no count of errors. { $others } is some (there are speakers that did) or none.
nerds-verdict-partly = { $others ->
    [none] We could not check any speaker for errors. Try again in a moment.
   *[some] We could not check { $list } for errors. We saw no errors on the other speakers.
  }
# The first line when no speaker gave any number.
nerds-verdict-none = We could not read the numbers from any speaker. Their software may not give them.
# The first line when the person stopped it before the second look.
nerds-verdict-stopped = Stopped before the second look, so there are no numbers.
# { $seconds } is a whole number: how many seconds were between the two looks.
nerds-window = { $seconds ->
    [one] We looked twice, one second apart.
   *[other] We looked twice, { $seconds } seconds apart.
  }
# Said under the first line, so nobody takes the numbers for more than they are.
nerds-note = These are the numbers the speakers count themselves. They show errors on the network link. They are not proof that the sound never drops.
# Names one speaker. { $room } is a room name, { $role } is a job like Main speaker or Sub, { $model } is a model name.
nerds-label = { $room }: { $role } ({ $model })
# Names one speaker that does not say its model.
nerds-label-no-model = { $room }: { $role }
# Under a speaker's name when it gave no numbers.
nerds-no-numbers = This speaker does not give these numbers, or it did not answer.
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-station = Link: on your Wi-Fi, channel { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-satellite = Link: joined to the main speaker of the home theatre, channel { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-other = Link: Wi-Fi, channel { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-own = Second link: channel { $channel }
# { $level } is a whole number in dBm, below zero.
nerds-noise = Noise: { $level } dBm
# { $inbound } and { $outbound } are megabits per second with two decimals. { $pin } and { $pout } are whole numbers of packets per second.
nerds-traffic = Traffic: { $inbound } Mbit/s in and { $outbound } Mbit/s out, { $pin } packets a second in and { $pout } out
# Said when a speaker counted no errors and no dropped packets.
nerds-losses-none = Errors and drops: none
# Said when a speaker gives its traffic and no usable count of errors and dropped packets.
nerds-losses-not-counted = Errors and drops: this speaker gives no reliable count
# { $errors } and { $dropped } are whole numbers that came between the two looks.
nerds-losses = Errors and drops: { $errors ->
    [one] { $errors } error
   *[other] { $errors } errors
  } and { $dropped } dropped
# { $count } is a whole number of signals the radio heard and could not make out.
nerds-phy = Garbled signals: { $count }
# The totals since the speaker started counting. { $inbound } and { $outbound } are gigabytes with one decimal, { $errors } and { $dropped } whole numbers.
nerds-totals = Since it started counting: { $inbound } GB in and { $outbound } GB out, errors: { $errors }, dropped: { $dropped }
# The same line for a speaker that gives no reliable count of errors and dropped packets, and has none to show. { $inbound } and { $outbound } are gigabytes with one decimal.
nerds-totals-traffic = Since it started counting: { $inbound } GB in and { $outbound } GB out
# Said when a speaker's counters went down between the two looks.
nerds-restarted = This speaker started counting again during the look, so some numbers are left out. Run it again.
# { $heard } of { $asked } answers came. { $low }, { $mid } and { $high } are whole milliseconds.
nerds-answers = Answers: { $heard } of { $asked } came; fastest { $low } ms, middle { $mid } ms, slowest { $high } ms
# { $asked } is a whole number of questions.
nerds-answers-none = Answers: none of { $asked } came
# { $state } is one of the fixed keys is-on (a Trueplay tuning, and it is on), is-off (there is one, but it is off) or is-unavailable (it says there is none it can use, which is not proof that it has none).
nerds-tuning = Trueplay tuning: { $state ->
    [is-on] on
    [is-off] there is one, but it is off
   *[is-unavailable] none that it can use
  }
# Said once for a set of speakers where some have a Trueplay tuning and others say there is none they can use. { $room } is a room name. { $list } is a list of those others, each named by room, job and model. { $count } is how many they are.
nerds-tuning-mixed = { $count ->
    [one] { $list } says it has no Trueplay tuning it can use, while another speaker of { $room } has one.
   *[other] { $list } say they have no Trueplay tuning they can use, while another speaker of { $room } has one.
  } Trueplay may not switch on for the whole set. On one set the soundbar kept saying this until every speaker had a tuning. Tuning the room again in the Sonos app may help.
# The heading above the short list at the end that explains the numbers.
nerds-legend-title = What the numbers mean
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-channel = Channel: the stretch of radio the speaker talks on. Some speakers name a second channel, for a link of their own.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-noise = Noise: the background noise on the radio. Lower is better: -95 is quieter than -80. Some speakers give the same number all the time, so don't read too much into it.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-losses = Errors and drops: packets that arrived damaged or were thrown away.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-phy = Garbled signals: what the radio heard and could not make out. It can be other Wi-Fi nearby. On its own it is not a fault, so it does not count as an error.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-answers = Answers: how long the speaker takes to answer a small question from here. The Wi-Fi of this device is part of that time.
# The heading above the numbers of the phone's own microphones, at the end of the stats on a phone.
nerds-mics-title = The microphones of this phone
# Said under the heading of the microphones: where the numbers come from.
nerds-mics-note = These numbers come from the maker of the phone. They may be typical ones, not measured on yours. Nothing is recorded to read them.
# Said when the phone gives no microphone numbers at all.
nerds-mics-none = This phone does not tell apps how its microphones hear.
# { $number } counts the microphones from 1. { $place } is where it sits: phone, outside (a headset or a loose microphone) or other (the phone doesn't say).
nerds-mic-title = { $place ->
    [phone] Microphone { $number }, in the phone
    [outside] Microphone { $number }, plugged in or wireless
   *[other] Microphone { $number }
}
# { $level } is a number like -37.0. dBFS counts down from the loudest a recording can hold.
nerds-mic-sensitivity = Sensitivity: a 1000 Hz tone at 94 dB gives { $level } dBFS
# { $level } is a number like 28.5.
nerds-mic-quietest = Quietest it can hear: { $level } dB
# { $level } is a number like 120.0.
nerds-mic-loudest = Loudest it can take: { $level } dB
# { $points } is a list of tones, each made with nerds-mic-point.
nerds-mic-curve = Curve: { $points }
# { $tone } is a whole number like 1000. { $level } is a number like -1.5.
nerds-mic-point = { $tone } Hz { $level } dB
# Said under one microphone for which the phone gave no number.
nerds-mic-nothing = The phone has no numbers for this microphone.
# Said once under the microphones, when one of them has a sensitivity.
nerds-mics-legend-level = dBFS: how loud it comes out in a recording. 0 is the loudest a recording can hold, so -26 is more sensitive than -37.
# Said once under the microphones, when one of them has a curve.
nerds-mics-legend-curve = Curve: how it hears low and high tones. A higher number means it hears that tone louder.
# { $command } is a command to type. Keep it exactly as it is.
nerds-no-room = We could not read the speakers of this room. Make sure they are on and on the same network as this computer, then try again. To see what we can find, run { $command }.
# { $seconds } is a whole number of seconds. Said on stderr before the two looks.
cli-nerds-working = Looking at the speakers for { $seconds } seconds. Ctrl-C stops it. It only reads and makes no sound.
# The button on Check my system that shows the network numbers of the speakers.
window-check-nerds = Stats for nerds
# Shown while the two looks are taken.
window-check-nerds-working = Looking at the speakers. This takes about ten seconds.
# Shown when the stats could not be made.
window-check-nerds-failed = We could not get the stats. Make sure the speakers are on and on the same network, then try again.
# { $max } is a whole number of kilobytes.
own-file-too-big = This tuning file is too big. It can be at most { $max } KB. Cut it down and try again.
# { $line } is a line number.
own-line-name-twice = Line { $line }: the name is given twice. Keep one "name" line.
# { $line } is a line number.
own-line-name-empty = Line { $line }: the name is empty. Write a name after "name", for example: name Evening
# { $line } is a line number. { $max } is a whole number of characters.
own-line-name-long = Line { $line }: the name is too long. It can be at most { $max } characters.
# { $line } is a line number. { $count } is how many words the line has. The line should have five.
own-line-fields = Line { $line }: a filter line has five words: channel, type, frequency, dB and Q, for example: L peak 125 -1.5 1.4. This line has { $count }.
# { $line } is a line number. { $word } is what the file says. { $names } is a list of the channel names.
own-line-channel = Line { $line }: "{ $word }" is not a channel. Use one of { $names }.
# { $line } is a line number. { $word } is what the file says. { $kinds } is a list of the filter types.
own-line-kind = Line { $line }: "{ $word }" is not a filter type. Use one of { $kinds }.
# { $line } is a line number. { $channel } is a channel name like L. { $max } is a whole number.
own-line-too-many = Line { $line }: channel { $channel } has more than { $max } filters. Remove some.
# { $field } is hz, db or q. Said in the middle of a line error.
own-field = { $field ->
    [hz] the frequency
    [db] the dB value
   *[q] the Q value
  }
# { $line } is a line number. { $field } is made with own-field. { $word } is what the file says.
own-line-number = Line { $line }: { $field } is "{ $word }", which is not a plain number. Write digits with a dot, like 125 or -1.5.
# { $line } is a line number. { $field } is made with own-field. { $word } is what the file says. { $min } and { $max } are numbers.
own-line-range = Line { $line }: { $field } is "{ $word }", which is out of range. Use a number from { $min } to { $max }.
# { $channel } is a number the speakers do not use.
own-bad-channel-number = Channel number { $channel } is not one the speakers use.
# { $channel } is a channel name like L. { $count } and { $max } are whole numbers.
own-too-many = Channel { $channel } has { $count } filters. A channel takes at most { $max }.
# { $channel } is a channel name like L. The others are the numbers of the filter.
own-filter-range = A filter on channel { $channel } (frequency { $hz }, dB { $db }, Q { $q }) is not a usable number. Check the file.
# { $channel } is a channel name like L. { $hz } is a frequency.
own-unstable = The filter at { $hz } Hz on channel { $channel } would not be stable. Change its numbers.
# { $channel } is a channel name like L. { $db } is the loudest the filters make it, in dB. { $max } is the most allowed.
own-boost = The filters on channel { $channel } make it up to { $db } dB louder than it is, at the most. More than { $max } dB is not allowed, because the speaker could clip. Lower the boosts or cut elsewhere.
own-wire-shape = The tuning does not fit the message the speakers take. Nothing was sent.
# { $size } and { $max } are whole numbers of bytes.
own-wire-too-big = The message to the speakers would be { $size } bytes. The most they take is { $max }. Use fewer filters. Nothing was sent.
own-wire-garbled = A speaker gave an answer we could not read.
own-line-not-home = This speaker is not on your home network, so it is not called.
own-line-no-answer = The speaker did not answer in time. Check that it is on and on the same network, then try again.
# { $status } is a number like 404.
own-line-http = The speaker said no (code { $status }).
own-line-too-big = The speaker's answer was bigger than we read, so it was thrown away.
own-line-said-error = The speaker said it could not do it.
# { $status } is a number the speaker gave.
own-line-status = The speaker did not take it (status { $status }).
# { $folder } is a folder name. { $number } is a line number.
own-store-bad-line = The record of tunings in { $folder } is damaged at line { $number }. It is left as it is. Move the file away to start a new record.
# { $folder } is a folder name.
own-store-newer = The record of tunings in { $folder } is from a newer sonostune. It is left as it is. Update sonostune to use it.
# { $folder } is a folder name. { $why } is the reason.
own-store-cant-read = The record of tunings in { $folder } could not be read: { $why }.
own-store-too-big = The record of tunings is too big to keep. Nothing more is kept.
own-refuse-pair = This room is a stereo pair. Sending a tuning to a pair is not supported. Nothing was changed.
own-refuse-part = This speaker is only a part of a room (a sub, a surround or the second half of a pair). Use the room's main speaker. Nothing was changed.
own-refuse-unknown = We could not tell which speakers make up this room, so nothing was sent. Nothing was changed.
# { $why } is the reason.
own-layout-failed = We could not read which speakers make up this room: { $why }. Nothing was changed.
# { $channel } is a channel name like SUB.
own-channel-missing = The tuning has filters for { $channel }, but no speaker in this room has that channel. Nothing was changed.
# { $number } is a whole number.
own-no-such-number = There is no tuning number { $number } for this room. Run { $command } to see the numbers.
# { $speaker } is a role like the sub. { $why } is the reason.
own-config-failed = We could not ask { $speaker } about its channels: { $why }. Nothing was changed.
# { $speaker } is a role like the sub.
own-config-mismatch = { $speaker } described its channels in a way we do not expect. Nothing was changed.
# { $why } is the reason.
own-rears-unreadable = We could not read the distance of the rear speakers first: { $why }. Nothing was changed.
# { $why } is the reason.
own-record-first = We could not write down what we are about to do ({ $why }), so we did not start. Nothing was changed.
# { $name } is the name of the tuning. { $number } is its number. { $speakers } is a list of speakers.
own-sent = Sent "{ $name }" (number { $number }) to { $speakers }. Trueplay is on with it.
own-record-not-saved = We could not write down that this was sent, so `tuning list` may not show it.
own-left-unchanged = Nothing was written to the speakers. They hold what they held.
# { $number } is the number of the tuning that was on before.
own-left-previous = The tuning that was on before (number { $number }) is sent again, so the speakers are as they were.
own-left-nothing = The tuning is taken off every speaker, and they said so. The Trueplay tuning that was there is gone: run Trueplay in the Sonos app to make a new one.
# { $speakers } is a list of speakers. { $command } is a command to type. Keep it exactly as it is.
own-left-unsure = We could not be sure the tuning is gone from { $speakers }. Run { $command } to try again.
own-resend-failed = Sending the tuning from before again did not work either, so it was removed instead.
own-rears-restored = The distance of the rear speakers is put back as it was.
# { $commands } is a list of commands to type. Keep them exactly as they are.
own-rears-lost = We could not put the distance of the rear speakers back. Set it again with { $commands }.
own-bug = Something went wrong inside sonostune. The speakers are put right first.
own-bug-twice = Something went wrong inside sonostune, and again while it put the speakers right.
own-stopped = Stopped before it was done.
# { $why } is the reason.
own-step-switch = Trueplay could not be switched: { $why }.
# { $speaker } is a role like the sub. { $why } is the reason.
own-step-apply = { $speaker } did not take the tuning: { $why }.
# { $speakers } is a list of speakers.
own-step-not-on = { $speakers } did not say Trueplay is on with the new tuning in time.
own-removed = The tuning is taken off every speaker, and they said so. The Trueplay tuning that was there is gone: run Trueplay in the Sonos app to make a new one.
# { $speakers } is a list of speakers. { $command } is a command to type. Keep it exactly as it is.
own-remove-unsure = We could not be sure the tuning is gone from { $speakers }. Run { $command } to try again.
# { $done } of { $of } are whole numbers.
own-remove-count = { $done } of { $of } speakers said they cleared it.
# { $room } is a room name. { $command } is a command to type.
own-list-none-in-room = No tuning of ours was sent to { $room } yet. Try { $command }.
# { $command } is a command to type.
own-list-empty = No tuning of ours was sent yet. Try { $command }.
# { $room } is a room name.
own-list-room = { $room }
# { $number } is the number, { $name } the name and { $when } the date and time of the tuning on the speakers.
own-list-on-ours = On the speakers now: number { $number }, "{ $name }", sent { $when }.
own-list-on-nothing = On the speakers now: no tuning.
own-list-on-unknown = On the speakers now: we do not know. It may be a Trueplay tuning from the Sonos app.
# { $number } is the number of the tuning. { $when } is a date and time. { $command } is a command to type.
own-list-pending-send = A send of number { $number } from { $when } did not finish. The speakers may hold something else than the line above says. Run { $command } to start clean.
# { $when } is a date and time. { $command } is a command to type.
own-list-pending-remove = A removal from { $when } did not finish. Run { $command } to finish it.
# { $number } is the number, { $name } the name, { $when } the date and time it was kept, { $channels } a list of channel names and { $count } how many filters it has.
own-list-item = Number { $number }: "{ $name }", kept { $when }, { $channels }, { $count ->
    [one] { $count } filter
   *[other] { $count } filters
  }
own-list-nothing-kept = No tuning is kept for this room.
# { $file } is a file name. { $why } is the reason.
own-cli-cant-read = We could not read { $file }: { $why }. Check the name and try again.
own-cli-not-text = it is not a text file
own-cli-stopping = Stopping. The speakers are put right first, so wait a moment.
own-cli-still-going = Still putting the speakers right. It cannot be cut short. Wait a moment.
# { $why } is the reason.
own-cli-no-ctrlc = We could not listen for Ctrl-C ({ $why }), so nothing was changed.
# { $command } is a command to type.
own-cli-file-or-number = Give a file or a number, for example: { $command }
# { $room } is a room name. { $number } is the number and { $name } the name of the tuning of ours that is on now.
own-warn-replaces-ours = This replaces the tuning on { $room }: number { $number }, "{ $name }". It is kept, so you can send it again. Trueplay in the Sonos app overwrites it. This is experimental.
# { $room } is a room name.
own-warn-replaces-other = This replaces the Trueplay tuning on { $room }, if it has one. That tuning can't be read back, so it is lost. To get one again, run Trueplay in the Sonos app. This is experimental.
# { $room } is a room name. { $number } is the number and { $name } the name of the tuning of ours that is on now.
own-warn-removes-ours = This takes the tuning off { $room }: number { $number }, "{ $name }". It is kept, so you can send it again. The speakers are then without a tuning until you send one or run Trueplay in the Sonos app.
# { $room } is a room name.
own-warn-removes-other = This takes every tuning off { $room }, also a Trueplay tuning from the Sonos app. That tuning can't be read back, so it is lost. To get one again, run Trueplay in the Sonos app.
# { $name } is the name of the tuning.
own-ask-send = Send "{ $name }"? [y/N]
own-ask-remove = Take the tuning off? [y/N]
own-cancelled = Cancelled. Nothing was changed.
# { $room } is a room name.
own-cli-sending = Sending to { $room }. This usually takes under a minute. If a speaker does not answer it can take several minutes. Ctrl-C stops it and puts the speakers right.
# { $room } is a room name.
own-cli-removing = Taking the tuning off { $room }. This usually takes under a minute. If a speaker does not answer it can take several minutes.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unsure-all = Every speaker took the order to remove the tuning, but the room did not say it has none now. We could not be sure it is gone. Run { $command } to try again.
# { $command } is a command to type. Keep it exactly as it is.
own-left-bug = Something went wrong inside sonostune while it put the speakers right, so we do not know what they hold now. Run { $command } to take the tuning off every speaker.
# { $command } is a command to type. Keep it exactly as it is.
own-remove-unsure-all = Every speaker took the order to remove the tuning, but the room did not say it has none now. We could not be sure it is gone. Run { $command } to try again.
# { $command } is a command to type. Keep it exactly as it is.
own-remove-bug = Something went wrong inside sonostune during the removal, so we do not know what the speakers hold now. Run { $command } again to finish it.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unchanged-off = Nothing was written to the speakers, but Trueplay was switched off and we could not switch it on again. It may be off now. Run { $command } to switch it on.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unchanged-unknown = Nothing was written to the speakers. The speaker did not say whether Trueplay was on before, and the send may have switched it off. We did not switch it on again. If it is off now and was on before, run { $command }.
own-cli-remove-stopping = Ctrl-C does not stop a removal halfway, because that would leave the speakers in a mess. It finishes first. Wait a moment.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-on = Trueplay is on now, and it was off before. To switch it off, run { $command }.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-on-unknown = Trueplay is on now. The speaker did not say whether it was on before. If it was off, run { $command } to switch it off.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-off = Trueplay is off now, and it was on before. To switch it on, run { $command }.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-off-unknown = Trueplay is off now. The speaker did not say whether it was on before. If it was on, run { $command } to switch it on.
# { $on } and { $off } are commands to type. Keep them exactly as they are.
own-trueplay-unsure = We could not tell what Trueplay is set to now. To set it as you want it, run { $on } or { $off }.
# { $why } is the reason the record could not be read, as a sentence.
own-record-unread = We could not read the record of what was sent here, so the removal goes on without it and the record is left as it is. { $why }
