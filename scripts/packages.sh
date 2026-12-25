#!/usr/bin/env bash
# Fill the package templates in packaging/ for one released version.
#   scripts/packages.sh <version> <SHA256SUMS.txt> <out-dir>
#   scripts/packages.sh 0.5.1 SHA256SUMS.txt out
# Writes Formula/sonostune.rb and Casks/sonostune.rb (a Homebrew tap) and
# manifests/n/Nijkampr/Sonostune/<version>/*.yaml (winget-pkgs). The file names
# are the ones release.yml builds and the sums come from the release's
# SHA256SUMS.txt. Publishes nothing and reaches no network.
# Refuses, and writes nothing, when the version is not X.Y.Z, a release file
# has no sum (or two different ones, or one that is not 64 hex digits), or the
# output folder is not empty. See docs/packages.md.
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "Usage: scripts/packages.sh <version> <SHA256SUMS.txt> <out-dir>, for example: scripts/packages.sh 0.5.1 SHA256SUMS.txt out" >&2
  exit 2
fi
version=$1
sums=$2
out=$3
root=$(cd "$(dirname "$0")/.." && pwd)

# the same shape the release uses: a tag vX.Y.Z, no leading zeros
if ! printf '%s' "$version" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'; then
  echo "The version \"$version\" is not X.Y.Z (for example 0.5.1), without a leading v. Use the number from Cargo.toml." >&2
  exit 1
fi
if [ ! -r "$sums" ]; then
  echo "Cannot read $sums. Download SHA256SUMS.txt from the release first." >&2
  exit 1
fi
if [ -e "$out" ] && [ -n "$(ls -A "$out" 2>/dev/null)" ]; then
  echo "The output folder $out is not empty. Use a new folder, so files of two versions never mix." >&2
  exit 1
fi

macos_file=sonostune-macos.zip
windows_file=sonostune-windows.zip
linux_file=sonostune-linux-x86_64.tar.gz

# the sum of one file: exactly one line whose name is exactly the file
sum_of() {
  local file=$1 found
  found=$(awk -v f="$file" '{ name = $2; sub(/^\*/, "", name); if (NF == 2 && name == f) print $1 }' "$sums")
  if [ -z "$found" ]; then
    echo "$sums has no sum for $file. Is the release complete? Check that its files and SHA256SUMS.txt are all there." >&2
    return 1
  fi
  if [ "$(printf '%s\n' "$found" | sort -u | wc -l)" -ne 1 ]; then
    echo "$sums lists $file more than once with different sums. Download SHA256SUMS.txt again." >&2
    return 1
  fi
  found=$(printf '%s\n' "$found" | head -n1)
  if ! printf '%s' "$found" | grep -Eq '^[0-9a-f]{64}$'; then
    echo "The sum for $file in $sums is not 64 lowercase hex digits. Download SHA256SUMS.txt again." >&2
    return 1
  fi
  printf '%s' "$found"
}

macos_sum=$(sum_of "$macos_file")
windows_sum=$(sum_of "$windows_file")
linux_sum=$(sum_of "$linux_file")

tmp=$(mktemp -d "${TMPDIR:-/tmp}/packages.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# everything is in [0-9a-z.-]: safe inside sed
fill() {
  sed -e "s/@VERSION@/$version/g" \
      -e "s/@MACOS_FILE@/$macos_file/g" -e "s/@MACOS_SHA256@/$macos_sum/g" \
      -e "s/@WINDOWS_FILE@/$windows_file/g" -e "s/@WINDOWS_SHA256@/$windows_sum/g" \
      -e "s/@LINUX_X86_64_FILE@/$linux_file/g" -e "s/@LINUX_X86_64_SHA256@/$linux_sum/g" \
      "$1" > "$2"
  if grep -nE '@[A-Z0-9_]+@' "$2" >&2; then
    echo "$1 has a placeholder that scripts/packages.sh does not fill (shown above)." >&2
    exit 1
  fi
}

winget_dir="$tmp/manifests/n/Nijkampr/Sonostune/$version"
mkdir -p "$tmp/Formula" "$tmp/Casks" "$winget_dir"
fill "$root/packaging/homebrew/Formula/sonostune.rb.in" "$tmp/Formula/sonostune.rb"
fill "$root/packaging/homebrew/Casks/sonostune.rb.in" "$tmp/Casks/sonostune.rb"
for t in "$root"/packaging/winget/*.yaml.in; do
  name=$(basename "$t" .in)
  fill "$t" "$winget_dir/$name"
done

mkdir -p "$out"
cp -R "$tmp"/. "$out"/
echo "Wrote the Homebrew formula and cask and the winget manifests for $version to $out."
