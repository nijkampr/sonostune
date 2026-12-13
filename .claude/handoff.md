# Handoff: sonostune runs

Coordinator = your main Claude Code session. Builders are `implementer` agents, each in its own worktree (a second checkout made with `git worktree add`) so they do not collide.

Kickoff: `Read .claude/handoff.md and execute it. Start now.` Name the issues to work in the same message. Without a list, run `gh issue list --state open` and ask the owner which ones.

Rules of the repo are in `AGENTS.md`, and the owner's own notes in `CLAUDE.local.md` (not in git). They win over anything here. This file only says how a multi-PR run is organised.

## Where the work is tracked

- **GitHub issues are the tracker.** Anything other people should see goes on the issue, not in a file.
- **The ledger is `PROGRESS.md` at the repo root.** It is gitignored, so it never reaches the public repo. Read it first when you come back to a run: it is the source of truth, the conversation is scratch. Sections: Done, Pending, Blocked, Verified. Prune it to the current state at each milestone.
- **Ledger rows key on issue and PR**, one row per issue:

  | Issue | PR | Head | State | Next |
  |---|---|---|---|---|
  | #239 | #241 | 1a2b3c4d | in review, round 1 | fix findings |

## Comment rhythm on each issue

The coordinator posts all of these. Builders only open the PR and report; they post nothing on the issue.

1. **Work starts:** a short comment saying who is on it and the plan in a line or two.
2. **PR opens:** `PR open: #N. In review now.`
3. **Before the issue closes:** a resolution comment. What was built, which PR(s), how it was tested, what is left or out of scope. A `Closes #N` in the PR does not replace it.
4. **An issue that splits into separate PRs** gets sub-issues (GitHub's sub-issue feature), one per PR, each with the same rhythm.

## Goal

Every issue in the kickoff list is merged to `main` with CI green and the review passed, and has its resolution comment.

## Done when

- Each PR is green on its head SHA (`ci-ok` is the gating check), reviewed with every lens passed, and merged.
- `CHANGELOG.md` has a bullet under `## Unreleased` for anything people can see.
- Each issue has its start comment, its `PR open` comment and its resolution comment, and is closed.
- `PROGRESS.md` matches the state of GitHub.

## Budget

The owner sets the cap in the kickoff message. Without one, ask before starting more than three builders at once. Take a cost baseline at the start, stop new work when the cap is near, and say so.

## Roles

- **Review starts: in parallel with CI.** The reviewer starts right after the push, on the pushed SHA, and does not wait for CI. CI here can take more than 10 minutes, and waiting for it first would idle the review. A red CI costs one wasted review, because the fix needs a new reviewer, and that is the price. A merge still needs CI green and the review passed on the same SHA.
- **Coordinator:** plans, keeps the ledger and the issue comments, runs `.claude/ci-green.sh <pr> <pushed-sha>` in the background (once per push), runs `.claude/gate.sh <pr> <head-sha>`, starts the reviewers (right after the push, not after CI), and merges (below).
- **Builders** (`implementer`): one issue each, own worktree, follow `.claude/builder-rules.md`, stop at "pushed, PR open".
- **Reviewers** (`reviewer`): a fresh one for every round, read-only, seeing only the diff, `AGENTS.md` and the issue. Pick two or three lenses from `docs/personas/` that fit the change and get a verdict per lens.
  - `engineering/skeptical-architect.md` for ports and adapters, the `--json` contract and the Android bridge.
  - `engineering/security-reviewer.md` for anything near the speaker, its notices, account tokens and the network.
  - `engineering/meticulous-qa.md` for tests, and the rule that the speaker is put back on every way out.
  - `product/customer-voice.md` for the window, the command line text and every message (people who are not technical).
- **Planners** (`docs/personas/planning/`: architect, product lead, UX designer): used at the start of something new. They return their output and post nothing; the coordinator posts it on the issue and creates the sub-issues.
- **Reading and lookups:** `scout` or `analyst` when the material is big and only the conclusion matters.

## Review and merge

1. A builder reports "pushed, PR open". The coordinator posts `PR open: #N. In review now.` on the issue (the builder does not).
2. Right after the push, start the reviewer on the pushed SHA, and run `.claude/ci-green.sh <pr> <pushed-sha>` in the background. The two run in parallel: the review does not wait for `GREEN`. Always give the script the SHA that was pushed, or it can report on the commit before. Before merging, run `.claude/gate.sh <pr> <sha the reviewer saw>` (7 or more characters): it fails when the PR head has moved.
   - `.claude/gate.conf` sets `CI_CHECK=ci-ok` for both scripts, so there is nothing to export. Without it every check counts, and the `changes` check can stay in progress for ever. With it, only the newest `ci-ok` run counts, and it has to be SUCCESS. A variable set in the environment wins over the file.
   - Exit codes of both scripts: 0 green, 1 red, closed or the head moved, 2 a usage, tool, `gh` or `gate.conf` error, 3 not finished yet (including `CHECK_NOT_FOUND`: the head has checks but none is called `ci-ok`, which can mean it registers late).
   - Both fail on a PR that is not open, so run them before merging, never after.
   - They print the merge state but do not judge it. A PR that is `DIRTY` (conflicts) or `BEHIND` (out of date with `main`) is not merged until it is fixed.
3. A fresh reviewer per round. If any lens fails, or CI is red, the builder (or a new one) fixes it and pushes; a new reviewer starts at once on the new head, in parallel with CI again. Repeat until every lens passes and CI is green on the same SHA.
4. A PR that changes phone screens runs `android-e2e` on its branch (`gh workflow run android-e2e.yml --ref <branch>`) and waits for green on both Android versions before the merge: that test is not part of `ci-ok` and does not run on PRs.
5. The coordinator merges when `ci-ok` is green and the review passed on the same SHA, no separate go needed. Never on red or pending CI, never with `--admin`. Use `gh pr merge <pr> --squash --delete-branch --match-head-commit <full sha the reviewer saw>`: the history is squash merges, and the merge itself then refuses a newer head.
6. Post the resolution comment, close the issue, update the ledger.

If CI is red, send the failure to the builder, who fixes it, runs the checks and pushes. Never push to `main`.

## Rules that bite in this repo

- Never touch a real speaker. No noise on one (measuring, `play`, `say`) without the owner's say-so each time. Tests never reach the network.
- Never leave a speaker changed: anything that changes it puts it back on every way out, each with a test.
- Never read, log or store account tokens, and never write a raw notice to disk.
- No `cargo fmt`, no em or en dashes, every text through `msg!` with entries in `en`, `nl` and `xx`.

## Lessons from earlier runs

- macOS runners can sit in a queue for a long time. That is GitHub, not the workflow.
- The `changes` check can stay in progress for ever. Gate on `ci-ok` only (set in `.claude/gate.conf`).
- `gh` prints a hint line on stderr. The scripts drop stderr; do the same when you read `gh` output into a variable.
