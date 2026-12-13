#!/usr/bin/env bash
# Usage: .claude/ci-green.sh <pr-number>   (run from the repo; gh must be logged in: gh auth login)
# In the background:  .claude/ci-green.sh 239 > ci-239.log 2>&1 &
# COORDINATOR ONLY, started once per PR in the background. Builders and reviewers never poll CI:
# every poll re-reads their whole context.
# Gates on the `ci-ok` check only. The `changes` check can stay in progress for ever, so the rest of the
# rollup is listed for information and never decides. gh prints a hint line on stderr, so stderr is dropped.
# Green means: the PR is OPEN, there is at least one ci-ok entry, and every ci-ok entry is SUCCESS. A merged or
# closed PR is never green (NOT_OPEN), so run this before merging, not after. Any ci-ok entry that finished
# with something else (failure, cancelled, timed out, skipped) is RED. Otherwise it waits.
# Polls every 30 seconds (no gh --watch: it can hang in non-interactive shells), for 2 hours at most
# (macOS runners can sit in a queue). Five failed gh calls in a row stop it. Prints one line:
#   RESULT <pr> <head8> <mergeState> GREEN|RED|HEAD_MOVED|NOT_OPEN|TIMEOUT|GH_FAILED [detail: ci-ok result, failing checks]
# Exit codes: 0 GREEN, 1 RED, HEAD_MOVED or NOT_OPEN, 2 usage or tool error, 3 TIMEOUT, 4 GH_FAILED.
# For tests only: CI_GREEN_INTERVAL (seconds between polls) and CI_GREEN_MAX_TRIES (polls) override the defaults.
set -u
pr=${1:-}
[ -n "$pr" ] || { echo "usage: .claude/ci-green.sh <pr-number>   (background: .claude/ci-green.sh 239 > ci-239.log 2>&1 &)" >&2; exit 2; }
for t in gh jq; do command -v "$t" >/dev/null 2>&1 || { echo "error: $t is not installed (macOS: brew install $t, Debian/Ubuntu: apt-get install $t)" >&2; exit 2; }; done
interval=${CI_GREEN_INTERVAL:-30}
max_tries=${CI_GREEN_MAX_TRIES:-240}
# Reads the PR into $j. Succeeds only when gh worked and printed a JSON object.
read_pr() {
  j=$(gh pr view "$pr" --json state,headRefOid,mergeStateStatus,statusCheckRollup 2>/dev/null) || return 1
  jq -e 'type == "object" and (.headRefOid | type == "string")' <<<"$j" >/dev/null 2>&1
}
read_pr || { echo "error: gh could not read PR $pr (no output, an error, or output that is not a PR). Run it from the repo and make sure gh is logged in (gh auth status)." >&2; exit 2; }
want=$(jq -r .headRefOid <<<"$j")
tries=0
fails=0
while [ "$tries" -lt "$max_tries" ]; do
  tries=$((tries + 1))
  if ! read_pr; then
    fails=$((fails + 1))
    if [ "$fails" -ge 5 ]; then echo "RESULT $pr ${want:0:8} - GH_FAILED gh failed $fails times in a row; check gh auth status and the network"; exit 4; fi
    sleep "$interval"; continue
  fi
  fails=0
  head=$(jq -r .headRefOid <<<"$j")
  [ "$head" = "$want" ] || { echo "RESULT $pr ${head:0:8} - HEAD_MOVED"; exit 1; }
  st=$(jq -r '.state // "UNKNOWN"' <<<"$j")
  [ "$st" = "OPEN" ] || { echo "RESULT $pr ${head:0:8} - NOT_OPEN state=$st"; exit 1; }
  # Every ci-ok entry counts. Red beats pending beats green. A null or missing rollup is MISSING (wait).
  ok=$(jq -r '[(.statusCheckRollup // [])[] | select(.name == "ci-ok") | if .status != "COMPLETED" then "PENDING" else (if (.conclusion // "") == "" then "UNKNOWN" else .conclusion end) end] as $s
    | if ($s | length) == 0 then "MISSING"
      elif any($s[]; . != "PENDING" and . != "SUCCESS") then ([$s[] | select(. != "PENDING" and . != "SUCCESS")] | first)
      elif any($s[]; . == "PENDING") then "PENDING"
      else "SUCCESS" end' <<<"$j" 2>/dev/null) || ok=""
  case "$ok" in
    MISSING|PENDING) ;;
    "") fails=$((fails + 1))
        if [ "$fails" -ge 5 ]; then echo "RESULT $pr ${want:0:8} - GH_FAILED gh output could not be read"; exit 4; fi ;;
    *)
      ms=$(jq -r '.mergeStateStatus // "UNKNOWN"' <<<"$j")
      if [ "$ok" = "SUCCESS" ]; then echo "RESULT $pr ${head:0:8} $ms GREEN"; exit 0; fi
      bad=$(jq -r '[(.statusCheckRollup // [])[] | select(.name != "ci-ok") | select(((.conclusion // .state // "") | test("^(FAILURE|CANCELLED|TIMED_OUT|ERROR|ACTION_REQUIRED|STARTUP_FAILURE)$"))) | (.name // .context)] | join("; ")' <<<"$j" 2>/dev/null)
      echo "RESULT $pr ${head:0:8} $ms RED ci-ok=$ok${bad:+ failing: $bad}"; exit 1 ;;
  esac
  sleep "$interval"
done
echo "RESULT $pr ${want:0:8} - TIMEOUT last ci-ok=${ok:-unknown}"; exit 3
