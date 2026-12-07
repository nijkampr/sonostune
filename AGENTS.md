# sonostune

A Sonos client in Rust: a command line and a window (egui) for speaker settings, playing files from this computer, and measuring what Trueplay changed. The README explains it for users; this file is for working on the code.

## Layout

Ports and adapters. Dependencies point inwards only.

- `src/domain`: pure logic and maths, no I/O. Settings, players, the measurement maths (Welch, bands, the confidence interval).
- `src/app`: use cases (`connect`, `control`, `play`, `measure`), the ports in `ports.rs`, and in-memory stand-ins in `fakes.rs`.
- `src/adapters`: the real world. UPnP in `upnp/`, the settings folder (`store.rs`), the file server, the microphone.
- `src/ui`: `cli.rs` (clap) and `gui/` (egui). No logic here beyond showing things and calling use cases.

Features: `gui` and `measure` are on by default, `spectrum` is optional. Code behind a feature must build with that feature off.

## Checks before you call it done

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
```

CI also builds every feature combination on Linux, so a missing `#[cfg(feature = ...)]` shows up there.

## Rules

- **Never leave someone's speaker changed.** Anything that changes the speaker to do its job puts it back on every way out: finished, stopped, failed, panicked. Each way out has a test. See `app/measure.rs`.
- **Hide what the speaker doesn't have.** No sub, no sub slider. No TV input, no TV option.
- **New behaviour lives in a use case** and is tested against `app/fakes.rs` or the fake speaker in `tests/fake_device.rs`, not against a real speaker.
- **Don't make noise on a real speaker** (measuring, `play`, `say`) without the person's say-so.
- **Messages are for people who aren't technical:** short sentences, no jargon without an explanation, and an error always says what to do next.
- **Docs and messages:** no em or en dashes, no marketing words. Plain and direct.
- **No rustfmt.** The code isn't formatted with it and uses long lines on purpose. Don't run `cargo fmt`; it rewrites every file.
- **Commit messages, tags and pull requests:** no session links or `Claude-Session:` lines.

## Releases

Push a tag `vX.Y.Z` (matching `version` in `Cargo.toml`). `.github/workflows/release.yml` builds a universal Mac app, a Windows zip and a Linux tarball and publishes the release. The Mac app is ad-hoc signed only; the README tells users how to open it.
