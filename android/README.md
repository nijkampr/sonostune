# sonostune on Android: the test build

This folder is a test build, not a release and not an app you can install from a
store. It runs the same window as the computer, with a layout for a phone. It finds
speakers, shows a media notification and lock screen player, uses the phone's volume
keys, has a widget and a quick settings tile, runs clock rules with the app closed,
applies profiles from the app icon and from NFC tags, takes audio shared from other
apps, and measures with the phone's microphone. The user guide for these is
[docs/phone.md](../docs/phone.md). The sections below were written during the first spike and say how
the pieces are put together and what to check on a phone.

## What is here

- `src/lib.rs`: the Rust library. It sets the settings folder to the app's own
  folder and opens the same window as the desktop app (`gui::run_android`).
- A small Gradle project (`app/`): one `GameActivity` class and a manifest.
  It only loads the Rust library.

Choices made for this spike:

- **GameActivity**, built with cargo-ndk and Gradle. It keeps screen reader
  support (accesskit) on, and later features like a lock screen player need a
  little Java code that NativeActivity cannot host.
- **Package id `nl.itsrene.tune`.** An id is permanent once people install the
  app. Debug builds (what this folder makes) use `nl.itsrene.tune.debug`, so they
  install next to a later release build. The app label stays sonostune.
- **Screen reader bridge.** `accesskit_winit` with the Android adapter is in the
  `android` crate, so TalkBack gets the window's controls. It is the same version
  the window library uses, so there is one copy.
- **Back.** The manifest still turns the new Back callback off (`enableOnBackInvokedCallback="false"`). `MainActivity` takes
  Back both ways, `onBackPressed` (when the opt-out is honoured) and the system's callback (Android 13 and newer, in case it is
  not), and asks the Rust side first: a page under More goes back to More, Sound, Sleep, More and the queue go back to Playing (`phone::Screen::back_to`), and on
  Playing the app leaves as it would for any app (`Bridge.backPressed`, `ui/gui/back.rs`). See "The core without the window" below for the rest of why the callback has to change.
- **Keyboard and screen edges.** winit shows the keyboard but never reads what it types. See "The keyboard, copy and paste" below for how
  the window reads the activity's text buffer (`ui/gui/ime.rs`) and gives each box its own kind of keyboard. Since Android 15 an app is drawn
  under the status bar, the gesture bar and the keyboard, so `MainActivity.keepClearOfTheBars` gives the window those spaces as numbers in dp (`Bridge.insets`: the bars and the camera hole on each side, and how much of the bottom the keyboard takes). Nothing pads the view: the window draws edge to edge and keeps clear of them itself (`ui/gui/shell.rs`), so its bar at the bottom reaches the edge of the screen with its words above the gesture bar, and the bar is left out while the keyboard is up.
- Android 8 or newer (API 26), built for Android 17 (API 37, Android Gradle plugin 9.5, Gradle 9.6). Phones
  (arm64-v8a) and the emulator (x86_64).
- The window draws with OpenGL ES (glow), not Vulkan. The desktop app keeps wgpu.

## What works, and what is unknown

