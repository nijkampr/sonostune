# Rooms, groups and sources

## Pinning rooms

With several rooms, put the ones you use most at the top.

```bash
sonostune pin Kitchen          Kitchen goes to the top
sonostune pin "Living Room"   and this one comes after it
sonostune rooms               pinned rooms first, in that order, then the rest from A to Z
sonostune unpin Kitchen       back to its place among the others
```

`rooms` marks the pinned ones, and the window's room picker (first run, and **Switch room**) lists them in the same order, with a **pin** button next to each room. Names don't need the right capitals. A room that is switched off or gone is not listed, but stays pinned, so it is back at its place when it returns. `sonostune unpin` works for it too, without the speaker being on. The list is the plain text file `pinned.txt` in your settings folder. Lines with odd characters in it are dropped. If that file can't be read, we list the rooms from A to Z, say so, and tell you to delete the file.

## Grouping rooms

To keep a group and its volumes under a name, see [Scenes](scenes.md).

`sonostune group Kitchen` makes the room you control play together with Kitchen. If Kitchen is already in a group, you join that group. `sonostune ungroup` takes the room out of its group again. Each command says what the group looks like afterwards, for example "Living Room now plays together with Kitchen."

```
sonostune --room "Living Room" group Kitchen
sonostune ungroup
```

We refuse and say why when you name the room itself, a room that isn't on the network, or a room you already play with. `ungroup` on a room that is alone does nothing and says so. If a change fails, we say we aren't sure and tell you how the room is grouped now.

### Several rooms at once

`sonostune group --here Kitchen Bath` makes Kitchen and Bath join the room you control (or the room that leads its group). `sonostune group --all` makes every room on the network that can be joined join. `sonostune ungroup --all` makes every room of the group play on its own again, and the room that leads keeps the music.

```
sonostune --room "Living Room" group --here Kitchen Bath
sonostune group --all
sonostune ungroup --all
```

`group Kitchen` and `ungroup` work as before. We refuse before anything is sent when `--here` has no names, when `--all` comes with names, when both are given, when a name is not on the network, is the room itself, or fits two rooms. Sub, surround and the second speaker of a stereo pair are not rooms and are never joined.

**What is left out.** A room is left out, and the answer names it with the reason, when:

- it plays something of its own (music or a radio station), because joining would stop it
- it holds a session from another app (the Spotify app or AirPlay), whether it plays or is paused: joining would end the session, stop its music, and sonostune can't put it back. A room with such a session is named for the session, never as one that plays something
- it plays the TV or the line-in
- it is busy with something else of ours (a clock rule, a scene, a move)
- something that was cut short left it changed (the answer names the `sonostune recover` command that puts it back)
- we can't read what it plays
- it already plays together with other rooms (it is in another group)
- it leads a group of its own

`--anyway` joins anyway every room of that list except the busy ones, the ones that were left changed and the ones that lead a group, as `move --anyway` does. A room from another group leaves that group to join. A room that leads other rooms comes along only when you asked for every room it leads too (by name, or with `--all`): those join first and the leader last. Otherwise it stays: take it out of its group first with `sonostune --room X ungroup`. A busy room is never forced: try again when it is done. When the room you control or the room that leads is busy itself, nothing is sent. A paused or stopped room is free to join. A room that joins with `--anyway` while on the TV loses the TV sound, and the answer says how to get it back. Rooms that are in the group already are said so and not joined again.

**One failing room doesn't stop the others.** The answer says who joined, who was already there, who was left out and who failed, and then how the group looks, read again from the speakers. If we can't tell whether a room joined, we say we aren't sure. The exit code is 1 when a room you named did not join (for whatever reason), and with `--all` when one failed, when we are unsure, or when no room joined and not every room was in the group already (for example because they all play something). While at least one room joined, a room that `--all` leaves out is not a failure.

**Volume.** Nothing changes any volume. A room that joins plays at its own volume at once, so a loud room can be loud for the whole group. Check `sonostune volume` after a join. This is different from `move`, which lowers the room to the level of the other. The volume ceiling of a room (see [Rules and timers](rules-and-timers.md)) is not changed or checked: each room keeps its own, and it holds while `ceiling watch` or the service runs.

**Ctrl-C.** The rooms that joined stay joined (a part of the rooms together is a valid group). The rooms not yet tried are named and not joined, and the exit code is 1. A second press says it is still stopping. A third quits at once, and then a room may be half done: check the group in the Sonos app.

