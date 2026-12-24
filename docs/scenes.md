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
- A room that shows the TV is not taken along without a word: it loses the TV sound while it is grouped. Add `--anyway` to take it along. Without it nothing changes.
- A room that leads rooms outside the scene is not taken apart. The answer names the rooms and says to ungroup them first.

Then it changes, in this order, so that nothing plays loud on the way:

1. **The volumes.** If one volume cannot be set, or the speaker says yes and stays where it was, everything after it is skipped: no sound change, no grouping, no music. The answer says what was done and what was not.
2. **The sound profile.** A room that fails is named, and the others carry on.
3. **The group.** The first room leads. A room that fails to join is named, and the others carry on.
4. **The favourite.** Only when the volumes were set and every room joined. A favourite that would replace the speaker's queue waits for `--yes`, and the answer says so.

The answer lists, room by room, what was done, what was left alone and what was not tried. A run that did not do everything ends with a failing exit code (`partly_done` in `--json`).

Which speakers form one set (a stereo pair, a Sub, rear speakers) is never touched. A scene only groups rooms.

## Undo

`sonostune undo` after a scene puts back, in one step:

- the volume of each room,
- the sound settings the scene wrote,
- the groups: a room that joined leaves again and goes back to the room it followed, and the room that led goes back too.

It only puts back what is still as the scene left it. A volume you moved since, a setting you changed since, or a room that was moved to another group since is left as it is, and the answer names it. A room that is gone is named too. A room that still leads other rooms stays where it is.

**What undo cannot put back:** what played before the scene, and the music the scene started. The favourite keeps playing, and the answer says so. Pause it yourself. If a room has a newer change of its own (you changed its bass after the scene), `undo` takes that change back first, as it always did, and the scene's step stays for the other rooms. The next scene replaces the step. One scene keeps one undo step.

## The window and the phone

The Rooms tab (and the Rooms page on the phone) has a short list of scenes. **Run** starts one, **save as a scene** keeps the rooms as they are now under a name, and **remove** asks first. There is no editor: save again with the same name to change a scene.

## Scripts

`--json` works on every scene command. `scene` and `scene show` answer with `scenes`, a list of `{name, rooms: [{room, unit, volume}], profile, favourite}`. `scene run` answers with `ok`, `message`, `done`, `left`, `failed`, `not_done`, `started`, `asks` and `undoable`; when `ok` is false the exit code is 1. `scene remove` needs `--yes` with `--json` (`needs_yes` otherwise).

## Your files

Scenes are in `scenes.txt` in the settings folder, and the undo step of the last run in `scene-undo.txt`. Both can only be read by you on a Mac and on Linux. `scenes.txt` is capped at 64 KB, changed under a lock so two programs cannot write at once, and a damaged file is named and never written over: fix the line it names or delete the file. A file from a newer sonostune is left alone, and an older sonostune ignores both files.

**Backups do not include scenes.** The backup file has a fixed set of sections, and keeping scenes in it would need a new plan, a new restore step and a new undo step. Copy `scenes.txt` by hand if you want a copy.
