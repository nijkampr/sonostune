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
- **Commit messages, tags and pull requests:** no session links or `Claude-Session:` lines.

## Pull requests

Every change goes through a pull request, including the maintainer's own work done with Claude.

1. **Review, without context.** Before merging, every PR gets an independent review from a fresh reviewer that never saw the session that wrote it: it reads only the diff, this file and the issue. In René's setup that is the `reviewer` agent, a new one per round, never continued. Review through three lenses, each with its own verdict:
   - **Rust and architecture:** layering, error handling, tests that can actually fail, feature flags.
   - **Safety and sound:** the speaker always put back, the file server and network input, the measurement maths.
   - **First-time user:** messages, README and help text, from someone who isn't technical.
2. **Fix, then review again** with a new reviewer until all three pass.
3. **Merge when CI is green** on all three systems and the review passed. Merging is allowed then; don't wait for a separate go. Never merge on red or pending CI, and never bypass the checks.

## Releases

Push a tag `vX.Y.Z` (matching `version` in `Cargo.toml`). `.github/workflows/release.yml` builds a universal Mac app, a Windows zip and a Linux tarball and publishes the release. The Mac app is ad-hoc signed only; the README tells users how to open it.
