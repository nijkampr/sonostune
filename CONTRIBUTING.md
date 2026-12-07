# Contributing to sonostune

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Reporting a problem

Open an [issue](https://github.com/nijkampr/sonostune/issues/new/choose) and pick **Something doesn't work**. The most useful things to include are which Sonos speaker you have, your computer, and the exact message you saw.

Found a security problem? Please report it privately instead, see [SECURITY.md](SECURITY.md).

## Sending a change

1. For anything bigger than a small fix, open an issue first so we can agree on the approach before you put time in.
2. Fork the repository, make your change on a branch, and open a pull request.
3. Before you send it:

```bash
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
```

CI runs both on Linux, macOS and Windows. Your first pull request needs a click from the maintainer before CI starts, so it can take a moment.

## How the code is laid out

The README's [For developers](README.md#for-developers) section explains the structure: the domain in the middle, use cases in `app`, the real world in `adapters`, and the window and command line in `ui`. New behaviour belongs in a use case with a test against the in-memory stand-ins in `src/app/fakes.rs`, or against the fake speaker in `tests/fake_device.rs`.

Two rules we don't bend:

- **Never leave someone's speaker changed.** Anything that changes the speaker to do its job (the measurement does) has to put it back on every way out, and has a test for each.
- **Hide what the speaker doesn't have.** No sub, no sub slider.

## Writing

Messages, help text and docs are written plainly, for someone who isn't technical: short sentences, no jargon without an explanation, and an error always says what to do next.

## Licence

By contributing you agree that your contribution is released under the [MIT licence](LICENSE).
