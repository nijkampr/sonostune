# sonostune on Android: a spike

This folder is a test build, not an app you can use yet. It proves that the
window opens on an Android phone. Nothing else works so far.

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
- **Back is the system's for now.** The manifest turns the new Back callback off
  (`enableOnBackInvokedCallback="false"`). The real callback comes with [#82].
- Android 8 or newer (API 26), built for Android 16 (API 36). Phones
  (arm64-v8a) and the emulator (x86_64).
- The window draws with OpenGL ES (glow), not Vulkan. The desktop app keeps wgpu.

## What works, and what is unknown

- Works: the library builds and the APK is produced by the android-spike workflow.
- Not tried yet, so unknown: everything in the list below, on a real phone.
- Not built on purpose: finding speakers (needs the multicast lock, [#35]),
  a layout for a phone screen ([#34]), the microphone, picking files.
  Expect a short search, then a screen headed "no speaker yet" with a message
  under it and a box for a room name or address, in a desktop-shaped window.
- Not safe yet: swiping the app away skips the window's exit step (`on_exit`),
  which is where the speaker is put back after a change. Automatic profiles on
  Android need [#80] and [#82] before they are switched on.

[#34]: https://github.com/nijkampr/sonostune/issues/34
[#35]: https://github.com/nijkampr/sonostune/issues/35
[#80]: https://github.com/nijkampr/sonostune/issues/80
[#82]: https://github.com/nijkampr/sonostune/issues/82

## What to check on a phone

Each line is pass or fail. Write the result on [#33](https://github.com/nijkampr/sonostune/issues/33).

1. The window opens, searches for a moment, then shows "no speaker yet" with a message under it (the same text as in "What works").
2. Tapping the address box opens the keyboard. Digits, dots and backspace work.
3. Nothing is drawn under the status bar, the notch or the gesture bar, upright and sideways.
4. Back goes one screen back. With only one screen open, Back leaves the app.
5. Screen off for a minute, then on: the window draws and still reacts.
6. The phone's largest font size (Settings > Display > Font size and style, the exact name differs per phone): the text grows and nothing is cut off.
7. Ten minutes open and untouched: then check the app's battery use (Settings > Battery > Battery usage). It should be close to nothing, because the app does not keep redrawing.
8. Turn on TalkBack (Settings > Accessibility > TalkBack). It reads every control with its name and value, says a switch's new state after a tap, and can move a slider.
9. glow: works or not, and anything that looks wrong. Only glow is built; wgpu is a later comparison.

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
