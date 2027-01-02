# sonostune

A Sonos client in Rust: a command line and a window (egui) for speaker settings, playing files from this computer, and measuring what Trueplay changed. The README explains it for users; this file is for working on the code.

## Layout

Ports and adapters. Dependencies point inwards only.

- `src/domain`: pure logic and maths, no I/O. Settings, players, the measurement maths (Welch, bands, the confidence interval).
- `src/app`: use cases (`connect`, `control`, `play`, `measure`), the ports in `ports.rs`, and in-memory stand-ins in `fakes.rs`.
- `src/adapters`: the real world. UPnP in `upnp/`, the settings folder (`store.rs`), the file server, the microphone (`mic.rs`), the clock and time zone (`clock.rs`), the terminal's colours (`console.rs`), song tags, web links and album art.
- `android/`: the Android test build (a Cargo workspace member next to the main crate: Rust core as a library, Java app in `android/app`). Not part of the default build; `android/README.md` says how to build and check it.
- `src/ui`: `tray.rs` (the small remote's icon: it draws the menu that `app/tray.rs` makes and passes the clicks back; all speaker work runs on a thread of its own), `cli.rs` and `cli/` (clap in `cli/args.rs`, the grouped `--help` in `cli/help.rs`, the commands in groups so no one function builds the whole list; one module per area), `json.rs` (the `--json` output: small serde structs, the field names are a documented contract), `gui/` (egui) and `spectrum.rs` (the terminal spectrum). No logic here beyond showing things and calling use cases.

Features: `gui`, `measure`, `tags` and `tray` (`sonostune tray`, the menu bar and tray icon; not built for Android) are on by default, `spectrum` is optional (it needs `tags`). Code behind a feature must build with that feature off.

The oldest Rust version we build on is the `rust-version` in `Cargo.toml`; don't use newer language or library features without raising it.

## Checks before you call it done

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
```

CI also builds every feature combination on Linux, so a missing `#[cfg(feature = ...)]` shows up there.

## Working with agents

`.claude/handoff.md` says how a multi-PR run is organised (GitHub issues as the tracker, the gitignored `PROGRESS.md` as the ledger, the comment rhythm, review and merge). `.claude/builder-rules.md` is for the agents that build, `.claude/ci-green.sh` and `.claude/gate.sh` check a PR on the `ci-ok` check (named in `.claude/gate.conf`); `gate.sh` also wants the `approved` label, which the coordinator puts on after the review passed on the current head. The reviewer roles are in `docs/personas/`. This file wins where they differ.

## Rules

- **Never leave someone's speaker changed.** Anything that changes the speaker to do its job puts it back on every way out: finished, stopped, failed, panicked. Each way out has a test. See `app/measure.rs`.
- **Never read, log or store account tokens from the speaker, and never write a raw notice to disk or into debug output.** A notice (the speaker's GENA message) can carry more than the one thing we want. Read the fields we need, keep those, and keep at most the names of the rest. Notice text stays in memory and is dropped. `tuning save` stores only the `RoomCalibration*` values and the names of the other elements. `tuning watch` keeps the values of exactly seven names, a list and not a prefix: `RoomCalibrationID`, `RoomCalibrationCoefficients`, `RoomCalibrationCalibrationMode`, `RoomCalibrationEnabled`, `RoomCalibrationAvailable`, and the two flags `SonarEnabled` and `SonarCalibrationAvailable` (Sonar is the speaker's own word for Trueplay). Any other name that starts with `Sonar` or `RoomCalibration` keeps its name and the length of its value, not the value, and is pointed out in the summary. It also reads (GET only) the names of the actions in a speaker's sound service description that hold "Calibration" or "Sonar", names only. It never shows or saves a speaker address.
- **Our own tuning is written only by `tuning send` and `tuning remove`.** They are the only calls that write over port 1443 (`ApplySpectralTuning`, `ClearAllTunings`, in `adapters/upnp/tuning_line.rs`), and only after everything was checked and the person said yes (or `--yes`). Each way out of a send puts the speakers right (see `app/own_tuning.rs`). The record per room (`own-tunings` in the settings folder) holds our own filters and the calibration ID we sent, and never anything read from a speaker's notice. The calibration ID holds the main speaker's unit id, so it and the file name are never shown or put in `--json`.
- **Hide what the speaker doesn't have.** No sub, no sub slider. No TV input, no TV option.
- **New behaviour lives in a use case** and is tested against `app/fakes.rs` or the fake speaker in `tests/fake_device.rs`, not against a real speaker.
- **Tests never reach the network.** A test that runs the program sets `SONOSTUNE_NO_NETWORK=1` (see `tests/json_cli.rs`): every search, speaker call, notice subscription, web link and album art then refuses at once (the same refusal the demo uses, `demo::refuse()`). A new place that opens a connection to another device asks `demo::refuse()` first. Tests that talk to a fake speaker on localhost use the library, not the program.
- **Don't make noise on a real speaker** (measuring, `play`, `say`) without the person's say-so.
- **Messages are for people who aren't technical:** short sentences, no jargon without an explanation, and an error always says what to do next.
- **Docs and messages:** no em or en dashes, no marketing words. Plain and direct.
- **No rustfmt.** The code isn't formatted with it and uses long lines on purpose. Don't run `cargo fmt`; it rewrites every file.
- **Commit messages, tags and pull requests:** no session links or `Claude-Session:` lines.

## Messages and languages

Every text a person reads is a message in `i18n/en/sonostune.ftl`, made with `msg!("id", name = value)` from `src/i18n.rs`. Full rules, how the language is chosen and how to test a converted use case: `docs/messages-and-languages.md`. Read it before you add or change a message or touch `src/i18n.rs`, `src/ui/json.rs` or a `.ftl` file. The short form:

- **A new message goes in three files**, with the same id and in the same order: `i18n/en/sonostune.ftl`, `i18n/nl/sonostune.ftl` and `i18n_test/xx/sonostune.ftl` (the made-up test language). Tests fail when one lacks a message or fills in different `{ $values }`, selector keys or references. Dutch uses "je", the same plain style, and no em or en dashes.
- **A message is whole sentences with named values.** No sentence glued from parts, no plural made by adding an "s" (use a Fluent plural), no `join(", ")` of text a person reads (use `i18n::list_comma` and `i18n::list_and`).
- **The program decides by type, never by words.** No `starts_with`, `contains` or `==` on a message. A translation must never change what the program does.
- **Commands, flags, file names and `error.code` values are never translated.** Pass them in as a value (`{ $command }`).
- **Selector keys are fixed keys, not words** (`is-on`, not "on"). A message whose value is not obvious has a `#` comment saying what it holds.
- **Domain code makes its own text with `msg!`** in the function that builds it. It never returns a typed value for the caller to turn into text.
- **Command-line help (clap) stays English.** `--json` `error.message` follows the language.
- Tests that start the program set `SONOSTUNE_LANGUAGE=en`.

## Releases

**Changelog rule:** a PR that changes something people can see adds its bullet under `## Unreleased` at the top of `CHANGELOG.md`. The release PR renames that heading to `## X.Y.Z (date)` and bumps `Cargo.toml`. The release also stops when the tag is not on main. The checks only look at the `Cargo.toml` version's heading, so an `Unreleased` section is ignored by the release checks.

The steps, and what the release workflow checks, are in `docs/releasing.md`. Read it when you cut a release.
