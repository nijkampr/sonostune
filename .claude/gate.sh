#!/usr/bin/env bash
# Usage: .claude/gate.sh [--ci-only] <pr-number> [expected-head-sha]   (run from the repo)
# One look at a PR: is CI green on its head? It is required before the merge, and before the review too when the project
# chose "review after CI is green". Pass the SHA the reviewer saw, and it fails when the PR has moved since.
#
# CI_CHECK: the name of the check that decides, for example  export CI_CHECK=all-checks
#   Set it when the repo has one required summary check. Then only that check counts, and it has to be SUCCESS.
#   Without it every check counts: SKIPPED and NEUTRAL are fine, but at least one has to be SUCCESS. A workflow that
#   has not registered its checks yet is invisible then, so a summary check is the safer choice.
#   Without CI_CHECK a skipped check also counts as fine, and a check that the PR removed is not there to fail. A
#   builder that disables the failing job, or deletes it from the workflow, gets GREEN. Set CI_CHECK for every run in
#   which agents open the PRs, and review changes to the workflows.
#
# A check that ran more than once (a failed job that was re-run) can show up more than once in the rollup, which is why
# gh pr checks drops repeats too. Per name and workflow, only the entry with the newest startedAt counts. An entry
# without startedAt is never dropped, and one that has not started yet counts as the newest.
#
# CI_APPROVAL_LABEL: the name of a label that stands for an approval (the owner sets it, or the coordinator sets it after the review passed on the current head, as the project decides), for example  export CI_APPROVAL_LABEL=approved
#   Set it, and a PR whose CI is green still gets the verdict NOT_APPROVED (exit 1) unless the label is on the PR and was
#   added after the current head was pushed. Only a green PR is looked at, with two more gh calls: the label events of the
#   PR give when the label was last added, the push feed of the repository (the same server clock) gives when this head
#   was pushed. The label must be strictly later. The JSON gets an "approval" object: label, state (approved, missing,
#   stale or unknown), labeled_at and pushed_at. When it cannot tell (a gh call fails, a fork head, no push of this head
#   in the newest 100 pushes of the branch, a time that does not parse) the state is unknown and the gate fails closed.
#   A variable that is set but empty (export CI_APPROVAL_LABEL="$TYPO") is a usage error, exit 2, so a typo cannot switch
#   the gate off silently. Unset it to run without the gate. ci-green.sh ignores the variable, it only waits for CI. Anyone who may label a PR can add the label: GitHub's
#   permissions decide who that is, not this script.
#
# --ci-only (first argument, internal, for ci-green.sh): the gate skips the approval label (also one from gate.conf) and answers
#   "is CI green", never "may this merge". The merge call is gate.sh without it. When it skips a label that was set, on a GREEN
#   PR, the gate prints one line on stderr and the JSON verdict line carries "approval":"skipped", so a merge script can tell.
#   Nothing in the environment can switch the label off: a variable such as GATE_NO_APPROVAL has no effect.
#
# Defaults per repo: .claude/gate.conf, next to this script. Lines of the form CI_CHECK=name and CI_APPROVAL_LABEL=name, blank
#   lines and lines that start with #. It is read as text, never run. A variable that is set in the environment wins over the file,
#   an empty one too (CI_APPROVAL_LABEL set but empty still fails with exit 2). An unknown key, a line that does not parse or a
#   key given twice is an error: exit 2 and a message, so a typo cannot switch a rule off. The file is read from the checkout the
#   script runs in. Run ci-green.sh and gate.sh from a detached worktree of the default branch. Waiting with ci-green.sh from the
#   PR's worktree is fine for convenience, but the gate call that decides the merge runs from the default branch's copy, or a PR
#   that changes gate.sh or gate.conf would be judged by its own version. The recipe (also for a repo's first PR, and what gh
#   needs inside the worktree) is in docs/run-kit.md, section "The gate worktree", in the folder you cloned the scaffold to (~/project-scaffold in its docs).
#   ci-green.sh reads it through this script (CI_CHECK only: it never applies the approval label).
#   A CI_CHECK that is set but empty is an error too, exit 2, like an empty CI_APPROVAL_LABEL: it would make every check count.
#
# It looks at CI and the label only. The merge state (DIRTY, BEHIND, BLOCKED) is printed, not judged, and a PR can add a
# job with the name in CI_CHECK itself, so review workflow changes.
#
# Merge with  gh pr merge <pr> --match-head-commit <sha>  (the head from this output), so the merge itself refuses
# a head that moved after the gate.
#
# Prints one line of JSON, and a second line "sonar: <status>" when SONAR_PROJECT and SONAR_TOKEN are set (see below).
# Exit codes: 0 green, 1 red, closed, other head or not approved, 2 usage, tool, gh or gate.conf error, 3 pending.
# Verdict CHECK_NOT_FOUND (exit 3): CI_CHECK is set, the head has checks, and none has that name. The JSON lists them under
# "checks_found". The check can register late, so ci-green.sh waits a short while before it gives up on it.
# Optional quality gate line from SonarCloud, for information only (it never changes the verdict or the exit code):
# export SONAR_PROJECT=<org_repo> and SONAR_TOKEN=<token>. It prints "sonar: <status>", or "sonar: unknown" when the
# answer could not be read. It also prints "sonar: unknown", without calling curl, when the token contains a double
# quote, backslash or newline (it goes into a curl config line), when SONAR_PROJECT has anything but letters, digits,
# dot, underscore, colon and hyphen (it goes into the URL; the PR argument is always a number, see above).
set -u
ci_only=0
if [ "${1:-}" = --ci-only ]; then ci_only=1; shift; fi
pr=${1:-}; expect=${2:-}
# The PR is a number: anything else (a flag, a typo, a URL) is refused here, before gh sees it.
case "$pr" in ''|*[!0-9]*) echo "usage: .claude/gate.sh [--ci-only] <pr-number> [expected-head-sha]" >&2; exit 2 ;; esac
# An empty second argument is usually an unset variable: refuse it, or the head check would be skipped silently.
if [ $# -ge 2 ] && [ "${#expect}" -lt 7 ]; then echo "error: give at least 7 characters of the expected head sha" >&2; exit 2; fi
# A set but empty label is usually a misspelled variable: refuse it, or the approval gate would be skipped silently.
if [ "${CI_APPROVAL_LABEL+set}" = set ] && [ -z "$CI_APPROVAL_LABEL" ]; then echo "error: CI_APPROVAL_LABEL is set but empty: give the label name, or unset it to run without the approval gate" >&2; exit 2; fi
# The same for a set but empty CI_CHECK: it would beat gate.conf and make every check count.
if [ "${CI_CHECK+set}" = set ] && [ -z "$CI_CHECK" ]; then echo "error: CI_CHECK is set but empty: give the check name, or unset it so gate.conf or 'every check counts' applies" >&2; exit 2; fi
# gate.conf: parsed line by line, never sourced. A variable set in the environment (even empty) is left alone.
conf="$(cd "$(dirname "$0")" && pwd)/gate.conf"
if [ -e "$conf" ] || [ -L "$conf" ]; then
  [ -f "$conf" ] && [ -r "$conf" ] || { echo "error: $conf is not a readable file" >&2; exit 2; }
  n=0; seen_check=0; seen_label=0
  while IFS= read -r line || [ -n "$line" ]; do
    n=$((n + 1)); line=${line%$'\r'}
    line=${line#"${line%%[![:space:]]*}"}; line=${line%"${line##*[![:space:]]}"}
    case "$line" in ''|'#'*) continue ;; esac
    case "$line" in
      CI_CHECK=?*) [ "$seen_check" = 0 ] || { echo "error: $conf line $n: CI_CHECK is given twice" >&2; exit 2; }
                   seen_check=1; [ "${CI_CHECK+set}" = set ] || CI_CHECK=${line#CI_CHECK=} ;;
      CI_APPROVAL_LABEL=?*) [ "$seen_label" = 0 ] || { echo "error: $conf line $n: CI_APPROVAL_LABEL is given twice" >&2; exit 2; }
                   seen_label=1; [ "${CI_APPROVAL_LABEL+set}" = set ] || CI_APPROVAL_LABEL=${line#CI_APPROVAL_LABEL=} ;;
      *) echo "error: $conf line $n is not CI_CHECK=name, CI_APPROVAL_LABEL=name, a # comment or blank: $line" >&2; exit 2 ;;
    esac
  done < "$conf"
