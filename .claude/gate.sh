#!/usr/bin/env bash
# Usage: .claude/gate.sh <pr-number>   (run from the repo)
# Final gate before the review: head SHA, merge state, the `ci-ok` result, and the other checks that are not green.
# Only `ci-ok` gates (the `changes` check can stay in progress for ever); the others are shown for information.
# Exit 0 when ci-ok is SUCCESS, 1 when it is not, 2 on a usage or tool error. gh prints a hint line on stderr, so stderr is dropped.
set -u
pr=${1:-}
[ -n "$pr" ] || { echo "usage: .claude/gate.sh <pr-number>" >&2; exit 2; }
for t in gh jq; do command -v "$t" >/dev/null 2>&1 || { echo "error: $t is not installed (macOS: brew install $t, Debian/Ubuntu: apt-get install $t)" >&2; exit 2; }; done
j=$(gh pr view "$pr" --json state,headRefOid,mergeStateStatus,statusCheckRollup 2>/dev/null) || { echo "error: gh could not read PR $pr. Run it from the repo and make sure gh is logged in (gh auth status)." >&2; exit 2; }
jq -c '{state: .state, head: .headRefOid[:8], merge: .mergeStateStatus,
  ci_ok: ([.statusCheckRollup[] | select(.name == "ci-ok") | if .status != "COMPLETED" then "PENDING" else (.conclusion // "UNKNOWN") end] | first // "MISSING"),
  others_not_green: [.statusCheckRollup[] | select(.name != "ci-ok") | {name: (.name // .context), state: (if (.status // "COMPLETED") != "COMPLETED" then .status else (.conclusion // .state) end)} | select(.state | test("^(SUCCESS|SKIPPED|NEUTRAL)$") | not)]}' <<<"$j"
[ "$(jq -r '[.statusCheckRollup[] | select(.name == "ci-ok" and .status == "COMPLETED" and .conclusion == "SUCCESS")] | length' <<<"$j")" -eq 1 ]
