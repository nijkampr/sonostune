# Builder rules: sonostune

Read `AGENTS.md` first. It is the rulebook and wins over this file. The base branch is `main`. Worktrees go in `<repo>-worktrees/` next to the repo (`<repo>` is your checkout of this repo), one per issue.

The main checkout `<repo>` stays on whatever the owner has open; touch it only for `git worktree add`.

## Setup
- `git -C <repo> fetch -q origin && git -C <repo> worktree add <repo>-worktrees/i<issue> -b <slug>-<issue> origin/main`, for example the branch `scaffold-239`.
- Read the issue first (`gh issue view <issue>`): its list is the bar. Check git log and the code, it may be partly done.
- The coordinator owns the issue comments (start, `PR open`, resolution). Do not post them yourself unless the coordinator asks.

## Build
- Tests first. Negative paths and boundaries. No test that cannot fail.
- New behaviour lives in a use case and is tested against `app/fakes.rs` or the fake speaker in `tests/fake_device.rs`. Tests never reach the network and never touch a real speaker.
- Every text a person reads goes through `msg!` with the same id in `i18n/en`, `i18n/nl` and `i18n_test/xx`. See "Messages and languages" in `AGENTS.md` for the short form and `docs/messages-and-languages.md` for the full rules.
- No `cargo fmt` (it rewrites every file). No em or en dashes in docs, messages or Dutch text. No marketing words.
- Same PR: a bullet under `## Unreleased` in `CHANGELOG.md` when people can see the change, and the affected docs.
- Stage explicit files only, never `git add -A` or `git add .`.

## Commits
- Commit `<what and why>` in plain words. No attribution lines in commits, tags or PR bodies: no `Co-Authored-By` trailer for Claude and no "Generated with" line.
- Never a `Claude-Session:` line or a session link, in commits, tags or PR bodies.
- Never `--no-verify`.

## Before push
Run all of it, redirect the output to a file and read the tail:
- `cargo test --all-features`
- `cargo clippy --all-features --all-targets -- -D warnings`
- CI also runs `cargo test --no-default-features` and clippy for every feature combination (`--no-default-features`, then `--features measure`, `gui`, `tags`, `spectrum` alone, then the defaults). If you touched code behind a feature, run the ones it touches.
- A bash script you touched: `bash -n <file>`.

## PR
- `gh pr create --base main`. Write the body to a file first and fill in every section of `.github/pull_request_template.md` (what changes and why, how you tested it, the real-speaker line). Say what the PR does, how it was tested, and a short note for the reviewer.
- Put `Closes #<issue>` in the body when the PR fixes an issue.
- Do not comment on the issue. The coordinator posts `PR open: #N. In review now.` from your report.

## Stop line
- Stop at "pushed, PR open, local checks green". Report: PR number, head SHA, test count, anything unfinished.
- After two review rounds in a row that end in "fix needed", the coordinator hands the next fix to a fresh builder, briefed from `PROGRESS.md` and the review findings, because the first builder's context is large by then. If that is you, start from those two, not from the earlier builder's history.
- The coordinator decides when the review starts. A fix after a review or a red CI is a new head: push it and report the new SHA.
- Never add or remove the `approved` label on a PR. Only the coordinator does: builders and reviewers use the same `gh` login, so the gate cannot tell who set it.
- Never poll CI (no `gh pr checks --watch`, no `gh run watch`), never merge, never `--admin`, never push to `main`. The coordinator waits for CI and merges.
- If a push is rejected, retry once normally, then stop and report the error.
- Stop only processes you started, by PID.
- A product question, or an action that cannot be undone: report it to the coordinator and stop. Leave `PROGRESS.md` alone, the coordinator keeps it.
- Return conclusions and file:line pointers, not file dumps.
