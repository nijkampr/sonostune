# Scenes

A scene is one name for a way you want the house to sound. "Dinner" can be: Kitchen and Living Room play together, the Kitchen at 20 and the Living Room at 25, the Music profile on both, and the favourite Jazz playing. Everything is kept on this computer. There is no Sonos account.

**Not tried on a real speaker yet.** Scenes are tested against a made-up house, with a failure at each step. Nobody has run one on a real speaker yet, so try it with the sound low and tell us what you see.

## Save, run, remove

```text
sonostune scene save Dinner                         the group of this room and each volume, as they are now
sonostune scene save Dinner --profile Music         also put the Music profile on each room
sonostune scene save Dinner --sound                 also keep this room's sound as a new profile called Dinner
sonostune scene save Dinner --favourite Jazz        also start the favourite Jazz
sonostune scene                                     list the scenes (also scene list)
sonostune scene show Dinner                         what it holds
sonostune scene run Dinner --dry-run                what it would do, without doing it
sonostune scene run Dinner                          do it
sonostune undo                                      put the groups, volumes and sound back
sonostune scene remove Dinner                       remove it (asks first; --yes for scripts)
```

`scene save` takes the group of the room you control: that room's group, with the room that leads first, and how loud each room is. A scene with the same name is replaced, and the answer says so. `--profile` takes a built-in profile or one you saved. `--sound` is for when you tuned this room by hand: it saves the room's sound as a profile with the scene's name (it never writes over a profile that already exists), and the scene uses it. You cannot give both. A room with a fixed volume (an Amp or a Port set that way) keeps no volume in the scene.

You can keep 50 scenes. A scene holds at most 16 rooms, and a name is at most 40 characters. Names are not case sensitive: `dinner` finds Dinner. Tab completion offers the saved names.

Rooms are kept by their unit id, with the name kept for people. Rename a room in the Sonos app and the scene still finds it. A scene that names a room that is gone stops before anything changes and says which room.

## What running a scene does

`scene run` reads everything first and changes nothing until the plan holds:

- Every room must be there and answer. If not, it says which, and nothing changes.
- Volume limits (`ceiling`) hold. A room whose limit is lower than the scene's volume gets the limit, and the answer says so.
- A room with a fixed volume is skipped, with a line.
- A room whose volume the scene keeps (the scene has no volume for it) is never touched, also when it is above its limit: the limit only holds back a volume the scene sets, and a scene never makes a room louder than its limit. A volume the scene sets above the limit goes to the limit, even when the room is louder than that now.
- The rooms of the scene are held while it runs, the same way a measurement or a held profile holds a room, and so is the grouping lock the automatic rules take. A room that is busy (a measurement, a soft alarm, a held profile) is refused with a sentence, and so is a run while a rule is moving rooms. Nothing changes then. The wait is short and has an end, and the rooms are always taken in the same order, so two commands never wait on each other for ever.
- A room that shows the TV is not taken along without a word: it loses the TV sound while it is grouped. Add `--anyway` to take it along. Without it nothing changes.
- A room that leads rooms outside the scene is not taken apart. The answer names the rooms and says to ungroup them first. The same goes for the first room of the scene: rooms that play with it and are not in the scene would play the scene's music too, so the answer names them and says to ungroup them first. `--anyway` does not allow this.
- If the scene has a favourite and the first room shows the TV, the favourite would replace the TV. That needs `--anyway` too.
- A room that already plays gets louder at once when its volume goes up. The plan (`--dry-run`) says which rooms. The volumes are set before the rooms join and before the music starts, but a room that plays now is not silenced while it changes.
- A muted room stays muted. Its volume is set, and the plan and the answer say so.
- The plan is read after the rooms are held, so what it sees is what the steps act on.
- The way back is saved before anything changes. If it cannot be saved, nothing changes and the answer says so.

Then it changes, in this order:

