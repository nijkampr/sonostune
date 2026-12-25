#!/usr/bin/env bash
# The release build on an emulator (.github/workflows/android-e2e.yml, job release-apk, #42).
#   android-release-e2e.sh <v1.apk> <v1 version> <v2.apk> <v2 version> <other-key.apk>
# v1 and v2 are release builds with rising versions, signed with the same key. other-key.apk has a
# higher version too, but another key. The script checks that:
#   1. v1 installs, and v2 installs over it (an update, no uninstall, the app's data would stay)
#   2. the system says the new version, which is the version code scripts/android-release.py gives
#   3. an APK with another key does not install over it, and an older version does not either
#   4. the shrunk release build starts, stays up, shows its window and does not crash (the screen reader
#      bridge finds GameActivity's view by field name, and Rust calls Bridge by name: both break if the
#      shrinking removed or renamed them)
# The emulator must be running. What it writes goes to $E2E_OUT.
set -u

V1=$1 V1_VERSION=$2 V2=$3 V2_VERSION=$4 OTHER=$5
PKG=nl.itsrene.tune
OUT="${E2E_OUT:-e2e-out}"
mkdir -p "$OUT"

finish() {
  status=$?
  adb logcat -d > "$OUT/logcat.txt" 2>&1
  if [ "$status" -ne 0 ]; then
    echo "--- a crash of the app, if there was one ---"
    grep -A 12 'FATAL EXCEPTION' "$OUT/logcat.txt" | head -n 30
    echo "--- the last of logcat (all of it is in $OUT/logcat.txt) ---"
    tail -n 60 "$OUT/logcat.txt"
  fi
}
trap finish EXIT

fail() {
  echo "FAILED: $*"
  exit 1
}

code_of() { python3 -I scripts/android-release.py version --from "$1" | cut -d' ' -f2; }
installed() { adb shell dumpsys package "$PKG" | tr -d '\r' | grep -m1 "$1=" | sed "s/.*$1=\([^ ]*\).*/\1/"; }

adb wait-for-device
adb uninstall "$PKG" > /dev/null 2>&1 || true

# 1 and 2. install, then update over it
adb install "$V1" || fail "version $V1_VERSION did not install"
[ "$(installed versionCode)" = "$(code_of "$V1_VERSION")" ] || fail "after the first install the version code is $(installed versionCode), expected $(code_of "$V1_VERSION")"
echo "ok: $V1_VERSION installed with version code $(installed versionCode)"
adb install -r "$V2" || fail "version $V2_VERSION did not install over $V1_VERSION"
[ "$(installed versionCode)" = "$(code_of "$V2_VERSION")" ] || fail "after the update the version code is $(installed versionCode), expected $(code_of "$V2_VERSION")"
[ "$(installed versionName)" = "$V2_VERSION" ] || fail "after the update the version name is $(installed versionName), expected $V2_VERSION"
echo "ok: updated to $V2_VERSION without uninstalling"

# 3. what must not install over it
out=$(adb install -r "$OTHER" 2>&1 || true)
echo "$out" | grep -q 'INSTALL_FAILED_UPDATE_INCOMPATIBLE' || fail "an APK with another key was not refused as expected: $out"
echo "ok: another key is refused"
out=$(adb install -r "$V1" 2>&1 || true)
echo "$out" | grep -q 'INSTALL_FAILED_VERSION_DOWNGRADE' || fail "an older version was not refused as expected: $out"
echo "ok: an older version is refused"
[ "$(installed versionName)" = "$V2_VERSION" ] || fail "the refused installs changed the installed version to $(installed versionName)"

# 4. the shrunk build starts
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
launcher_up() { adb shell dumpsys activity activities | grep -i 'topResumedActivity\|mResumedActivity' | grep -qi launcher; }
for _ in $(seq 1 60); do launcher_up && break; sleep 1; done
sleep 5
adb logcat -c
adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" || fail "the app did not start"
shown=
for _ in $(seq 1 60); do
  if adb shell dumpsys activity activities | tr -d '\r' | grep -i 'topResumedActivity\|mResumedActivity' | grep -q "$PKG/"; then shown=yes; break; fi
  sleep 1
done
[ -n "$shown" ] || fail "the window of the release build did not come to the front within 60 seconds"
# the screen reader bridge and the library load run at start; give a late crash time to show
sleep 20
[ -n "$(adb shell pidof "$PKG" | tr -d '\r')" ] || fail "the release build is not running 20 seconds after it started"
adb shell dumpsys activity activities | tr -d '\r' | grep -i 'topResumedActivity\|mResumedActivity' | grep -q "$PKG/" || fail "the window of the release build is no longer in front"
adb logcat -d > "$OUT/logcat-start.txt" 2>&1
if python3 -I scripts/android-ui.py crashes "$OUT/logcat-start.txt" "$PKG" > "$OUT/crash-lines.txt"; then
  echo "ok: the release build is up and did not crash"
else
  cat "$OUT/crash-lines.txt"
  fail "the release build crashed"
fi
