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
- **Package id `io.github.nijkampr.sonostune` is provisional.** An id is
  permanent once people install the app, so it is not final until the owner
  says so.
- Android 8 or newer (API 26), built for Android 16 (API 36). Phones
  (arm64-v8a) and the emulator (x86_64).
- The window draws with OpenGL ES (glow), not Vulkan. The desktop app keeps wgpu.

## What works, and what is unknown

- Works: the library builds and the APK is produced. [This run of the android-spike workflow](https://github.com/nijkampr/sonostune/actions/runs/47890417118) was green and made one. It built commit `c72c5cd`.
- Not tried yet, so unknown: whether the window opens on a real phone, whether
  glow or wgpu is better there, and what TalkBack (the screen reader) reads.
- Not built on purpose: finding speakers (needs the multicast lock, [#35]),
  a layout for a phone screen ([#34]), the microphone, picking files.
  Expect "no speaker found" or a desktop-shaped window.

[#34]: https://github.com/nijkampr/sonostune/issues/34
[#35]: https://github.com/nijkampr/sonostune/issues/35

## Get the APK

1. On GitHub, open the Actions tab, pick **android-spike** and press **Run workflow**.
   You need write access to the repository for that.
2. When it is green, open the run and download `sonostune-debug-apk`. You need to be
   logged in to GitHub for that, and the download is deleted after 14 days. Unzip it.
3. Copy `app-debug.apk` to the phone and open it, or from a computer with the
   phone plugged in and USB debugging on: `adb install app-debug.apk`.
   Android asks you to allow installing from that source first, and Play Protect
   or an "unknown app" warning will probably show up, because the APK is not from a
   store. That is expected for a debug build.

The APK is signed with a throwaway debug key that changes with each build. To
install a newer build, uninstall the old one first.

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
