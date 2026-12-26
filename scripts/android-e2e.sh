#!/usr/bin/env bash
# The Android emulator test (.github/workflows/android-e2e.yml). The emulator must be running, and the
# debug APK built. It starts the fake speaker on this computer, starts the app with the fake's address,
# presses Pause through the app's service, and checks the fake went from playing to paused. Then it leaves the
# app the way the system closes it, waits, and fails if the Rust side keeps calling into the dead activity (#102).
# Everything it writes (the fake's log, logcat) goes to $E2E_OUT so CI can keep it.
set -u

APK="${APK:-android/app/build/outputs/apk/debug/app-debug.apk}"
OUT="${E2E_OUT:-e2e-out}"
PKG=nl.itsrene.tune.debug
# the emulator reaches the computer's loopback at 10.0.2.2
ADDRESS=10.0.2.2:1400
# the fake speaker's unit id: the window names it for the address, and the buttons only act on that speaker
UNIT=RINCON_FAKE01400
FAKE_LOG="$OUT/fake.log"
mkdir -p "$OUT"
# a file at this path makes the fake put itself back as it started (step 6c changes it); absolute, as the fake runs elsewhere
FAKE_RESET="$(cd "$OUT" && pwd)/fake-reset"
rm -f "$FAKE_RESET"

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

# crashed <logcat file>: succeeds when our app crashed in that log, and says where. A Java exception is one way; a signal or
# an abort in the Rust library is the other, and it ends the process with no exception (scripts/android-ui.py crashes).
crashed() {
  if python3 -I scripts/android-ui.py crashes "$1" "$PKG" > "$OUT/crash-lines.txt"; then
    return 1
  fi
  cat "$OUT/crash-lines.txt"
  return 0
}
crashed_now() {
  adb logcat -d > "$OUT/logcat-now.txt" 2>&1
  crashed "$OUT/logcat-now.txt"
}

fail() {
  echo "FAILED: $*"
  exit 1
}

# wait_for <seconds> <what it waits for> <command...>: run the command until it succeeds
wait_for() {
  limit=$1
  what=$2
  shift 2
  # by the clock, not by counting turns: a helper that takes long itself (the seek helpers swipe and read the tree) must not stretch the limit.
  # HELPER_UNTIL is the second by which a helper has to give up, so a failure is reported about when it says it will be.
  end=$((SECONDS + limit))
  while [ "$SECONDS" -lt "$end" ]; do
    HELPER_UNTIL=$end
    if "$@"; then
      echo "ok: $what"
      HELPER_UNTIL=
      return 0
    fi
    sleep 1
  done
  HELPER_UNTIL=
  fail "$what did not happen within $limit seconds"
}

fake_said() { grep -q -- "$1" "$FAKE_LOG" 2>/dev/null; }

# 1. the fake speaker: a Spotify track, playing. SONOSTUNE_FAKE_SECONDS has to outlive the whole test (about 9 minutes and more with the steps of the pages under More)
echo "starting the fake speaker"
SONOSTUNE_FAKE_BIND=127.0.0.1:1400 SONOSTUNE_FAKE_ADVERTISE="$ADDRESS" SONOSTUNE_FAKE_SECONDS=1500 SONOSTUNE_FAKE_RESET="$FAKE_RESET" \
  cargo test --locked --test fake_device serve_for_the_emulator -- --ignored --nocapture > "$FAKE_LOG" 2>&1 &
wait_for 120 "the fake speaker is listening" fake_said "listening on"
wait_for 10 "the fake speaker is playing" fake_said "TransportState=PLAYING"

# 2. install, allow the notification, start the app with the fake's address (a debug build reads it)
# `adb root` works on the google_apis emulator image. The service is not exported, so only root may start it from adb.
adb root > /dev/null 2>&1
adb wait-for-device
# Android freezes the processes of cached apps, and API 36 froze the window's process after the swipe at the end of the first block, so
# its destroy was never logged. The setting is the "Suspend execution for cached apps" switch of the developer options. It is set here,
# before the app is installed and first opened, so every part of the test runs with it (it was set after the swipe block before, and
# the swipe block is the one that needs it). It is read back: a setting that is not "disabled" now stops the run, because the swipe
# check below would otherwise fail for a reason that has nothing to do with the app.
adb shell settings put global cached_apps_freezer disabled
freezer_setting=$(adb shell settings get global cached_apps_freezer | tr -d '\r')
echo "cached_apps_freezer setting: $freezer_setting"
[ "$freezer_setting" = disabled ] || fail "could not switch the freezer of cached apps off: the setting reads '$freezer_setting'"
sleep 2
echo "freezer in the system's own words: $(adb shell dumpsys activity settings 2>/dev/null | tr -d '\r' | grep -m 1 'use_freezer' || echo 'not listed')"
echo "freezer log line: $(adb logcat -d | grep -m 1 'Freezer \(disabled\|enabled\)' | tr -d '\r' || true)"
adb install -r "$APK" || fail "the APK did not install"
# a crash line from before this run (an earlier install on the same emulator) is not this run's: the crash checks read from here. A crash
# fails the script at once, so a line is never reported in one step and counted again in a later one.
adb logcat -c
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
  adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" --es address "$ADDRESS" --es unit "$UNIT" || fail "the app did not start"
  for _ in $(seq 1 60); do fake_said "asked " && break; sleep 1; done
  fake_said "asked " && break
done
wait_for 5 "the app asked the fake speaker what is playing" fake_said "asked "

# 3b. the window's own search (it starts at launch, and finds nothing here: the emulator's network does not pass multicast)
# takes the multicast lock and lets it go (#35). This is the only run of the Java and JNI side on a real build.
lock_events() { adb logcat -d -s sonostune | grep -c "$1"; }
wait_for 90 "the search let the multicast lock go" sh -c "adb logcat -d -s sonostune | grep -q 'multicast lock released'"
[ "$(lock_events 'multicast lock held')" -ge 1 ] || fail "the search never took the multicast lock"
echo "ok: the search took the multicast lock and let it go"

# a picture of the window at the phone's size and density, kept with the logs (the window has found no speaker here)
adb exec-out screencap -p > "$OUT/window.png" 2>/dev/null || echo "no screenshot"

# 4. Pause, as the notification's button does it: the service's own action
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.PAUSE --es address "$ADDRESS" --es unit "$UNIT" || fail "the service did not take the Pause action"
wait_for 60 "the fake speaker was paused" fake_said "TransportState=PAUSED_PLAYBACK"
fake_said "asked Pause" || fail "the fake went to paused without being sent Pause"
echo "PASSED: the app paused the fake speaker"

# 4b. the media session (#39): the notification's buttons and the phone's media keys, with no window involved. After the
# Pause above the session says "paused"; Play and Next come in as media keys, the volume key as a key with the screen off.
adb shell cmd media_session help > "$OUT/media-session-help.txt" 2>&1
media_session_up() { adb shell dumpsys media_session | grep -q "$PKG"; }
wait_for 30 "the media session is up" media_session_up
media_notification_up() { adb shell dumpsys notification --noredact | grep -q 'MediaStyle'; }
wait_for 30 "the notification is a media notification" media_notification_up
adb shell dumpsys media_session > "$OUT/media-session-paused.txt" 2>&1
# the phone's volume keys are the phone's own while the speaker is paused, and the speaker's only while it plays
session_volume() { adb shell dumpsys media_session | awk '/^ *sonostune nl.itsrene.tune.debug/ {f=1} f && /volumeType=/ {print $1; exit}'; }
paused_keys_are_local() { session_volume | grep -q 'volumeType=LOCAL'; }
playing_keys_are_remote() { session_volume | grep -q 'volumeType=REMOTE'; }
wait_for 30 "the volume keys are the phone's own while the speaker is paused" paused_keys_are_local
# A media key, the way Android routes it: `cmd media_session dispatch`. Android sends it to the session it takes for the
# media button session, and which that is depends on the system's own bookkeeping (on the emulator image it stayed unset
# for a session that had played, see media-session-paused.txt). When it does not arrive, the same key goes to the session
# through its controller (the service takes it by number in a debug build), which still runs the session's callbacks.
press_media_key() {
  name=$1; code=$2; marker=$3
  adb shell cmd media_session dispatch "$name" || fail "could not send the $name key"
  for _ in $(seq 1 10); do fake_said "$marker" && break; sleep 1; done
  if fake_said "$marker"; then
    echo "ok: the $name key was routed by Android to the session and reached the fake speaker"
  else
    echo "note: Android did not route the $name key to the session; sending it to the session directly"
    adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a android.intent.action.MEDIA_BUTTON --ei key_code "$code" --es address "$ADDRESS" --es unit "$UNIT" || fail "the service did not take the $name key"
    wait_for 30 "the $name key reached the fake speaker through the session" fake_said "$marker"
  fi
}
press_media_key play 126 "asked Play"
# give the service a moment to read the speaker again, so the session says playing before the next key
sleep 5
press_media_key next 87 "asked Next"
wait_for 30 "the volume keys are the speaker's while it plays" playing_keys_are_remote
# the window names the speaker's unit id for the address; a different unit there is refused, and nothing is sent to it
nexts() { grep -c 'asked Next' "$FAKE_LOG"; }
before=$(nexts)
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.NEXT --es address "$ADDRESS" --es unit RINCON_SOMEONE_ELSE || fail "the service did not take the next button"
sleep 6
[ "$(nexts)" = "$before" ] || fail "a button reached a speaker that is not the one the window named"
adb exec-out screencap -p > "$OUT/other-speaker.png" 2>/dev/null || true
adb shell dumpsys notification --noredact > "$OUT/notification-other-speaker.txt" 2>&1
grep -q 'Open sonostune\|open sonostune' "$OUT/notification-other-speaker.txt" || fail "the notification does not say to open sonostune when another speaker answers"
echo "ok: a different speaker at the address is refused and the notification says to open sonostune"
# the right unit again, so the rest of the run is as before
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.REFRESH --es address "$ADDRESS" --es unit RINCON_FAKE01400 || fail "the service did not take the unit again"
sleep 4
adb shell dumpsys media_session > "$OUT/media-session-playing.txt" 2>&1
# the volume keys with the screen off, outside the app: the session's remote volume takes them while it plays
volume_asked() { fake_said "asked SetRelative"; }
! volume_asked || fail "the fake was asked for a volume change before any key was pressed"
adb shell input keyevent KEYCODE_SLEEP || fail "could not switch the screen off"
sleep 3
adb shell input keyevent KEYCODE_VOLUME_UP
for _ in $(seq 1 15); do volume_asked && break; sleep 1; done
# the screen back on and unlocked, so the next step starts as it always did
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard > /dev/null 2>&1
sleep 2
if volume_asked; then
  echo "ok: the volume key with the screen off was routed by Android to the session and reached the fake speaker"
