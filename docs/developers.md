# For developers

## How it's built

<p align="center"><img src="architecture.svg" alt="Ports and adapters: the window and command line call the use cases in app; the domain sits inside; the speaker, settings folder, file server and microphone plug into the app's ports" width="880"></p>

The code follows ports and adapters:

```text
src/
  domain/      the settings catalogue, profiles, a speaker's state and hardware,
               choosing a room, the measurement maths. No network, no files.
  app/         the use cases: connect, change, undo, profiles, play, measure.
               Written against the ports in app/ports.rs.
  adapters/    the real world behind those ports: UPnP to the speaker, the
               settings folder, the file server, the microphone.
  ui/          the command line and the window. Both call the same use cases.
```

We borrow the domain-driven design vocabulary where it fits: value objects for settings, values and states, and use cases as application services. We leave out what a device client doesn't need, such as aggregates, repositories and domain events.

The speaker side is plain `std`: SSDP to find speakers, SOAP over HTTP on port 1400 to talk to them, no async runtime and no XML library.

## Build options

| Feature | What it adds | On by default |
|---|---|---|
| `gui` | the window | yes |
| `measure` | `sonostune measure` and the measure section in the window | yes |
| `tags` | song titles, artists and lengths from the files, for the speaker's queue (without it the Sonos app shows file names) | yes |
| `tray` | `sonostune tray`, the small remote in the menu bar and the tray (not built for Android) | yes |
| `spectrum` | `sonostune spectrum <file>`, a scrolling spectrum in the terminal (shows the first 13 seconds or so of the file) | no |

`cargo install --path . --no-default-features` gives a command-line-only build with no window or audio libraries.

## Releases

A release is a tag `vX.Y.Z` on a commit that is on `main`. The version in `Cargo.toml` must be `X.Y.Z`, and `CHANGELOG.md` must have a `## X.Y.Z` section: the release stops before it builds anything if the tag and the version differ, if the section is missing or empty, or if the tag is not on `main`. Then `.github/workflows/release.yml` builds the Mac app (one app for both kinds of Mac, signed only ad hoc), the Windows zip and the Linux tarball (both carry the README and the `docs` folder, so its links and pictures work), and publishes them with `SHA256SUMS.txt`, a signed proof of where they were built, and the changelog section as the release notes. Once `android/signing-certificate.txt` holds a fingerprint it also builds, signs and checks an Android APK (`docs/android-release.md`). `docs/releasing.md` has the steps. `docs/packages.md` covers the prepared (not yet published) Homebrew and winget packages.

## Testing

```bash
cargo test --all-features
```

- **The use cases** run against in-memory stand-ins for the speaker, the microphone and the settings folder. That covers undo, profiles, hidden hardware, picking a room, and every way a measurement can end: finished, stopped halfway, failed halfway, a crash inside, a silent microphone. Each one has to leave the speaker the way it found it.
- **A fake Sonos speaker** (`tests/fake_device.rs`) runs on your own computer and speaks enough UPnP to stand in for a real one. It sends half its answers chunked and can be told to fail a single call, or to act like a speaker with its UPnP switch off (403 with nothing in it for every control call and subscription, while the description still answers). It checks that a missing setting is hidden, that a setting that fails to read fails the whole read (so undo never writes a value it never read), and that nonsense from the speaker is refused instead of read as 0.
- **The file server** (`tests/streamer.rs`) over real sockets: never chunked, exact byte ranges, the right errors for other paths and methods, and the port freed when it stops.

None of the tests touch a real speaker or your real settings folder.

**Messages.** Every text a person reads is a message in `i18n/en/sonostune.ftl`. A new message goes in three files, with the same id and in the same order: `i18n/en/sonostune.ftl`, `i18n/nl/sonostune.ftl` (Dutch, written with "je", the same plain style) and `i18n_test/xx/sonostune.ftl` (the made-up test language, each message marked `xx:`). The messages follow the writing rules: no em or en dashes, plain words, and an error says what to do next. A test fails when a file lacks a message or fills in different values, and a test checks that no message in `en` or `nl` has a dash. Commands, options and file names stay English.

The pictures in `docs/` are drawn with the bundled fonts turned into outlines, so they look the same everywhere.

## The app icon

The drawing is `assets/icon/icon.svg`, with `assets/icon/icon-small.svg` for sizes up to 32 pixels: the same five bars, wider, on a grid of whole pixels, so they stay sharp. The colours are the window's (`INK`, `PAPER`, `ACCENT` in `src/ui/gui/theme.rs`), and a test checks that. After you change a drawing, run `scripts/make-icons.sh` (it needs ImageMagick, `iconutil` and Chrome) and check in what it writes: the Windows icon, the Mac icon, the window's pictures, the Android drawables and the notification icon. A build needs none of those tools.

- **Mac:** `packaging/macos/sonostune.icns`, with the margin macOS expects. The release workflow copies it into the app, and `CFBundleIconFile` in `Info.plist` names it. The window hands the Dock the same picture, because eframe would otherwise replace the app's icon with its own.
- **Windows:** `assets/icon/sonostune.ico`. `build.rs` turns it into a resource file (`build_support/icon_res.rs`, no extra crate) and the MSVC linker puts it in the program. The window sets the title bar and task bar icon at run time.
- **Linux:** `packaging/linux/sonostune.desktop` and the 256 pixel picture go in the tarball.
- **Android:** an adaptive icon (`res/mipmap-anydpi/ic_launcher.xml`), with a one-colour layer for themed icons. The bars stay inside the 66 dp safe circle. The notification uses the bars too (`ic_notification`). `ic_tile` is still the tile and shortcut icon.