1. **The volumes.** If one volume cannot be set, or the speaker says yes and stays where it was, everything after it is skipped: no sound change, no grouping, no music. The answer says what was done and what was not.
2. **The sound profile.** A room that fails is named, and the others carry on. A profile saved before 0.6.0 with only a volume, the status light or the touch lock holds nothing that is used any more: `scene save --profile` refuses it, and a scene that already has one leaves the sound alone and says so once (in `--dry-run` too), while the groups, volumes and favourite still happen. A room whose speaker has none of the profile's settings is named in that same line, and the other rooms get the sound. This is a note in `left`, not a failure: the exit code and `ok` in `--json` do not change.
3. **The group.** The first room leads. A room that fails to join is named, and the others carry on.
4. **The favourite.** It is found by its whole title. When it is no longer in your Sonos favourites, or two of them have that title, the scene says so and changes nothing. It starts only when the volumes were set and every room joined. A favourite that would replace the speaker's queue waits for `--yes`, and the answer says so.

A run that stops early says how to put back what changed only when it changed something. When it changed nothing, it says that, and `undoable` in `--json` is false: `undo` would take back an earlier scene.

`undo` looks at the room it is asked for, so every command a run offers names a room: `sonostune --room 'Kitchen' undo`. The room is one of the scene's rooms that is still there and has no newer step of its own. If you run a scene from a room that is not in it, or with `--room`, the command still works. When no such room is left, no undo is offered and `undoable` is false. A plain `sonostune undo` in a room with nothing of its own to undo, while a scene step waits for other rooms, says so and gives the command with the room. It does not undo the scene by itself.

If the run's way back could not be updated after the run, the answer says that undo may list changes that never happened. It only puts back what is still as the scene left it.

A scene does not change shuffle, repeat or crossfade. Its favourite starts with those as they are set at that moment.

The answer lists, room by room, what was done, what was left alone and what was not tried. A run that did not do everything ends with a failing exit code (`partly_done` in `--json`).

Which speakers form one set (a stereo pair, a Sub, rear speakers) is never touched. A scene only groups rooms.

## Undo

`sonostune undo` after a scene puts back, in one step:

- the volume of each room,
- the sound settings the scene wrote,
- the groups: a room that joined leaves again and goes back to the room it followed, and the room that led goes back too.

It only puts back what is still as the scene left it. A volume you moved since, a setting you changed since, or a room that was moved to another group since is left as it is, and the answer names it. A room that is gone is named too. A room that still leads other rooms stays where it is.

`undo` holds the rooms of the step and the grouping lock like a run does, and says which room is busy.

Volume limits (`ceiling`) hold in `undo` too, the same way as the undo of a volume change. A room goes back to its saved volume, or to its limit when the limit is lower now, and the answer says the volume it really has and that the limit held it. That includes a room that was above its limit before the scene. If the limits can't be read, `undo` changes nothing and keeps the step. A room that an earlier `undo` already held at its limit counts as back, not as changed by you.

**When a part cannot be put back,** the answer names the room, says what failed and says what to do: type `sonostune undo` again to try that part once more, or set it yourself. The step is not used up: what went back, and what you changed since, leaves it, and what failed stays. A second `undo` then tries only that part and leaves the rest alone. The step is only removed when nothing is left, so a crash halfway loses nothing: a second `undo` is safe, because a part that is already back is left alone. You can try as often as you like, and the step stays until it all went back or the next scene replaces it.

**What undo cannot put back:** what played before the scene, and the music the scene started. The favourite keeps playing, and the answer says so. Pause it yourself. If a room has a newer change of its own (you changed its bass after the scene), `undo` takes that change back first, as it always did, and the scene's step stays for the other rooms. The next scene replaces the step. One scene keeps one undo step. Run the same scene again (or run it with `--yes` after it asked) and the step still goes back to before the first run: a room, a setting or a group that is still as the earlier run left it keeps the earlier value, and what you changed in between counts from where it is now. A scene saved again under the same name with fewer rooms keeps what the earlier run changed in the rooms it lost, so undo still puts their volume and sound back. Their group goes back only when the same room leads; when it cannot, the answer of the run names the rooms. A different scene replaces the step. A run that changes nothing leaves the step as it was. A run that stops halfway keeps only what it really changed, so undo says nothing about a room it never touched.

## In the window and on the phone

Scenes are at the bottom of the **Rooms** page, on the phone and in the computer's window (the same page). Each scene is a name with a short line of what it holds (its rooms at their volumes, a profile, a favourite) and **Run** at the right, with **Remove** under it. With no scene the page says so in one sentence and the form below it saves the first.

