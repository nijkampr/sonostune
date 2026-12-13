#!/usr/bin/env bash
# Usage: .claude/ci-green.sh <pr-number>   (run from the repo; gh must be logged in: gh auth login)
# In the background:  .claude/ci-green.sh 239 > ci-239.log 2>&1 &
# COORDINATOR ONLY, started once per PR in the background. Builders and reviewers never poll CI:
# every poll re-reads their whole context.
# Gates on the `ci-ok` check only. The `changes` check can stay in progress for ever, so the rest of the
# rollup is listed for information and never decides. gh prints a hint line on stderr, so stderr is dropped.
# Polls every 30 seconds (no gh --watch: it can hang in non-interactive shells), for 2 hours at most
# (macOS runners can sit in a queue). Prints one line:
#   RESULT <pr> <head8> <mergeState> GREEN|RED|HEAD_MOVED|TIMEOUT [ci-ok result and failing checks]
set -u
pr=${1:-}
[ -n "$pr" ] || { echo "usage: .claude/ci-green.sh <pr-number>   (background: .claude/ci-green.sh 239 > ci-239.log 2>&1 &)" >&2; exit 2; }
for t in gh jq; do command -v "$t" >/dev/null 2>&1 || { echo "error: $t is not installed (macOS: brew install $t, Debian/Ubuntu: apt-get install $t)" >&2; exit 2; }; done
want=$(gh pr view "$pr" --json headRefOid -q .headRefOid 2>/dev/null) || { echo "error: gh could not read PR $pr. Run it from the repo and make sure gh is logged in (gh auth status)." >&2; exit 2; }
tries=0
while [ "$tries" -lt 240 ]; do
  tries=$((tries + 1))
  j=$(gh pr view "$pr" --json headRefOid,mergeStateStatus,statusCheckRollup 2>/dev/null) || { sleep 30; continue; }
  head=$(jq -r .headRefOid <<<"$j")
  [ "$head" = "$want" ] || { echo "RESULT $pr ${head:0:8} - HEAD_MOVED"; exit 1; }
  # ci-ok: not there yet or not finished means wait; only SUCCESS is green (a skipped ci-ok is not a pass)
  ok=$(jq -r '[.statusCheckRollup[] | select(.name == "ci-ok")] | first | if . == null then "MISSING" elif .status != "COMPLETED" then "PENDING" else (.conclusion // "UNKNOWN") end' <<<"$j")
  case "$ok" in
    MISSING|PENDING) ;;
    *)
      ms=$(jq -r .mergeStateStatus <<<"$j")
      if [ "$ok" = "SUCCESS" ]; then echo "RESULT $pr ${head:0:8} $ms GREEN"; exit 0; fi
      bad=$(jq -r '[.statusCheckRollup[] | select(.name != "ci-ok") | select(((.conclusion // .state // "") | test("^(FAILURE|CANCELLED|TIMED_OUT|ERROR|ACTION_REQUIRED|STARTUP_FAILURE)$"))) | (.name // .context)] | join("; ")' <<<"$j")
      echo "RESULT $pr ${head:0:8} $ms RED ci-ok=$ok${bad:+ failing: $bad}"; exit 1 ;;
  esac
  sleep 30
done
echo "RESULT $pr ${want:0:8} - TIMEOUT"; exit 1
