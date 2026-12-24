#!/usr/bin/env bash
# Tests for scripts/packages.sh and scripts/check-packages.rb. No network, no
# package manager; runs in a second. CI runs it in the "packages" job.
#   scripts/test-packages.sh
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
fill="$here/packages.sh"
check="$here/check-packages.rb"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fails=0
n=0

ok() { n=$((n + 1)); echo "ok   $*"; }
bad() { n=$((n + 1)); fails=$((fails + 1)); echo "FAIL $*" >&2; }

# expect_fail <name> <message fragment> <command...>: the command must exit non-zero and say the fragment
expect_fail() {
  local name=$1 frag=$2; shift 2
  local out
  if out=$("$@" 2>&1); then bad "$name: expected a refusal, got success"; return; fi
  if printf '%s' "$out" | grep -qF -- "$frag"; then ok "$name"; else bad "$name: refused, but without \"$frag\": $out"; fi
}

h1=1111111111111111111111111111111111111111111111111111111111111111
h2=2222222222222222222222222222222222222222222222222222222222222222
h3=3333333333333333333333333333333333333333333333333333333333333333
sums="$work/SHA256SUMS.txt"
printf '%s  sonostune-linux-x86_64.tar.gz\n%s  sonostune-macos.zip\n%s  sonostune-windows.zip\n' "$h3" "$h1" "$h2" > "$sums"

# a good run
out="$work/good"
if "$fill" 1.2.3 "$sums" "$out" > "$work/good.log" 2>&1; then ok "fills a released version"; else bad "good run failed: $(cat "$work/good.log")"; fi
for f in Formula/sonostune.rb Casks/sonostune.rb \
  manifests/n/Nijkampr/Sonostune/1.2.3/Nijkampr.Sonostune.yaml \
  manifests/n/Nijkampr/Sonostune/1.2.3/Nijkampr.Sonostune.installer.yaml \
  manifests/n/Nijkampr/Sonostune/1.2.3/Nijkampr.Sonostune.locale.en-US.yaml; do
  [ -s "$out/$f" ] && ok "writes $f" || bad "missing $f"
done
if grep -rnE '@[A-Z0-9_]+@' "$out" > /dev/null 2>&1; then bad "a placeholder is left in the output"; else ok "no placeholder left"; fi
grep -qF 'releases/download/v#{version}/sonostune-macos.zip' "$out/Casks/sonostune.rb" && grep -q '^  version "1.2.3"' "$out/Casks/sonostune.rb" && ok "cask url has the tag and the real file name" || bad "cask url"
grep -q "$h1" "$out/Casks/sonostune.rb" && ok "cask has the mac sum" || bad "cask sum"
grep -q "$h3" "$out/Formula/sonostune.rb" && ok "formula has the linux sum" || bad "formula linux sum"
grep -q "$h2" "$out/manifests/n/Nijkampr/Sonostune/1.2.3/Nijkampr.Sonostune.installer.yaml" && ok "winget has the windows sum" || bad "winget sum"

if "$check" "$out" "$sums" > "$work/check.log" 2>&1; then ok "the checker accepts a good run"; else bad "checker rejected a good run: $(cat "$work/check.log")"; fi

# the same input twice gives the same files
"$fill" 1.2.3 "$sums" "$work/again" > /dev/null 2>&1
if diff -r "$out" "$work/again" > /dev/null; then ok "the output is the same each time"; else bad "the output differs between runs"; fi

# refusals
for v in "" 1 1.2 v1.2.3 1.2.3-rc1 1.2.3.4 01.2.3 1.2.x '1.2.3; rm' '../1.2.3'; do
  expect_fail "refuses version '$v'" "version" "$fill" "$v" "$sums" "$work/o-v"
done
[ ! -e "$work/o-v" ] && ok "a refused run writes nothing" || bad "a refused run left $work/o-v"

for gone in sonostune-macos.zip sonostune-windows.zip sonostune-linux-x86_64.tar.gz; do
  grep -vF "$gone" "$sums" > "$work/missing.txt"
  expect_fail "refuses when $gone is not in the sums" "$gone" "$fill" 1.2.3 "$work/missing.txt" "$work/o-m"