else
  # Android only sends a volume key to a remote session when it thinks something plays; on the emulator it did not
  echo "note: Android did not route the volume key to the session; asking the session to adjust its volume directly"
  adb shell dumpsys media_session > "$OUT/media-session-volume.txt" 2>&1
  adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.VOLUME --ei adjust 1 --es address "$ADDRESS" --es unit "$UNIT" || fail "the service did not take the volume step"
  wait_for 30 "the session's volume step reached the fake speaker" volume_asked
fi
adb logcat -d -s sonostune | grep 'volume keys' | tail -n 3
# what the service costs while the speaker plays and the screen is on: how often it asks the fake
asked_lines() { grep -c 'fake speaker: asked ' "$FAKE_LOG"; }
before=$(asked_lines)
sleep 45
after=$(asked_lines)
echo "the fake was asked $((after - before)) things in 45 seconds while it plays (the screen on, nobody pressing anything)"
adb shell dumpsys batterystats --charged "$PKG" > "$OUT/batterystats.txt" 2>&1
echo "PASSED: play, next and the volume key worked through the media session"

# 4c. the share menu (#41): a link shared to the app waits for a room and a yes, so the fake speaker must be asked
# nothing but reads. A share that is not a link or an audio file is dropped. Nothing shared is played here.
# everything the fake was asked that is not a read: any request that is not Get... or a Browse counts as a change
writes() { grep 'fake speaker: asked ' "$FAKE_LOG" | grep -v -E 'asked (Get|Browse|ListAlarms)' | wc -l | tr -d ' '; }
before=$(writes)
adb shell "am start -n $PKG/nl.itsrene.tune.ShareActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT 'Radio http://10.0.2.2:1400/radio.mp3'" || fail "the share did not start"
wait_for 30 "the app took the shared link" sh -c "adb logcat -d -s sonostune | grep -q 'something was shared: text'"
adb shell "am start -n $PKG/nl.itsrene.tune.ShareActivity -a android.intent.action.SEND -t image/png" || fail "the second share did not start"
wait_for 30 "the app dropped a share it can't use" sh -c "adb logcat -d -s sonostune | grep -q 'something was shared: nothing usable'"
# a send aimed straight at the window, not through the share entry, is ignored
adb shell "am start -n $PKG/nl.itsrene.tune.MainActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT 'http://10.0.2.2:1400/direct.mp3'" || fail "the direct send did not start"
wait_for 30 "the app ignored a send that did not come through the share entry" sh -c "adb logcat -d -s sonostune | grep -q 'did not come through the share entry'"
sleep 8
[ "$(writes)" = "$before" ] || fail "something shared reached the speaker before a room was picked and confirmed"
adb exec-out screencap -p > "$OUT/shared.png" 2>/dev/null || true
echo "PASSED: a shared link waits for a room and a yes, and nothing reached the fake speaker"

# 5. leave the app and let the system close the window (#102). "Don't keep activities" makes Android destroy the
# activity as soon as the person goes home, which is what happens when it needs the memory or the person swipes
# the app away. The Rust side must then stop calling into it, and the app must open again afterwards.
LOOP_LINE='after GameActivity was destroyed'
# a few of these lines are normal: the last event loop turn can run once more as the activity goes. A loop is thousands.
LOOP_LIMIT=20
# logcat since the mark: logcat is not cleared, so a failure still has all of it
mark_logcat() { MARK=$(adb logcat -d | wc -l); }
since_mark() { adb logcat -d | tail -n +"$((MARK + 1))"; }
window_events() { since_mark | grep -c "$1"; }
destroyed() { since_mark | grep -q APP_CMD_DESTROY; }
top_activity() { adb shell dumpsys activity activities | grep -i 'topResumedActivity\|mResumedActivity' | head -n 2; }
cp_logcat() { since_mark > "$OUT/$1" 2>&1; }

