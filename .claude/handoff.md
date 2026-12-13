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

- **Coordinator:** plans, keeps the ledger and the issue comments, runs `.claude/ci-green.sh <pr>` in the background (once per PR), runs `.claude/gate.sh <pr>`, starts the reviewers, and merges (below).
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
2. `.claude/ci-green.sh <pr>` runs in the background. When it prints `GREEN`, `.claude/gate.sh <pr> <head-sha>` confirms the head SHA (7 or more characters). Both scripts fail on a PR that is not OPEN, so run them before merging, never after. Read the merge state they print before merging: the scripts only judge `ci-ok` and do not act on `DIRTY` (conflicts) or `BEHIND` (out of date with `main`), and a PR in either state is not merged until it is fixed. Pass the SHA the reviewer saw (and again before merging): it fails when the PR head has moved. Both scripts pass only when at least one `ci-ok` entry exists and every `ci-ok` entry is SUCCESS.
3. A fresh reviewer per round. If any lens fails, the builder (or a new one) fixes it, CI goes green again on the new head, and a new reviewer starts. Repeat until every lens passes.
4. The coordinator merges when `ci-ok` is green and the review passed, no separate go needed. Never on red or pending CI, never with `--admin`. Use `gh pr merge <pr> --squash --delete-branch`, as the history is squash merges.
5. Post the resolution comment, close the issue, update the ledger.

If CI is red, send the failure to the builder, who fixes it, runs the checks and pushes. Never push to `main`.

## Rules that bite in this repo

- Never touch a real speaker. No noise on one (measuring, `play`, `say`) without the owner's say-so each time. Tests never reach the network.
- Never leave a speaker changed: anything that changes it puts it back on every way out, each with a test.
- Never read, log or store account tokens, and never write a raw notice to disk.
- No `cargo fmt`, no em or en dashes, every text through `msg!` with entries in `en`, `nl` and `xx`.

## Lessons from earlier runs

- macOS runners can sit in a queue for a long time. That is GitHub, not the workflow.
- The `changes` check can stay in progress for ever. Gate on `ci-ok` only.
- `gh` prints a hint line on stderr. The scripts drop stderr; do the same when you read `gh` output into a variable.
