#!/bin/sh
# Emulator smoke test: install the release APK, pair it with the test player
# through a prmp:// link, and check that it runs and reaches the main screen.
# Usage: android-smoke.sh WORKDIR APK OUTDIR
set -eu
w=$1
apk=$2
out=$3
pkg=io.github.hofheinz.prmp
mkdir -p "$out"
devices() {
	curl -sf --noproxy '*' --unix-socket "$w/run/admin.sock" http://localhost/api/v2/devices |
		python3 -c 'import json,sys; print(len(json.load(sys.stdin)["devices"]))'
}
# Save the emulator's log in a file. Reading it sometimes ends with an error
# (the connection drops), with the app in good order: then it is written on
# the emulator and fetched as a file.
save_log() {
	status=0
	adb logcat -d > "$1" || status=$?
	[ $status -eq 0 ] && return
	echo "warning: reading the emulator's log ended with status $status; fetching it as a file"
	timeout 60 adb wait-for-device || true
	adb shell 'logcat -d > /data/local/tmp/prmp.log' && adb pull /data/local/tmp/prmp.log "$1" >/dev/null && return
	echo "warning: the emulator's log could not be read"
}
# The app is well at this point ($1: what it did): it runs, as the same
# process as since the last start (a crash would have ended it), and the log
# (saved as logcat-$2.txt) names none.
app_pid=
alive() {
	log="$out/logcat-$2.txt"
	save_log "$log"
	if grep -q "FATAL EXCEPTION" "$log"; then
		echo "App crashed: $1"
		grep -A30 "FATAL EXCEPTION" "$log"
		exit 1
	fi
	now=$(adb shell pidof $pkg | tr -d '\r') || true
	[ -n "$now" ] || { echo "App is not running: $1"; exit 1; }
	[ -z "$app_pid" ] || [ "$app_pid" = "$now" ] || { echo "App was started again (it must have ended): $1"; exit 1; }
	app_pid=$now
}
# The emulator's network comes up some time after boot; the app tries to
# pair once, so wait until the player is reachable from the emulator.
for _ in $(seq 60); do
	adb shell 'echo | toybox nc -w 2 10.0.2.2 17443' >/dev/null 2>&1 && break
	sleep 2