mark_logcat
echo "on top before leaving:"; top_activity
adb shell cmd activity help > "$OUT/activity-help.txt" 2>&1
# the window's process is the package name; the notification's service is "$PKG:player". pidof matches whole names.
main_pid=$(adb shell pidof "$PKG" | tr -d '\r')
player_pid=$(adb shell pidof "$PKG:player" | tr -d '\r')
[ -n "$main_pid" ] || fail "the window's process is not running before leaving"
[ -n "$player_pid" ] || fail "the notification's service is not in its own process ($PKG:player)"
echo "window process $main_pid, service process $player_pid"
# Leave the way a person closes an app: Home, open the recent apps, swipe the app's card away. (Home alone only
# stops the window. "Don't keep activities" and Back did not destroy it on this emulator image.)
# A flick sometimes misses the card (#116), so each attempt starts from Home again, opens the recent apps afresh,
# flicks, and checks for the destroy before the next one. If no flick works, the last resort removes the app's task,
# which is what a swipe does to it (see below). The result of each attempt goes to $OUT/swipe.txt.
# the screen size, so the swipe fits any emulator: "Physical size: 1080x2400"
size=$(adb shell wm size | tr -d '\r' | grep -o '[0-9]*x[0-9]*' | tail -n 1)
width=${size%x*}
height=${size#*x}
[ -n "$width" ] && [ -n "$height" ] || fail "could not read the screen size"
mid_x=$((width / 2))
# wait_destroyed <seconds>: true as soon as the destroy shows in the log
wait_destroyed() {
  for _ in $(seq 1 "$1"); do destroyed && return 0; sleep 1; done
  destroyed
}
# the app's task id (the first match: the emulator runs one app), from the system's list of tasks ("Task{4f1c2 #57 type=standard A=10150:nl.itsrene.tune.debug ...")
# The format of that line differs between Android versions (an API 34 run once gave nothing), so there are three ways in: the Task{} line,
# the activity records ("ActivityRecord{... nl.itsrene.tune.debug/.MainActivity t8}"), and the stacks ("taskId=8: nl.itsrene.tune.debug/..."). The dumps are kept in $OUT.
task_id() {
  adb shell dumpsys activity activities | tr -d '\r' > "$OUT/activities.txt" 2>&1
  adb shell am stack list | tr -d '\r' > "$OUT/stack-list.txt" 2>&1
  id=$(grep -o 'Task{[^}]*' "$OUT/activities.txt" | grep -F "$PKG" | grep -o '#[0-9]*' | head -n 1 | tr -d '#')
  [ -n "$id" ] || id=$(grep -F "$PKG/" "$OUT/activities.txt" | grep -o ' t[0-9][0-9]*[ }]' | head -n 1 | tr -d ' t}')
  [ -n "$id" ] || id=$(grep -F "$PKG/" "$OUT/stack-list.txt" | grep -o 'taskId=[0-9]*' | head -n 1 | cut -d= -f2)
  echo "$id"
}
: > "$OUT/swipe.txt"
swiped=no
task_gone=no
# The card of the most recent app sits in the middle; flick it up and off the screen. Different speeds and
# start points, since the card needs a fast enough swipe, and the recents screen is not always ready.
# E2E_SKIP_FLICKS=1 skips the flicks, to try the task removal below by itself (a debug switch, see android/README.md).
attempt=0
if [ "${E2E_SKIP_FLICKS:-}" = 1 ]; then
  echo "E2E_SKIP_FLICKS is set: skipping the flicks" | tee -a "$OUT/swipe.txt"
else
  for round in 1 2 3; do
    for flick in "$((height / 2)) $((height / 24)) 60" "$((height * 5 / 8)) $((height / 48)) 100" "$((height * 4 / 10)) $((height / 24)) 40" "$((height * 11 / 20)) $((height / 12)) 80" "$((height * 11 / 20)) $((height / 40)) 250"; do
      attempt=$((attempt + 1))
      read -r from_y to_y ms <<< "$flick"
      adb shell input keyevent KEYCODE_HOME || fail "could not press Home"
      sleep 2
      adb shell input keyevent KEYCODE_APP_SWITCH || fail "could not open the recent apps"
      sleep 3
      [ "$attempt" -eq 1 ] && { adb exec-out screencap -p > "$OUT/recents.png" 2>/dev/null || true; }
      adb shell input swipe "$mid_x" "$from_y" "$mid_x" "$to_y" "$ms" || fail "could not swipe"
      if wait_destroyed 10; then
        echo "attempt $attempt (flick $from_y to $to_y in $ms ms): the window closed" | tee -a "$OUT/swipe.txt"
        swiped=yes
        break 2
      fi
      echo "attempt $attempt (flick $from_y to $to_y in $ms ms): the window is still there" | tee -a "$OUT/swipe.txt"
      adb exec-out screencap -p > "$OUT/recents-after-$attempt.png" 2>/dev/null || true
      # a flick that removed the task leaves nothing to flick at: stop, and look for the destroy below. Only when
      # dumpsys answered and the task is not in it: an empty answer says nothing about the task.
      tid=$(task_id)
      if [ -s "$OUT/activities.txt" ] && [ -z "$tid" ]; then
        echo "attempt $attempt: the app's task is gone, so no more flicks" | tee -a "$OUT/swipe.txt"
        task_gone=yes
        break 2
      fi
    done
  done
fi
if [ "$task_gone" = yes ]; then
  # the flick worked on the task but the destroy line has not come: give it longer, and if it still does not, say what was seen
  wait_destroyed 30 || {
    pid_now=$(adb shell pidof "$PKG" | tr -d '\r')
    frozen=$(since_mark | grep -c "freezing ${pid_now:-$main_pid} " || true)
    fail "the app's task is gone but its destroy was never logged (APP_CMD_DESTROY): the window's process is ${pid_now:-gone}, the log says it was frozen $frozen time(s), $(adb shell settings get global cached_apps_freezer | tr -d '\r') is the freezer setting"
  }
  swiped=yes
fi
if [ "$swiped" = no ]; then
  # Swiping the card makes the system remove the app's task (the same thing as "am stack remove" on its stack), which
  # finishes its activities and destroys them. Do that by hand if no flick landed, and say so loudly.
  echo "WARNING: the swipe never landed, used am stack remove" | tee -a "$OUT/swipe.txt"
  echo "::warning title=android-e2e::the swipe never landed, used am stack remove (the test passed only through the fallback)"
  id=$(task_id)
  echo "the app's task id: '$id'" | tee -a "$OUT/swipe.txt"
  [ -n "$id" ] || fail "could not find the app's task to remove"
  # API 34 has no "cmd activity remove-task" ("cmd activity help" lists "stack remove <STACK_ID>" only), so find the stack that holds the task
  stack=$(awk -v t="taskId=$id:" '/^[[:space:]]*(RootTask|Stack)/ { for (i = 1; i <= NF; i++) if ($i ~ /^id=/) sid = substr($i, 4) } index($0, t) { print sid; exit }' "$OUT/stack-list.txt")
  echo "the stack of task $id: '$stack' (am stack list is in stack-list.txt)" | tee -a "$OUT/swipe.txt"
  [ -n "$stack" ] || fail "could not find the stack of the app's task"
  out=$(adb shell am stack remove "$stack" 2>&1); code=$?
  echo "am stack remove $stack: exit $code: $out" | tee -a "$OUT/swipe.txt"
  wait_destroyed 10 || { echo "on top now:"; top_activity; adb exec-out screencap -p > "$OUT/recents-after.png" 2>/dev/null; }
fi
destroyed || fail "the system did not close the window"
echo "ok: the system closed the window"
# the window's process must end by itself after the destroy (winit makes one event loop per process), and the
# destroy must have been logged first; the service's process must still be there
wait_for 30 "the window's process ended" sh -c "[ -z \"\$(adb shell pidof $PKG)\" ]"
since_mark > "$OUT/logcat-leaving.txt"
destroy_line=$(grep -n APP_CMD_DESTROY "$OUT/logcat-leaving.txt" | head -n 1 | cut -d: -f1)
died_line=$(grep -n "Process $PKG (pid $main_pid) has died" "$OUT/logcat-leaving.txt" | head -n 1 | cut -d: -f1)
[ -n "$destroy_line" ] || fail "no destroy was logged"
[ -n "$died_line" ] || fail "the window's process (pid $main_pid) was not logged as ended"
[ "$destroy_line" -lt "$died_line" ] || fail "the window's process ended before the destroy was logged"
[ -n "$(adb shell pidof "$PKG:player")" ] || fail "the notification's service went with the window"
echo "ok: destroyed first, then the window's process ended, and the service's process stayed"
echo "waiting 20 seconds to see whether the Rust side keeps calling the closed window"
sleep 20
loops=$(window_events "$LOOP_LINE")
echo "lines saying '$LOOP_LINE': $loops (limit $LOOP_LIMIT)"
cp_logcat logcat-after-leaving.txt
[ "$loops" -le "$LOOP_LIMIT" ] || fail "the Rust side kept calling the closed window: $loops lines in 20 seconds"
crashed "$OUT/logcat-after-leaving.txt" && fail "the app crashed when the window closed"
echo "ok: the Rust side stayed quiet after the window closed"
# leaving the screen tells the Rust side first (#38): onStop logs what it stopped. Nothing is measured here, so nothing to stop.
grep -q 'the window stopped: {"version":1,"stopped":0,"back":true}' "$OUT/logcat-leaving.txt" || fail "onStop did not tell the Rust side the window left the screen"
echo "ok: onStop told the Rust side, which had no measurement to stop"

# 6. come back: the app must open its window again (the notification's service lives on in its own process)
mark_logcat
adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" || fail "the app did not start again"
wait_for 60 "the window opened again" sh -c 'adb logcat -d | tail -n +'"$((MARK + 1))"' | grep -q APP_CMD_INIT_WINDOW'
sleep 5
cp_logcat logcat-after-return.txt
crashed "$OUT/logcat-after-return.txt" && fail "the app crashed when it opened again"
[ "$(window_events "$LOOP_LINE")" -le "$LOOP_LIMIT" ] || fail "the Rust side called a closed window after the app opened again"
echo "PASSED: the app stayed quiet when its window closed and opened again"

# 6b. What the phone checklist (#33) leaves to a person, lines 2 to 4 (#205): the keyboard, the screen edges, and Back. The
# window is open again with no speaker yet, so it shows the address box. A person types the fake's address there, and the
# window then shows the room screen, which has the sound screen one tap away.
# android-ui.py reads the window's tree (uiautomator, which sees the controls through the screen reader bridge). Exit 2 from it
# means "not ready yet" (no tree, not turned yet) and is tried again; exit 1 is a real answer and fails at once.
UI="python3 -I scripts/android-ui.py"
# The last dump goes first, here and on the phone: a dump that fails must not leave an old one to be read as the screen of now.
ui_dump() {
  rm -f "$1"
  adb shell rm -f /sdcard/e2e-ui.xml > /dev/null 2>&1 || true
  for _ in 1 2 3; do
    if adb shell uiautomator dump /sdcard/e2e-ui.xml > /dev/null 2>&1 && adb pull /sdcard/e2e-ui.xml "$1" > /dev/null 2>&1; then
      return 0
    fi
    sleep 2
  done
  return 1
}
# has_control <word>...: the window shows a control with one of these names (the dump is kept as $OUT/ui.xml)
has_control() { ui_dump "$OUT/ui.xml" && $UI find "$OUT/ui.xml" "$PKG" "$@" > /dev/null; }
# tap_control <word>...: tap the middle of that control
tap_control() {
  ui_dump "$OUT/ui.xml" || return 1
  spot=$($UI find "$OUT/ui.xml" "$PKG" "$@") || return 1
  set -- $spot
  adb shell input tap "$1" "$2"
}
# tap_scrolled <word>...: tap a control, scrolling first when the room's list pushed it out of sight (the tree lists it anyway).
# `place` says tap (x y), down, up or unknown. Controls far below the page have empty bounds [0,0][0,0] in the tree, and so can a
# control that scrolled off the top, so "unknown" is not taken for a side: first scroll down (up to 8 swipes), then up (up to 16,
# which is back past where it started), then give up (the other way round for the back button). A swipe starts at 80% (down) or
# 30% (up) of the height, which on 1080x2400 is y 1920 or 720: never in the volume row (y 1552 to 1678), where a drag could move a slider.
tap_scrolled() {
  unknown=0
  first=down; second=up
  [ "$1" = back ] && { first=up; second=down; }
  for _ in $(seq 1 30); do
    ui_dump "$OUT/ui.xml" || return 1
    # exit 0: tap, 3: scroll first; 1 (not in the tree) and 2 (no tree) fail this try, and wait_for tries again
    spot=$($UI place "$OUT/ui.xml" "$PKG" "$height" "$@") || [ "$?" -eq 3 ] || return 1
    case "$spot" in
      down) swipe_page down ;;
      up) swipe_page up ;;
      unknown)
        unknown=$((unknown + 1))
        # the way back sits at the top of its page, so a scrolled page hides it above: look up first for that one
        if [ "$unknown" -le 8 ]; then swipe_page "$first"
        elif [ "$unknown" -le 24 ]; then swipe_page "$second"
        else echo "tap_scrolled: $* is in the tree with empty bounds after 8 swipes down and 16 up"; return 1; fi ;;
      *) set -- $spot
         adb shell input tap "$1" "$2"
         return 0 ;;
    esac
    sleep 1
  done
  return 1
}
# seek_far [look] <word>...: tap a control (or, with look, only make sure it is in view) that may be far down a long page. The tree lists only
# what is in view and the first control past the edge, so a control far below is NOT IN THE TREE (not even with empty bounds): `place` says
# 1 (absent) and tap_scrolled would give up at once. Here absent means: swipe on and look again, down to the end of the page (the tree no
# longer changes after a swipe), then up to the start the same way, then fail. Use it for controls on a page that is longer than a screen
# (the name box of Sound, the rows under it, the buttons of an opened queue row); tap_scrolled stays the quick one for the others.
seek_far() {
  mode=tap
  [ "$1" = look ] && { mode=look; shift; }
  phase=down; prev=""; unknown=0
  # its own deadline: 45 seconds, and never past the step's (see wait_for)
  stop=$((SECONDS + 45))
  [ -n "${HELPER_UNTIL:-}" ] && [ "$HELPER_UNTIL" -lt "$stop" ] && stop=$HELPER_UNTIL
  while [ "$SECONDS" -lt "$stop" ]; do
    ui_dump "$OUT/ui.xml" || { sleep 1; continue; }
    spot=$($UI place "$OUT/ui.xml" "$PKG" "$height" "$@"); code=$?
    case "$code" in
      0) [ "$mode" = look ] && return 0
         set -- $spot
         adb shell input tap "$1" "$2"
         return 0 ;;
      3) case "$spot" in
           down) swipe_page down ;;
           up) swipe_page up ;;
           *) unknown=$((unknown + 1))
              if [ "$unknown" -le 8 ]; then swipe_page down; else swipe_page up; fi ;;
         esac ;;
      1) now=$(cksum < "$OUT/ui.xml")
         if [ "$now" = "$prev" ]; then
           # the swipe changed nothing: the end of the page (going up: its start)
           [ "$phase" = up ] && return 1
           phase=up
         fi
         prev=$now
         swipe_page "$phase" ;;
    esac
    sleep 1
  done
  return 1
}
# nudge_up: scroll a fifth of the screen towards the start of the page, slowly, so that it hardly coasts on.
nudge_up() { adb shell input swipe "$mid_x" $((height * 30 / 100)) "$mid_x" $((height * 50 / 100)) 900; }
# swipe_page down|up: scroll the page towards its end (down) or its start (up). The fixed area at the bottom (the bar, and above it the small
# player on every screen but Playing) is never where a swipe starts or ends: it is read from the tree each time (0 when there is none).
swipe_page() {
  low=$((height * 80 / 100))
  fixed=$($UI fixed-top "$OUT/ui.xml" "$PKG" 2>/dev/null || echo 0)
  if [ "${fixed:-0}" -gt 0 ] && [ "$low" -gt $((fixed - height / 20)) ]; then low=$((fixed - height / 20)); fi
  if [ "$1" = down ]; then
    adb shell input swipe "$mid_x" "$low" "$mid_x" $((height * 30 / 100)) 400
  else
    adb shell input swipe "$mid_x" $((height * 30 / 100)) "$mid_x" "$low" 400
  fi
}
# tap_bar <playing|sound|sleep|more>: tap that place of the bar at the bottom. The bar is the one place a tap may land in the fixed area.
tap_bar() {
  ui_dump "$OUT/ui.xml" || return 1
  spot=$($UI bar "$OUT/ui.xml" "$PKG" "$1") || return 1
  set -- $spot
  adb shell input tap "$1" "$2"
}
# on_screen <name>: the screen with this name is up. A screen is known by its heading (a name that can't be pressed, above the fixed
# area), and Playing by the selected place of the bar: never by a word that is also in the bar ("Sound" is in both).
on_screen() {
  ui_dump "$OUT/ui.xml" || return 1
  [ "$($UI screen "$OUT/ui.xml" "$PKG")" = "$1" ]
}
box_text() { ui_dump "$OUT/ui.xml" && $UI text "$OUT/ui.xml" "$PKG"; }
ime_shown() { adb shell dumpsys input_method | tr -d '\r' | grep -q 'mInputShown=true\|isInputViewShown=true'; }
# tap_box: tap the middle of the text box, as a finger does
tap_box() {
  ui_dump "$OUT/ui.xml" || return 1
  b=$(grep -o '<node [^>]*class="android.widget.EditText"[^>]*>' "$OUT/ui.xml" | head -n 1 | grep -o 'bounds="\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]"' | grep -o '[0-9][0-9]*' | tr '\n' ' ')
  set -- $b
  [ -n "${1:-}" ] || return 1
  adb shell input tap $(( ($1 + $3) / 2 )) $(( ($2 + $4) / 2 ))
}
# long_press_box: press the text box and hold it, as a finger does (the box's menu opens after about a second)
long_press_box() {
  ui_dump "$OUT/ui.xml" || return 1
  b=$(grep -o '<node [^>]*class="android.widget.EditText"[^>]*>' "$OUT/ui.xml" | head -n 1 | grep -o 'bounds="\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]"' | grep -o '[0-9][0-9]*' | tr '\n' ' ')
  set -- $b
  [ -n "${1:-}" ] || return 1
  x=$(( ($1 + $3) / 2 )); y=$(( ($2 + $4) / 2 ))
  adb shell input swipe "$x" "$y" "$x" "$y" 1500
}
# mark_now: remember the phone's clock before a tap, so that a line the keyboard logs for an earlier box is not mistaken for the box that was tapped
mark_now() { MARK=$(adb shell date '+%m-%d %H:%M:%S.000' | tr -d '\r'); }
# ime_input_type: the type of the box the keyboard was last started for after the mark, as the keyboard logs it (the number after "inputType=0x"),
# or nothing when it logged none since the mark (or words its log differently). The dumpsys report also lists older boxes, so it is not read.
ime_input_type() { adb logcat -d -T "${MARK:-01-01 00:00:00.000}" 2>/dev/null | tr -d '\r' | grep 'onStartInputView(EditorInfo{inputType=0x' | tail -n 1 | grep -o 'inputType=0x[0-9a-fA-F]*' | sed 's/inputType=0x//'; }
# menu_has <word>: a long press on the box, then the menu shows that word
menu_has() { long_press_box && sleep 1 && has_control "$1"; }
# input_type_has <mask-in-hex> <value-in-hex>: the keyboard's box type has exactly these bits under the mask. Says so (and passes) when the system does not report one.
input_type_has() {
  got=$(ime_input_type)
  if [ -z "$got" ]; then echo "NOTE: the keyboard logged no box type after the tap; the type is covered by the unit tests only"; return 0; fi
  [ $(( 0x$got & 0x$1 )) -eq $(( 0x$2 )) ]
}
# upright, and the phone does not turn by itself while the test runs
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 0
# an emulator with a hardware keyboard hides the on-screen one; a phone has none
adb shell settings put secure show_ime_with_hard_keyboard 1
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard > /dev/null 2>&1