`ungroup --all` lets every room but the lead leave. If the room you control is a follower, the whole group falls apart, you included. A busy room stays and is named, and so is a room that something cut short left changed (with the `sonostune recover` command for it). The exit code is then 1, as when a room could not leave. Only the room you control and the rooms that leave are checked: a lead that is busy itself keeps its music and doesn't stop this. A room that is alone says so and nothing changes.

Joining makes a room play what the other room plays. A soundbar that was on the TV loses the TV sound while it is grouped. Run `sonostune ungroup`, then `sonostune tv`, to get it back.

In the window, the Rooms tab shows who the room plays together with, with a **leave group** button. **join...** lists the other rooms. It is left out when there are no other rooms.

**Several rooms at once in the window and on the phone.** Two actions on the Rooms page do what `group --here` and `ungroup --all` do. They call the same code, so the rules above hold: a room that plays something of its own is left out, a room that leads other rooms is left out, a busy room is left out.

- **Bring rooms here...** opens a list of the other rooms, each with a switch. Rooms that already play together with this room are named above the switches, not in the list. Switch on the rooms and press **Bring 2 rooms here** (the button says how many). It is only there when two or more rooms can join; with one, **Play together with...** does it. The switches and the button are held while the rooms are being brought, and the switches go off when the rooms are sent.
- **Let every room play on its own** is only there when the group has three rooms or more (counting this room). With two, **Leave the group** does the same. The room that leads the group keeps the music, and a busy room stays in the group and is named.

The window never says "anyway" on its own. When rooms were left out that a yes would bring, the page asks **Bring them anyway?** above the rooms. It names each room and what it loses: the music stops, the TV sound goes off, a line-in stops, a session from another app ends and can't be put back, or the room leaves its other group. **Bring these rooms anyway** brings exactly those rooms and nothing else, and **No, leave them out** closes the question. The question stays until it is answered. Choosing another room drops it too, and so do a new press on the bring button and **Let every room play on its own**. Your yes is only for what the question said: if a room would lose something else by then, it is left out again and the page asks about that. A room that no yes can bring (it leads other rooms, it is busy, something cut it short) is never offered, and the answer says what to do in the window: for a room that something cut short, choose that room on the Rooms page, which puts it back when it opens. Two rooms with the same name are not offered, since the name would not say which one is meant.

The answers name no command. They say what happened and what to press, as the other answers of the window do. A run that left a room out or failed shows on the status line as a problem, as the command's exit code 1 does. Closing the window, choosing another room or leaving the app on a phone is handled as for the other grouping buttons: the run stops after the room it is on, the rooms not tried are named, and what nobody saw is kept for the next room you choose. The demo has one room, so neither action is there.

**Volume in a group.** When a room plays together with others, `sonostune volume 20` sets the whole group, and the rooms keep their balance: a room that was half as loud as another stays half as loud. The command goes to the room that leads the group, which is how Sonos wants it. The rooms are moved the way the Sonos app moves them, so the volume you type is the group's, not each room's. A room on its own works as it always did.

- `sonostune volume 20 --room-only` sets just the room you control. The others stay where they are.
- `sonostune volume 20 --level-all` puts every room of the group at 20, whatever it was. If one room doesn't answer, we name it, and the others are still set.
- `sonostune mute` and `sonostune unmute` follow the same rule: in a group they go to the room that leads it and reach every room, and `--room-only` changes just the room you control. The volumes are not touched, except that a room above its volume ceiling is turned down to the ceiling before its sound comes back.
- In the window and on the phone, a tap on **muted** turns the sound back on in every room of the group, and its hint and spoken name say so. The word **muted** shows the room you are looking at, not the other rooms of the group.
- `sonostune volume` with no number shows this room's volume, and for a group the group's volume and each room's.
- `sonostune undo` puts every room of the group back to what it was before the change. A room that left the group since is left alone, and we say so. If this room is no longer in that group, or the speakers can't say who plays with whom, undo changes nothing and says what to do. One change keeps one undo step: a change to the bass afterwards replaces it.

If we can't tell whether the room is grouped (the speaker doesn't answer the question), `volume` sets this room only, as it always did.

The window shows the group in the volume section: the big slider is the whole group, each room has a slider under it, and **same level for every room** puts all of them at the level of the big slider. A room on its own shows one slider, as before.

**Fast volume.** The volume slider follows your finger. The window sends the speaker one request at a time and only the last level counts, so a quick drag does not queue up behind a slow speaker. The number shows the new level at once. If the speaker ends up somewhere else (it has a volume limit, or someone used the Sonos app), the slider moves to where it really is. A drag is still one undo step.

