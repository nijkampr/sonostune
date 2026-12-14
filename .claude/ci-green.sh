#!/usr/bin/env bash
# Usage: .claude/ci-green.sh <pr-number> [expected-head-sha]   (run from the repo; gh must be logged in: gh auth login)
# In the background:  .claude/ci-green.sh 12 abc1234 > ci-12.log 2>&1 &
# For the coordinator, started once per PR in the background. Builders and reviewers don't poll CI: every poll
# re-reads their whole context.
# Asks gate.sh every 30 seconds, for 2 hours at most, until CI is finished on the head SHA it started with.
# Two mistakes that would otherwise wait the full 2 hours stop early, after a grace period (CI_GREEN_GRACE seconds, default 300,
# because a push or a check can register late):
#   - the PR shows a head other than the expected one and has never shown the expected one (a typo in the SHA, a force-push):
#     exit 1, RESULT HEAD_MOVED with the head it sees;
#   - CI_CHECK names a check that does not exist while the head has other checks: exit 2, RESULT CHECK_NOT_FOUND, and the names
#     that do exist (gate.sh lists them). With no checks at all it keeps waiting, as the checks may not have started.
#     While any other check on the head is still pending it keeps waiting too, however long that takes: a summary check often
#     registers only after the jobs it depends on. The grace period starts when nothing is pending.
# A SHA that is not 7 to 40 hex characters is refused at once, exit 2.
# Started right after a push, give the SHA you pushed (7 characters or more, as for gate.sh). Without it the first
# answer decides which head counts, and GitHub can still show the previous head for a moment, so the result can be
# GREEN for the commit before. With it, a PR that still shows another head is waited for, not failed. Once the PR
# has shown the expected head, a later change of head is final again (HEAD_MOVED).
# Exit 0 means CI is green on that head. It does not mean the PR is approved: it calls gate.sh --ci-only, which answers
# "is CI green", never "may this merge". The merge goes through gate.sh without that flag.
# gate.sh decides what green means; see CI_CHECK there. (No gh --watch: it can hang in non-interactive shells.)
# Prints:  RESULT <pr> <verdict> <gate.sh output>   (only RESULT <pr> GH_FAILED when gh keeps failing)
# Exit codes: 0 green, 1 red, closed or head moved, 2 usage, tool or gh error or a check that does not exist, 3 still not finished after the limit.
# CI_GREEN_INTERVAL (seconds), CI_GREEN_MAX_TRIES and CI_GREEN_GRACE (seconds) override the defaults.
set -u
pr=${1:-}; expect=${2:-}
# The PR is a number: anything else (a flag, a typo, a URL) is refused here, before any gh call.
case "$pr" in ''|*[!0-9]*) echo "usage: .claude/ci-green.sh <pr-number> [expected-head-sha]" >&2; exit 2 ;; esac
# An empty second argument is usually an unset variable: refuse it, or the head check would be skipped silently.
if [ $# -ge 2 ] && [ "${#expect}" -lt 7 ]; then echo "error: give at least 7 characters of the expected head sha" >&2; exit 2; fi
case "$expect" in *[!0-9a-fA-F]*) echo "error: the expected head sha has to be 7 to 40 hex characters, not: $expect" >&2; exit 2 ;; esac
[ "${#expect}" -le 40 ] || { echo "error: the expected head sha has to be 7 to 40 hex characters, not: $expect" >&2; exit 2; }
# A set but empty CI_CHECK would make every check count: say so here, the gate refuses it too (exit 2).
if [ "${CI_CHECK+set}" = set ] && [ -z "$CI_CHECK" ]; then echo "error: CI_CHECK is set but empty: give the check name, or unset it" >&2; exit 2; fi
gate="$(cd "$(dirname "$0")" && pwd)/gate.sh"
# Sonar is gate.sh's extra line for people, not for this loop. The approval label is not for waiting on CI either.
# The gate gets --ci-only (below): it answers "is CI green", never "may this merge".
unset SONAR_PROJECT SONAR_TOKEN CI_APPROVAL_LABEL
grace=${CI_GREEN_GRACE:-300}; case "$grace" in ''|*[!0-9]*) grace=300 ;; esac
moved_at=""; nf_at=""
head=""; out=""; tries=0; fails=0; seen=0
while [ "$tries" -lt "${CI_GREEN_MAX_TRIES:-240}" ]; do
  tries=$((tries + 1))
  want=${head:-$expect}
  new=$(bash "$gate" --ci-only "$pr" ${want:+"$want"}); rc=$?
  case "$rc" in
    0|1) # The PR still shows another head than the one expected, and has not shown the expected one yet: wait.
       if [ "$rc" = 1 ] && [ -n "$expect" ] && [ "$seen" = 0 ] && [ "$(jq -r .verdict <<<"$new")" = HEAD_MOVED ]; then
         # Wait for the push to land, but not for ever: a wrong SHA or a force-push never shows up.
         t=$(date +%s); [ -n "$moved_at" ] || moved_at=$t
         if [ $((t - moved_at)) -ge "$grace" ]; then echo "RESULT $pr HEAD_MOVED $new"; exit 1; fi
         fails=0; out=$new
       else echo "RESULT $pr $(jq -r .verdict <<<"$new") $new"; exit "$rc"; fi ;;
    3) fails=0; seen=1; out=$new; head=$(jq -r .head <<<"$new")
       if [ "$(jq -r .verdict <<<"$new")" = CHECK_NOT_FOUND ]; then
         # The named check may still show up behind the jobs that are running: the grace clock only runs while nothing is pending.
         if [ "$(jq -r '[.not_green[]? | select(.state == "PENDING")] | length' <<<"$new")" != 0 ]; then nf_at=""
         else t=$(date +%s); [ -n "$nf_at" ] || nf_at=$t; fi
         if [ -n "$nf_at" ] && [ $((t - nf_at)) -ge "$grace" ]; then
           echo "error: no check named ${CI_CHECK:-the one in gate.conf} on the head. The checks there: $(jq -r '.checks_found | join(", ")' <<<"$new")" >&2
           echo "RESULT $pr CHECK_NOT_FOUND $new"; exit 2
         fi
       else nf_at=""; fi ;;
    *) fails=$((fails + 1))
       # A wrong PR number or a missing login fails at once; a network hiccup later on gets five tries.
       if [ -z "$out" ] || [ "$fails" -ge 5 ]; then echo "RESULT $pr GH_FAILED"; exit 2; fi ;;
  esac
  sleep "${CI_GREEN_INTERVAL:-30}"
done
echo "RESULT $pr TIMEOUT $out"; exit 3
