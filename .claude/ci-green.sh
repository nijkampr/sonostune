#!/usr/bin/env bash
# Usage: .claude/ci-green.sh <pr-number> [expected-head-sha]   (run from the repo; gh must be logged in: gh auth login)
# In the background:  .claude/ci-green.sh 12 abc1234 > ci-12.log 2>&1 &
# For the coordinator, started once per PR in the background. Builders and reviewers don't poll CI: every poll
# re-reads their whole context.
# Asks gate.sh every 30 seconds, for 2 hours at most, until CI is finished on the head SHA it started with.
# Started right after a push, give the SHA you pushed (7 characters or more, as for gate.sh). Without it the first
# answer decides which head counts, and GitHub can still show the previous head for a moment, so the result can be
# GREEN for the commit before. With it, a PR that still shows another head is waited for, not failed. Once the PR
# has shown the expected head, a later change of head is final again (HEAD_MOVED).
# gate.sh decides what green means; see CI_CHECK there. (No gh --watch: it can hang in non-interactive shells.)
# Prints:  RESULT <pr> <verdict> <gate.sh output>   (only RESULT <pr> GH_FAILED when gh keeps failing)
# Exit codes: 0 green, 1 red, closed or head moved, 2 usage, tool or gh error, 3 still not finished after the limit.
# CI_GREEN_INTERVAL (seconds) and CI_GREEN_MAX_TRIES override the defaults.
set -u
pr=${1:-}; expect=${2:-}
[ -n "$pr" ] || { echo "usage: .claude/ci-green.sh <pr-number> [expected-head-sha]" >&2; exit 2; }
# An empty second argument is usually an unset variable: refuse it, or the head check would be skipped silently.
if [ $# -ge 2 ] && [ "${#expect}" -lt 7 ]; then echo "error: give at least 7 characters of the expected head sha" >&2; exit 2; fi
gate="$(cd "$(dirname "$0")" && pwd)/gate.sh"
# Sonar is gate.sh's extra line for people, not for this loop. The approval label is not for waiting on CI either.
unset SONAR_PROJECT SONAR_TOKEN CI_APPROVAL_LABEL
head=""; out=""; tries=0; fails=0; seen=0
while [ "$tries" -lt "${CI_GREEN_MAX_TRIES:-240}" ]; do
  tries=$((tries + 1))
  want=${head:-$expect}
  new=$(bash "$gate" "$pr" ${want:+"$want"}); rc=$?
  case "$rc" in
    0|1) # The PR still shows another head than the one expected, and has not shown the expected one yet: wait.
       if [ "$rc" = 1 ] && [ -n "$expect" ] && [ "$seen" = 0 ] && [ "$(jq -r .verdict <<<"$new")" = HEAD_MOVED ]; then fails=0; out=$new
       else echo "RESULT $pr $(jq -r .verdict <<<"$new") $new"; exit "$rc"; fi ;;
    3) fails=0; seen=1; out=$new; head=$(jq -r .head <<<"$new") ;;
    *) fails=$((fails + 1))
       # A wrong PR number or a missing login fails at once; a network hiccup later on gets five tries.
       if [ -z "$out" ] || [ "$fails" -ge 5 ]; then echo "RESULT $pr GH_FAILED"; exit 2; fi ;;
  esac
  sleep "${CI_GREEN_INTERVAL:-30}"
done
echo "RESULT $pr TIMEOUT $out"; exit 3