Next to the slider are **-** and **+** buttons: one tap moves the volume by 1. The speaker does the adding, so a tap goes from where the volume is now, not from what the window last saw. In a group they move the whole group and keep the balance.

On a phone, the **Rooms** page lists every room with what it is doing. It opens from the room's name at the top of Playing, and from **More**. A tap on another room switches to it. A tap on the room you control opens its actions: play together, leave the group, move the music here or away, and the line-in. See [The phone](phone.md).

On Android, while the window is open, the phone's volume keys move the speaker instead of the phone. A **limit the volume keys** switch under the slider (off by default) sets the highest level the keys can reach, so presses in a pocket do not get loud. The **-** and **+** buttons keep to it too. The speaker's own level decides, not what the window shows: if it is already at or above the limit, a press up does nothing (it never makes the speaker quieter) and says so. In a group, no room goes above the limit: the group stops where its loudest room reaches it. Going down always works, and the slider ignores the limit. With the window closed or the screen off, the keys are the media notification's job (see "Lock screen player" in `android/README.md`): they move the speaker while it plays, and keep to the same limit.

On Android 17 and newer the test build asks first whether it may reach the speakers on your home network, and says why: without it no speaker shows up. Choose **Allow**. If you say no, a box says what that costs and has a button to the app's page in the phone's settings. Android calls the switch **Nearby devices** (Permissions > Nearby devices). Switch it on, then come back: the window looks for speakers again by itself. The widget, the tile and the notification do not send anything until it is allowed, and say so. A clock rule that goes off without it shows a notification that opens the app. Older Android versions never ask.

On Android the test build also shows a media notification with the song and the play, next and previous buttons, on the lock screen too. **Privacy:** the song, the artist and the room name are readable on the lock screen without unlocking the phone, and so are the buttons. Anyone holding the phone can pause, skip or change the volume. To get rid of it, switch notifications off for sonostune in the phone's settings. **Hide player** only hides it until you open the app again. The notification, and the volume keys for the speaker, need the notification permission: the app asks when you first pick a speaker, and says why. If you say **Not now**, or say no in Android's own box, it asks once more the next time you open the app, and then not again. Without it there is no lock screen player and the volume keys stay the phone's own. The keys are the speaker's only while it plays. **Battery:** while the speaker plays and the screen is on, the phone asks it one small question every 15 seconds. With the screen off it asks once every 5 minutes, and a button press or a volume key is one request. Nothing stays awake in between, and the notification goes away after 15 minutes without music or when you press **Hide player**. A Play key that comes from a headset, a car or a Bluetooth connect only resumes the speaker if you used the app or a notification button in the last 5 minutes. On Android 8 (the oldest we build for) the lock screen's Play button cannot be told from a headset's, so it is held back the same way; the notification's own buttons always work there. This is an estimate from how often it asks, not a measurement on a phone.

## Moving the music to another room

`sonostune move Kitchen` moves what plays in the room you control to Kitchen. The music goes on there, at the same place in the track and with the same queue. This room keeps its volume, goes quiet and plays on its own.

**Volume.** If Kitchen is louder than this room, it is turned down first, so it never joins loud. Once Kitchen has the music, it is set to this room's volume. A room that was in the group already keeps its own. A Kitchen that can't be turned down is refused, and nothing is changed.

In the window, **move music...** next to **join...** lists the other rooms.

```
sonostune --room "Living Room" move Kitchen
```

Under the hood Kitchen joins this room's group, takes over as the leader, and this room steps out. Nothing is copied, and the address of a radio station is never kept or written down.

We say no, and change nothing, when:

- **The TV or a line-in plays.** That sound can't move to another room.
- **Nothing plays.**
- **This room plays together with another room.** The music is that room's. We name the room and the command to run from there.
- **The other room is in a group of its own, is playing something, or is set to the TV or a line-in.** Moving the music there would break the group or stop what plays, and a TV or line-in sound doesn't come back by itself. Take it out of the group or stop it first.

**When something goes wrong.**

- The speakers take a moment to report the new layout. We wait up to five seconds for it.
- If the move fails half way, Kitchen is taken out again and this room keeps playing. The message says "Both rooms are as they were."
- If the layout never shows the move, we put the rooms back and say: "The move didn't go through in time, so sonostune put the rooms back. If the music moved anyway, check Kitchen first."
- If the layout can't be read, we don't guess and put nothing back. The message says the speakers didn't say whether it worked, and to look at Kitchen first, then this room, in the Sonos app.
- If putting back fails, the message says to look at Kitchen first, then this room.
- Kitchen gets its old volume back only when it is out of the group again, and two layout readings in a row say so. Until then it stays turned down, and the message says "Kitchen was turned down so it can't be louder than" this room.
- Rooms that played together with this room keep playing, now with Kitchen.

