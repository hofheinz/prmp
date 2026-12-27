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
	curl -sf --noproxy '*' --unix-socket "$w/run/admin.sock" http://localhost/admin/devices |
		python3 -c 'import json,sys; print(len(json.load(sys.stdin)["devices"]))'
}
# Save the emulator's log in a file. Reading it sometimes ends with status 255
# (the connection drops), with the app in good order: then try again.
save_log() {
	for _ in 1 2 3; do
		adb logcat -d > "$1" && return
		sleep 2
	done
	echo "The emulator's log could not be read"
	return 1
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
save_log "$out/logcat-scanner.txt"
if grep -q "FATAL EXCEPTION" "$out/logcat-scanner.txt"; then
	echo "App crashed in the scanner:"; grep -A30 "FATAL EXCEPTION" "$out/logcat-scanner.txt"; exit 1
fi
adb shell pidof $pkg >/dev/null || { echo "App died in the scanner"; exit 1; }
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
save_log "$out/logcat.txt"
echo "--- texts on screen:"
python3 -c 'import re,sys; print(" | ".join(re.findall(r"text=\"([^\"]+)\"", open(sys.argv[1]).read())))' "$out/ui.xml"
echo "--- app log:"
grep -E " (prmp|AndroidRuntime)" "$out/logcat.txt" | tail -40 || true
echo "---"
if grep -q "FATAL EXCEPTION" "$out/logcat.txt"; then
	echo "App crashed:"; grep -A30 "FATAL EXCEPTION" "$out/logcat.txt"; exit 1
fi
adb shell pidof $pkg >/dev/null || { echo "App is not running"; exit 1; }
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
save_log "$out/logcat-screens.txt"
if grep -q "FATAL EXCEPTION" "$out/logcat-screens.txt"; then
	echo "App crashed on a screen:"; grep -A30 "FATAL EXCEPTION" "$out/logcat-screens.txt"; exit 1
fi
adb shell pidof $pkg >/dev/null || { echo "App died while visiting screens"; exit 1; }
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
save_log "$out/logcat-smart.txt"
if grep -q "FATAL EXCEPTION" "$out/logcat-smart.txt"; then
	echo "App crashed in smart shuffle:"; grep -A30 "FATAL EXCEPTION" "$out/logcat-smart.txt"; exit 1
fi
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
save_log "$out/logcat-nav.txt"
if grep -q "FATAL EXCEPTION" "$out/logcat-nav.txt"; then
	echo "App crashed while navigating:"; grep -A30 "FATAL EXCEPTION" "$out/logcat-nav.txt"; exit 1
fi
echo "Smoke test passed: app paired, shows the main screen, smart shuffle fills the queue, navigation works."
