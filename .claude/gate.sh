#!/usr/bin/env bash
# Usage: .claude/gate.sh <pr-number> [expected-head-sha]   (run from the repo)
# Final gate before the review and before the merge: head SHA, merge state, the `ci-ok` result, and the other
# checks that are not green. Only `ci-ok` gates (the `changes` check can stay in progress for ever); the others
# are shown for information. With an expected head sha (full or a prefix of 7 or more characters), it also fails when the PR head differs.
# Passes only when the PR is OPEN (a merged or closed PR fails, so run it before merging), there is at least one ci-ok entry and every ci-ok entry is SUCCESS. A failed, cancelled, timed
# out or skipped entry fails; a pending or missing one fails too (it is not green yet).
# A second argument must be at least 7 characters: an empty or short one is an error, not a skipped check.
# Exit codes: 0 pass, 1 not open, not green or head differs, 2 usage (an empty or short sha), tool or gh error.
# gh prints a hint line on stderr, so stderr is dropped.
set -u
pr=${1:-}
expect=${2:-}
[ -n "$pr" ] || { echo "usage: .claude/gate.sh <pr-number> [expected-head-sha]" >&2; exit 2; }
# a second argument that is given but empty (an unset variable) is an error, never "skip the check"
[ "$#" -lt 2 ] || [ "${#expect}" -ge 7 ] || { echo "error: the expected head sha must be at least 7 characters (got ${#expect})" >&2; exit 2; }
for t in gh jq; do command -v "$t" >/dev/null 2>&1 || { echo "error: $t is not installed (macOS: brew install $t, Debian/Ubuntu: apt-get install $t)" >&2; exit 2; }; done
j=$(gh pr view "$pr" --json state,headRefOid,mergeStateStatus,statusCheckRollup 2>/dev/null) || j=""
jq -e 'type == "object" and (.headRefOid | type == "string")' <<<"$j" >/dev/null 2>&1 || { echo "error: gh could not read PR $pr (no output, an error, or output that is not a PR). Run it from the repo and make sure gh is logged in (gh auth status)." >&2; exit 2; }
ok=$(jq -r '[(.statusCheckRollup // [])[] | select(.name == "ci-ok") | if .status != "COMPLETED" then "PENDING" else (if (.conclusion // "") == "" then "UNKNOWN" else .conclusion end) end] as $s
  | if ($s | length) == 0 then "MISSING"
    elif any($s[]; . != "PENDING" and . != "SUCCESS") then ([$s[] | select(. != "PENDING" and . != "SUCCESS")] | first)
    elif any($s[]; . == "PENDING") then "PENDING"
    else "SUCCESS" end' <<<"$j" 2>/dev/null) || { echo "error: could not read the checks from gh output." >&2; exit 2; }
jq -c --arg ok "$ok" '{state: .state, head: .headRefOid[:8], merge: .mergeStateStatus, ci_ok: $ok,
  others_not_green: [(.statusCheckRollup // [])[] | select(.name != "ci-ok") | {name: (.name // .context), state: (if (.status // "COMPLETED") != "COMPLETED" then .status else (.conclusion // .state) end)} | select(.state | tostring | test("^(SUCCESS|SKIPPED|NEUTRAL)$") | not)]}' <<<"$j"
rc=0
if [ -n "$expect" ]; then
  head=$(jq -r .headRefOid <<<"$j")
  case "$head" in "$expect"*) ;; *) echo "FAIL: the PR head is ${head:0:8}, not the expected $expect" >&2; rc=1 ;; esac
fi
[ "$(jq -r .state <<<"$j")" = "OPEN" ] || { echo "FAIL: the PR is not open (state $(jq -r .state <<<"$j"))" >&2; rc=1; }
[ "$ok" = "SUCCESS" ] || { [ "$ok" = "MISSING" ] && echo "FAIL: no ci-ok check on this PR yet" >&2; rc=1; }
exit "$rc"