**Ctrl-C, a closed terminal or a closed window.** `sonostune move` stops between its steps. Ctrl-C (and a closed terminal or a stop from the system) is read like this:

- **Before anything changed:** nothing is changed, and the message says so.
- **After Kitchen was turned down or joined, before the hand-over is sent:** both rooms are put back (Kitchen's volume, its group, and the shuffle, repeat and crossfade of the queue) and the message says "You stopped the move." If the put-back fails, the message says to look at Kitchen first, then this room.
- **After the hand-over is sent:** it is too late to take back, so the move is finished. It takes a moment, and the message says what happened as usual, plus that you stopped it too late. Either way you end with the music in one room, never half in each.

The first press does this. The put-back is never cut short. A second press says it is still putting back. A third quits at once, and then the rooms may be half done: look at both in the Sonos app. In the window, closing it in the middle of a move works the same way: the window waits until the move is stopped and put back, or finished, and then closes (Cmd-Q waits up to 40 seconds). On a phone, leaving the app does the same. Choosing another room in the window lets a move finish, and closing the window after that still waits for it (so it does for a grouping, the line-in, and pause or play everywhere, which have no stop: they are short).

If the shuffle, repeat or crossfade of the room that got the music can't be written back after a move, the message says so (the same message as when the speaker says no).

Not tested on a real speaker yet: the speaker's own hand-over of the lead.

## The line-in

Some speakers have a line-in, a socket for a cable (a Five or a Port, for example). `sonostune line-in` makes the room play it, and `sonostune line-in --from Shed` makes this room play what is plugged into the line-in of the Shed. The speaker with the cable keeps playing it too. In the window, **line-in...** sits next to **move music...**: it lists this room's line-in and the line-in of every other room that has one, and it is not shown at all when no room has one.

**The whole group follows.** When the room leads a group, everyone in the group plays the line-in. A room that only plays along can't switch by itself, and sonostune says which room to switch from.

Switching is what you asked for, so it is not put back afterwards. If the room switches but can't start, sonostune puts it back on what it played before, plays again when it was playing, and says what it did. A room that played its queue goes back to the same track, also when it was paused or stopped, and a paused room stays quiet. A speaker that answers slowly may still have switched, and the message says so. If even that fails, it says so and tells you to choose the source in the Sonos app. A speaker without a line-in says so and changes nothing, and a room you name with `--from` must have one too. A line-in can't be paused, and its sound can't move to another room. `auto add line-in ...` (see [Rules, timers and alarms](rules-and-timers.md)) still works as a rule.

## The battery of a Move or a Roam

A Sonos Move or Roam has a battery. sonostune shows how full it is and whether it charges:

- `sonostune status` has a **battery** line, for example `64 percent, charging`.
- `sonostune rooms` and `rooms --json` show it next to each room that has one. See [Scripts](scripts.md) for the `battery` field.
- The window shows it on the player, next to Trueplay, on the computer and on the phone.
- `sonostune check` says so when the battery is under 20 percent and the speaker is not charging, so you can charge it in time.

A speaker without a battery shows nothing, and is never asked for one. A Move or a Roam that sleeps or is switched off is a normal state, not a fault. The line then reads "not known right now". If sonostune can't find out which model it is either, it shows no battery line, or the room is not in the list at all.

**Where it comes from.** The speaker's own status page, `/status/batterystatus`. It lists `Level` and `PowerSource`, and only those two are read. SoCo's `get_battery_info` and Home Assistant's Sonos integration read the same page. A speaker without a battery answers it with an empty page, so only a speaker whose model is a Move or a Roam is asked: in a home without batteries `status` costs no extra call. `rooms` reads each room's description once to learn its model. The answer is kept for 30 seconds, so the window does not ask on every refresh. A level above 100, a negative one or one that is not a number is not shown as a level. A power source we do not know shows the level and says nothing about charging.

**A stereo pair of two portables** shows the battery of the main speaker only, the one the room is named after. The other speaker of the pair has a battery of its own, and we do not ask for it.

**Not tried on a real Move or Roam yet.** It is built against the page as SoCo and Home Assistant describe it and tested with a fake speaker. On Sonos S1 software the page may not exist; the line then reads "not known right now".
