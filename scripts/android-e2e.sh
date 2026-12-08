#!/usr/bin/env bash
# The Android emulator test (.github/workflows/android-e2e.yml). The emulator must be running, and the
# debug APK built. It starts the fake speaker on this computer, starts the app with the fake's address,
# presses Pause through the app's service, and checks the fake went from playing to paused.
# Everything it writes (the fake's log, logcat) goes to $E2E_OUT so CI can keep it.
set -u

APK="${APK:-android/app/build/outputs/apk/debug/app-debug.apk}"
OUT="${E2E_OUT:-e2e-out}"
PKG=nl.itsrene.tune.debug
# the emulator reaches the computer's loopback at 10.0.2.2
ADDRESS=10.0.2.2:1400
FAKE_LOG="$OUT/fake.log"
mkdir -p "$OUT"

finish() {
  status=$?
  adb logcat -d > "$OUT/logcat.txt" 2>&1
  adb shell dumpsys activity services "$PKG" > "$OUT/services.txt" 2>&1
  adb shell dumpsys notification --noredact > "$OUT/notifications.txt" 2>&1
  pkill -f 'fake_device-' || true
  if [ "$status" -ne 0 ]; then
    echo "--- the fake speaker's log ---"
    cat "$FAKE_LOG" 2>/dev/null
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

# wait_for <seconds> <what it waits for> <command...>: run the command until it succeeds
wait_for() {
  limit=$1
  what=$2
  shift 2
  for _ in $(seq 1 "$limit"); do
    if "$@"; then
      echo "ok: $what"
      return 0
    fi
    sleep 1
  done
  fail "$what did not happen within $limit seconds"
}

fake_said() { grep -q -- "$1" "$FAKE_LOG" 2>/dev/null; }

# 1. the fake speaker: a Spotify track, playing
echo "starting the fake speaker"
SONOSTUNE_FAKE_BIND=127.0.0.1:1400 SONOSTUNE_FAKE_ADVERTISE="$ADDRESS" SONOSTUNE_FAKE_SECONDS=900 \
  cargo test --locked --test fake_device serve_for_the_emulator -- --ignored --nocapture > "$FAKE_LOG" 2>&1 &
wait_for 120 "the fake speaker is listening" fake_said "listening on"
wait_for 10 "the fake speaker is playing" fake_said "TransportState=PLAYING"

# 2. install, allow the notification, start the app with the fake's address (a debug build reads it)
# `adb root` works on the google_apis emulator image. The service is not exported, so only root may start it from adb.
adb root > /dev/null 2>&1
adb wait-for-device
adb install -r "$APK" || fail "the APK did not install"
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS
# A fresh emulator says it has booted while it is still setting up (the launcher, the user's unlock). An app
# started in that time can be closed again, so wait for the launcher, then start the app, and start it again if
# the fake still has not heard from it.
launcher_up() { adb shell dumpsys activity activities | grep -i 'topResumedActivity\|mResumedActivity' | grep -qi launcher; }
for _ in $(seq 1 60); do launcher_up && break; sleep 1; done
sleep 10
# 3. the app's service asks the fake what is playing: the emulator reaches the fake
for try in 1 2 3; do
  echo "starting the app (try $try)"
  adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" --es address "$ADDRESS" || fail "the app did not start"
  for _ in $(seq 1 60); do fake_said "asked " && break; sleep 1; done
  fake_said "asked " && break
done
wait_for 5 "the app asked the fake speaker what is playing" fake_said "asked "

# 4. Pause, as the notification's button does it: the service's own action
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.PAUSE || fail "the service did not take the Pause action"
wait_for 60 "the fake speaker was paused" fake_said "TransportState=PAUSED_PLAYBACK"
fake_said "asked Pause" || fail "the fake went to paused without being sent Pause"
echo "PASSED: the app paused the fake speaker"