done
expect_fail "refuses a missing sums file" "SHA256SUMS" "$fill" 1.2.3 "$work/nope.txt" "$work/o-n"
: > "$work/empty.txt"
expect_fail "refuses an empty sums file" "sonostune-macos.zip" "$fill" 1.2.3 "$work/empty.txt" "$work/o-e"
sed "s/^$h1/${h1:0:63}/" "$sums" > "$work/short.txt"
expect_fail "refuses a short sum" "sonostune-macos.zip" "$fill" 1.2.3 "$work/short.txt" "$work/o-s"
sed "s/^$h1/${h1:0:63}g/" "$sums" > "$work/nothex.txt"
expect_fail "refuses a sum that is not hex" "sonostune-macos.zip" "$fill" 1.2.3 "$work/nothex.txt" "$work/o-h"
{ cat "$sums"; printf '%s  sonostune-macos.zip\n' "$h2"; } > "$work/twice.txt"
expect_fail "refuses two different sums for one file" "sonostune-macos.zip" "$fill" 1.2.3 "$work/twice.txt" "$work/o-t"
# a file that only ends in the right name is not the file
sed 's/  sonostune-macos.zip/  other-sonostune-macos.zip/' "$sums" > "$work/lookalike.txt"
expect_fail "refuses a look-alike name" "sonostune-macos.zip" "$fill" 1.2.3 "$work/lookalike.txt" "$work/o-l"
expect_fail "refuses a non-empty output folder" "not empty" "$fill" 1.2.3 "$sums" "$out"
expect_fail "needs three arguments" "Usage" "$fill" 1.2.3 "$sums"

# binary mode sums ("hash *name") are read too
sed 's/  /  */' "$sums" > "$work/star.txt"
"$fill" 1.2.3 "$work/star.txt" "$work/o-star" > /dev/null 2>&1 && grep -q "$h1" "$work/o-star/Casks/sonostune.rb" && ok "reads sums written in binary mode" || bad "binary mode sums"

# the checker catches what the filler would never make
cp -R "$out" "$work/broken"
sed -i.bak "s/$h1/$h2/" "$work/broken/Casks/sonostune.rb"; rm -f "$work/broken/Casks/sonostune.rb.bak"
expect_fail "checker: a wrong sum in the cask" "sonostune-macos.zip" "$check" "$work/broken" "$sums"
cp -R "$out" "$work/broken2"
echo "class Sonostune <" >> "$work/broken2/Formula/sonostune.rb"
expect_fail "checker: a Ruby syntax error" "Formula/sonostune.rb" "$check" "$work/broken2" "$sums"
cp -R "$out" "$work/broken3"
sed -i.bak '/NestedInstallerType/d' "$work/broken3"/manifests/n/Nijkampr/Sonostune/1.2.3/*.installer.yaml; rm -f "$work"/broken3/manifests/n/Nijkampr/Sonostune/1.2.3/*.bak
expect_fail "checker: a zip without NestedInstallerType" "needs NestedInstallerType" "$check" "$work/broken3" "$sums"
cp -R "$out" "$work/broken4"
sed -i.bak 's/^ManifestVersion: .*/ManifestVersion: 1.5.0/' "$work"/broken4/manifests/n/Nijkampr/Sonostune/1.2.3/*.yaml; rm -f "$work"/broken4/manifests/n/Nijkampr/Sonostune/1.2.3/*.bak
expect_fail "checker: the wrong manifest version" "ManifestVersion" "$check" "$work/broken4" "$sums"
cp -R "$out" "$work/broken5"
mv "$work/broken5/manifests/n/Nijkampr/Sonostune/1.2.3" "$work/broken5/manifests/n/Nijkampr/Sonostune/1.2.4"
expect_fail "checker: folder and PackageVersion disagree" "PackageVersion" "$check" "$work/broken5" "$sums"
cp -R "$out" "$work/broken6"
sed -i.bak 's#releases/download/v1.2.3/sonostune-windows.zip#releases/download/v1.2.3/other.zip#' "$work"/broken6/manifests/n/Nijkampr/Sonostune/1.2.3/*.installer.yaml; rm -f "$work"/broken6/manifests/n/Nijkampr/Sonostune/1.2.3/*.bak
expect_fail "checker: an installer url that is not a release file" "InstallerUrl" "$check" "$work/broken6" "$sums"

cp -R "$out" "$work/broken7"
sed -i.bak "s/$h2/$h1/" "$work"/broken7/manifests/n/Nijkampr/Sonostune/1.2.3/*.installer.yaml; rm -f "$work"/broken7/manifests/n/Nijkampr/Sonostune/1.2.3/*.bak
expect_fail "checker: a wrong sum in the winget installer" "InstallerSha256" "$check" "$work/broken7" "$sums"
cp -R "$out" "$work/broken8"
sed -i.bak 's#download/v1.2.3/#download/v1.2.2/#' "$work"/broken8/manifests/n/Nijkampr/Sonostune/1.2.3/*.installer.yaml; rm -f "$work"/broken8/manifests/n/Nijkampr/Sonostune/1.2.3/*.bak
expect_fail "checker: an installer url for another version" "InstallerUrl is for version" "$check" "$work/broken8" "$sums"
cp -R "$out" "$work/broken9"
sed -i.bak 's#^  version "1.2.3"#  version "1.2.2"#' "$work/broken9/Casks/sonostune.rb"; rm -f "$work/broken9/Casks/sonostune.rb.bak"
expect_fail "checker: a cask url for another version" "not for one version" "$check" "$work/broken9" "$sums"

echo "$n checks, $fails failed"
[ "$fails" -eq 0 ]