done
adb install -r "$apk"
adb shell pm grant $pkg android.permission.POST_NOTIFICATIONS || true
adb shell pm grant $pkg android.permission.CAMERA || true
# Tap a button by its text (from a uiautomator dump).
tap() {
	adb shell uiautomator dump /sdcard/ui.xml >/dev/null
	adb pull /sdcard/ui.xml "$out/ui.xml" >/dev/null
	xy=$(python3 - "$out/ui.xml" "$1" <<'PY'
import html, re, sys
xml, label = open(sys.argv[1]).read(), html.escape(sys.argv[2])
for node in re.findall(r"<node [^>]*>", xml):
    if f'text="{label}"' in node or f'content-desc="{label}"' in node:
        x1, y1, x2, y2 = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
        print((x1 + x2) // 2, (y1 + y2) // 2)
        break
PY
)
	[ -n "$xy" ] || { echo "No \"$1\" on screen"; return 1; }
	adb shell input tap $xy
}
# The in-app QR scanner (CameraX + ZXing) opens with the emulator's
# virtual camera and closes again without a crash.
adb logcat -c
adb shell am start -W -n $pkg/.MainActivity
# Wait for the pairing screen (a slow first start can take a while). A
# "not responding" dialog on a slow emulator: prmp's own is dismissed with
# Wait; another app's (often the launcher) is closed and prmp brought back.
for _ in $(seq 45); do
	sleep 2
	adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1 && adb pull /sdcard/ui.xml "$out/ui.xml" >/dev/null 2>&1 || continue
	grep -q 'Scan QR code' "$out/ui.xml" && break
	if grep -q "isn.*t responding" "$out/ui.xml"; then
		if grep -q 'text="prmp isn.*t responding"' "$out/ui.xml"; then
			tap "Wait" || true
		else
			tap "Close app" || tap "Wait" || true
			sleep 2
			adb shell am start -W -n $pkg/.MainActivity >/dev/null || true
		fi
	fi
done
if ! tap "Scan QR code"; then
	echo "Texts on screen:"
	grep -o 'text="[^"]\+"' "$out/ui.xml" || true
	save_log "$out/logcat-start.txt"
	grep -A 20 "FATAL EXCEPTION" "$out/logcat-start.txt" || true
	exit 1
fi
sleep 10
adb exec-out screencap -p > "$out/scanner.png"
adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui-scanner.xml" >/dev/null
grep -q "Point the camera" "$out/ui-scanner.xml" || echo "warning: scanner hint not shown (camera unavailable?)"
grep -o 'text="The camera could not be started[^"]*"' "$out/ui-scanner.xml" || true
adb shell input keyevent KEYCODE_BACK
sleep 3
alive "in the scanner" scanner
echo "Scanner opened and closed without a crash."
before=$(devices)
uri=$("$(dirname "$0")/pairing-uri.sh" "$w" 10.0.2.2)
adb logcat -c
adb shell "am start -W -a android.intent.action.VIEW -d '$uri' $pkg"
# A link pairs only once confirmed in the app.
confirmed=no
for _ in $(seq 10); do
	sleep 2
	if grep -q "Pair with this player?" "$out/ui.xml" 2>/dev/null && tap "Connect"; then confirmed=yes; break; fi
	adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui.xml" >/dev/null
done
[ "$confirmed" = yes ] || { echo "No confirmation for the pairing link"; grep -o 'text="[^"]\+"' "$out/ui.xml" || true; exit 1; }
paired=no
for _ in $(seq 30); do
	sleep 2
	if [ "$(devices)" -gt "$before" ]; then paired=yes; break; fi
done
sleep 8
adb exec-out screencap -p > "$out/after-pairing.png"
adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui.xml" >/dev/null
echo "--- texts on screen:"
python3 -c 'import re,sys; print(" | ".join(re.findall(r"text=\"([^\"]+)\"", open(sys.argv[1]).read())))' "$out/ui.xml"
alive "after pairing" paired
echo "--- app log:"
grep -E " (prmp|AndroidRuntime)" "$out/logcat-paired.txt" | tail -40 || true
echo "---"
[ "$paired" = yes ] || { echo "The app did not pair"; tail -50 "$w/prmpd.log"; exit 1; }
grep -q "Now playing" "$out/ui.xml" || { echo "Main screen not shown"; exit 1; }
# Visit the other screens; none of them may crash. The queue is the last
# tab of Music (the tab row scrolls; after Favourites it is in view).
for label in Music Playlists Favourites Queue Artists Radio Settings; do
	tap "$label" || echo "(could not tap $label)"
	sleep 2
done
adb exec-out screencap -p > "$out/settings.png"
for label in "Music & sound" "TV & video" Player; do
	tap "$label" || { echo "Settings have no tab $label"; exit 1; }
	sleep 1
done
adb exec-out screencap -p > "$out/settings-player.png"
alive "visiting the screens" screens
# Smart shuffle: from the (empty) queue, opened with the queue button of
# "Now playing" (Music, its Queue tab), fill it, then the other tabs.
tap "Now playing" && sleep 2
tap Queue && sleep 2
tap "Smart shuffle" && sleep 2
tap "Replace the queue and play" && sleep 5
adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui-smart.xml" >/dev/null
adb exec-out screencap -p > "$out/smart.png"
tap Preferences && sleep 2
tap History && sleep 2
adb shell input keyevent KEYCODE_BACK && sleep 2
adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui-queue.xml" >/dev/null
grep -q 'text="Queue"' "$out/ui-queue.xml" || { echo "Not back on the queue screen"; exit 1; }
grep -q "The queue is empty." "$out/ui-queue.xml" && { echo "Smart shuffle did not fill the queue"; tail -30 "$w/prmpd.log"; exit 1; }
alive "in smart shuffle" smart
# Lyrics from "Now playing", then the rail must still switch screens, and
# "Now playing" must come back without the lyrics on top (regression).
# The test tracks last 3 s, so the queue has ended by now: start "One" from
# its album and pause it in the mini player, so there is a current track
# (the lyrics button needs one).
screen_texts() { python3 -c 'import re,sys; print(" | ".join(re.findall(r"(?:text|content-desc)=\"([^\"]+)\"", open(sys.argv[1]).read())))' "$1"; }
tap Music && sleep 2
tap "First Album" || { tap Albums && sleep 2 && tap "First Album"; } || screen_texts "$out/ui.xml"
sleep 2
tap One && tap Pause && sleep 1
tap "Now playing" && sleep 2
tap Lyrics && sleep 3
grep_screen() { adb shell uiautomator dump /sdcard/ui.xml >/dev/null && adb pull /sdcard/ui.xml "$out/ui-nav.xml" >/dev/null && grep -q "$1" "$out/ui-nav.xml"; }
grep_screen 'content-desc="Back"' || { echo "Lyrics screen did not open; on screen:"; screen_texts "$out/ui-nav.xml"; exit 1; }
tap Music && sleep 2
grep_screen 'content-desc="Back"' && { echo "Music tab did not replace the lyrics"; exit 1; }
tap "Now playing" && sleep 2
grep_screen 'content-desc="Back"' && { echo "Now playing still shows the lyrics"; exit 1; }
# Surround screen: presets and a speaker test (skipped if not on screen).
if tap Settings && sleep 2 && tap "Music & sound" && sleep 1 && tap "Surround sound"; then
	sleep 2
	tap "Concert hall" || echo "(no preset chips: stereo layout)"
	tap "Front left" && sleep 2
	adb exec-out screencap -p > "$out/surround.png"
	adb shell input keyevent KEYCODE_BACK
fi
alive "while navigating" nav
echo "Smoke test passed: app paired, shows the main screen, smart shuffle fills the queue, navigation works."
