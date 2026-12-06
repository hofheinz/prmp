#!/usr/bin/env bash
# prmp M0 hardware test: HDMI audio path, multichannel, and CEC behaviour.
#
# Run on the Raspberry Pi 5 as a user in the groups audio + video, from an
# SSH session (not on the TV console).
#
# Packages:
#   Alpine:              doas apk add bash alsa-utils alsa-lib v4l-utils
#                        (cec-ctl: if missing, `apk search cmd:cec-ctl`; edid-decode optional)
#   Raspberry Pi OS:     sudo apt install v4l-utils alsa-utils edid-decode
#
#   bash audio-path-test.sh A      # Pi -> TV HDMI (current setup)
#   bash audio-path-test.sh B      # Pi -> soundbar HDMI IN, soundbar OUT -> TV
#
# The script is interactive: it plays test sounds and asks what you heard.
# Results are written to ./prmp-test-<setup>-<timestamp>/ (send that folder back).
#
# Before running, on the TV: Settings > Sound > Expert Settings:
#   HDMI-eARC Mode = Auto, Digital Output Audio Format = Pass-Through (for 5.1 tests)
set -u

SETUP="${1:-}"
case "$SETUP" in A|B) ;; *) echo "usage: $0 A|B"; exit 1;; esac

OUT="prmp-test-$SETUP-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$OUT"
LOG="$OUT/results.txt"
exec > >(tee -a "$LOG") 2>&1

need() { command -v "$1" >/dev/null || { echo "missing: $1 (see header)"; exit 1; }; }
need cec-ctl; need speaker-test; need aplay

ask() { # ask "question" -> records answer
  local a; read -r -p ">>> $1 [y/n/notes]: " a </dev/tty; echo "ANSWER: $1 => $a"; }
pause() { read -r -p ">>> $1 (press Enter when ready)" _ </dev/tty; }
section() { echo; echo "=================== $* ==================="; }

CEC=/dev/cec0
[ -e "$CEC" ] || CEC=/dev/cec1
section "System info (setup $SETUP)"
uname -a; cat /etc/os-release | head -3
grep -o 'video=[^ ]*\|drm.edid_firmware=[^ ]*' /proc/cmdline || echo "no forced video/edid on cmdline"
ls /dev/cec* 2>/dev/null; echo "Using CEC device: $CEC"
cat /proc/asound/cards
ls /usr/share/alsa/cards/vc4-hdmi.conf || echo "WARNING: alsa-lib card config vc4-hdmi.conf missing; hdmi: device unavailable"

# The Pi 5 has two HDMI ports (ALSA cards vc4hdmi0/vc4hdmi1). Pick the one whose
# ELD reports a connected sink, else the first one.
hdmi_card() {
  local d id first=""
  for d in /proc/asound/card[0-9]*; do
    id=$(cat "$d/id" 2>/dev/null); case "$id" in vc4hdmi*) ;; *) continue;; esac
    [ -n "$first" ] || first=$id
    if grep -qE 'monitor_present[[:space:]]+1' "$d"/eld* 2>/dev/null; then echo "$id"; return; fi
  done
  echo "$first"
}
# vc4-hdmi's raw hw: device accepts only IEC958_SUBFRAME_LE samples, so plain PCM
# to hw:N,0 fails with "Setting of hwparams failed: Invalid argument".
# alsa-lib's card config (cards/vc4-hdmi.conf) provides the "hdmi:" device, which
# wraps it in the iec958 plugin and accepts normal S16/S32 PCM.
hdmi_dev() { echo "hdmi:CARD=$1,DEV=0"; }
echo "Selected HDMI audio device: $(hdmi_dev "$(hdmi_card)")"

# Claim a CEC logical address once; later cec-ctl calls reuse it. (Re-claiming on
# every call delays each <User Control Released> by ~1 s, which the TV/soundbar
# may treat as a held key.)
cec-ctl -d "$CEC" --playback --osd-name prmp >/dev/null
CC="cec-ctl -d $CEC"
snapshot() { # snapshot <label>: connector, EDID, ELD, CEC topology
  local L="$1"
  echo "--- snapshot: $L"
  for c in /sys/class/drm/card*-HDMI-A-*; do
    echo "$c: $(cat "$c/status" 2>/dev/null)"
    local f="$OUT/edid-$L-$(basename "$c").bin"
    cat "$c/edid" > "$f" 2>/dev/null; [ -s "$f" ] || rm -f "$f"
  done
  for e in /proc/asound/card*/eld*; do
    echo "## $e"; grep -E 'monitor_present|eld_valid|monitor_name|sad[0-9]+_coding_type|sad[0-9]+_channels|sad[0-9]+_rates' "$e"
  done
  $CC -S 2>&1 | sed -n '1,60p' > "$OUT/cec-topology-$L.txt"
  grep -E 'Logical Address|Power Status|OSD Name|Physical Address' "$OUT/cec-topology-$L.txt"
}

