# Try it without a speaker

No speaker yet, or you want a screenshot? **try it without a speaker** on the "nothing found" screen opens the window on a made-up one, and `sonostune --demo` does the same from the command line.

- **Nothing leaves your computer.** The demo never searches the network and never sends anything. A real speaker is never touched.
- **Nothing is saved.** Changes live in memory and are gone when you close the window or the command ends. Your settings folder stays as it is.
- **It says so.** The window shows a DEMO line on every screen, and every command prints one.
- **What is in it.** A soundbar called Demo room with a sub, playing a made-up song from a made-up queue of four (the position moves, and pause, resume, next, previous and seek work). It has no surround speakers, so nothing for them is shown. Volume, EQ, the switches, profiles, undo, `now` and `measure` work, and `sonostune --demo tv` switches to the TV input. In the window you can also play from the queue, take songs out and move them. `measure` shows a made-up result, marked as one: nothing plays and no microphone is used. Playing files, favourites, music servers, groups and the rest say they are not in the demo.
- **Each command starts fresh.** Every `sonostune --demo ...` run starts from the same made-up speaker, because nothing is kept between runs. A change, an undo step or a saved profile is gone when the command ends. To try anything that needs memory across steps (change, then `undo`, or save a profile, then use it), open the window with `sonostune --demo`: it keeps its changes until you close it.
- **One room.** `--room` is ignored in the demo, and it says so.

```sh
sonostune --demo status
sonostune --demo sub 5
sonostune --demo measure
```

To leave the demo, close the window. Start sonostune again without `--demo` for your own speaker.
