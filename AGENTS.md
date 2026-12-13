# sonostune

A Sonos client in Rust: a command line and a window (egui) for speaker settings, playing files from this computer, and measuring what Trueplay changed. The README explains it for users; this file is for working on the code.

## Layout

Ports and adapters. Dependencies point inwards only.

- `src/domain`: pure logic and maths, no I/O. Settings, players, the measurement maths (Welch, bands, the confidence interval).
- `src/app`: use cases (`connect`, `control`, `play`, `measure`), the ports in `ports.rs`, and in-memory stand-ins in `fakes.rs`.
- `src/adapters`: the real world. UPnP in `upnp/`, the settings folder (`store.rs`), the file server, the microphone (`mic.rs`), the clock and time zone (`clock.rs`), the terminal's colours (`console.rs`), song tags, web links and album art.
- `android/`: the Android test build (a Cargo workspace member next to the main crate: Rust core as a library, Java app in `android/app`). Not part of the default build; `android/README.md` says how to build and check it.
- `src/ui`: `cli.rs` and `cli/` (clap in `cli/args.rs`, the grouped `--help` in `cli/help.rs`, the commands in groups so no one function builds the whole list; one module per area), `json.rs` (the `--json` output: small serde structs, the field names are a documented contract), `gui/` (egui) and `spectrum.rs` (the terminal spectrum). No logic here beyond showing things and calling use cases.

Features: `gui`, `measure` and `tags` are on by default, `spectrum` is optional (it needs `tags`). Code behind a feature must build with that feature off.

The oldest Rust version we build on is the `rust-version` in `Cargo.toml`; don't use newer language or library features without raising it.

## Checks before you call it done

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
```

CI also builds every feature combination on Linux, so a missing `#[cfg(feature = ...)]` shows up there.

## Working with agents

`.claude/handoff.md` says how a multi-PR run is organised (GitHub issues as the tracker, the gitignored `PROGRESS.md` as the ledger, the comment rhythm, review and merge). `.claude/builder-rules.md` is for the agents that build, `.claude/ci-green.sh` and `.claude/gate.sh` check a PR on the `ci-ok` check. The reviewer roles are in `docs/personas/`. This file wins where they differ.

## Rules