# the window after the search: the box for the address is there
wait_for 150 "the window shows the address screen" has_control connect
adb exec-out screencap -p > "$OUT/address-screen.png" 2>/dev/null || true
cp "$OUT/ui.xml" "$OUT/ui-address-screen.xml"

# Keyboard: tap the box, the keyboard comes up, digits, a dot and a colon arrive, backspace takes one away
mark_now
wait_for 30 "the address box is tapped" tap_box
wait_for 30 "the keyboard came up after tapping the address box" ime_shown
adb exec-out screencap -p > "$OUT/keyboard.png" 2>/dev/null || true
# the address box asks for the keyboard for addresses, with no corrections and no capital (#311): text class, URI variation, no suggestions
wait_for 30 "the address box has the keyboard for addresses (text, URI, no suggestions, no corrections, no capital)" input_type_has 8cfff 80011
# the box a person types in must sit above the keyboard (the window is padded by the keyboard's height). Exit 2: not ready yet.
box_above_keyboard() {
  ui_dump "$OUT/ui-keyboard.xml" || return 1
  adb shell dumpsys window > "$OUT/window-keyboard.txt" 2>&1
  $UI above-ime "$OUT/ui-keyboard.xml" "$OUT/window-keyboard.txt" "$PKG" > "$OUT/above-ime.txt" 2>&1
  code=$?
  return "$code"
}
# Exit 1 can be a layout that is still moving as the keyboard slides up, so it is retried for 30 seconds like "not ready".
ime_ok=no
for _ in $(seq 1 30); do
  if box_above_keyboard; then ime_ok=yes; break; fi
  sleep 1
done
cat "$OUT/above-ime.txt"
[ "$ime_ok" = yes ] || fail "the address box does not sit above the keyboard (last answer above, see keyboard.png and above-ime.txt)"
echo "ok: the address box sits above the keyboard"
adb shell input text "10.0.2.2:14009"
typed_is() { [ "$(box_text | tr -d '\r\n')" = "$1" ]; }
sleep 3
adb exec-out screencap -p > "$OUT/typed.png" 2>/dev/null || true
ui_dump "$OUT/ui-typed.xml" || true
adb logcat -d | grep -i 'key\|ime\|text' | tail -n 40 > "$OUT/typed-logcat.txt" 2>&1 || true
# The box's text shows in the window's tree on some Android versions only. Where it does, it is compared here. Either way the
# address is proved below: the extra "9" is taken off by backspace, so only the right address reaches the fake, and only then does
# the room screen come up.
box_text_seen=no
for _ in $(seq 1 15); do typed_is "10.0.2.2:14009" && { box_text_seen=yes; break; }; sleep 1; done
adb shell input keyevent KEYCODE_DEL
if [ "$box_text_seen" = yes ]; then
  wait_for 30 "the text typed in the address box arrived, and backspace took one character away" typed_is "10.0.2.2:1400"
else
  echo "note: the window's tree does not show the box's text; the address is checked by connecting to the fake below"
  sleep 3
fi
adb exec-out screencap -p > "$OUT/typed-after-backspace.png" 2>/dev/null || true
# a hint that is still showing means nothing arrived: the box fills with text, the hint goes
echo "the address box was typed into (see typed.png and typed-after-backspace.png)"

# Connect, the way a person does, with the connect button. The fake answers and the room screen comes up.
wait_for 30 "the connect button is tapped" tap_control connect
wait_for 90 "the room screen is up, so the address that was typed (digits, dots, a colon, one backspace) reached the fake (Playing, with the bar at the bottom)" on_screen playing
echo "PASSED: the keyboard opened and the address box got what was typed"
adb exec-out screencap -p > "$OUT/room-screen.png" 2>/dev/null || true
cp "$OUT/ui.xml" "$OUT/ui-room-screen.xml"

# Screen edges: nothing a person reads or taps lies under the status bar or the navigation bar, upright and sideways.
# The frames of the bars come from dumpsys window; the controls and their places from the tree.
density=$(adb shell wm density | tr -d '\r' | grep -o '[0-9][0-9]*' | tail -n 1)
edges_check() {
  label=$1
  orientation=$2
  for _ in $(seq 1 30); do
    ui_dump "$OUT/ui-edges-$label.xml" || { sleep 2; continue; }
    adb shell dumpsys window > "$OUT/window-$label.txt" 2>&1
    # (not ready until the page is filled in: a pause or play control is there, and at least 8 named controls)
    $UI edges "$OUT/ui-edges-$label.xml" "$OUT/window-$label.txt" "$PKG" "$orientation" "$density" 8 pause play > "$OUT/edges-$label.txt" 2>&1
    code=$?
    cat "$OUT/edges-$label.txt"
    if [ "$code" -eq 0 ]; then
      adb exec-out screencap -p > "$OUT/edges-$label.png" 2>/dev/null || true
      echo "ok: nothing is drawn under the system bars, $label"
      return 0
    fi
    [ "$code" -eq 2 ] || { adb exec-out screencap -p > "$OUT/edges-$label.png" 2>/dev/null || true; fail "something is drawn under the system bars, $label (see $OUT/edges-$label.png and edges-$label.txt)"; }
    sleep 2
  done
  adb exec-out screencap -p > "$OUT/edges-$label.png" 2>/dev/null || true
  fail "could not check the screen edges, $label: the window's controls never showed (see $OUT/edges-$label.txt)"
}
edges_check upright portrait
adb shell settings put system user_rotation 1
edges_check sideways landscape
# the other way up: the bars and the camera hole swap sides
adb shell settings put system user_rotation 3
edges_check sideways-the-other-way landscape
adb shell settings put system user_rotation 0
edges_check upright-again portrait
echo "PASSED: nothing is drawn under the status bar or the navigation bar, upright and sideways"

# Back: from the sound screen to Playing, then out of the app. (`phone::Screen::back_to` has a test per screen: a page under More goes back to More, the rest to Playing.) The log lines are the app's own (MainActivity.onBackPressed).
back_lines() { adb logcat -d -s sonostune | grep -c "$1"; }
ours_on_top() { top_activity | grep -q "$PKG"; }
wait_for 30 "the sound place of the bar is tapped" tap_bar sound
wait_for 30 "the sound screen is up (its heading, not the word in the bar)" on_screen sound
adb exec-out screencap -p > "$OUT/sound-screen.png" 2>/dev/null || true
back_before=$(back_lines 'back: one screen back')
adb shell input keyevent KEYCODE_BACK || fail "could not press Back"
wait_for 30 "Back on the sound screen went to Playing" on_screen playing
[ "$(back_lines 'back: one screen back')" -gt "$back_before" ] || fail "the room screen came up, but the app did not log that it took Back"
ours_on_top || fail "Back on the sound screen left the app"
echo "ok: Back stayed in the app"

leave_before=$(back_lines 'back: nothing to go back to')
pid_before=$(adb shell pidof "$PKG" | tr -d '\r')
[ -n "$pid_before" ] || fail "the window's process is not there before Back"
adb shell input keyevent KEYCODE_BACK || fail "could not press Back on the room screen"
wait_for 30 "the app took Back on Playing as a way out" sh -c "[ \$(adb logcat -d -s sonostune | grep -c 'back: nothing to go back to') -gt $leave_before ]"
gone() { ! ours_on_top; }
wait_for 30 "the app is not on top any more" gone
echo "PASSED: Back went from the sound screen to the room screen, and from there out of the app"

# the app left with Back: open it again, so step 7 starts with the window open as it did before step 6b
mark_logcat
adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" || fail "the app did not start again after Back"
wait_for 60 "the window is open again after Back" ours_on_top
# At once, not after a wait: a window that was finished by Back and opened again within a second or two hung (its old window was not destroyed
# yet). Back keeps the window, so it is the same process, and it still draws and takes a tap.
wait_for 30 "the window that was opened again shows Playing" on_screen playing
wait_for 30 "the Sound place of the bar is tapped in the window that was opened again" tap_bar sound
wait_for 30 "the window that was opened again took the tap" on_screen sound
wait_for 30 "the Playing place of the bar is tapped" tap_bar playing
wait_for 30 "Playing is back" on_screen playing
pid_after=$(adb shell pidof "$PKG" | tr -d '\r')
[ "$pid_after" = "$pid_before" ] || fail "Back ended the window's process ($pid_before, now ${pid_after:-none}): it should keep the window"
echo "PASSED: the app opened again right after Back shows its window and takes a tap"