- **Run** is one tap. When a run needs a yes, a question comes first that says what would happen: a room that shows the TV and would lose its sound by joining the group, the first room's TV that a favourite would replace, or a favourite that would replace the songs in the queue (with how many). **Don't run it** is the first answer and leaves everything as it is. While it runs the page says so, and nothing else on the scenes can be started. Afterwards it says what was done, room by room when something failed, and the same sentences that the command line has, without commands in them: where the command line says to type something, the page says which button to use.
- **Undo** is a text action under the answer, only when the run changed something (and again after an undo that could not finish, which tries only what is left). It puts back the volumes, the sound and the groups, as `undo` does.
- **Save these rooms as a scene** keeps the group this room plays in and how loud each room is now: a name, what to do with the sound (leave it, keep this room's sound as a profile with the scene's name, or use a profile), and a favourite to start. A name that is taken asks before the old scene is replaced. **Remove** asks first too, and changes nothing on a speaker.
- A list that can't be read (damaged, or from a newer sonostune) is said in words that tell what to do, nothing is shown to run, and nothing is ever written over it. The page has no file names in it, and points to the "Your files" section below on GitHub, which says how the damaged file is fixed or removed.
- **Closing the window** while a scene runs (or is taken back) waits for it to finish, so no room is left half changed. The window closes when the work is over. Undo is there afterwards. When you chose another room meanwhile, a scene, Undo, save or remove that fails or is only partly done is said in the next room's status line ("Earlier in Kitchen, scene Dinner: ..."), and a question that nobody can answer any more counts as not run and is said too. If you close anyway while such a scene runs, the question says to check the rooms.
- **A yes to the queue is a yes to the number of songs that was named.** The queue is counted again right before it is emptied. When it holds another number by then (songs were added in the seconds after the yes), it is left alone, the volumes, sound and groups the scene set stay as set, the answer says what was done and what was not, and **Undo** takes the rooms back. Run the scene again to be asked about the new number. On the command line `--yes` names no number, so it replaces the queue as it is.
- **The demo** shows one made-up scene, Evening, and runs it on the made-up room. It saves nothing and removes nothing: **Save scene** and **Remove** say so. Run and Undo work for as long as the demo window is open.

`sonostune --demo scene run Evening` tries the same on the command line: nothing is saved and nothing is sent. Every run of the command line demo starts again, so `--demo undo` has nothing to take back later, and the answer of the run says so instead of offering undo (`undoable` is false there).

## Scripts

`--json` works on every scene command. `scene` and `scene show` answer with `scenes`, a list of `{name, rooms: [{room, unit, volume}], profile, favourite}`. `scene run` answers with `ok`, `message`, `done`, `left`, `failed`, `not_done`, `started`, `asks` and `undoable`; when `ok` is false the exit code is 1. `scene remove` needs `--yes` with `--json` (`needs_yes` otherwise).

## Your files

Scenes are in `scenes.txt` in the settings folder, and the undo step of the last run in `scene-undo.txt`. Both can only be read by you on a Mac and on Linux. `scenes.txt` is capped at 64 KB, changed under a lock so two programs cannot write at once, and a damaged file is named and never written over: fix the line it names or delete the file. A file from a newer sonostune is left alone, and an older sonostune ignores both files.

**Backups include scenes.** `sonostune backup` keeps every scene with its rooms, volumes, profile and favourite, and `restore` puts them back. A scene that is in the backup and not here is added. One with the same name (capitals don't matter) is replaced, and the preview says so first: it shows what the scene from the backup does and what you have now, in the words of `scene list`. A room in it is named as it is here, because the scene finds a room by its id. A scene that is here and not in the backup stays, as a saved profile does: a restore never removes a scene. If the list would grow past 50 scenes, or past 64 KB, the scenes of the backup are left alone and the preview says so. A scene that names a room or a favourite you don't have now is put back as it is. A room name longer than 40 characters is cut in the backup. It is only used in messages: a scene finds its rooms by their id. Running it says what is missing. If you save or change one of those scenes between the preview and your yes, the restore stops, puts back what it wrote and says so. If the restore stops halfway, the scenes go back to what they were, unless you saved or removed a scene in the meantime: then your list is kept and the answer names the scenes step. A backup from before scenes were kept, or one where the scenes could not be read, leaves your scenes alone. A backup that says there were none also leaves them alone. More in [Safety](safety.md).