- **Never leave someone's speaker changed.** Anything that changes the speaker to do its job puts it back on every way out: finished, stopped, failed, panicked. Each way out has a test. See `app/measure.rs`.
- **Never read, log or store account tokens from the speaker, and never write a raw notice to disk or into debug output.** A notice (the speaker's GENA message) can carry more than the one thing we want. Read the fields we need, keep those, and keep at most the names of the rest. Notice text stays in memory and is dropped. `tuning save` stores only the `RoomCalibration*` values and the names of the other elements.
- **Hide what the speaker doesn't have.** No sub, no sub slider. No TV input, no TV option.
- **New behaviour lives in a use case** and is tested against `app/fakes.rs` or the fake speaker in `tests/fake_device.rs`, not against a real speaker.
- **Tests never reach the network.** A test that runs the program sets `SONOSTUNE_NO_NETWORK=1` (see `tests/json_cli.rs`): every search, speaker call, notice subscription, web link and album art then refuses at once (the same refusal the demo uses, `demo::refuse()`). A new place that opens a connection to another device asks `demo::refuse()` first. Tests that talk to a fake speaker on localhost use the library, not the program.
- **Don't make noise on a real speaker** (measuring, `play`, `say`) without the person's say-so.
- **Messages are for people who aren't technical:** short sentences, no jargon without an explanation, and an error always says what to do next.
- **Docs and messages:** no em or en dashes, no marketing words. Plain and direct.
- **No rustfmt.** The code isn't formatted with it and uses long lines on purpose. Don't run `cargo fmt`; it rewrites every file.
- **Commit messages, tags and pull requests:** no session links or `Claude-Session:` lines.

## Messages and languages

Every text a person reads comes from `i18n/en/sonostune.ftl` (Fluent, built into the program, debug builds too) through `msg!("id", name = value)` from `src/i18n.rs`. One language per process, chosen once at start by `i18n::init`: `SONOSTUNE_LANGUAGE` wins, then the choice kept in the settings folder (`language.txt`, set in the window), then the computer's own language, then English. The Android app passes the phone's language to `i18n::init_with` (`App.onCreate` calls `Bridge.language` first in every process, the window's and the service's); the window's saved choice still comes first. A language is a folder under `i18n/`: English and Dutch (`i18n/nl/sonostune.ftl`). Converted: the window (`ui/gui`, ids start with `window-`), the use cases in `src/app`, the adapters, the domain texts and the command line's own sentences in `ui/cli.rs` (the clap help stays English). `ui/json.rs::split_advice` is the one place that reads translated text: it only cuts a message from its advice for `--json` (at the marks in `i18n::SPACED_ENDS` and `UNSPACED_ENDS`, the same ones `i18n::sentence` uses) and never decides behaviour from it. A reason that ends a longer message is passed whole (`{ $why }`), never trimmed in Rust; `i18n::sentence` adds a full stop where a text has none. Lists use `list_comma`, `list_and` and `list_or`. In the window, text the program builds (a title, a count, a time) is a message too, and an enum shown as a word (a setting, a source) is matched in the window to its own message, never shown through its command-line word.

- **A message is whole sentences with named values.** No sentence glued from parts, no word or phrase that changes by case or number made in code, no plural made by adding an "s": use a Fluent plural (see `recover-age-minutes`). Whole messages may follow each other (joined with a space); fragments may not be put inside a sentence.
- **Domain code makes its own text with `msg!` in the function that builds the text.** `src/i18n.rs` is crate-level and reads nothing from disk when a message is made, so the domain stays pure. One rule, not two: domain code never returns a typed value for the caller to turn into text, and never decides from a message. A name or word the program also uses as a command, a rule line or a JSON value (`Setting::key`, `Trigger::word`, `Speech::word`) stays fixed and English; the same thing for a person is a message (`Setting::name`, `Source::word`), picked with a fixed key (`Source::key`) as the selector.
- **Lists are messages too.** A list of items joined by a comma or "and" goes through `i18n::list_comma` and `i18n::list_and` (their separators are messages `list-comma`, `list-and-two`, `list-and-last`), and each item is a message of its own. Never `join(", ")` text a person reads.
- **The program decides by type, never by words.** No `starts_with`, `contains` or `==` on a message to find out what happened. Use a variant, a flag or an error type (`Looked::Stuck`, `Told::Stuck`, `Unreachable`, `NotASpeaker`). A translation must never change what the program does.
- **Commands, flags, file names and `error.code` values are never translated.** Build them in Rust and pass them in as a value (`{ $command }`). Fluent's invisible direction marks are off, so a pasted command still matches; a test checks the `recover --forget` hint.
- **Fluent selector keys are fixed keys, not words.** When a message changes with a value (on or off), the program passes a key such as `is-on` (see `on_off` in `app/recover.rs`), never an English word, and a comment above the message tells translators to keep the keys. Every message whose value is not obvious has a `#` comment saying what it holds.
- **`--json`: `error.code` is fixed, `error.message` follows the language** (it is for a person, the code is for a program).
- **Command-line help (clap) stays English.**
- The `.ftl` file follows the writing rules above: no dashes, plain words, an error says what to do next. A new message goes in `i18n/en/sonostune.ftl` and in `i18n_test/xx/sonostune.ftl` (the made-up test language; a test checks both have the same messages). Test a converted use case in the made-up language with `i18n::tests::in_language("xx", || ...)` (per thread, so other tests stay English); `src/app/language_tests.rs` has one test per use case, and a test checks that every message in `xx` is marked. **A new message goes in `nl` too, with the same id and in the same order as in `en`** (and in `xx`): a test fails when `en` has a message `nl` lacks, or when a Dutch message fills in different `{ $values }`, selects on different keys or refers to different messages than the English one. Write natural Dutch, "je" and not "u", the same plain style, and no em or en dashes in it either (a test checks); commands, options, file names, placeables and selector keys stay exactly as in English. A person who speaks Dutch reads the file before a release. Add a new language by adding `i18n/<code>/sonostune.ftl` and its name to `i18n::name_of`. Tests that start the program set `SONOSTUNE_LANGUAGE=en`, because the computer's language would otherwise decide.

## Releases

**Changelog rule:** a PR that changes something people can see adds its bullet under `## Unreleased` at the top of `CHANGELOG.md`. The release PR renames that heading to `## X.Y.Z (date)` and bumps `Cargo.toml`. The release also stops when the tag is not on main. The checks only look at the `Cargo.toml` version's heading, so an `Unreleased` section is ignored by the release checks.

Pushing a tag `vX.Y.Z` (matching `version` in `Cargo.toml`) makes `.github/workflows/release.yml` build a universal Mac app, a Windows zip and a Linux tarball and publish the release. The notes are the `## X.Y.Z` section of `CHANGELOG.md`; the workflow fails if the tag and `Cargo.toml` disagree or the section is empty. The Mac app is ad-hoc signed only; the README tells users how to open it.

To release:

1. Everything for the release is merged, and main is green, including the macOS run.
2. Open a release PR with the version bump in `Cargo.toml` and `Cargo.lock`, a new `CHANGELOG.md` section written for people who use sonostune (not a commit list), and `docs/roadmap.md` brought up to date. CI fails if the changelog has no section for the version. `scripts/changelog-section.sh <version>` prints that section; CI, the release check and the release notes all use it.
3. Get the review and green CI.
4. Merge the PR.
5. Tag `vX.Y.Z` on that merge commit and push the tag.
6. Watch the release workflow until it finishes.
7. Check the release has the Mac zip, the Windows zip, the Linux tarball and `SHA256SUMS.txt`, that the notes are the changelog section, and that `gh attestation verify <file> --repo nijkampr/sonostune` passes.
8. Post on the issues that shipped, and close them with a resolution comment.