fi
# ci-green.sh only waits for CI: it asks for no approval label, whether it comes from the environment or from gate.conf.
# The skip is announced when it applies (a label was set and the PR is green), so a stray export cannot hide it.
skipped_label=""
if [ "$ci_only" = 1 ]; then skipped_label=${CI_APPROVAL_LABEL:-}; CI_APPROVAL_LABEL=""; fi
for t in gh jq; do command -v "$t" >/dev/null 2>&1 || { echo "error: $t is not installed (macOS: brew install $t, Debian/Ubuntu: apt-get install $t)" >&2; exit 2; }; done

# gh can print hints on stderr, so stderr is dropped and the output is checked instead.
# jq 1.6 exits 0 for empty input even with -e (1.7 exits 4), so the answer is also checked for being empty below.
j=$(gh pr view "$pr" --json state,headRefOid,headRefName,isCrossRepository,labels,mergeStateStatus,statusCheckRollup 2>/dev/null) || j=""
out=$(jq -ce --arg check "${CI_CHECK:-}" --arg expect "$expect" '
  # A check run has status and conclusion, an old style commit status has only state.
  def result:
    if has("state") and (has("status") | not)
    then (.state // "" | if . == "" then "UNKNOWN" elif . == "EXPECTED" then "PENDING" else . end)
    elif .status != "COMPLETED" then "PENDING"
    else (.conclusion // "" | if . == "" then "UNKNOWN" else . end) end;
  def fine: . == "SUCCESS" or ($check == "" and (. == "SKIPPED" or . == "NEUTRAL"));
  # Newest run per name and workflow. Entries without a start time are kept as they are.
  def sortkey:
    if (.startedAt | type) != "string" then null
    elif (.startedAt | startswith("0001")) or (has("status") and .status != "COMPLETED") then "9999"
    else .startedAt end;
  def gname: .name // .context // "?";
  def gkey: [gname, (.workflowName // "")];
  if (.headRefOid | type) != "string" or (.state | type) != "string" then error("not a PR") else . end
  | (.statusCheckRollup // []) as $raw
  | [$raw[] | . as $e | select(sortkey == null or ([$raw[] | select(gkey == ($e | gkey) and sortkey != null and sortkey > ($e | sortkey))] | length) == 0)] as $kept
  | [$kept[] | {name: gname, state: result}] as $all
  | [$all[] | select($check == "" or .name == $check)] as $deciding
  | (if .state != "OPEN" then .state
     elif (.headRefOid | startswith($expect) | not) then "HEAD_MOVED"
     elif any($deciding[]; .state != "PENDING" and (.state | fine | not)) then "RED"
     elif any($deciding[]; .state == "PENDING") then "PENDING"
     elif any($deciding[]; .state == "SUCCESS") then "GREEN"
     elif $check != "" and ($all | length) > 0 and ($deciding | length) == 0 then "CHECK_NOT_FOUND"
     else "NO_CHECKS" end) as $verdict
  | {verdict: $verdict, head: .headRefOid, merge: .mergeStateStatus,
     not_green: [$all[] | select(.state | . != "SUCCESS" and . != "SKIPPED" and . != "NEUTRAL")]}
    + (if $verdict == "CHECK_NOT_FOUND" then {checks_found: ([$all[].name] | unique)} else {} end)
' <<<"$j" 2>/dev/null) && [ -n "$out" ] || { echo "error: gh could not read PR $pr. Run this from the repo and check: gh auth status" >&2; exit 2; }

# The approval label, for a green PR only. Prints one JSON object: label, state, labeled_at, pushed_at.
approval() {
  local label=$1 ev="" ac="" evs="" br
  if ! jq -e --arg l "$label" '[.labels[]?.name] | index($l) != null' <<<"$j" >/dev/null 2>&1; then
    jq -nc --arg l "$label" '{label: $l, state: "missing"}'; return 0
  fi
  br=$(jq -r '.headRefName // empty' <<<"$j")
  ev=$(gh api -X GET "repos/{owner}/{repo}/issues/$pr/events" -F per_page=100 --paginate 2>/dev/null) || ev=""
  ac=$(gh api -X GET "repos/{owner}/{repo}/activity" -f ref="refs/heads/$br" -F per_page=100 2>/dev/null) || ac=""
  evs=$(jq -sc 'add' <<<"$ev" 2>/dev/null) || evs=""
  # The feeds go to jq through files: one command line argument is capped at 128 KB on Linux, and a busy PR is bigger.
  td=$(mktemp -d "${TMPDIR:-/tmp}/gate.XXXXXX" 2>/dev/null) || { jq -nc --arg l "$label" '{label: $l, state: "unknown"}'; return 0; }
  trap 'rm -rf "$td"' EXIT
  printf '%s' "$j" > "$td/pr"; printf '%s' "${evs:-null}" > "$td/ev"; printf '%s' "${ac:-null}" > "$td/ac"
  # A time is only believed when it parses. Anything unclear ends in "unknown".
  jq -nc --arg l "$label" --slurpfile prf "$td/pr" --slurpfile evf "$td/ev" --slurpfile acf "$td/ac" '
    $prf[0] as $pr | $evf[0] as $ev | $acf[0] as $ac
    | def secs: try fromdateiso8601 catch null;
    def arr: if type == "array" then [.[] | objects] else [] end;
    ([$ev | arr[] | select(.event == "labeled" and .label.name == $l) | .created_at | strings | secs | numbers] | max) as $lab
    | ([$ac | arr[] | select(.after == $pr.headRefOid and .ref == ("refs/heads/" + $pr.headRefName)) | .timestamp | strings | secs | numbers] | max) as $push
    | {label: $l, state: (if $pr.isCrossRepository != false or $lab == null or $push == null then "unknown"
                          elif $lab > $push then "approved" else "stale" end),
       labeled_at: ($lab | if . then todate else null end), pushed_at: ($push | if . then todate else null end)}
  ' 2>/dev/null || jq -nc --arg l "$label" '{label: $l, state: "unknown"}'
}
if [ -n "${CI_APPROVAL_LABEL:-}" ] && [ "$(jq -r .verdict <<<"$out")" = GREEN ]; then
  ap=$(approval "$CI_APPROVAL_LABEL")
  out=$(jq -c --argjson a "$ap" '. + {approval: $a} | if $a.state == "approved" then . else .verdict = "NOT_APPROVED" end' <<<"$out") || { echo "error: could not read the approval state of PR $pr" >&2; exit 2; }
fi
if [ -n "$skipped_label" ] && [ "$(jq -r .verdict <<<"$out")" = GREEN ]; then
  echo "warning: approval label \"$skipped_label\" skipped because of --ci-only. That answers 'is CI green', not 'may this merge': merge through gate.sh without it." >&2
  out=$(jq -c '. + {approval: "skipped"}' <<<"$out") || { echo "error: could not mark the skipped approval label" >&2; exit 2; }
fi
echo "$out"
if [ -n "${SONAR_PROJECT:-}" ] && [ -n "${SONAR_TOKEN:-}" ]; then
  # The token goes in through stdin, so it does not show up in the process list.
  sonar=""
  nl=$'\n'
  case "$SONAR_TOKEN" in *'"'*|*'\'*|*"$nl"*) safe=0 ;; *) safe=1 ;; esac
  case "$SONAR_PROJECT" in *[!A-Za-z0-9._:-]*) safe=0 ;; esac
  if [ "$safe" = 1 ] && command -v curl >/dev/null 2>&1; then
    sonar=$(printf 'user = "%s:"\n' "$SONAR_TOKEN" | curl -s --max-time 20 -K - "https://sonarcloud.io/api/qualitygates/project_status?projectKey=$SONAR_PROJECT&pullRequest=$pr" | jq -r '.projectStatus.status // empty' 2>/dev/null)
  fi
  echo "sonar: ${sonar:-unknown}"
fi
case "$(jq -r .verdict <<<"$out")" in GREEN) exit 0 ;; PENDING|NO_CHECKS|CHECK_NOT_FOUND) exit 3 ;; *) exit 1 ;; esac