# 6c. The four phone screens (#229): sleep timer, alarms, queue and favourites, each opened with one step taken on it, and the step checked by what
# the fake speaker received (the fake prints a line for each change it takes). Sleep is a place of the bar; alarms and favourites are rows of
# More; the queue is opened from Playing. egui's controls can't be driven through uiautomator by id, but each has its words in the tree.
# The fake is the tests' own fake speaker on this computer: nothing here reaches a real speaker or the internet. Favourites go
# last: playing one changes what the fake plays. At the end the fake is put back as it started, for the steps after this one.
echo "phone screens: sleep timer, alarms, queue and favourites"
fake_acts() { grep -c -- "fake speaker: asked $1\$" "$FAKE_LOG" 2>/dev/null; }
# a track is taken out with RemoveTrackFromQueue or RemoveTrackRangeFromQueue
removes() { grep -c -- 'fake speaker: asked RemoveTrack' "$FAKE_LOG" 2>/dev/null; }
more_removes() { [ "$(removes)" -gt "$1" ]; }
more_acts() { [ "$(fake_acts "$1")" -gt "$2" ]; }
shot() { adb exec-out screencap -p > "$OUT/screen-$1.png" 2>/dev/null || true; }
# open_page <row of More> <screen it opens> <something that screen shows>: More from the bar, then the row
open_page() {
  wait_for 60 "the More place of the bar is tapped" tap_bar more
  wait_for 60 "the More screen is up" on_screen more
  shot more
  wait_for 60 "the $1 row of More is tapped" tap_scrolled "$1"
  wait_for 60 "the $2 screen is up (its heading)" on_screen "$2"
  wait_for 60 "the $2 screen shows $3" has_control "$3"
  shot "$2"
}
# back_to_room: the Playing place of the bar, from wherever the step left
back_to_room() {
  wait_for 60 "the Playing place of the bar is tapped" tap_bar playing
  wait_for 60 "Playing is back" on_screen playing
}
# back_from <screen>: the phone's Back goes one page back: from a page under More to More, and from More to Playing
back_once() {
  before=$(back_lines 'back: one screen back')
  adb shell input keyevent KEYCODE_BACK || fail "could not press Back on the $1 screen"
  wait_for 30 "Back on the $1 screen went to $2" on_screen "$2"
  [ "$(back_lines 'back: one screen back')" -gt "$before" ] || fail "$2 came up, but the app did not log that it took Back"
}

# the sleep timer: a place of the bar. 30 min is the second of the lengths
wait_for 60 "the Sleep place of the bar is tapped" tap_bar sleep
wait_for 60 "the sleep screen is up (its heading, not the word in the bar)" on_screen sleep
wait_for 60 "the sleep screen shows 30 min" has_control "30 min"
shot sleep
asks=$(fake_acts ConfigureSleepTimer)
wait_for 60 "the 30 min button is tapped" tap_scrolled "30 min"
wait_for 60 "the fake speaker was asked for a sleep timer" more_acts ConfigureSleepTimer "$asks"
wait_for 30 "the fake speaker holds a sleep timer of 30 minutes" fake_said "SleepTimer=00:30:00$"
wait_for 30 "the sleep screen shows the time left" has_control "30 min left"
back_to_room

# a profile of your own: saved on Sound (typed, and the Enter key saves it; a second one is saved with a tap on "Save this sound"), then removed after the question. The fake speaker is read for the sound,
# nothing on it changes. The hand-made profile is gone again at the end, so the steps after this one start as before.
wait_for 60 "the Sound place of the bar is tapped" tap_bar sound
wait_for 60 "the sound screen is up (its heading)" on_screen sound
wait_for 60 "the sound screen shows the fixed profiles" has_control "film"
# The page of Sound is longer than a screen. The tree lists what is in view and the first control past the edge, so the name box, far below, is
# not in the tree until the page has been swiped to it: seek_far swipes on until it is there. The swipes start in the middle of the page, over
# sliders: a drag there scrolls the page (a slider moves by a tap on its line or a drag that starts sideways), and the fake speaker is checked for it.
sets() { grep -c -- 'fake speaker: asked Set' "$FAKE_LOG" 2>/dev/null; }
sets_before=$(sets)
# The end of the list of your own profiles is proved by what stands around it: the name box above and the heading "For a while" below are
# both in view, and between them there is no "Remove <name>". (In the tree "absent" alone would also be true of a row that has scrolled away.)
quiet_list_in_view() {
  for _ in $(seq 1 8); do
    [ -n "${HELPER_UNTIL:-}" ] && [ "$SECONDS" -ge "$HELPER_UNTIL" ] && return 1
    seek_far look "for a while" || return 1
    ui_dump "$OUT/ui.xml" || return 1
    if $UI find "$OUT/ui.xml" "$PKG" "@edittext" > /dev/null && $UI find "$OUT/ui.xml" "$PKG" "for a while" > /dev/null; then return 0; fi
    # the box is above: back up a little at a time. A whole swipe moves further than the room there is for both, and coasts on after it: it can
    # jump from "only the heading" to "only the box" and back for ever (API 36, 25 Dec, when the row of the four profiles came above the list).
    nudge_up
    sleep 1
  done
  return 1
}
# the name is the one argument of both: the profile that is looked for
quiet_absent() { quiet_list_in_view && ! $UI present "$OUT/ui.xml" "$PKG" "Remove $1"; }
quiet_there() { quiet_list_in_view && $UI present "$OUT/ui.xml" "$PKG" "Remove $1" && $UI find "$OUT/ui.xml" "$PKG" "Remove $1" > /dev/null; }
# own_profile <name> enter|tap: types the name on Sound, saves it (the Enter key, or a tap on "Save this sound"), checks its remove row
# is there, then removes it again after the question and checks it is gone.
own_profile() {
  name=$1; how=$2
  wait_for 90 "there is no $name on Sound before it is saved (the list is in view, with no Remove $name)" quiet_absent "$name"
  wait_for 90 "the name box is tapped" seek_far "@edittext"
  sleep 2
  adb shell input text "$name"
  sleep 2
  if [ "$how" = enter ]; then
    # The keyboard's Enter key arrives as an editor action of the window's text input, not as a key: MainActivity turns it back into Enter (#298).
    # No Back first: Back would close the keyboard and nothing else.
    adb shell input keyevent KEYCODE_ENTER || fail "could not press Enter"
    wait_for 30 "the app turned the keyboard's Enter into the Enter key" sh -c "adb logcat -d -s sonostune | grep -q 'sent to the window as Enter'"
  else
    # Back closes the keyboard, but only when the system says it is showing: with no keyboard up, Back leaves Sound.
    if ime_shown; then adb shell input keyevent KEYCODE_BACK; sleep 1; fi
    wait_for 90 "Save this sound is tapped" seek_far "Save this sound"
  fi
  wait_for 90 "the new profile $name ($how) has its remove row in view, between the name box and For a while" quiet_there "$name"
  # the keyboard may still be up after Enter; Back closes it, but only when the system says it is showing
  if ime_shown; then adb shell input keyevent KEYCODE_BACK; sleep 1; fi
  shot "sound-own-$how"
  wait_for 90 "the remove button of $name is tapped" seek_far "Remove $name"
  wait_for 60 "the screen asks first" has_control "keep"
  shot "sound-remove-question-$how"
  wait_for 60 "the question's Remove is tapped" tap_scrolled remove
  wait_for 90 "the profile $name is gone: the list is in view and has no Remove $name" quiet_absent "$name"
}
own_profile Quiet enter
own_profile Calm tap
# Copy, cut and paste (#311): the name is typed once, selected with the box's menu (a long press, then Select all), cut to the phone's clipboard,
# and pasted back from the same menu (the clipboard is read only then). Enter saves it. The remove row is named for the text in the box, so a
# word that arrived twice or not at all shows as the wrong name. The keyboard's own clipboard key and a swiped word are not shown by this
# (an emulator's keyboard has none); the unit tests cover them with what the keyboard's buffer would say.
# box_is <text>: the name box holds exactly that text (the tree gives the box's text; the guard spaces are not in it)
box_is() { [ "$(box_text)" = "$1" ]; }
own_profile_by_menu() {
  name=$1
  wait_for 90 "there is no $name on Sound before it is saved (the list is in view, with no Remove $name)" quiet_absent "$name"
  mark_now
  wait_for 90 "the name box is tapped" seek_far "@edittext"
  sleep 2
  # the name box asks for a message keyboard: text class, a capital at the start of a sentence, corrections on (#311)
  wait_for 30 "the name box has the keyboard for text (text class, capital at the start of a sentence, corrections)" input_type_has 8cfff c001
  adb shell input text "$name"
  sleep 2
  wait_for 30 "the name arrived once, as typed" box_is "$name"
  wait_for 60 "the long press opened the box's menu with Select all" menu_has "Select all"
  shot sound-menu
  wait_for 30 "Select all is tapped" tap_control "Select all"
  wait_for 30 "the menu stays open after Select all and offers Cut" has_control "Cut"
  wait_for 30 "Cut is tapped" tap_control "Cut"
  sleep 2
  wait_for 30 "the box is empty after Cut" box_is ""
  wait_for 60 "a long press opened the menu again, with Paste" menu_has "Paste"
  wait_for 30 "Paste is tapped" tap_control "Paste"
  sleep 2
  wait_for 30 "the pasted text is in the box once, as it was cut" box_is "$name"
  adb shell input keyevent KEYCODE_ENTER || fail "could not press Enter"
  wait_for 90 "the profile $name, typed once, cut and pasted back, has its remove row (so it holds exactly the text that was typed)" quiet_there "$name"
  if ime_shown; then adb shell input keyevent KEYCODE_BACK; sleep 1; fi
  shot sound-own-menu
  wait_for 90 "the remove button of $name is tapped" seek_far "Remove $name"
  wait_for 60 "the screen asks first" has_control "keep"
  wait_for 60 "the question's Remove is tapped" tap_scrolled remove
  wait_for 90 "the profile $name is gone: the list is in view and has no Remove $name" quiet_absent "$name"
}
own_profile_by_menu Pasted
[ "$(sets)" -eq "$sets_before" ] || fail "the swipes or the steps on Sound wrote to the fake speaker ($(sets) Set calls, $sets_before before)"
back_to_room

# the alarms: a row of More. The fake's one alarm is on, and its button says so. A tap switches it off (a type-and-add step would need the keyboard).
open_page "alarms" alarms "Remove the alarm at *"
asks=$(fake_acts UpdateAlarm)
# the alarm is a switch row named by its time ("07:00, Every day"); the Remove button under it is named for the alarm and asks first
wait_for 60 "the alarm's switch is tapped" tap_scrolled "07:00*"
wait_for 60 "the fake speaker was asked to change the alarm" more_acts UpdateAlarm "$asks"
wait_for 30 "the fake speaker holds the alarm switched off" fake_said "AlarmsOn=0$"
# Remove asks first, and Keep takes nothing out
wait_for 60 "the alarm's remove button is tapped" tap_scrolled "Remove the alarm at *"
wait_for 60 "the screen asks first" has_control "keep"
shot alarms-remove-question
wait_for 60 "the question's Keep is tapped" tap_scrolled keep
wait_for 60 "the alarm's remove button is there again after Keep" has_control "Remove the alarm at *"
# Back goes one page back from a page under More, and from More to Playing
back_once alarms more

