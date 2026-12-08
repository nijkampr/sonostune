# sonostune

A Sonos client in Rust: a command line and a window (egui) for speaker settings, playing files from this computer, and measuring what Trueplay changed. The README explains it for users; this file is for working on the code.

## Layout

Ports and adapters. Dependencies point inwards only.

- `src/domain`: pure logic and maths, no I/O. Settings, players, the measurement maths (Welch, bands, the confidence interval).
- `src/app`: use cases (`connect`, `control`, `play`, `measure`), the ports in `ports.rs`, and in-memory stand-ins in `fakes.rs`.
- `src/adapters`: the real world. UPnP in `upnp/`, the settings folder (`store.rs`), the file server, the microphone (`mic.rs`), the clock and time zone (`clock.rs`), the terminal's colours (`console.rs`), song tags, web links and album art.
- `src/ui`: `cli.rs` (clap), `json.rs` (the `--json` output: small serde structs, the field names are a documented contract), `gui/` (egui) and `spectrum.rs` (the terminal spectrum). No logic here beyond showing things and calling use cases.

Features: `gui`, `measure` and `tags` are on by default, `spectrum` is optional (it needs `tags`). Code behind a feature must build with that feature off.

The oldest Rust version we build on is the `rust-version` in `Cargo.toml`; don't use newer language or library features without raising it.

## Checks before you call it done

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
```

CI also builds every feature combination on Linux, so a missing `#[cfg(feature = ...)]` shows up there.

## Rules

- **Never leave someone's speaker changed.** Anything that changes the speaker to do its job puts it back on every way out: finished, stopped, failed, panicked. Each way out has a test. See `app/measure.rs`.
- **Never read, log or store account tokens from the speaker, and never write a raw notice to disk or into debug output.** A notice (the speaker's GENA message) can carry more than the one thing we want. Read the fields we need, keep those, and keep at most the names of the rest. Notice text stays in memory and is dropped. `tuning save` stores only the `RoomCalibration*` values and the names of the other elements.
- **Hide what the speaker doesn't have.** No sub, no sub slider. No TV input, no TV option.
- **New behaviour lives in a use case** and is tested against `app/fakes.rs` or the fake speaker in `tests/fake_device.rs`, not against a real speaker.
- **Don't make noise on a real speaker** (measuring, `play`, `say`) without the person's say-so.
- **Messages are for people who aren't technical:** short sentences, no jargon without an explanation, and an error always says what to do next.
- **Docs and messages:** no em or en dashes, no marketing words. Plain and direct.
- **No rustfmt.** The code isn't formatted with it and uses long lines on purpose. Don't run `cargo fmt`; it rewrites every file.
- **Commit messages, tags and pull requests:** no session links or `Claude-Session:` lines.

## Releases

**Changelog rule:** a PR that changes something people can see adds its bullet under `## Unreleased` at the top of `CHANGELOG.md`. The release PR renames that heading to `## X.Y.Z (date)` and bumps `Cargo.toml`. The release also stops when the tag is not on main. The checks only look at the `Cargo.toml` version's heading, so an `Unreleased` section is ignored by the release checks.

Pushing a tag `vX.Y.Z` (matching `version` in `Cargo.toml`) makes `.github/workflows/release.yml` build a universal Mac app, a Windows zip and a Linux tarball and publish the release. The notes are the `## X.Y.Z` section of `CHANGELOG.md`; the workflow fails if the tag and `Cargo.toml` disagree or the section is empty. The Mac app is ad-hoc signed only; the README tells users how to open it.

To release:

1. Everything for the release is merged, and main is green, including the macOS run.
2. Open a release PR with the version bump in `Cargo.toml` and `Cargo.lock`, a new `CHANGELOG.md` section written for people who use sonostune (not a commit list), and the README roadmap brought up to date. CI fails if the changelog has no section for the version. `scripts/changelog-section.sh <version>` prints that section; CI, the release check and the release notes all use it.
3. Get the review and green CI.
4. Merge the PR.
5. Tag `vX.Y.Z` on that merge commit and push the tag.
6. Watch the release workflow until it finishes.
7. Check the release has the Mac zip, the Windows zip, the Linux tarball and `SHA256SUMS.txt`, that the notes are the changelog section, and that `gh attestation verify <file> --repo nijkampr/sonostune` passes.
8. Post on the issues that shipped, and close them with a resolution comment.
