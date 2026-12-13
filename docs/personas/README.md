# Review personas

Written reviewer roles. Each has a point of view, what they check and how they decide. You ask the `reviewer` agent to review "as" one or more of them. They come from the project scaffold and live in the repo on purpose, so they are public with it. How they fit into a run is in `.claude/handoff.md`.

## Reviewers (use at the end, on the finished change)

| Persona | Folder | Looks at |
|---|---|---|
| Distinguished engineer | `engineering/` | Code quality, module boundaries, readability |
| Meticulous QA | `engineering/` | Tests: do they prove behaviour, negative paths, edge cases |
| Skeptical architect | `engineering/` | Seams: APIs, integrations, contracts, what breaks for the callers you cannot see |
| On-call realist | `engineering/` | Running it: logs, rollback, what happens when it fails at 3 AM |
| Security reviewer | `engineering/` | Secrets, input handling, data exposure |
| Proportionality officer | `engineering/` | Is this more than the problem needs |
| Customer voice | `product/` | Does the user get the outcome, is it understandable and accessible |
| Intrapreneur | `product/` | Outcome, cost, is it worth it |
| Stakeholder from hell | `product/` | Does it actually work end to end, or is it only listed |

## Planners (use at the start, they write rather than review)

| Persona | Folder | Writes |
|---|---|---|
| Architect | `planning/` | A plan that splits the work into small end-to-end pieces |
| Product lead | `planning/` | Requirements and issues from a short description of what to build |
| UX designer | `planning/` | A design brief and a clickable prototype |

Use a planner for something new and non-trivial: "Act as docs/personas/planning/architect.md and turn this idea into a plan." Skip them for fixes and small builds.

## Reading the personas in this repo

The personas were written for bigger projects. Read their words like this here:

- **Brief, PRD, ticket:** the GitHub issue.
- **AC (acceptance criterion):** a line in the issue's checklist.
- **ADR (architecture decision record) and baseline:** sonostune has no ADR folder. The rules in `AGENTS.md` and the layout (ports and adapters) are the binding decisions.
- **Slice:** one pull request.
- **Protected areas:** the speaker rules in `AGENTS.md` (put it back on every way out, no tokens or raw notices on disk, no noise without the person's say-so).
- Parts about services, queues, tenants or model evals do not apply. Skip them.

## Which ones for sonostune

- Anything near the speaker, its notices or the network: security reviewer and meticulous QA (the speaker must be put back on every way out).
- Ports, adapters, the `--json` contract, the Android bridge: skeptical architect.
- The window, the command line text, any message: customer voice. The people using it are not technical.
- Pick two or three. A small fix rarely needs the product reviewers.

## How to ask for a review

> Review PR #12 with the reviewer agent as meticulous-qa and security-reviewer. Personas are in docs/personas/.

- Once per round, with a fresh reviewer each time, until every lens passes.
- The `reviewer` agent's own output format (a verdict per persona) wins over any format a persona file describes.
- Where a persona's general advice disagrees with `AGENTS.md`, `AGENTS.md` wins.
