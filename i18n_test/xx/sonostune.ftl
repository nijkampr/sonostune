# A made-up language for the tests: English with "xx: " in front, so a test can tell it from English.
# It is not shipped.
# A message is whole sentences with named values. The commands and file names in them are made by the
# program and passed in, so they are never changed by a translation.

recover-stuck = xx: The speaker is not back yet.

recover-no-note = xx: Couldn't keep a note of what the speaker had ({ $why }), so if sonostune is closed halfway it can't put things back by itself. It still puts them back when it finishes.

recover-way-out-file = xx: To skip the put-back, delete { $file }. That works even when the speaker is off. Or run: { $command }. Either one leaves the speaker as it is now.
recover-way-out-command = xx: To skip the put-back, run: { $command }. It leaves the speaker as it is now.

recover-note-stays = xx: The note couldn't be removed ({ $why }), so it is looked at again at the next start.
recover-note-stays-file = xx: The note couldn't be removed ({ $why }), so it is looked at again at the next start. Delete { $file } by hand.

recover-lock-failed = xx: A note about a run for { $room } that ended halfway is there, but we couldn't take the room's lock ({ $why }), so we can't tell whether a run still uses it. We put nothing back.
recover-unreadable = xx: A note about a run for { $room } that ended halfway is there, but it can't be read right now ({ $why }). We try again at the next start.
recover-unreachable = xx: A run for { $room } ended halfway, and we couldn't reach the speaker to put things back. Check that it is on and on the same Wi-Fi. We try again at the next start, and only put back what still looks like ours.

recover-unusable = xx: A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We removed it and changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.
recover-unusable-kept = xx: A note about a run for { $room } that ended halfway couldn't be used ({ $why }). We changed nothing. If sonostune was closed in the middle of something, check the volume, Trueplay and source of { $room } in the Sonos app.

recover-too-old = xx: A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing and removed the note. Check { $room } in the Sonos app.
recover-too-old-kept = xx: A note about a run for { $room } that ended halfway, { $age } ago, was still there. It said { $held }. That is too long ago to put anything back by itself, so we changed nothing. Check { $room } in the Sonos app.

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
recover-put-back = xx: Put back: { $list }.
recover-left-alone = xx: Left alone, because it changed since: { $list }.
recover-failed = xx: Couldn't put back: { $list }. Set that by hand in the Sonos app, or we try again at the next start.

recover-now = xx: { $setting } is { $value } now
recover-item-volume = xx: volume { $level }
recover-item-trueplay = xx: Trueplay { $state }
recover-item-source = xx: the source ({ $label })

recover-group-other = xx: { $room } was not put back in its group, because the device at { $other }'s old address is not { $other } any more. { $hint }
recover-group-silent = xx: { $room } was not put back in its group, because nothing answered at { $other }'s old address. { $hint }

recover-cannot-measure = xx: This version of sonostune can't measure, so it can't put { $room } back by itself. Before the measurement the volume was { $volume } and Trueplay was { $trueplay ->
    [on] on
   *[off] off
  }. Set them in the Sonos app.

recover-forget-busy = xx: A measurement or automatic profiles is running for { $room }, and it uses the note. Stop that first, then try again.
recover-forget-none = xx: There is no note for { $room }. Nothing to forget.
recover-forget-done = xx: Removed the note for { $room }.
recover-forget-nothing-back = xx: Nothing was put back.
recover-forget-check = xx: Nothing was put back, so check { $room } in the Sonos app.
recover-held = xx: It said { $held }.
recover-held-unreadable = xx: It couldn't be read ({ $why }), so we don't know what it held.