# the pages of More that only look and set nothing: language, check my system, say something (never "say it": that plays out loud) and the
# measure page with its rows Seats and Blind test (nothing starts on opening a page). Each is opened from More and left with Back, and the
# fake is sent no change in all that time.
only_looked=$(writes)
for page in "language|language" "check my system|check" "say something|say"; do
  row=${page%%|*}; screen=${page##*|}
  wait_for 60 "the $row row of More is tapped" seek_far "$row"
  wait_for 60 "the $screen screen is up (its heading)" on_screen "$screen"
  shot "$screen"
  # the say page has its button (it only plays when pressed: not here)
  [ "$screen" = say ] && { wait_for 60 "the say page shows its button" seek_far look "say it"; }
  back_once "$screen" more
done
# Measure the room is behind Expert settings (#269), which is off on a fresh install. First the row is shown not to be there, then the switch
# is turned on the way a person does it (a tap on the switch of More, which the screen reader names "Expert settings" and gives a checked
# state), the row shows, and the page goes on. The choice is kept in the app's folder: step 9 checks it survived the app ending.
# switch_is <on|off>: the switch of More is in view (scrolling to it) and the tree says it is on or off
switch_is() {
  seek_far look "expert settings*" || return 1
  ui_dump "$OUT/ui.xml" || return 1
  [ "$($UI state "$OUT/ui.xml" "$PKG" "expert settings*")" = "$1" ]
}
# row_is_missing <word>...: the page of More has no control with one of these names. The tree lists only what is in view and the first control past
# the edge, so one look proves nothing: the page is swiped to its start and then to its end, and the word is looked for at every stop. The
# switch must be seen on the way, so it is More that was swept.
row_is_missing() {
  seen=no; phase=up; prev=""
  for _ in $(seq 1 40); do
    [ -n "${HELPER_UNTIL:-}" ] && [ "$SECONDS" -ge "$HELPER_UNTIL" ] && return 1
    ui_dump "$OUT/ui.xml" || return 1
    code=0; $UI present "$OUT/ui.xml" "$PKG" "$@" || code=$?
    [ "$code" -eq 1 ] || return 1
    code=0; $UI present "$OUT/ui.xml" "$PKG" "expert settings*" || code=$?
    [ "$code" -eq 0 ] && seen=yes
    now=$(cksum < "$OUT/ui.xml")
    if [ "$now" = "$prev" ]; then
      [ "$phase" = down ] && { [ "$seen" = yes ]; return; }
      phase=down; prev=""
    else
      prev=$now
    fi
    swipe_page "$phase"
    sleep 1
  done
  return 1
}
wait_for 60 "Expert settings on More is off on a fresh install" switch_is off
wait_for 90 "the Measure the room row is not on More with Expert settings off" row_is_missing "measure the room"
wait_for 60 "the Expert settings switch is tapped" seek_far "expert settings*"
wait_for 60 "Expert settings says it is on" switch_is on
wait_for 60 "the Measure the room row of More is there with Expert settings on" seek_far look "measure the room"
wait_for 60 "the Measure the room row of More is tapped" seek_far "measure the room"
wait_for 60 "the measure screen is up (its heading)" on_screen measure
wait_for 60 "the measure page shows its Seats row" seek_far look "seats"
shot measure
wait_for 60 "the Seats row is tapped" seek_far "seats"
wait_for 60 "the seats screen is up (its heading)" on_screen seats
back_once seats measure
wait_for 60 "the Blind test row is tapped" seek_far "blind test"
wait_for 60 "the blind screen is up (its heading)" on_screen blind
back_once blind measure
back_once measure more
[ "$(writes)" = "$only_looked" ] || fail "a page of More that only looks sent the fake a change ($only_looked before, $(writes) after)"
back_once more playing

# the queue: opened from Playing. A tap on a song opens its row (Play from here, Remove) and changes nothing; Remove asks, and the answer Remove takes it out
wait_for 60 "the queue button on Playing is tapped" tap_scrolled "queue"
wait_for 60 "the queue screen is up (its heading)" on_screen queue
wait_for 60 "the queue screen shows a first row" has_control "1  *"
has_control "remove" && fail "the queue shows remove before a row was tapped"
shot queue
asks=$(removes)
wait_for 60 "the first row is tapped" tap_scrolled "1  *"
# the song that plays has only Remove; the others also have Play from here. The page scrolls once to the opened row and its buttons.
# ("Remove *" also matches the title of the question, "Remove <song>?" in the tree: it may only be used while no question is up.)
wait_for 60 "the row opens with remove in view" seek_far look "Remove *"
shot queue-row
[ "$(removes)" -eq "$asks" ] || fail "a track was taken out by the tap on its row"
# there is no undo: Remove asks first, and Keep takes nothing out
wait_for 60 "the remove button of the open row is tapped (no question is up yet)" seek_far "Remove *"
wait_for 60 "the screen asks first" has_control "keep"
shot queue-remove-question
[ "$(removes)" -eq "$asks" ] || fail "a track was taken out before the question was answered"
wait_for 60 "the question's Keep is tapped" tap_scrolled keep
sleep 1
[ "$(removes)" -eq "$asks" ] || fail "a track was taken out by Keep"
# the question is gone (Keep was tapped), so "Remove *" can only be the row's own button again
wait_for 60 "the remove button of the open row is tapped again" seek_far "Remove *"
wait_for 60 "the question's Remove is tapped" tap_scrolled remove
wait_for 60 "the fake speaker was asked to take a track out" more_removes "$asks"
wait_for 30 "the fake speaker's queue changed" fake_said "QueueUpdateID=2$"
back_once queue playing

# the favourites: a row of More. A radio station plays at once (a playlist would ask about the queue first)
open_page "favourites" favourites "Play Radio 2"
asks=$(fake_acts SetAVTransportURI)
wait_for 60 "the radio station is tapped" tap_scrolled "Play Radio 2"
wait_for 60 "the fake speaker was told to load the station" more_acts SetAVTransportURI "$asks"
wait_for 30 "the fake speaker holds the station" fake_said "TrackURI=x-sonosapi-stream:s6534"
# the small player is up on every screen but Playing: it shows the song, and a tap beside its pause button opens Playing
tap_mini() {
  ui_dump "$OUT/ui.xml" || return 1
  spot=$($UI mini "$OUT/ui.xml" "$PKG") || return 1
  set -- $spot
  adb shell input tap "$1" "$2"
}
# the way back at the top of a page under More: an arrow named for where it goes, next to the heading
wait_for 60 "the way back at the top of the favourites is tapped" tap_control "back to more"
wait_for 60 "More is up after the way back at the top" on_screen more
shot small-player
wait_for 30 "a tap beside the pause button of the small player (above the bar) is made" tap_mini
wait_for 30 "Playing is up after the tap on the small player" on_screen playing

crashed_now && fail "the app crashed on one of the four phone screens"
# put the fake back as it started: the steps after this one expect the Spotify track
touch "$FAKE_RESET"
wait_for 30 "the fake speaker was put back as it started" fake_said "put back as it started"
echo "PASSED: sleep timer, alarms, queue and favourites each took one step, and the fake speaker received it"

# 6d. The Rooms screen of the phone (#284): opened from the Rooms row of More, it names the room that is controlled (the fake alone in the
# house, as the emulator's network passes no multicast), says the house has no other room, and a tap on "Look again" looks once more and
# leaves the page as it was. The fake is sent no change while the page is up (any request that is not a read counts), and it is asked
# something after the tap (any read: the screen also reads on its own, so this does not say which read it was). The controls sit below a
# heading that stays in place; seek_far makes sure of each (the tree lists only what is in view and the first control past the edge), and
# Back goes one step back, to More.
echo "phone rooms screen"
open_page "rooms" rooms "Pause everywhere"
wait_for 60 "Look again is in view on the rooms screen (alone in the house)" seek_far look "Look again"
writes_before=$(writes); asked_before=$(asked_lines)
wait_for 60 "Look again is tapped" seek_far "Look again"
wait_for 30 "the fake was asked something after Look again" sh -c "[ \$(grep -c 'fake speaker: asked ' '$FAKE_LOG') -gt $asked_before ]"
wait_for 60 "the rooms screen is still up after looking again" on_screen rooms
wait_for 60 "Pause everywhere is still in view" seek_far look "Pause everywhere"
back_once rooms more
[ "$(writes)" = "$writes_before" ] || fail "the rooms screen sent the fake a change ($writes_before before, $(writes) after)"
crashed_now && fail "the app crashed on the rooms screen"
echo "PASSED: the rooms screen opened from More, looked again, and went back"
back_to_room

# 6e. Say something with the phone's own voice (#307). The page asks Android's text to speech engine to write the message into a sound file in the
# app's own folder, serves it from the phone and tells the fake speaker where to fetch it, then puts everything back. Two things only this
# emulator can show: whether its image has a text to speech engine (and voice data), and what the Java side does with it. The fake speaker is on
# the runner and cannot reach the emulator's network, so it never fetches the file: the run ends with "the speaker never asked for it", which is
# the failure way out, and the put-back after it is what is checked. What the fake is sent is read from its log (MediaURI is printed since this
# step). Without an engine the page says what to install, the button stays dimmed and the fake is sent nothing. With an engine but no voice data
# the run stops before the speaker is touched. Every branch says which one ran, so the log shows what was and was not covered.
echo "say something with the phone's voice"
last_of() { grep -- "fake speaker: $1=" "$FAKE_LOG" | tail -1 | sed "s/^fake speaker: $1=//"; }
open_page "say something" say "say it"
shot say-start
say_writes=$(writes)
volume_asks() { grep -c -E -- 'fake speaker: asked (SetVolume|SetRelativeVolume)$' "$FAKE_LOG" 2>/dev/null; }
volume_before=$(volume_asks)
media_before=$(last_of MediaURI)
temp_is_empty() { adb shell "run-as $PKG sh -c 'ls files/tmp 2>/dev/null | grep -c ^sonostune-'" | tr -d '\r' | grep -qx 0; }
if has_control "This phone has no voice*"; then
  echo "NOTE: this emulator image has no text to speech engine: only the page without a voice is tested here. The rest is covered by the unit tests with a stand-in engine, and by a real phone."
  wait_for 30 "the page says what to install" has_control "This phone has no voice*"
  shot say-no-voice
  # the button is dimmed: a tap does nothing
  tap_scrolled "say it" || true
  sleep 3
  [ "$(writes)" = "$say_writes" ] || fail "the dimmed say button sent the fake a change"
  echo "PASSED: no text to speech engine here: the page says what to do and nothing was changed"
else
  wait_for 60 "the message box is tapped" seek_far "@edittext"
  sleep 2
  adb shell input text "Dinner%sis%sready"
  sleep 2
  if ime_shown; then adb shell input keyevent KEYCODE_BACK; sleep 1; fi
  wait_for 60 "say it is tapped" tap_scrolled "say it"
  shot say-running
  url_sent() { grep -- 'fake speaker: MediaURI=' "$FAKE_LOG" | grep -qE 'MediaURI=http://10\.0\.2\.[0-9]+:[0-9]+/[0-9a-f]+/speech\.wav$'; }
  # the page's own words when the engine could not make the file: both start with "The phone's voice"
  refused() { has_control "The phone's voice*"; }
  url_or_refused() { url_sent || refused; }
  wait_for 150 "the speaker was sent the file's address, or the page said the phone's voice could not make it" url_or_refused
  if url_sent; then
    echo "NOTE: the engine wrote the file and the fake was sent its address on the phone. The fake cannot reach the emulator's network, so it never fetched it."
    media_is_back() { [ "$(last_of MediaURI)" = "$media_before" ]; }
    playing_again() { [ "$(last_of TransportState)" = PLAYING ]; }
    wait_for 120 "the music is back in the fake (the queue it played before)" media_is_back
    wait_for 60 "the fake plays again" playing_again
    adb logcat -d -s sonostune | grep -q 'text to speech: the message is written' || fail "the app did not log that the engine wrote the file"
    echo "PASSED: the phone's voice wrote a wave file, the fake was sent its address, and the fake is back as it was"
  else
    echo "NOTE: this emulator's engine made no file (no voice data, most likely). Only the page's message and the untouched fake are checked here."
    shot say-refused
    [ "$(last_of MediaURI)" = "$media_before" ] || fail "the fake was changed although the phone's voice made no file"
    [ "$(writes)" = "$say_writes" ] || fail "the fake was sent a change although the phone's voice made no file"
    echo "PASSED: the phone's voice made no file: the page says so and the fake was not touched"
  fi
  [ "$(volume_asks)" = "$volume_before" ] || fail "the fake's volume was changed although no volume of its own was asked"
  wait_for 30 "no sound file is left in the app's folder" temp_is_empty
fi
crashed_now && fail "the app crashed on the say page"
back_to_room

# 6f. Backup and restore on the phone (#280). The page opens from the "This app" group of More. A tap on "put a backup back" opens the system's
# own file picker (another app's window: nothing of ours is on top), and Back out of it changes nothing: the page is as it was, says so, and
# the fake is sent no change. The picker is not driven further: its look differs from image to image, so a save and a restore of a real file are
# for a real phone. The save needs the speaker's rooms read first, and is covered by the unit tests with a stand-in picker.
echo "backup and restore on the phone"
open_page "backup" backup "put a backup back"
backup_writes=$(writes)
picker_up() { adb shell dumpsys window | tr -d '\r' | grep 'mCurrentFocus' | grep -qi 'documentsui'; }
wait_for 60 "put a backup back is tapped" tap_scrolled "put a backup back"
wait_for 60 "the system's file picker is in front" picker_up
shot backup-picker
adb shell input keyevent KEYCODE_BACK || fail "could not press Back in the file picker"
wait_for 60 "our backup page is in front again" on_screen backup
wait_for 60 "the page says nothing was changed" has_control "Nothing was changed*"
wait_for 60 "put a backup back is in view again" has_control "put a backup back"
shot backup-after-back
[ "$(writes)" = "$backup_writes" ] || fail "leaving the file picker sent the fake a change"
crashed_now && fail "the app crashed on the backup page"
echo "PASSED: the backup page opened the system's file picker, and Back out of it changed nothing"
back_once backup more
back_to_room

# 7. The widget's and the tile's way in (#40). Both work with the room last used, which the window keeps in the settings
# folder. This window never found the fake by itself (the emulator's network passes no multicast), so write the file the
# window writes when a room is picked: address, id and room name, tab separated. Then press the widget's buttons the way
# the widget does (a FAVOURITE broadcast to the widget's receiver) and the tile the way the quick settings panel does.
fake_count() { grep -c -- "$1" "$FAKE_LOG" 2>/dev/null; }
adb shell "run-as $PKG sh -c 'mkdir -p files/sonostune; printf \"$ADDRESS\tRINCON_FAKE01400\tFake Room\n\" > files/sonostune/speaker'" || fail "could not keep the fake as the room last used"
widget() { adb shell am broadcast -n "$PKG/nl.itsrene.tune.FavouriteWidget" -a nl.itsrene.tune.FAVOURITE --es command "$1" || fail "the widget's receiver did not take the widget's $1"; }
# step 4b left the fake playing: pause it with the notification's button, so the widget's play button has something to start
paused_before=$(fake_count 'TransportState=PAUSED_PLAYBACK')
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.PAUSE --es address "$ADDRESS" --es unit "$UNIT" || fail "the service did not take the Pause action"
wait_for 60 "the fake speaker was paused before the widget's turn" sh -c "[ \$(grep -c 'TransportState=PAUSED_PLAYBACK' '$FAKE_LOG') -gt $paused_before ]"
playing=$(fake_count 'TransportState=PLAYING')
plays=$(fake_count 'asked Play$')
widget play
wait_for 60 "the widget's button played the fake speaker" sh -c "[ \$(grep -c 'TransportState=PLAYING' '$FAKE_LOG') -gt $playing ]"
# the fake logs the state and the ask from different threads, so the state line can come first (seen on API 36): wait for the ask itself
wait_for 60 "the fake was sent Play" sh -c "[ \$(grep -c 'asked Play\$' '$FAKE_LOG') -gt $plays ]"
# a Play button that was drawn before the room started playing sends nothing: the room plays now, so a second Play is stale
plays=$(fake_count 'asked Play$')
widget play
sleep 10
[ "$(fake_count 'asked Play$')" -eq "$plays" ] || fail "a stale Play was sent to the fake speaker"
echo "ok: a stale Play button sent nothing"
# Count each button's own volume change. An earlier step already made the fake hear one, so "heard any" is true from the
# start and a late Quieter would land after the profile step's noise count (#179 failed that way).
louds=$(fake_count 'asked SetRelativeVolume')
widget louder
wait_for 60 "the widget's Louder reached the fake speaker" sh -c "[ \$(grep -c 'asked SetRelativeVolume' '$FAKE_LOG') -gt $louds ]"
louds=$(fake_count 'asked SetRelativeVolume')
widget quieter
wait_for 60 "the widget's Quieter reached the fake speaker" sh -c "[ \$(grep -c 'asked SetRelativeVolume' '$FAKE_LOG') -gt $louds ]"
echo "ok: the widget's buttons work the fake speaker"

# the tile: the quick settings panel adds it, then a click is the tap. A tile may not start a service, so this is a short background call.
paused=$(fake_count 'TransportState=PAUSED_PLAYBACK')
TILE="$PKG/nl.itsrene.tune.FavouriteTile"
adb shell cmd statusbar add-tile "$TILE" || fail "could not add the tile to the quick settings"
sleep 3
# the tile sends play or pause from what it shows, so it must have drawn first: opening the panel makes it read
adb shell cmd statusbar expand-settings
wait_for 60 "the tile read the speaker when the panel opened" sh -c "adb logcat -d -s sonostune | grep -q 'tile: read took'"
adb shell cmd statusbar click-tile "$TILE" || fail "could not tap the tile"
wait_for 60 "the tile's tap paused the fake speaker" sh -c "[ \$(grep -c 'TransportState=PAUSED_PLAYBACK' '$FAKE_LOG') -gt $paused ]"
# the tile logs after its read that follows the press, a moment after the fake saw Pause
wait_for 30 "the tile logged how long its call took" sh -c "adb logcat -d -s sonostune | grep -q 'tile: pause took'"
adb logcat -d -s sonostune > "$OUT/logcat-tile.txt"
grep 'tile: ' "$OUT/logcat-tile.txt"
grep -q 'tile: pause took' "$OUT/logcat-tile.txt" || fail "the tile did not log how long its call took"
crashed_now && fail "the app crashed on the widget or the tile"
adb shell cmd statusbar collapse > /dev/null 2>&1
adb shell cmd statusbar remove-tile "$TILE" > /dev/null 2>&1
echo "PASSED: the widget's buttons and the tile worked the fake speaker"

# 7b. Profiles from the app icon and from a tag (#145), with the room last used still the fake (step 7 wrote it). The
# shortcuts are made when the window starts and stops, so they must be listed by now. A shortcut starts ProfileActivity,
# which is not exported: `adb root` may start it, as the launcher does for a long-press. It must apply the profile to the
# fake (settings are written: SetEQ) and never play anything. The emulator has no NFC, so a real tag can't be tapped: a tag
# intent made by hand has no tag object with it, so Java drops it and nothing is written. (A forged intent that does carry a tag
# object is stopped by the Rust checks instead: the unit tests cover those.)
echo "profiles: the icon's shortcuts and a tag"
adb shell dumpsys shortcut > "$OUT/shortcuts.txt" 2>&1
for p in film music late party; do
  grep -q "id=profile-$p" "$OUT/shortcuts.txt" || fail "the shortcut for $p is not on the app icon"
done
echo "ok: the four built-in profiles are on the app icon"
eq_writes() { grep -c 'asked SetEQ' "$FAKE_LOG" 2>/dev/null; }
loud() { grep -c 'SetAVTransportURI\|SetVolume\|SetRelativeVolume' "$FAKE_LOG" 2>/dev/null; }
# Anything still on its way from the steps before (a slow widget button, a late read) must have landed before the count is
# taken: wait until the fake has heard nothing but reads for 3 seconds (the app reads all the time, so only the
# lines that are not reads count).
not_reads() { grep -v -E 'asked (Get|Browse|ListAlarms)' "$FAKE_LOG" | wc -l | tr -d ' '; }
settled_for=0
last=$(not_reads)
for _ in $(seq 1 60); do
  sleep 1
  now=$(not_reads)
  if [ "$now" = "$last" ]; then settled_for=$((settled_for + 1)); else settled_for=0; last=$now; fi
  [ "$settled_for" -ge 3 ] && break
done
[ "$settled_for" -ge 3 ] || fail "the fake speaker kept hearing changes for a minute before the profile step"
noise_before=$(loud)
writes=$(eq_writes)
adb shell am start -n "$PKG/nl.itsrene.tune.ProfileActivity" -a nl.itsrene.tune.APPLY_PROFILE --es profile film || fail "the shortcut did not start"
wait_for 60 "the shortcut applied the film profile to the fake speaker" sh -c "[ \$(grep -c 'asked SetEQ' '$FAKE_LOG') -gt $writes ]"
# a name that is no profile changes nothing. The profile writes several settings: let the last of them land before counting.
sleep 10
writes=$(eq_writes)
adb shell am start -n "$PKG/nl.itsrene.tune.ProfileActivity" -a nl.itsrene.tune.APPLY_PROFILE --es profile nonesuch || fail "the shortcut did not start"
sleep 8
[ "$(eq_writes)" -eq "$writes" ] || fail "a shortcut for a profile that does not exist wrote to the fake speaker"
echo "ok: a shortcut for a missing profile wrote nothing"
# an intent that only looks like a tag
adb logcat -c
adb shell "am start -n $PKG/nl.itsrene.tune.TagActivity -a android.nfc.action.NDEF_DISCOVERED -d 'sonostune://profile?room=Fake%20Room&name=film'" || fail "the tag entry did not start"
wait_for 30 "the tag entry refused an intent with no tag" sh -c "adb logcat -d -s sonostune | grep -q 'a tag was ignored'"
sleep 5
[ "$(eq_writes)" -eq "$writes" ] || fail "a forged tag wrote to the fake speaker"
[ "$(loud)" -eq "$noise_before" ] || fail "the fake speaker heard a noise or a volume change from a profile"
crashed_now && fail "the app crashed on a shortcut or a tag"
echo "PASSED: a shortcut applied a profile with the app closed, a missing profile and a forged tag changed nothing"

# 8. A clock rule with the app closed (#88). The settings folder gets a rule that holds the whole day and the fake
# as the remembered speaker, then the alarm's receiver is fired by hand for a minute inside the rule and then one
# outside it. The fake must be written to (the profile), then written to again (the sound put back). The receiver
# is not exported: `adb root` may call it. A debug build takes the minute as given (as_given), so the test does not
# depend on the emulator's clock.
echo "clock rules: writing a rule and the remembered speaker into the app's folder"
tmp_file=$(mktemp)
printf 'switch off\nany 00:00-23:59 late\n' > "$tmp_file"
adb push "$tmp_file" /data/local/tmp/e2e-auto.txt > /dev/null || fail "could not push the rules"
printf '10.0.2.2:1400\tRINCON_FAKE01400\tFake Room\n' > "$tmp_file"
adb push "$tmp_file" /data/local/tmp/e2e-speaker > /dev/null || fail "could not push the speaker"
adb shell chmod 644 /data/local/tmp/e2e-auto.txt /data/local/tmp/e2e-speaker
adb shell "run-as $PKG sh -c 'mkdir -p files/sonostune && cp /data/local/tmp/e2e-auto.txt files/sonostune/auto.txt && cp /data/local/tmp/e2e-speaker files/sonostune/speaker'" || fail "could not write into the app's folder"
app_file() { adb shell "run-as $PKG cat files/sonostune/$1" 2>/dev/null | tr -d '\r'; }
sets() { grep -c 'asked SetEQ' "$FAKE_LOG" 2>/dev/null; }
more_sets() { [ "$(sets)" -gt "$1" ]; }
holding() { app_file clock.txt | grep -q '^holding RINCON_FAKE01400 [0-9][0-9]* any 00:00-23:59 late'; }
not_holding() { ! holding; }
has_note() { adb shell "run-as $PKG ls files/sonostune/notes" 2>/dev/null | grep -q RINCON_FAKE01400; }
no_note() { ! has_note; }
fire() { adb shell am broadcast -n "$PKG/nl.itsrene.tune.ClockReceiver" -a nl.itsrene.tune.CLOCK_FIRE --ei minute "$1" --ez as_given true; }

mark_logcat
before=$(sets)
fire 600 || fail "could not fire the clock alarm"
wait_for 60 "the clock rule switched the fake speaker" more_sets "$before"
wait_for 20 "the clock file says the rule's profile is on" holding
wait_for 20 "a note was kept for putting it back" has_note
# the job set the next alarm before it ran
adb shell dumpsys alarm > "$OUT/alarms.txt" 2>&1
grep -q 'tag=.*nl.itsrene.tune.CLOCK_FIRE' "$OUT/alarms.txt" || fail "no alarm for the next clock rule time was set"
echo "ok: the next alarm is set"

# the same rule again changes nothing
after=$(sets)
fire 700 || fail "could not fire the clock alarm again"
sleep 8
[ "$(sets)" -eq "$after" ] || fail "the same rule wrote to the speaker a second time"
echo "ok: the same rule wrote nothing more"

# a minute outside the rule (the end of 00:00-23:59 is 23:59): the sound is put back
fire 1439 || fail "could not fire the clock alarm at the end"
wait_for 60 "the sound was put back" more_sets "$after"
wait_for 20 "the clock file holds nothing any more" not_holding
wait_for 20 "the note is gone" no_note
since_mark > "$OUT/logcat-clock.txt"
crashed "$OUT/logcat-clock.txt" && fail "the app crashed during the clock rule"
echo "PASSED: a clock rule switched the fake speaker with the app closed and put it back"

# 9. Not a check, a question for Android 13 and newer (#39): is the media notification shown when the notification
# permission is taken away? The answer decides what the app tells the person. Taking the permission away ends the
# app's processes, so this comes last. It only writes what it sees; it never fails the run.
adb shell pm revoke "$PKG" android.permission.POST_NOTIFICATIONS > /dev/null 2>&1
sleep 3
adb shell am start-foreground-service -n "$PKG/nl.itsrene.tune.PlayerService" -a nl.itsrene.tune.REFRESH --es address "$ADDRESS" --es unit "$UNIT" > /dev/null 2>&1
# the player ends itself after its first read when there is no permission to show it (PlayerService.afterAnswer)
sleep 1
adb shell dumpsys notification --noredact > "$OUT/notifications-without-permission.txt" 2>&1
sleep 10
if adb shell dumpsys activity services "$PKG" | grep -q 'PlayerService'; then
  echo "without the notification permission: the player is still running"
else
  echo "without the notification permission: the player ended by itself"
fi
if grep -q 'MediaStyle' "$OUT/notifications-without-permission.txt"; then
  echo "without the notification permission: the media notification IS listed"
else
  echo "without the notification permission: the media notification is NOT listed"
fi
adb shell dumpsys activity services "$PKG" > "$OUT/services-without-permission.txt" 2>&1
adb shell dumpsys media_session > "$OUT/media-session-without-permission.txt" 2>&1

# 9. The microphone question (#38). It is asked only when the person taps measure; a debug build can ask at launch, so this
# test can answer it. The answer is the system's own dialog, which uiautomator taps. Nothing here makes a noise: no
# measurement starts, and the fake speaker must hear nothing. Revoking the permission ends the app's processes, so this is last.
echo "microphone: revoking the permission, then asking twice and saying no each time"
fake_noise() { grep -c 'SetAVTransportURI\|SetVolume\|SetRelativeVolume' "$FAKE_LOG" 2>/dev/null; }
noise_before=$(fake_noise)
# it was never given, so this may end nothing; it makes sure the answer starts from "not allowed"
adb shell pm revoke "$PKG" android.permission.RECORD_AUDIO || fail "could not take the microphone permission away"
# the notification's own question must not stand in front of the microphone's
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS
adb shell pm reset-permissions > /dev/null 2>&1 || true
sleep 2
# tap_id <resource id>...: tap the first of these buttons that is on the screen
tap_id() {
  adb shell uiautomator dump /sdcard/e2e-ui.xml > /dev/null 2>&1
  adb shell cat /sdcard/e2e-ui.xml | tr -d '\r' | sed 's/></>\n</g' > "$OUT/ui.xml"
  for id in "$@"; do
    box=$(grep "$id" "$OUT/ui.xml" | grep -o 'bounds="\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]"' | head -n 1 | grep -o '[0-9][0-9]*' | tr '\n' ' ')
    set -- $box
    if [ -n "${1:-}" ]; then
      adb shell input tap $(( ($1 + $3) / 2 )) $(( ($2 + $4) / 2 ))
      return 0
    fi
  done
  return 1
}
mic_lines() { adb logcat -d -s sonostune | grep -c "$1"; }
mic_said() { adb logcat -d -s sonostune | grep -q "$1"; }
asked_twice() { [ "$(mic_lines 'microphone: asking')" -ge 2 ]; }

# The app was ended by the revoke and the notification's own question comes first on the next start. Answer it, or the
# system turns the microphone's question down at once (one question at a time).
adb shell am start -n "$PKG/nl.itsrene.tune.MainActivity" || fail "the app did not start after the revoke"
sleep 10
tap_id permission_allow_button || echo "no notification question on the screen"
sleep 3
# the app's own question about the lock screen player comes back too, because the reset above took the notification permission away again. It
# lies over the window, so the bar cannot be reached until it is answered (Not now). The app then shows a short message at the bottom: let it go first.
wait_for 60 "the app's own question about the lock screen player is answered with Not now" tap_id android:id/button2
sleep 5
# the choice made in step 6c was written to the app's folder: it holds after the app's processes ended and the window started again
wait_for 60 "the More place of the bar is tapped after the restart" tap_bar more
wait_for 60 "the More screen is up after the restart" on_screen more
wait_for 60 "Expert settings is still on after the app ended and started again" switch_is on
# single top: the window may still be open from step 6, and then the ask reaches it as a new intent instead of making a second window
adb shell am start --activity-single-top -n "$PKG/nl.itsrene.tune.MainActivity" --ez ask_mic true || fail "the app did not start for the microphone check"
wait_for 60 "the microphone question was asked" mic_said 'microphone: asking'
sleep 3
adb exec-out screencap -p > "$OUT/mic-question.png" 2>/dev/null || true
wait_for 20 "the system's dialog has a Don't allow button" tap_id permission_deny_button permission_deny_and_dont_ask_again_button
wait_for 30 "the first no was counted" mic_said "microphone: answered, granted=false, no's=1"

# the second question
adb shell am start --activity-single-top -n "$PKG/nl.itsrene.tune.MainActivity" --ez ask_mic true || fail "could not ask again"
wait_for 60 "the microphone question was asked a second time" asked_twice
sleep 3
wait_for 20 "the system's dialog has a Don't allow button again" tap_id permission_deny_button permission_deny_and_dont_ask_again_button
wait_for 30 "the second no was counted" mic_said "microphone: answered, granted=false, no's=2"

# a third time is not asked: after two no's only the phone's settings can change it
asked=$(mic_lines 'microphone: asking')
adb shell am start --activity-single-top -n "$PKG/nl.itsrene.tune.MainActivity" --ez ask_mic true || fail "could not ask a third time"
wait_for 30 "the third time was not asked" mic_said 'microphone: not asked (state 3)'
[ "$(mic_lines 'microphone: asking')" -eq "$asked" ] || fail "the microphone was asked for a third time"
[ "$asked" -eq 2 ] || fail "the microphone was asked $asked times, not two"
[ "$(fake_noise)" -eq "$noise_before" ] || fail "the fake speaker heard a noise or a volume change during the microphone check"
crashed_now && fail "the app crashed during the microphone check"
echo "PASSED: the microphone was asked twice, a third time was refused, and the fake speaker heard nothing"