play_stereo() {
  local card; card=$(hdmi_card); [ -n "$card" ] || { echo "no vc4hdmi ALSA card"; return; }
  echo "Playing stereo pink noise L/R on $(hdmi_dev "$card") for ~8 s"
  timeout 12 speaker-test -D "$(hdmi_dev "$card")" -c 2 -r 48000 -t pink -l 1 2>&1 | tail -3
}
play_51() {
  local card; card=$(hdmi_card); [ -n "$card" ] || return
  echo "Playing 6-channel test (FL FR FC LFE RL RR announced by voice) on $(hdmi_dev "$card")"
  timeout 40 speaker-test -D "$(hdmi_dev "$card")" -c 6 -r 48000 -t wav -l 1 2>&1 | tail -8
}

section "1. Baseline: TV on, input switched to the Pi"
pause "Turn the TV on and select the Pi's input (setup B: the soundbar's HDMI IN is passed through)"
snapshot tv-on
play_stereo
ask "Stereo noise audible from the soundbar, both sides?"
play_51
ask "6-channel test: did each channel come from the right speaker (esp. centre, surrounds, sub)? Or only front L/R?"
ask "What does the soundbar display show as input format (e.g. PCM 2CH, PCM 5.1, D)?"

section "2. CEC power control"
$CC --to 0 --standby; sleep 8
$CC --to 0 --give-device-power-status 2>&1 | grep -i 'pwr-state\|power'
ask "Did the TV go to standby? Did the soundbar turn off too?"
snapshot tv-standby
play_stereo
ask "With the TV in standby: any sound from the soundbar? (expected NO for A; this is the key test for B)"
if [ "$SETUP" = B ]; then
  echo "Trying to wake only the soundbar (logical address 5) and make the Pi active source"
  $CC --to 5 --user-control-pressed ui-cmd=power-on-function
  $CC --to 5 --user-control-released
  sleep 3
  $CC --active-source phys-addr="$($CC | awk '/Physical Address/ {print $4; exit}')"
  sleep 3
  play_stereo
  ask "Setup B, TV still in standby, soundbar woken by CEC: sound now?"
  $CC --to 5 --system-audio-mode-request phys-addr=0.0.0.0 2>&1 | tail -2
  play_stereo
  ask "After System Audio Mode request: sound?"
fi

echo "Waking the TV: Image View On + Active Source"
$CC --to 0 --image-view-on; sleep 10
$CC --active-source phys-addr="$($CC | awk '/Physical Address/ {print $4; exit}')"
sleep 5
snapshot tv-woken
play_stereo
ask "TV woke up, switched to the Pi, and sound came from the soundbar?"

section "3. CEC volume"
for t in 5 0; do
  echo "Volume up x3 via logical address $t"
  for _ in 1 2 3; do
    $CC --to $t --user-control-pressed ui-cmd=volume-up
    $CC --to $t --user-control-released; sleep 0.4
  done
  $CC --to $t --give-audio-status 2>&1 | grep -i 'aud\|vol'
  ask "Did the soundbar volume go up when targeting address $t?"
  for _ in 1 2 3; do
    $CC --to $t --user-control-pressed ui-cmd=volume-down
    $CC --to $t --user-control-released; sleep 0.4
  done
done

section "4. Monitoring (what does the TV send when the user acts?)"
[ "$(id -u)" = 0 ] || echo "NOTE: CEC monitoring needs root; re-run this section with doas/sudo to capture it."
echo "Monitoring CEC for 60 s. During this time: switch TV input away and back with the remote,"
echo "then turn the TV off with its remote."
timeout 60 $CC -M 2>&1 | tee "$OUT/cec-monitor.txt" | grep -E 'Received|Transmitted' | head -50

section "Done"
echo "Results: $OUT/  (results.txt, EDID dumps, CEC topology/monitor logs)"
command -v edid-decode >/dev/null && for f in "$OUT"/edid-*.bin; do [ -e "$f" ] && edid-decode "$f" > "$f.txt" 2>&1; done
tar czf "$OUT.tar.gz" "$OUT" && echo "Archive: $OUT.tar.gz"
