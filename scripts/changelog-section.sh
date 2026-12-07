#!/usr/bin/env bash
# Print the CHANGELOG.md section for one version, without its heading.
#   scripts/changelog-section.sh 0.2.0
# The heading may carry a date: "## 0.2.0 (2026-12-07)". The section runs up to
# the next "## " heading. Exits 1 with a plain message when the section is
# missing or has no "- " bullet. The CI guard, the release check and the
# release notes all use this, so they can't drift apart.
set -euo pipefail

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
  echo "Usage: scripts/changelog-section.sh <version>, for example 0.2.0." >&2
  exit 2
fi
version=$1
changelog=${CHANGELOG_FILE:-CHANGELOG.md}

section=$(awk -v want="$version" '
  /^## / { if (found) exit; split(substr($0, 4), a, " "); if (a[1] == want) { found = 1; seen = 1 } next }
  found { print }
  END { if (!seen) exit 3 }
' "$changelog") || {
  echo "$changelog has no section \"## $version\". Add it, merge it and try again." >&2
  exit 1
}

if ! printf '%s\n' "$section" | grep -q '^- '; then
  echo "$changelog has no bullet (a line starting with \"- \") under \"## $version\". Write what changed for people who use sonostune, then try again." >&2
  exit 1
fi

printf '%s\n' "$section"