- Works: the library builds and the APK is produced by the android-spike workflow.
- The screens of the redesign (#265) and the keyboard (#311) were used on one real phone with real speakers in December 2026, with the movements (#312) switched on but not checked one by one. All three run in an emulator (API 34 and 36, by the android-e2e workflow). Other phones are unknown.
- Small movements and a tick of vibration (#312): the phone's controls glide (`src/ui/gui/motion.rs`: one place for on or off, timing and easing; time is egui's input time). On or off comes from Android's animator duration scale, which `MainActivity` passes to `Bridge.animations` when the window opens and each time it comes back (0 is off; `MotionRules.animationsAllowed`). A slider with its zero in the middle asks for one tick each time a dragged thumb passes zero: the Rust side calls `Bridge.tick` (the `Touch` port in `src/app/phone_touch.rs`), `MainActivity.tick` gives it with `View.performHapticFeedback(CLOCK_TICK)` on the main thread, so the phone's own touch feedback setting decides and there is no VIBRATE permission. Java lets at most one tick through every 120 ms (`MotionRules.tickDue`). Tested with a made-up clock (`cargo test`) and `MotionRulesTest`; the build with the movements was used on one real phone, but the separate movements, the tick and animations switched off were not checked there.
- Built in [#34]: a layout for a phone screen. A window narrower than 600 points (`phone.rs`) shows one screen at a time, with a bar at the bottom for Playing, Sound, Sleep and More, a small player over the bar, and 48 point touch targets (the pictures are in [docs/phone.md](../docs/phone.md)). Java hands over the phone's text size (`fontScale`) when the window opens and when it changes (`Bridge.textScale`), and the window zooms by it, up to 1.5 for the layout; the text takes the rest. Try it on a computer with `SONOSTUNE_SIZE=480x1200`. With `SONOSTUNE_SHOT` the window can be 360 wide (otherwise 400 at the least), and `SONOSTUNE_TEXT_SIZE=2` draws it at the largest text size (0.8 to 2, the value Java passes; only with `SONOSTUNE_SHOT`). The queue and Rooms open from Playing. Alarms, favourites, automatic profiles, saying something (with the phone's own voice, see below), language, the system check and measuring are pages under More.
- Not built on purpose: picking files.
  Expect a short search (see "Finding speakers" below), then either the speakers or a screen headed "no speaker yet" with a message
  under it and a box for a room name or address, in a desktop-shaped window.
- Not safe yet: swiping the app away may kill the process before the window's exit step runs. When the system only closes the window, the speaker is put back first (see "When the window closes"). Automatic profiles on
  Android need [#80] and a service that outlives the window (the spike below) before they are switched on.

## Volume keys ([#37])

While the window is open and shows a speaker, the phone's volume keys move the speaker, not the phone.

- `MainActivity.dispatchKeyEvent` sees the key first (before the window and the system) and asks `Bridge.volumeKey`. `VolumeKeys.direction` says which way: 1 for up, -1 for down, 0 for any other key.
- The Rust side (`src/ui/gui/keys.rs`) counts the press and wakes the window, on the activity's own thread, with no network. It answers true when the window took the key, and Java then returns true, so the phone's own volume does not change. The matching key up is taken too.
- It answers false, and the phone's volume moves as always, when there is no speaker yet, the window is closing, or a measurement runs.
- A held key repeats. Every repeat counts, and the window folds the presses into one change (volume has its own thread, one request at a time, last level wins).
- An optional limit (switch under the slider, off by default, kept in `key_limit.txt` in the settings folder) stops the keys, and the window's plus button, going up past it. With a limit set, a press up asks the speaker how loud it is and sets a level (the limit at most), so a window that shows an old level cannot take the speaker past it. At or above the limit a press up does nothing: it never makes the speaker quieter. In a group the group stops where its loudest room reaches the limit. Down always works.
- At most 3 presses are acted on per turn of the window.
- If the thread that sends volume changes dies, the window starts it again once and reads the speaker again. If it dies a second time, volume changes stop for good: every attempt says so and the sliders stay where the speaker last said they were.
- Keys with the screen off are the media notification's job (see "Lock screen player" below, [#39]).

This uses `dispatchKeyEvent` and not `onKeyDown`: GameActivity's surface can take key events before `onKeyDown` runs, and `dispatchKeyEvent` is called first for every key. Not tried on a phone yet.

[#37]: https://github.com/nijkampr/sonostune/issues/37
[#39]: https://github.com/nijkampr/sonostune/issues/39
[#43]: https://github.com/nijkampr/sonostune/issues/43

## Lock screen player and volume keys outside the app ([#39])

The notification from [#82] is now a media notification with a media session (`PlayerService.java`, in the `:player` process, so it outlives the window).

- **How it starts:** when the window has a speaker (picked, or found again) the Rust side tells Java (`Phone::speaker_chosen`, then `Bridge.speakerChosen`). `MainActivity` keeps the address and the speaker's unit id, asks about notifications if that is still to do, and starts the service with both. At the next start the kept address is used before any window has a speaker. An address given on the command line (debug builds only) has no unit id.
- **What it shows:** the track and artist (the room as a sub line), and previous, play or pause, next and **Hide player**. From the speaker's own answer (`controls` in `now --json`): the TV input has no play, next or previous, and then only Hide player is offered. `MediaMap.java` makes the session's state and its buttons from the answer; `NowStatus` reads it. The lock screen shows it (visibility public). **No album art:** the speaker gives an address on its own network, and the system's UI would need the picture fetched and decoded first. Left out on purpose.
- **Privacy:** visibility is public on purpose, so the song, the artist and the room are on the lock screen, and the buttons work on a locked phone. The README says so in a line.
- **Buttons with the screen off:** the session's callbacks (`onPlay`, `onPause`, `onSkipToNext`, `onSkipToPrevious`, `onStop`) call `Bridge.resume`, `pause`, `next` and `previous`. They are the same use cases as the command line (`playback::act`), tested against the fake speaker (`the_bridge_...` in `tests/fake_device.rs`). A button the speaker refuses answers with the usual error and the notification says so.
- **A Play key you did not press:** a headset, a car or a Bluetooth connect can send Play by itself. A Play from the notification or the lock screen (the system's own player, `com.android.systemui`, or the notification's own buttons) always works. A Play from anywhere else resumes the speaker only if you pressed a notification button or opened the app in the last 5 minutes (`PlayerRules.playKeyAllowed`); otherwise it is ignored and logged. A speaker that only a media key's intent named (a process that was started again by a headset) can be read but never started (`speakerFromApp`). Only the system's own player (and the notification's buttons, and opening the app) count as use: a car that sends Play at every connect does not renew its own leave. Pause, next and previous are not held back. Below Android 9 (API 28) `getCurrentControllerInfo` does not exist, so the lock screen's Play cannot be told from a headset's and is held back like any outside Play unless the app or a notification button was used in the last 5 minutes (the app builds for Android 8, API 26). The notification's own buttons are intents there and always work.
- **The right speaker:** the media key's intent carries the address and unit it was made for, which can be the speaker before the one just picked: the service ignores them when it already has a speaker (`PlayerRules.takesSpeakerFromIntent`), and rebuilds the receiver whenever its speaker changes. After the idle end or Hide player, a key that starts the service reads the speaker, so the notification shows it and the 15 minute limit runs. Every press and every volume key checks the unit id at the address first (`app/player_guard.rs`, called from `android/src/bridge.rs`). The window names it (`Bridge.expect`); the window's process keeps it with the saved speaker (the same place as the address), and hands it over at every start of the service and in every button of the notification, so a process that was ended and started again is told again. An address nobody named is **not trusted**: nothing acts on it (not even a read) until the window has picked the speaker once, which is the case after an update from a version that saved no unit. Another unit at a named address: nothing is sent, and the notification says to open sonostune.
- **Volume keys:** the session plays to a remote volume (`VolumeProvider`, relative) **only while the speaker plays** (and the notification may be shown). Paused, idle or in an error, the session is local and the keys are the phone's own (`MediaMap.remoteVolume`). `Bridge.volumeKeys` hands the net presses to `fast_volume::keys`, the same path as the window's keys (#37): at most 3 steps per burst, one request at a time (the worker is one thread, so presses that come in while one is sent are summed), the key limit read from the settings folder on each burst (Java passes the folder, because `android_main`'s environment is the window's process only). A press up at or over the limit does nothing and never lowers; down always works. The screen off reads the speaker only every 5 minutes, so the first key of a burst reads it again when the last read is older than 30 seconds (`PlayerRules.needsFreshRead`, `fast_volume::require_playing`): a speaker that someone paused from another app refuses the keys (a speaker that is starting counts as playing), and the service reads it, so the keys go back to the phone. A limit file that is there but cannot be read (or holds nonsense) means no volume change at all, not "no limit" (`FileStore::key_limit_checked`). No undo step is kept from here: the undo file is the window's. When the window is open and has a speaker, it takes the key first (as before). A key the window declines (no speaker yet) may reach the speaker through the session, if the speaker is playing.
- **Following the speaker: polling, not live updates.** Live updates ([#23]) need the speaker to call the phone back. The emulator's network cannot show that (the fake cannot reach into it), and a phone in doze delays the network anyway, so this was not tried and is not used. The service asks (`now`) every 15 seconds while it plays and the screen is on, every minute when nothing plays, and every 5 minutes with the screen off (`PlayerRules.java`). Switching the screen on asks at once, and so does each button (and again 2 seconds later, for the speaker's new track; a slower ask never pushes that one away, `PlayerRules.replacesPending`). The timers do not hold the phone awake: with the screen off a late timer simply runs when the phone next wakes. Unverified: whether live updates work from a phone.
- **When it goes away:** **Hide player** (and the session's stop key): the notification goes at once, and the service ends when the worker has finished the call it was in (a Pause or a volume step is not cut off). It also goes by itself when the speaker has not been playing for 15 minutes in a row (paused, stopped, or not reachable). Playing at any moment starts the count again. With the screen off the check runs every 5 minutes, so it goes between 15 and 20 minutes. **Hide player lasts until the app is opened again**: every time the window comes to the front (`onStart`) the notification starts again, unless it was hidden while the window stayed open. A start that comes while it is being hidden cancels the hide (the service ends with the id of the last start). 
- **Battery:** an estimate, not a measurement on a phone. While it plays with the screen on: one `now` every 15 seconds (a few small calls to the speaker each); with nothing playing one a minute; with the screen off one every 5 minutes (12 an hour). The e2e run saves `dumpsys batterystats` and counts the requests the fake got in 45 seconds (`e2e-out/batterystats.txt`, and the log line "the fake was asked ..."); the emulator's power model is not a phone, so no milliamp-hour figure is given.
- **Notification permission (Android 13 and newer):** asked when the first speaker is chosen, not at the first launch (before that there is nothing to show), with the reason in words: the lock screen player and the volume keys come with it. A "not now" is asked once more at a later start, never a third time (`PlayerRules.askForNotifications`). The count is of questions shown, so a denial in Android's own box counts as the first answer and the second question follows the same way. Without the permission the session is not active and takes no volume keys, so the keys stay the phone's own, and the service ends after its first read (Android would let it run with its notification hidden, but that is a speaker asked for nobody; the app starts it again when it is opened, or when the permission is given). Back or a tap outside the question counts as Not now. The emulator (Android 14) still listed the media notification after the permission was revoked (`notifications-without-permission.txt` in the e2e logs); Android 13 on a phone is unverified, so the text says what the app does, not what Android does.
- **What the emulator showed (API 34, google_apis):** the session and the media notification come up; the play and next callbacks reach the fake speaker; the volume step goes through the session's remote volume to Rust and the fake. The e2e also checks that the keys are local while paused and remote while playing, and that a button with another unit id reaches nothing. **Android did not route the keys itself** on that image: `cmd media_session dispatch play`/`next` and a volume key with the screen off found no session ("Media button session is null" in `media-session-paused.txt`), so the e2e then hands the same key to the session through its controller (a debug-only way in `PlayerService`). So the callbacks, the Rust calls and the remote volume are proven; that a real phone's lock screen, headset button and volume keys reach this session is **not proven** and is the first thing to check on a phone.
- **Check on a phone** (write the phone's model and Android version on [#39]):
  1. Play something on the speaker, open the app, lock the phone. The lock screen shows the song with previous, pause and next. Press next: the speaker skips.
  2. With the screen off press the volume keys: the speaker moves a step each. Pause the speaker: the keys move the phone's volume again.
  3. **Play key while paused:** pause, wait 6 minutes without touching the app or the notification, then press play on a Bluetooth headset or a wired headset button. Expected: nothing starts. Press the notification's Play: it starts.
  4. **Bluetooth connect:** with the speaker paused for more than 5 minutes, connect a Bluetooth speaker or a car. Expected: the Sonos speaker does not start.
  5. Press **Hide player**: the notification goes. Open the app: it comes back.
  6. First launch on a new install (Android 13 or newer): nothing is asked until you pick a speaker, then the question with its reason. Say "Not now", restart the app and pick again: it asks once more, then not again.
- The emulator test (`scripts/android-e2e.sh`, block 4b) sends the play and next keys with `cmd media_session dispatch`, presses the volume key with the screen off, and checks the fake got each.

[#23]: https://github.com/nijkampr/sonostune/issues/23

## When the window closes ([#102])

The system destroys the window's activity when you swipe the app away, or when it needs the memory. The window library (winit) is not told about that, so before this fix the Rust side kept running its loop and logged an error each turn ("Attempting to swap input buffers after GameActivity was destroyed").

- `MainActivity.onCreate` calls `Bridge.windowCreated()` before the Rust side starts, and `onDestroy` calls `Bridge.windowGone()`. The Rust side counts the destroys since the window was created, so a destroy that comes before the loop has started still counts.
- The window loop (`run_android` in `src/ui/gui/mod.rs`) is turned one step at a time. When the activity is gone, or the loop ended by itself, it puts the speaker back (`put_back`, once) and stops. eframe's own exit is not trusted for this: it needs the window, which is gone by then, and can panic before it reaches the put-back.
- Then `android_main` ends the process (`_exit`). winit builds one event loop per process, so a window that opens again needs a new process. This is why the notification's service runs in its own process (`android:process=":player"`): swiping the app away still leaves the notification.
- The window's process is the only one that saves the speaker's address. It hands the address to the service in the intent, and the notification's buttons hand it back. The service keeps it in memory only.
- The language: `App.onCreate`, which runs first in every process (the window's and the service's), hands the phone's language tag (`Locale.getDefault().toLanguageTag()`) and the files folder to `Bridge.language`, which calls `i18n::init_with` with the language picked in the window (read from the settings folder, if any) and that tag. So the notification and the widget texts the program makes follow it too. This also means `App.onCreate` now loads the native library in every process, the service's included (it is loaded when `Bridge` first loads, so every process now pays that cost at start). `i18n::pick` is tested with the tags Android gives (`nl-NL`, `zh-Hans-CN`, `und`); that the phone really passes its language is checked by hand (set the phone to Dutch and open the app, then look at the notification). The words on the buttons are Android strings, still English.
- `configChanges` on the activity lists every kind of settings change (language, text size, layout direction, colours, font weight, and the rest), so none of them destroys the window and ends the process.
- The emulator test (`scripts/android-e2e.sh`): after the Pause check it goes Home, opens the recent apps, and swipes the app's card away. The swipe is sized from `wm size`. A flick can miss the card, so the test checks for the destroy after each flick and starts again from Home. It tries up to fifteen flicks, waiting 10 seconds for each. If none lands, it finds the app's task id three ways (the `Task{}` line, the activity records, the stack list; the dumps are `activities.txt` and `stack-list.txt` in the logs) and removes the app's task with `am stack remove`, because the API 34 emulator has no `cmd activity remove-task`. That is what a swipe does to the task ([#116]). If a flick removed the task, it stops flicking, waits 30 seconds for the destroy and then fails with what it saw (process, freezes in the log, the freezer setting). At the start it switches off the system's freezer for stopped apps (`settings put global cached_apps_freezer disabled`), which on API 36 froze the window's process before its destroy was logged, and prints whether it is off. The run still passes, but it prints "WARNING: the swipe never landed, used am stack remove" and a GitHub warning. To try the removal alone, run the workflow with `skip_flicks` ticked (`gh workflow run android-e2e.yml --ref <branch> -f skip_flicks=true`). That sets `E2E_SKIP_FLICKS=1` for the script. The test then checks that the destroy was logged and that the window's process ended while the service's process stayed. It waits 20 seconds and fails if the error line comes back in numbers. Last, it starts the app again and checks the window opens.

**Volume ceilings are kept only while the window is open.** The window's loop keeps a room's ceiling (whether or not the automatic profiles switch is on), and it ends with the window. The notification's service, the widget, the tile and the clock rules do not keep ceilings, and a clock rule does not cap its profile's volume under the room's ceiling. The phone's volume limit for the keys (the "limit the volume keys" switch) is a separate thing and does hold with the window closed. The README says the same for people.

Two limits, both about the speaker:

- **The put-back can be cut short.** After a swipe the system may kill the window's process right away, before `put_back` has finished. Nothing is lost for good: [#80]'s note on disk is how the next start puts the speaker back. (On Android nothing changes the speaker from the window yet, so for now this is only about later.)
- **Opening the app again while the put-back runs.** The old process is still busy with the put-back when Android starts the new one, so for a moment two processes use the speaker. The new window reads the same note, and puts back only what still looks like ours.

[#102]: https://github.com/nijkampr/sonostune/issues/102
[#116]: https://github.com/nijkampr/sonostune/issues/116
[#34]: https://github.com/nijkampr/sonostune/issues/34
[#35]: https://github.com/nijkampr/sonostune/issues/35
[#80]: https://github.com/nijkampr/sonostune/issues/80
[#82]: https://github.com/nijkampr/sonostune/issues/82
[#88]: https://github.com/nijkampr/sonostune/issues/88
[#22]: https://github.com/nijkampr/sonostune/issues/22

## Finding speakers ([#35])

The window looks for speakers the same way the computer does (an SSDP search, then the room layout from the first speaker that answers), with three things a phone needs on top. The logic is in `src/app/find.rs`, tested without a phone; Java only holds what Android owns.

- **The multicast lock.** Without it Android drops the answers to the search to save battery. `Finder.java` takes a `WifiManager.MulticastLock` (not counting) when a search starts and lets it go when the last search ends. The Rust side counts overlapping searches and calls Java for the first and the last. Every way out lets go: the search finds rooms, finds nothing, fails, or panics (a guard's drop), and the window closes mid-search. That last one is `MainActivity.onDestroy` (`Finder.stop`) and again `windowGone` on the Rust side, because the window's process ends with `_exit`, which runs no drop. Tests: `src/app/find.rs` for each way out against a fake phone, `MulticastGuardTest.java` for the guard.
- **A second way to look.** When the search finds nothing, `ServiceBrowser.java` browses `_sonos._tcp` with Android's NsdManager for three seconds and hands the addresses to Rust. One address gives the whole house: Rust reads the room layout from it, so a sub or a surround speaker that announces itself is never a room of its own (if no layout comes back from an address, it is skipped). Only addresses on the home network are asked. This needs no permission beyond the ones below.
- **A message for the cause** when nothing is found (`why_nothing` in `find.rs`, from `Finder.link()`): Wi-Fi switched off, not on Wi-Fi, a VPN, or "might be a guest network or a router that keeps devices apart". The Wi-Fi and the VPN are read from Android; the guest network is a guess, and the message says "might". A speaker that is found but has UPnP switched off ([#81]) gets its own message instead.
- **Remembered address first.** When no room is asked for, the connect step already tries last time's speaker at its address before any search (`connect` in `src/app/connect.rs`). Remembering every room is [#36].
- **The settings folder** is the app's own files folder (`android_main` sets `SONOSTUNE_CONFIG`). The store makes it on the first save; a test opens it again as a new process would.

Permissions, and why each is there (the manifest says it too):

- `INTERNET`: every call to a speaker.
- `ACCESS_NETWORK_STATE`: tell "not on Wi-Fi" and "a VPN is on" apart.
- `ACCESS_WIFI_STATE`: tell "Wi-Fi is switched off" apart. Read only.
- `CHANGE_WIFI_MULTICAST_STATE`: the multicast lock.
- Not asked: `NEARBY_WIFI_DEVICES` (Wi-Fi Aware, Wi-Fi Direct and hotspots, none of which we do; NsdManager does not need it).
- `ACCESS_LOCAL_NETWORK` (Android 17, [#43]): from target 37 an app reaches devices on the home network only when the person allows it. It is a runtime permission in the Nearby devices group. Without it UDP (the search) fails at once and TCP (every call to a speaker) times out. It is asked for in `MainActivity.askForLocalNetwork`, with the reason in words before Android's own box, at every start until allowed. Only an answer counts as asked (an empty result from Android is a cancelled box, not a no: the question stays open and is shown again in `onResume`). A no says what it costs and has a button to the app's page in the settings. The settings call it **Nearby devices** (Settings > Apps > sonostune > Permissions), so the words say "Nearby devices (local network)". When the person comes back from the settings with it allowed, `onResume` calls `Bridge.lookAgain`, and a window that shows "nothing found" searches again. We picked the permission over the system's device picker, which hands over one device at a time and has no search or room list. Before Android 17 the permission does not exist and nothing is asked.
  - **The first search waits for the answer.** `MainActivity.onCreate` calls `LocalNetworkGate.expect()` before the Rust side starts, and every search begins with `Phone::before_search` (`Finder.awaitLocalNetwork`), which waits on it, at most two minutes. The wait is outside the lock of `Platform` (`find.rs`), so another search, a guard dropping and the window closing never queue behind it; a test pins that. Each question has a number, so a late answer from an older window releases nothing of a newer one. So the search after Allow works, and after a no it finds nothing at once and says why (`Link::NoLocalNetwork`, `LinkKind.NO_LOCAL_NETWORK`). The wait is on the search's own thread (`search` in `ui/gui` spawns one), not the window's.
  - **With the app closed.** The widget, the tile, the notification's buttons and the volume keys check `Finder.localNetworkAllowed` first. When it is not allowed they send nothing and say so ("Can't reach your speakers", a tap opens the app; the volume keys show it in the notification). The notice for a clock rule is a quiet one (low importance), so it makes no sound at each rule boundary. A clock rule that goes off without it posts a notification that opens the app (`LocalNetworkNotice`) and applies nothing.
  - **Rotation and large screens.** The window handles every configuration change itself (`configChanges`), so a turn does not remake it. The manifest sets no `screenOrientation` and no `resizeableActivity`, so nothing locks the window on a large screen (target 37 ignores such a lock at 600dp and wider).

What was not checked: the Java and the Android Rust code were written without an SDK or NDK at hand, so they are built by CI only (the `android` job checks the Rust, the `android-spike` workflow builds the APK and runs the Java tests). Whether `getHostAddresses` / `getHost` give an IPv4 address for a Sonos speaker on a real phone is unverified; an IPv6 answer is dropped, so the worst case is a search that falls back to the typed address.

### Other Android 17 changes with target 37 ([#43])

Checked against the Android 17 behaviour changes (developer.android.com/about/versions/17/behavior-changes-17, and /changes/bg-audio):

- **Audio in the background.** An audio foreground service needs while-in-use capability. `PlayerService` is `mediaPlayback` and is started from the window (`MainActivity.startPlayer`, from `onStart` and after the notification answer) or from a media key. `ClockWatcher` (not exported: every action it listens to is a system broadcast, which the system delivers to a receiver that is not exported) handles `BOOT_COMPLETED` and only sets the alarm: nothing starts the service from a boot, and a clock rule changes settings and plays nothing. Not affected. Not tried on an Android 17 phone.
- **Widget memory limit.** The widget has text and shapes only (`widget_background`, `widget_button` are XML drawables) and no bitmap or album art. Not affected.
- **Large screens (600dp and wider).** An app can no longer opt out of orientation and resizing. We never did. Not affected.

### Add a speaker by its address, and remember the rooms ([#36])

The typed address is the box on the "no speaker yet" screen, the same one as on the computer. What [#36] adds, in `src/app/connect.rs`:

- One address gives the whole house (`Network::house`, the room layout from that speaker), and every room is kept in the settings folder (`house`, next to `speaker`). A search that finds the house keeps it too. An empty search never wipes the list, and an address that does not answer keeps nothing.
- At the start, the kept rooms are asked before any search (up to three, no multicast, three seconds in all), so a phone where the search is blocked still gets in. An answer counts only when it is the same household: it has a room we kept (by id). Another house at an old address is ignored and the search runs. If none answers, the search runs as before.
- A one-off `--room <address>` does not replace the kept house, unless that room is part of it. A short answer (one room, from a layout read that failed) never replaces a bigger list.
- What is read back from the `house` file is not trusted: control characters go, fields are cut short, repeated ids count once, and an address off the home network is skipped.
- While a search runs, the window lists the rooms from last time with their addresses. Tapping one first asks whether the same speaker is still at that address (in the background, three seconds at most); if it is, the window starts with it, and if not, the room leaves the list with a note and the search carries on. "Look again" reads the list again.
- A wrong address says what to try (the speaker is on, same network, the address is right, the firewall), already in the desktop message. A test in `tests/fake_device.rs` (`by_address`) covers a dead port and a port that answers but is no speaker.

Check on a phone: type the address of one speaker, open the app again, and see all rooms listed at once with the search still running. Then type a wrong address and read the message.

[#36]: https://github.com/nijkampr/sonostune/issues/36

### Check it on a phone (reading only, no sound)

Nothing here changes the speaker. Write each result (pass or fail) on [#35].

1. Install the debug APK on the Wi-Fi the speaker is on. Open the app. Within a few seconds it lists your rooms (one speaker: it opens straight to it). A sub or surround speaker is not listed as a room.
2. `adb logcat -s sonostune` while you open it: a line "multicast lock held", then "multicast lock released" a few seconds later. A held line with no released line is a fail.
3. Close the app while it is still searching (press Back, or press Home and swipe the app away from the recent apps). Pass: the log shows "multicast lock released (the window closed)", or no further line at all because Android ended the app's process and freed the lock then. Fail: the lock still shows as held (`adb shell dumpsys wifi | grep -i multicast`) after the app is gone.
4. Without the lock: `adb shell am force-stop nl.itsrene.tune.debug`, then `adb shell am start -n nl.itsrene.tune.debug/nl.itsrene.tune.MainActivity --ez no_multicast_lock true` (debug builds only). The log says "multicast lock skipped". Note whether the speakers are still found. Then again without the flag. Write down both results and the phone's model: this is how we learn if the lock matters on that phone.
5. Switch off the router's internet (or unplug its internet cable), keep mobile data on, and open the app. The speakers are still found, because they are on the home network. If they are not, write which phone it is.
6. Switch Wi-Fi off, open the app: the message says Wi-Fi is switched off. Join no network: "not on Wi-Fi". Switch a VPN on (if you have one): the message names the VPN.
7. Close the app, and open it again: the last speaker comes back first, with no search.

## The core without the window ([#82])

The spike for [#5]: can Java call the Rust core when the window is gone? Yes, in code. Not yet run on a phone or an emulator (the emulator run belongs to [#89]).

- `src/bridge.rs`: two hard-coded commands, `now` (what is playing) and `pause`. They take the speaker's address and answer with the same JSON as `sonostune now --json` and `sonostune pause --json`. They call the same use cases as the command line, nothing new. No binding generator, only two JNI functions in `src/lib.rs`.
- `PlayerService.java`: a foreground service with a media notification (a media session) that shows what is playing and has previous, play or pause, next and Hide player buttons. All calls into Rust run on one worker thread.
- `NowStatus.java`: reads the JSON and makes the notification text. It has no Android classes, so `./gradlew testDebugUnitTest` runs it on a plain JVM.
- The Rust side is tested on any computer against the fake speaker: the four `the_bridge_...` tests in `tests/fake_device.rs` include `bridge.rs` and call it.
- The service does not search. You give it the speaker's address once, and it remembers it. The window searches ([#35], below).

What the spike found, and what it decided:

- **Live updates ([#23]) in the background.** The window's live updates (a subscription the speaker sends news to, renewed on a timer) stop with the window. A foreground service can keep a subscription, but a phone in doze mode still delays the timer and the network. So the service polls (`now`) at the rhythm of `PlayerRules`, and on every button. Holding a subscription for the notification is a later choice, and it will be written down on [#23].
- **Foreground service type: `mediaPlayback`.** It is the type for something that plays media or controls it, which is what a speaker remote does. Kore, the Kodi remote, ships the same. The other types do not fit: `connectedDevice` is for hardware like Bluetooth and USB, and `dataSync` has a time limit on Android 15. It needs the `FOREGROUND_SERVICE_MEDIA_PLAYBACK` permission, and `POST_NOTIFICATIONS` on Android 13 and newer to show the notification at all.
- **A quick-settings tile.** A tile can't start a foreground service from the background. A tap on a tile may do a short background call, and Pause is that: one request, over in a moment. The spike does not have a tile. What to check on the phone: does a short call from a tap finish before Android stops the process? If it does not, the tile opens the notification's service from a visible activity instead.
- **The Back key.** On Android 16 with target 36, the Back key no longer reaches the app unless the app has a Back callback. So `MainActivity` will register one and ask Rust whether a screen can go back. The spike leaves Back to the system (the manifest line above).
- **Pause is the person's own action.** The only change this spike makes to a speaker is the Pause the person presses.

## Clock rules with the app closed ([#88])

A clock rule is a rule of [#22] with a time and no source (`any 21:00-23:00 Late`). Rules for the TV or music need something watching the speaker, and nothing does that with the app closed, so they are left out. The decisions are in Rust (`src/domain/clock.rs`, `src/app/clock.rs`, tested against the fake speaker and a fake clock); Java only sets alarms.

- **Two edges per rule.** At the start, `apply_due` switches the profile through the same code as automatic profiles, so the note is written before the first change. At the end it puts back through `recover_locked`, which writes only over what still looks like ours. What a person changed by hand stays theirs. Two rules in a row keep the sound from before the first one.
- **What carries state between alarms** is the note and `clock.txt` in the settings folder: which rule's profile is on, and the misses (at most 20, none older than a day, read strictly). The window does not put back a clock profile while its time is on (`clock::holds`); it does when the time is over.
- **The room's lock** is taken for each look. If another sonostune (or the window's own automatic loop) holds it, the rule is skipped and kept as a miss. The speaker must be the one the window remembered (same unit id); another speaker at that address is never written to.
- **Never applied late by itself.** A speaker out of reach or a busy room is a miss. The window lists the misses: **Apply now** only while the rule is still in charge, **Skip** or **Got it** otherwise. A missed end needs no miss: the note puts the sound back at the next open.
- **An end that could not run** is kept as a miss of its own (not listed for the person). While a profile is held past its end, or its rule was taken out, `clock_edges` says `"retry": true` and the alarm also comes every 15 minutes (inexact), for four hours; the first success puts the sound back and ends it. The four hours are counted from the end of the rule, which is kept with the profile in `clock.txt` (`holding <room> <end> <rule>`) when it is switched on. Nothing else moves it (not a failed try, not a miss that is kept or forgotten, not an early return), so the retries always stop. The miss for an end is only there to tell the person; ends and starts have separate limits. `retry_wanted` only reads. A rule taken out while it is on counts its four hours from the end it had. The window does the same when it opens (`put_back_if_over`), and when a held rule is removed. A rule that is edited counts as a new rule: it is started again from the same "before" sound.
- **Revoking the access:** the alarm is set the inexact way when the access is not there at the time it is set (when the window opens, on every alarm, after every change of the access). Android clears an app's alarms when the access is revoked, so until the app is opened (or another alarm path runs) there is none. The phone checklist below has a step for it.
- **`ClockSchedule.java`** (plain JVM, `ClockScheduleTest`): the next moment from the edge minutes Rust gives (`Bridge.clockEdges`), summer time included, exact or not, which minute to apply when an alarm comes late or a little early, and when to ask for the access.
- **`ClockAlarm.java`**: sets one alarm for the next edge (`setExactAndAllowWhileIdle` with the "Alarms & reminders" access, `setAndAllowWhileIdle` without). The next alarm is set before the job runs, so a job that is cut short never breaks the chain.
- **`ClockReceiver`** (alarm) and **`ClockWatcher`** (restart, app update, time or time zone change, change of the access) run in the `:player` process, so closing the window does not end them. They pass the settings folder (`files/sonostune`) to Rust, because `android_main` never ran in that process.
- **The question for the access** is shown the first time a clock rule is made, with the reason, before the settings page (`SCHEDULE_EXACT_ALARM`, not `USE_EXACT_ALARM`, which is for alarm clocks). "Not now" leaves rules running up to an hour late, and the Clock rules part says so.

Not verified (needs a phone): that an inexact alarm really arrives within an hour on every phone (doze can delay it); that the receiver's job finishes within the system's limit on a slow network (the system is told it is done after 9 seconds; a job cut off is safe because the note is kept before any change); that the question appears in the right place on every phone.

### Check clock rules on a phone

Write pass or fail for each step on [#88]. This changes the speaker: say before you start.

1. Open the app, find the speaker (it is remembered), and open **Automatic profiles** under **More**, where the clock rules are. Add a rule for about 5 minutes from now, to 10 minutes later (for example 21:00 to 21:10, **Late**).
2. The first time, the question for "Alarms & reminders" appears with the reason. Allow it. (To see the other path, say **Not now**: the screen must say rules can run up to an hour late.)
3. Close the app (swipe it away) and lock the phone. At 21:00, within a few minutes, the speaker switches to Late. Write down how late it was.
4. At 21:10 the sound is back as it was.
5. Switch Wi-Fi off before the start time, wait until after it, then switch it on and open the app. The missed rule is listed, nothing was applied. **Skip** removes it. (Try **Apply now** while the rule's time is still on.)
6. Restart the phone with a rule ahead and check that it still fires. Change the phone's time zone, and check that the next alarm follows the new local time (`adb shell dumpsys alarm | grep nl.itsrene.tune`).
7. Take the access away (Settings > Apps > sonostune > Alarms & reminders) while a rule is ahead, open the app, and check with `adb shell dumpsys alarm | grep nl.itsrene.tune` that an alarm is set again (it will be inexact).
8. Switch Wi-Fi off before a rule's end time and on again later: the sound is put back within a quarter of an hour of the Wi-Fi coming back. Take a rule out while its profile is on: the sound goes back at once.
9. Turn the phone off for the start time and on again after: nothing is applied late.

## Check the notification on a phone

You need the debug APK (see "Get the APK" below) and `adb`.

1. Start the app with the speaker's address: `adb shell am start -n nl.itsrene.tune.debug/nl.itsrene.tune.MainActivity --es address 192.168.1.20`. Allow notifications when Android asks. Only the debug build reads this address, and only an address on the home network (10.x, 172.16 to 172.31, 192.168.x, or 169.254.x, with an optional port) is accepted, because any app on the phone can start the app with an extra. The service checks it again before saving it.
2. Play something on the speaker. A notification shows the track, the artist and the state. If it only says the room, the source has no track information (for example the TV).
3. **Swipe the app away** from the recent apps. The notification stays.
4. Press **Pause** in the notification. The speaker pauses, and the notification then says "paused".
5. Press **Hide player** to end the service.
6. Write the result on [#82], pass or fail for each step. If the notification went away at step 3, say which phone it is.

## What to check on a phone

Each line is pass or fail. Write the result on [#33](https://github.com/nijkampr/sonostune/issues/33).

1. The window opens, searches for a moment, then shows "no speaker yet" with a message under it (the same text as in "What works").
2. Tapping the address box opens the keyboard. Digits, dots and backspace work. (The emulator test checks this, #205. On a phone: also try a letter and Enter.)
3. Nothing is drawn under the status bar, the notch or the gesture bar, upright and sideways. (The emulator test checks the bars; the notch is for a phone.)
4. Back goes one screen back. With only one screen open, Back leaves the app. (The emulator test checks this, #205.)
5. Screen off for a minute, then on: the window draws and still reacts.
6. The phone's largest font size (Settings > Display > Font size and style, the exact name differs per phone): the text grows and nothing is cut off.
7. Ten minutes open and untouched: then check the app's battery use (Settings > Battery > Battery usage). It should be close to nothing, because the app does not keep redrawing.
8. Turn on TalkBack (Settings > Accessibility > TalkBack). It reads every control with its name and value, says a switch's new state after a tap, and can move a slider.
9. glow: works or not, and anything that looks wrong. Only glow is built; wgpu is a later comparison.

## The emulator test

The emulator cannot see the fake speaker by search: its network sits behind a NAT, and multicast does not reach the computer it runs on. So the test keeps the address path. What it does check about searching is that the window's own search, which starts at launch, took the multicast lock and let it go (the app's log lines), which is the only run of the Java and JNI side on a real build.

The android-e2e workflow runs after each push to main, and by hand from the Actions tab (it is not a required check and does not run on pull requests). It builds the debug APK for x86_64, starts the fake speaker from `tests/fake_device.rs` on the runner (the ignored test `serve_for_the_emulator`), boots an emulator and starts the app with the address `10.0.2.2:1400`, which is how the emulator reaches the runner. It then sends the service's Pause action and checks that the fake speaker went from playing to paused. The steps are in `scripts/android-e2e.sh`. When it fails, the run keeps the fake speaker's log and logcat as the `android-e2e-logs-api34 and android-e2e-logs-api36` download.

Lines 2, 3 and 4 of the phone checklist (keyboard, screen edges, Back) are in the emulator test too (step 6b, [#205](https://github.com/nijkampr/sonostune/issues/205)). It taps the address box, checks the keyboard shows, types an address with a mistake and a backspace, and connects to the fake with it. Then it takes the window's controls from the screen reader tree (`scripts/android-ui.py`) and fails if any of them lies under the status bar or the navigation bar, upright and sideways. Last it opens the sound screen, presses Back (the room screen must come back and the app stay), and presses Back again (the app must leave). The screenshots are in the run's logs. It runs on Android 14 (API 34) and 16 (API 36) on every push to main; `gh workflow run android-e2e.yml --ref <branch> -f api_level=36` runs one version only (the stable SDK has no 37 yet). Not checked here: a camera hole on the side (the emulator draws none), and the keyboard of a phone other than the emulator's Gboard. Volume is not tested because the bridge has no volume yet; that waits for the full bridge.

The emulator test also checks that the address box lies above the keyboard's frame (`android-ui.py above-ime`, from `dumpsys window`; the frame is the keyboard's visible insets; when the system says the keyboard is showing but gives no frame, the check fails). **What the emulator test does not prove:** typing as a person does (it types digits, a dot and a colon into the address box, and a short word into the name box with `adb input text`, which the keyboard does not correct or suggest on; no swiping, no composing), the keyboard's own Done key, characters that are not ASCII (accents, other scripts, emoji, and a keyboard that composes text), the Back gesture (it presses the Back key, which is not the same path on a phone with gesture navigation), a keyboard other than the emulator's, and a camera hole on the side. Those are for a person with a phone. The Sound step of the test saves one profile with the Enter key (`adb shell input keyevent KEYCODE_ENTER`) and one with a tap on "Save this sound". **Why Enter needs a hook (#298):** the window's text input (GameActivity) does not turn the keyboard's Enter or Done key into a key press or a new line. It sends an "editor action" instead (the emulator log showed `processKeyEvent(key=66)` followed by `onEditorAction 1`, for the key going down and again for it coming up), and winit 0.30 drops that action, so the window never saw Enter. `MainActivity.onEditorAction` turns the action back into the Enter key (`onKeyDown` and `onKeyUp`, as a key from a computer's keyboard arrives), so every box that takes Enter on a computer takes it on the phone, and it logs `sent to the window as Enter` (never what was typed). `EditorActions` holds back the second action of one press (it comes within a few milliseconds). The Done key is the same path with another action number; `adb` can send Enter but not Done, so Done is covered by the unit test of the hook and not by the emulator. The keyboard's Enter key worked in the profile name box and the address box on one real phone (one phone, one try); Done is the same path with another action number and has not been tried apart from it. A note on the window's insets: `MainActivity.keepClearOfTheBars` returns `CONSUMED` after it has taken the bars and the keyboard as padding, so nothing below the content view sees them again. The window library draws inside the padded view and does not read insets itself, so this is believed to be fine, but the test only proves that the controls stay clear of the bars and the box above the keyboard, not that winit or egui never wanted the insets.

The four phone screens are in the emulator test too (step 6c, [#229](https://github.com/nijkampr/sonostune/issues/229)). The fake speaker now has two favourites (a radio station and a playlist), three queued songs and one alarm that is on. From the room screen the test opens each screen with its button and takes one step: **sleep timer** picks 30 min, **alarms** switches the alarm off, **queue** removes the first track and answers the question, **favourites** plays the radio station. Each step is checked by what the fake received: the fake prints a line when its sleep timer, alarm, queue or track changes, and the test waits for it. The screens are drawn by egui, so the test finds each button by its words in the screen reader tree and scrolls when the room screen pushed it out of sight. Adding an alarm is not tested, because it needs the keyboard. The fake is the one from `tests/fake_device.rs`, on the runner, and the test never talks to a real speaker. Playing a favourite changes what the fake plays, so the test then puts the fake back by creating the file named in `SONOSTUNE_FAKE_RESET`. It passed on the emulator at API 34 and 36.

## Get the APK

1. On GitHub, open the Actions tab, pick **android-spike** and press **Run workflow**.
   You need write access to the repository for that.
2. When it is green, open the run and download `sonostune-debug-apk`. You need to be
   logged in to GitHub for that, and the download is deleted after 14 days. Unzip it.
3. Install it with `adb`, a small tool that talks to the phone over a cable. If you have not used it before:
   1. Install Android's "platform-tools" on the computer: download them from
      https://developer.android.com/tools/releases/platform-tools, unzip, and run it from that folder. On a Mac or Linux that means typing `./adb` instead of `adb` in the steps below.
   2. On the phone, open Settings > About phone and tap **Build number** 7 times. This switches on Developer options. On a Samsung phone, Build number is under About phone > Software information.
   3. In Settings > System > Developer options, switch on **USB debugging**. On a Samsung phone, Developer options is at the bottom of the main Settings list.
   4. Connect the phone with a cable and accept the "Allow USB debugging?" prompt on the phone.
   5. `adb devices` should list the phone. Then run `adb install app-debug.apk`.
      If an older sonostune debug build is on the phone, uninstall it first (`adb uninstall nl.itsrene.tune.debug`),
      because each build is signed with a different key.

   Or copy `app-debug.apk` to the phone and open it. Android asks you to allow installing from that source first, and Play Protect
   or an "unknown app" warning will probably show up, because the APK is not from a
   store. That is expected for a debug build.

The APK is signed with a throwaway debug key that changes with each build.

## Build it yourself

You need the Android SDK and NDK, Java 17, `rustup target add aarch64-linux-android x86_64-linux-android`
and `cargo install cargo-ndk --locked --version 4.1.2`.

```bash
CARGO_PROFILE_DEV_STRIP=symbols cargo ndk -t arm64-v8a -t x86_64 -o android/app/src/main/jniLibs build --locked -p sonostune-android
cd android && ./gradlew assembleDebug
# the APK: android/app/build/outputs/apk/debug/app-debug.apk
```

The desktop commands (`cargo build`, `cargo test`, `cargo clippy`) in the
repository root do not touch this folder.

## The widget and the quick settings tile ([#40])

A home screen widget and a quick settings tile for the **favourite room**, which is the room last used: the one the window keeps in the settings folder (`speaker`, next to `house`). Pick a room in the window once and both follow it. They work with the window closed.

- **The Rust side.** `favourite` in `src/bridge.rs` takes the settings folder and one word: `now`, `status`, `play`, `pause`, `louder`, `quieter`, `night_on`, `night_off`, `speech_on` or `speech_off`. It answers with the same JSON as `now --json`, `status --json` or a change. The logic is `src/app/favourite.rs` (the use case) with `playback::now_following` and `act_following`, `volume::step` and `control::switch`, all tested against the in-memory speaker and the fake speaker. A press is one step (`fast_volume::STEP`, the same as the window's plus and minus), done by the speaker (`volume::step`, the relative call from [#37]) for the whole group when the room is in one. It respects the key limit from [#37] (read from the settings folder): up never passes it and never lowers the volume, a press at the limit changes nothing and says so, down always works.
- **Which process.** The widget's receiver, the tile and the service its buttons start all run in the `:player` process, so a window that closes (and ends its process with `_exit`) never cuts a tap short. That process does not run `android_main`, so Java passes the settings folder (`getFilesDir()/sonostune`) on every call. It only reads the file: the window's process is still the only one that saves the speaker.
- **Which failures open the app.** `FavouriteStatus` reads the error code of the answer. Only `no_speaker` (no room picked, or another speaker at the kept address) opens the app, from the room's name, the card and the tile. Any other failure (the speaker does not answer, UPnP is off) keeps a try-again tap that reads again.
- **Safety.** The kept room is checked by its id, not only its address: another speaker at the old address is refused and nothing is sent to it. A press says which way it goes (`play` or `pause`, `night_on` or `night_off`, `speech_on` or `speech_off`, from what the button showed); if the room is not in that state, nothing is sent. A follower whose leader can't be read sends nothing and says "Couldn't read the room that leads the group". The state is read once (`playback::act_to_state`). A room that follows another is read and pressed on its leader.
- **The widget** (`FavouriteWidget.java`, `res/layout/widget_favourite.xml`). Its buttons are `PendingIntent.getBroadcast` to the widget's own receiver (not exported, so no other app can press them) with the action `nl.itsrene.tune.FAVOURITE` and the word in an extra. A tap used to start `PlayerService` as a foreground service, which meant a notification flash on every tap when no player ran: Android makes `startForegroundService` promise a notification within seconds, so it cannot be skipped or delayed for that start type. A broadcast needs none. The receiver runs the call on a worker thread, draws the widget again, and tells the system it is done at the latest after 9 seconds (the same guard as `ClockReceiver`, `LIMIT_MS`), for the tap and for the read when the widget is added. A call that is cut off shows "The speaker didn't answer" with a tap to read again, unless it had already drawn its answer. A tap that had not started yet when the 9 seconds passed never starts, so it does not press a button the person was told did not work. If a call that is running ends later, its own answer is drawn then. There is no update timer (`updatePeriodMillis` is 0): it reads when added and after a tap, so nothing wakes the phone's Wi-Fi in doze. Night sound and speech show when `now` says the source is the TV and `status` has both fields.
- **The tile** (`FavouriteTile.java`). A tile may not start a foreground service, so a tap is a short background call on a worker thread: `play` or `pause`. The library reads the room once and presses only if it is not in that state yet, and the tile draws what that leaves from the answer, with no second read. While a press runs the tile is greyed out with a short note; the read when the panel opens does not grey it. The tile reads again at every panel open (a tap before it has drawn only reads). It logs `tile: pause took N ms` (tag `sonostune`) so the time is on record. The emulator test taps it with `cmd statusbar click-tile`.
- **Words.** The labels on the buttons are fixed Android strings (`strings.xml`), and so are the words for a state the library gave none for (no speaker yet, no local network access, an unreadable answer, a timeout): `NowTexts.java`, set for each process by `App.java`, and `NowTextsTest` checks the plain JVM copy says what `strings.xml` says. Everything else (the room, the track, what a tap did, every problem and what to do about it) is the library's text, in its language. `FavouriteStatus.java` maps the JSON to the widget and the tile and has no Android classes, so `FavouriteStatusTest` runs on a plain JVM.
- **Emulator test.** `scripts/android-e2e.sh` step 7 writes the kept room as the window does, presses the widget's actions (play, a stale play, louder, quieter) and the tile (after opening the panel, so it has drawn), and checks the fake speaker got Play once, SetRelativeVolume twice and Pause, and that the stale Play sent nothing.

Check on a phone (write pass or fail on [#40]):

1. Pick a room in the app, then swipe the app away. Add the widget (long press the home screen, Widgets, sonostune room). It shows the room and what plays within a few seconds.
2. **Play** or **Pause** on the widget starts and stops the room. The button's label changes. Pause the room from the Sonos app, then press **Pause** on the widget before it has redrawn: nothing is sent, and the line under the title says it is not playing.
3. **Louder** and **Quieter** move the volume by one step. With a limit set for the volume keys (in the window, under the volume slider), **Louder** stops at it and the line under the title says so.
4. While the room plays the TV: the widget shows **Night sound** and **Speech**, and a tap flips each one and the label follows. Start music instead: they are gone, and a room without a TV input never shows them.
5. Edit the quick settings and add the sonostune tile. Pull the panel down: the tile shows the room's name and is on while it plays. Tap it: the room pauses within a second or two. Tap again: it plays. Write down if it ever feels slow.
6. With the app closed and the phone locked for a while, tap the widget and the tile again.
7. Switch the speaker off and tap: the line says what to do, and nothing crashes. Take the phone off the Wi-Fi: the same. Tapping the text under the name (or the tile) then tries again, and works once the speaker is back. While the tile works it is greyed out.
8. With no room picked (clear the app's data), the widget says to open sonostune once, and tapping it opens the app. Tapping the room's name always opens the app.
9. Night sound and Speech: change one in the Sonos app, then press the widget's button before it has redrawn. Nothing is sent and the line says it is already that way.
10. Group two rooms and keep the follower as your last room: Play and Pause on the widget act on the room that leads, and the answer names it.

[#37]: https://github.com/nijkampr/sonostune/issues/37
[#40]: https://github.com/nijkampr/sonostune/issues/40

## Measuring with the phone's microphone ([#38])

**Measure the room** under **More** opens the measure section. All the logic is in Rust and tested on any computer; Java holds only what Android owns.

- **The microphone.** The Rust side opens it with cpal, whose Android host is AAudio (the NDK's audio API). The name shown before measuring comes from Java, because AAudio's default input is just "default": `MicInput.pick` reads Android's list of inputs and says builtin, headset or usb, and the window words it (`src/app/phone_mic.rs`). cpal does not set an input preset, so the system's default applies. Whether a phone adds noise reduction or automatic gain to it is unverified. The test without a change shows what it does to a result.
- **The permission** (`RECORD_AUDIO`). `MicPermission` holds the rules (JUnit: `MicPermissionTest`): at most two no's, a "don't ask again" counts as the last, a yes starts over. `MicAccess` asks, counts the no's in the app's own preferences (`microphone`) and opens the settings page. The Rust side polls the answer, since the question is the system's own dialog. The reason, the no message and the settings help are Rust messages (`mic-phone-*`).
- **Leaving the screen.** `MainActivity.onStop` calls `Bridge.windowStopped`. Every running measurement registers its stop flag (`src/app/leave.rs`), so this does not depend on the window's loop turning while the app is off the screen. It sets the flags and waits up to 2.5 seconds on the main thread for the speaker to be put back. A put back that is cut short is finished at the next start from the note on disk ([#80]). One test per way out: finished, stopped, failed, crashed, left the screen (`src/app/measure.rs`, and through the bridge in `tests/fake_device.rs`), killed (the recover tests).
- **The test without a change** switches nothing and saves nothing. Its answer is the two ends of the run of steady bands (at least three, a sixth of an octave each) that ends at the highest steady band up to 10 kHz. A band is steady when it is heard well above the room, its repeats agree within 1 dB, and "on" and "off" differ by no more than 1 dB. The dB figure it reports is the largest difference between repeats over that run only.
- **The speaker can't reach the phone.** If the speaker never asks the phone's file server for the noise, the message names a guest network and client isolation, instead of the old "never started" one.
- **The emulator test** (step 9 of `scripts/android-e2e.sh`): takes the permission away, asks (a debug build asks at launch with `--ez ask_mic true`), taps "Don't allow" in the system's dialog twice, checks a third ask shows nothing, and checks the fake speaker heard no noise and no volume change. The emulator test also fails on a crash in the Rust library (a "Fatal signal", an abort, a crash report header) of our own package, not only on a Java "FATAL EXCEPTION": `scripts/android-ui.py crashes` reads the log, and `scripts/android-ui-test.py` tests it with real log lines. (Until now an `exit 0` at the end of step 8 stopped the script before this step, so it never ran; it is a leftover from before step 9 was added. It uses only the fake speaker and starts no measurement, so it makes no noise on anything real.) Step 5 also checks that onStop told the Rust side. The measure button itself is drawn by the window, so the emulator test does not tap it.

### Check it on a phone (René)

Noise needs your OK each time. Write each result on [#38].

1. Open **More**, then **Measure the room**. Tap measure. Before the noise card lets you play, the reason is shown and the button says allow the microphone. Pass: nothing plays yet.
2. Say no. Pass: the message says what you lose, and the button asks again. Say no again. Pass: the button now opens the phone's settings and the message says where to switch the microphone on.
3. Switch it on in the settings, come back. Pass: the card shows "Microphone: ..." and "play the noise" works. Keep the volume where it is (it is capped at 40).
4. Plug in a headset with a microphone, look again. Pass: the name changes to the headset's.
5. Test without a change, seated where you sit. Pass: the result names two frequencies, from and to, or says nothing could be trusted. Write it down with the phone model. Note if the speaker's Trueplay is the same afterwards.
6. Measure, and press Home while the noise plays. Pass: the noise stops at once and the speaker is back at its volume, Trueplay and source as they were before.
7. Measure, swipe the app away while the noise plays. Pass: the noise stops, and the speaker is back (if it is not, the next start puts it back).
8. Put the phone on a guest network and measure. Pass: the message names the guest network and client isolation.

[#38]: https://github.com/nijkampr/sonostune/issues/38

## Profiles from the app icon and from an NFC tag ([#145])

Both apply a saved or built-in profile with the app closed, through the bridge of [#82], and say what happened in a toast.

- **Shortcuts.** `Shortcuts.publishAsync` makes one dynamic shortcut per profile (the four built-in ones, then the saved ones, cut at what the launcher allows) from `Bridge.profileNames`, when the window starts and when it stops. Each starts `ProfileActivity`, which is **not exported**: the launcher starts a shortcut as this app and no other app can. It has no window and its own task (`taskAffinity=""`), runs in `:player`, and hands the name to `ProfileService`.
- **The service.** `ProfileService` (not exported, `:player`) runs `Bridge.profile` or `Bridge.tag` on a worker thread and shows the library's own words. They are the use cases in `src/app/tag.rs`: the profile must exist (checked before any speaker is asked), the room is the favourite one for a shortcut, and for a tag the room named on it, looked up by name in the rooms the window kept (`house`). A speaker that answers as another unit is refused. Nothing searches, because this process has no multicast lock.
- **Reading a tag.** `TagActivity` has the `NDEF_DISCOVERED` filter for `sonostune://profile`, so it has to be exported. `TagIntent.link` only drops what is plainly not a tag (another action, no `EXTRA_TAG`, a first record that is not a link of ours, matched without regard to case). It can't prove a tag was tapped: an app that handled a real tag can attach it to a forged intent. The protection is `parse` in Rust, which checks the whole link strictly (scheme and host without regard to case, only `room` and `name`, no repeats, no raw marks, length limits), the profile existing, and the room being one the app already knows. The worst a fake can do is apply a profile the person made to a room the app already knows. The emulator test sends such an intent by hand and checks nothing is written.
- **Writing a tag.** `TagWriter` switches reader mode on only while the window waits for a tag (and off in `onPause`). The message is the link first and an Android Application Record last. It checks that the tag is writable and big enough, and formats a blank one. The numbers it reports are the ones of `Writing` in `src/app/tag.rs`. A phone with no NFC reports "missing", and the window shows nothing about tags.
- **What is on the tag.** The room's name and the profile's name. No address, no unit id.
- **Tests.** Rust: `src/app/tag.rs` (links, refused links, rooms), `tests/fake_device.rs` (the bridge against the fake speaker), `language_tests.rs`. Java: `TagIntentTest`, `ShortcutsTest`, `ProfileResultTest`. The emulator test (step 7b) checks the shortcuts are listed, applies one to the fake speaker, and refuses a made-up tag. The emulator has no NFC, so reading and writing a real tag is a test by hand.

## The keyboard, copy and paste ([#311])

A box is made by `ui/gui/field.rs` (`theme::line_edit`), never by egui's own `TextEdit`, so every one-line box does the same on a phone.

- **A keyboard for each box.** The box has a kind (`field::Kind`): `Text` (messages, names, search: suggestions, corrections and a capital at the start of a sentence), `Address` (an address or a link: the keyboard for addresses, no suggestions, no corrections, no capital), `Number` and `Time`. `ime::spec` is the rule, as `InputType` bits, and it is a plain function with tests. When a box takes the focus, `ime::Keyboard` passes the bits to `set_ime_editor_info`, and `Bridge.restartKeyboard` makes the keyboard read them (`InputMethodManager.restartInput`: GameActivity only builds its editor info when the input restarts). The action key is always Done, which `MainActivity.onEditorAction` turns into Enter (#298). No box takes a second line.
- **The buffer is a copy of the box.** GameActivity keeps a text buffer for the keyboard. It used to hold only what was typed since the tap, so a corrected word could only change the end. Now it holds the focused box: 16 spaces (the guard), then the box's text, with the box's selection (`ime::buffer_of`). The box says what it holds after each turn (`field::Report`, in egui's memory for one turn). On each turn `ime::Mirror::step` compares the buffer with the last one it knew: the smallest change (`ime::diff`) becomes one `Edit` (replace these characters, then put the cursor here). The box makes the edit itself, at the start of its own turn (`field::Line`), so a word the keyboard was still composing is in the box in the turn it is read, and an Enter or a tap on a button in that turn finds it there. Each change is made once: the mirror remembers the buffer it has seen. Places in the buffer are UTF-16 units (Java's), the box counts characters: an emoji is two units and one character (`ime::chars_at`).
- **Who wins.** If something else changed the box (a tap that moved the cursor, a paste from the menu, the page clearing it after a save), the box wins and the buffer is set to it again; what the keyboard was composing is dropped. The same when another box takes the focus.
- **The guard.** The library behind the buffer crashes on an empty one, so the buffer never is. The box never sees the guard: an edit that reaches into it is cut at its edge, and an edit inside it only makes the buffer be set again. The guard is spaces only, so the keyboard still counts the start of the box as the start of a sentence (to be seen on a phone: that a capital comes after the guard).
- **One line.** Every box is one line. Line breaks in what the keyboard puts in (a paste from its clipboard) become spaces (`phone_text::one_line`) and the buffer is set again so it matches. No text a keyboard puts in the buffer can press Enter in a box: a line break in it becomes a space. Enter comes from `onEditorAction` (the keyboard's Enter and Done keys), and a raw Enter key event (a computer keyboard, or `adb input keyevent KEYCODE_ENTER`) still presses it, as it should.
- **The menu.** After a long press a box offers Paste, and Copy, Cut and Select all when they apply (`field::items`). It is drawn only when the phone's clipboard is installed (not on a computer). Select all keeps the menu open, because a long press puts the cursor down and so Copy and Cut only make sense afterwards. Paste is the only thing that reads the phone's clipboard, because Android shows a notice for every read; the keyboard's own clipboard key is the keyboard's business and arrives as typed text.
- **Copy.** The menu, **copy report** on Check my system and the share button on the pages copy through `field::copy`, which on a phone calls the `PhoneText` port (`app/phone_text.rs`, like `PhoneVoice`) and so `Bridge.copyText` and `TextClipboard`, and on a computer gives the text to the window's clipboard. The port's `copy` says whether the phone took the text (false when the activity is gone, the text is empty, `setPrimaryClip` threw, or the JNI call failed). "Copied" is shown only when it did, otherwise a plain message says what to do; a Cut takes the text out of the box only when the copy worked. Other copy commands of the window (a computer keyboard's Ctrl+C in a box) still go through `Shared::ui`, which hands them to the port without a message.
- **Paste.** Only a clip whose description says `text/plain` or `text/html` is pasted (`ClipRules.isText`), and only the item's own text (never `coerceToText`, which gives a picture's `content://` address). Anything else, or an empty clip, pastes nothing and the menu says there is no text to paste. `ClipRules.tidy` cuts the text to 10 000 units, never inside an emoji, in Java, before it crosses to Rust.
- **A reset buffer.** GameTextInput's native side never clears its copy of the buffer by itself (`gametextinput.cpp` only sets it from our `setState` or from the Java events), but the Java `InputConnection` behind it is a new object when the keyboard restarts, and may hand the keyboard an empty buffer after our own `restartKeyboard`, a turn of the screen or the window coming back to the front. I could not read that Java here (it is in the games-activity library), so the code does not rely on it. For 2.5 seconds after one of those three (`ime::DISTRUST`, set in `Keyboard::feed`), a buffer without its guard is read as a reset: the box is put in it again and is not emptied. Outside that time a person who selects everything and deletes it empties the box, as before.
- **Logs.** Nothing typed, copied or pasted is logged: the Rust side logs only that a call failed, the Java side logs fixed lines.
- **Tests.** The Rust tests (`ime.rs`, `field.rs`, `phone_text.rs`) run the mirror against awkward buffers (a correction in the middle, a swipe replacing a word, a replaced and a deleted selection, emoji and accents, a word still composing when the page clears the box or Enter comes, a paste with line breaks, a keyboard that ate the guard). `ClipRulesTest` is the Java rule. The Sound step of `scripts/android-e2e.sh` (and the address box step before it) checks the type the system reports for the address box and the name box, and types a name, selects it all, cuts it, pastes it back from the menu and saves it with Enter: the profile has to carry exactly the typed name, and the clipboard went out and back through the phone.
- **What the emulator cannot show:** a real keyboard's autocorrect, suggestions, swiping, its clipboard key and its capital after the guard (the emulator's keys arrive as key events, not composed text); that a keyboard other than the emulator's reads the new editor info after the restart; the long press with a real finger. Those need a phone. On one real phone the keyboard was reported as fixed (corrections, copy and paste, Enter); swiping, the clipboard key and other keyboards were not reported on separately.

Check on a phone (write pass or fail on [#311]):

1. Open More, then Say something. Type "teh " and see the keyboard change it to "the". Start a sentence: a capital comes by itself.
2. Type a few words, tap in the middle of the text, correct a word: only that word changes and the rest stays. Pick a suggestion in the middle of the text.
3. Swipe a word across the keys. It arrives once. Press Enter in a name box with a word still underlined: the word is in the box, once.
4. Open the speaker's address box: the keyboard has a slash and a dot and does not correct. Open the alarm's time box: a number pad.
5. Copy a sentence in another app, then long press a box and tap Paste. A text with several lines becomes one line, and Enter is not pressed. Use the keyboard's own clipboard key too.
6. Type a word, long press, Select all, Copy. Open another app and paste: the word is there.
7. Check my system, copy report, paste it in another app.

## Say something with the phone's voice ([#307])

The Say something page reads a message with Android's own text to speech, then announces the sound file the way a computer does (`app::announce::say`: the same put-back on every way out). Rust decides, Java holds what Android owns.

- **The port.** `Voice` (`src/app/ports.rs`) gets a phone version, `PhoneSpeech` (`src/adapters/voice.rs`), made over a second port, `PhoneVoice` (`src/app/phone_voice.rs`): is an engine installed, start a message, how is it going, cut it off, keep the phone awake. `PhoneSpeech` polls the progress every 20 ms, honours the stop flag, ends an engine that takes over 30 seconds, checks the file is a RIFF WAVE with sound in it (`is_wave`) and removes a half written one on every way out. `AndroidPhone` (`android/src/phone.rs`) is the JNI side; `Bridge.speech*` forward to `Speech.java`. `SpeechRules.java` holds the choices that need no Android classes (`SpeechRulesTest`).
- **The engine.** `Speech.begin` makes a `TextToSpeech`, waits for its init callback and then, on a thread of its own and outside the lock, picks the language and calls `synthesizeToFile` into the file Rust named. The engine is made outside the lock, because its init answer can arrive on the same thread before the constructor returns; a failure answer then ends the run as failed at once (`SpeechRules.stateForInit`). One message at a time; every run has a number, so a late answer of a cut off run is ignored. The engine is shut down after every message (`cancel`), and in `onDestroy`. The text is never logged: the log has the size of the file.
- **The language.** Only the app's language (`i18n::current()`). There is no fallback to the phone's language or the engine's default: a message must not be read in another voice without anyone saying so. A language counts when `isLanguageAvailable` and `setLanguage` answer 0 or more. `LANG_MISSING_DATA` (or `ERROR_NOT_INSTALLED_YET`) gives the no-voice-data page (`voice-phone-no-data`); any other answer gives `voice-phone-no-language`. Both say nothing was played.
- **The manifest.** `<queries>` names the `android.intent.action.TTS_SERVICE` action: since Android 11 an app sees only the apps it names, so without it `engine()` finds nothing and `TextToSpeech` cannot bind to an engine. `WAKE_LOCK` is for the locks below.
- **The sound.** Android's engines write 16 bit PCM in a WAVE file. The file server hands it out as `audio/wav` (`mime_for`), the same as the espeak voices on Linux, and the speaker plays WAV. On one real phone with a real speaker it played (one phone, one try, so no promise for every phone).
- **Where the file is.** The phone's `std::env::temp_dir()` is `/data/local/tmp`, which the app cannot write to. `android_main` points `TMPDIR` at `files/tmp` and clears what a killed run left there (`clear_temporary_leftovers`). The window makes one folder per message there, mode 0700, and removes it on every way out (`Scratch`).
- **The address the speaker fetches from** is the phone's address toward the speaker (`lan_ip_toward`: a UDP socket "connected" to the speaker's address, nothing sent), so it is the Wi-Fi address and not mobile data. The file server only answers the speaker's own address. Android 17's local network permission (asked at the first search) covers the incoming connection too; unverified.
- **Screen off and the background.** The window's process is not the player service's (`:player`), so the service keeps nothing alive for an announcement. Instead the run holds a partial wake lock and a Wi-Fi lock (`Speech.awake`, through the `Awake` guard in `ui/gui/announce.rs`, released when the put-back is done on every way out, and by a timer after 3 minutes whatever happens). `Speech.stop` (in `onDestroy`) only cuts a message off and releases no lock, so the wake lock stays until the guard drops. Turning the phone does not destroy the window (`configChanges`), and any other destroy ends the process after the put-back. Leaving the app does not stop the message. Closing the window does, through the window's usual put-back; a process that Android ends first leaves the note on disk, and the next start puts the speaker back (#80). On one real phone the message also played with the screen off (one phone, one try). Not promised for every phone: the process and the Wi-Fi may not stay up with the screen off for the length of a message on another one (the platform documents that the Wi-Fi lock, low latency from Android 14 where high performance is deprecated and replaced by it, only works with the screen on and the app in front, so with the screen off only the wake lock helps; a foreground service would be the next step if this fails).
- **The emulator test** (step 6e of `scripts/android-e2e.sh`): opens the page, and then follows what the image has. With no engine, the page says what to install and a tap sends the fake nothing. With an engine it types a message and taps say it. If the engine writes a file, the fake must be told an address on the phone ending in `speech.wav`, and must be back on its queue and playing afterwards; no volume change and no sound file left in `files/tmp`. If the engine has no voice data, the page says so and the fake is untouched. The fake is on the runner and cannot reach the emulator's network, so it never fetches the file: the run ends as "the speaker never asked", which is the put-back after a failure. The log line says which of the three ran. That the speaker really plays the sound, and in which voice, is for a phone.

Check on a phone (write pass or fail on [#307]). This plays out loud: say before you start.

1. Open More, then Say something. With a text to speech engine installed the say it button works once you type something. Switch the phone's engine off in Settings (or use a phone without one): the page says to install one and the button is dimmed.
2. Type a short message, pick this room, tap say it. The speaker pauses the music, says the message in the app's language, then the music comes back at the same place and volume.
3. Switch on own volume, give it a level and say again: the room goes to that level and returns to the old one.
4. Press stop while it speaks: the music is back at once.
5. Tap say it and turn the screen off straight away. Write down whether the message plays and the music comes back. Expect trouble on Android 14 and later.
6. Tap say it and press Home. The same.
7. Change the app's language to Dutch (More, Language) and say again: the voice speaks Dutch if the phone has it. With a voice that has no Dutch, or no data for it: the page says so, nothing plays, and the music is untouched.
8. `adb shell run-as nl.itsrene.tune.debug ls files/tmp` lists nothing after each run.

## Backup and restore on the phone ([#280])

More, under This app, has a Backup page: **Save a backup** and **Put a backup back**. The backup is the computer's (`domain/backup.rs`, `app/backup.rs`, `ui/backup.rs`); only the file picker is the phone's.

- **The port.** `PhoneFiles` (`src/app/phone_backup.rs`): begin a save (a suggested name and the text), begin an open, the state, and the text that was read. `AndroidPhone` (`android/src/phone.rs`) implements it over four static methods of `Bridge` (`backupBeginSave`, `backupBeginOpen`, `backupState`, `backupText`). Java is polled with a number, like Say: the numbers are `BackupRules` and `State::from_code`, and a test on each side holds them.
- **The picker.** `BackupPicker` starts `ACTION_CREATE_DOCUMENT` (request code 4) and `ACTION_OPEN_DOCUMENT` (5) from the window and gets the answer in `MainActivity.onActivityResult`. The system's picker needs no storage permission: the person picks the place and we get an address for that one file. Only `content://` addresses of other apps are used (`BackupRules.addressAllowed`; our own provider is refused, as for a shared file).
- **The file.** A read takes at most 1 MiB (`BackupRules.readCapped` never takes in more than one byte past it) and decodes strict UTF-8. Rust checks the size again and parses the text with the computer's parser (`read_picked`: empty, not a backup and too big each have a message). A save makes the whole text first (reading every room, nothing written), then Java writes it, reads it back and compares. A file that did not come out whole is deleted with `DocumentsContract.deleteDocument` and the page says nothing was saved. Rust says "Saved" only when Java says it is.
- **One request.** `BackupSlot` holds it: one at a time, numbered, a final answer is given once, and a late answer (the watchdog of 30 seconds, or a read that comes back after it) of an old request changes nothing.
- **The app is ended while the picker is open.** The activity is not recreated (`configChanges`), but Android may end the process. An answer then lands in a new process with no request: it is `LOST`, a created document is deleted (it is empty) and the page says nothing was saved or changed. A lost answer nobody asks for within two minutes is dropped. Rust treats "idle" while it waits the same way.
- **Restore and the background.** The question is only good for that stay on the Backup page (`question_is_good`: it compares `screen::returns()`). The restore registers with `app::leave` like a measurement: `MainActivity.onStop` calls `windowStopped`, the restore stops between rooms and puts back what it wrote (`Stopper::left`), and a restore that is killed leaves the per-room notes that the next start puts back. The `:player` process (the clock rules, the widget, the tile) reads settings from disk when it is called and takes the same per-room locks as the restore, so a rule that fires in a room the restore is writing is refused or waits. When the restore ends, the window calls `clock::rules_changed()`, so the next alarm is scheduled for the rules that were put back.
- **The emulator test** (step 6f of `scripts/android-e2e.sh`): opens the page, taps **put a backup back**, checks the system's picker is in front, presses Back and checks the page says nothing was changed and the fake was sent nothing. A full save and restore of a file is not driven: the picker's layout differs per image.

Check on a phone (write pass or fail on [#280]):

1. More, Backup, Save a backup: pick a folder, keep the name. The page says "Saved" with how many rooms, profiles and alarms. Open the file in a text editor: the first line is `sonostune-backup 1`. Copy it to a computer and run `sonostune restore <file>`: it shows the same list.
2. Save again to the same name: the phone asks whether to replace it or makes `sonostune-backup (1).txt`. Either way the page says "Saved".
3. Put a backup back: pick the file. The list shows what would change. Cancel: nothing changed. Back from the page: nothing changed.
4. Change the volume of a room, put the backup back, tap Put it back: the volume is back, and the page says what was done. The Sonos app agrees.
5. Make a backup on the computer (`sonostune backup`), move it to the phone, pick it: it works. A photo, an empty file and a file over 1 MiB each give their own message and change nothing.
6. Open the picker, then leave: press Home, wait, come back. Then swipe the app away while the picker is open and open it again: nothing happens and nothing was changed.
7. Open the list, press Home and come back: the list is gone and the page says so. Tap Put it back and press Home straight away: the restore stops and puts back what it wrote.
8. A measurement running (or an announcement, or automatic profiles on): Put a backup back is dimmed and says why.

[#280]: https://github.com/nijkampr/sonostune/issues/280

[#307]: https://github.com/nijkampr/sonostune/issues/307
[#311]: https://github.com/nijkampr/sonostune/issues/311

## Share to sonostune ([#41])

The share menu's entry is `ShareActivity`: no window, no Rust, no network. It hands the shared text or the content address (with the permission to read it) to `MainActivity` with `CLEAR_TOP | SINGLE_TOP`, so the one window of the process is reused, and closes. `MainActivity.shareArrived` reduces the intent with `ShareIntent` (a plain JVM class, tested in `ShareIntentTest`) and calls `Bridge.shared`. The Rust side (`src/app/incoming.rs`) checks it again, because any app can send anything, and keeps it in memory.

- Nothing plays on arrival. The window shows a line above the rooms, then a question that names the room (`src/ui/gui/incoming.rs`). Only a yes sends the play command.
- A file is opened after the yes: Rust calls `Bridge.openShared`, which gives a file descriptor, and reads it into memory (100 MB at most, checked with the size of the open file before anything is read) to serve it. No copy on disk.
- The window takes a send intent only from `ShareActivity`: it adds an extra with a random value made when the process starts, and `MainActivity` checks it (any app can start `MainActivity` with its own intent). Addresses of the app's own content providers are refused.
- Only `content://` addresses count for files. A `file://` path never does.
- The address is never logged (Java logs only the kind) and never in debug output.
- A start that Android brings back from the recent apps, or a window made again by the system, does not offer the share a second time.

[#41]: https://github.com/nijkampr/sonostune/issues/41

`MainActivity` is `singleTask`: any start of it, also an explicit one from another app, reaches the open window through `onNewIntent`. Without it the android-e2e run showed a second instance that hung loading the library (one event loop per process).
