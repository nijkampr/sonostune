# Review personas

Written reviewer and planner roles. Each has a point of view, what they check and how they decide. You ask the `reviewer` agent to review "as" one or more of them. They are fitted to this repo: each file speaks of GitHub issues and their checklists, `AGENTS.md`, and what sonostune has (the command line, the window, the speaker, the settings folder, the CI and release workflows). How they fit into a run is in `.claude/handoff.md`.

## Reviewers (use at the end, on the finished change)

| Persona | Folder | Looks at |
|---|---|---|
| Distinguished engineer | `engineering/` | Code quality, layers, readability, safe repeats and restores |
| Meticulous QA | `engineering/` | Tests: do they prove behaviour, negative paths, edge cases |
| Skeptical architect | `engineering/` | Seams: ports, the speaker protocol, `--json`, saved files, the Android bridge |
| On-call realist | `engineering/` | Stopping, recovery, settings files, CI and release, what a person sees when it fails |
| Security reviewer | `engineering/` | Tokens, notices, the file server, input from outside |
| Proportionality officer | `engineering/` | Is this more than the problem needs |
| Customer voice | `product/` | Does the person get the outcome, in plain words |
| Intrapreneur | `product/` | Outcome, cost, is it worth it |
| Stakeholder from hell | `product/` | Does it work end to end, or is it only listed |

## Planners (use at the start, they write rather than review)

| Persona | Folder | Writes |
|---|---|---|
| Architect | `planning/` | A plan of small pull requests, one sub-issue each when an issue splits |
| Product lead | `planning/` | An issue with a checklist from a short description |
| UX designer | `planning/` | A short design brief for a screen or a printed text |

Use a planner for something new and non-trivial. Skip them for fixes and small builds.

## Which ones here

- Anything near the speaker, its notices or the network: security reviewer and meticulous QA (the speaker must be put back on every way out).
- Ports, adapters, the `--json` contract, the Android bridge: skeptical architect.
- The window, the command line text, any message: customer voice. The people using it are not technical.
- Any change to a screen (layout, controls, spacing, text size): the UX designer (`planning/ux-designer.md`) as well, next to customer voice. It is a planner, but its file says it reviews after the build, and it checks the screens against its brief.
- Pick two or three. A small fix rarely needs the product reviewers.

## How to ask

> Review PR #12 with the reviewer agent as meticulous-qa and security-reviewer. Personas are in docs/personas/.

- Once per round, with a fresh reviewer each time, until every lens passes.
- The `reviewer` agent's own output format (a verdict per persona) wins over any format a persona file describes.
- Where a persona's general advice disagrees with `AGENTS.md`, `AGENTS.md` wins.
