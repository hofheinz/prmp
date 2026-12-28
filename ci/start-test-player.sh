#!/bin/sh
# Start prmpd for end-to-end tests (null output, no CEC/display, loopback).
# Usage: start-test-player.sh WORKDIR PRMPD_BINARY
set -eu
w=$1
bin=$2
mkdir -p "$w/state" "$w/cache" "$w/run"
"$(dirname "$0")/make-test-library.sh" "$w/music"
# Deliberately in the oldest format (no version, [library], [video] mpv_args,
# [tv]): prmpd migrates it when reading, so the tests cover that too.
cat > "$w/prmp.toml" <<TOML
[library]
path = "$w/music"
[network]
listen = ["127.0.0.1:17443"]
interface = "*"
admin_socket = "$w/run/admin.sock"
[state]
dir = "$w/state"
cache_dir = "$w/cache"
TOML
# Videos, if mpv and ffmpeg are installed (played without picture or sound).
if command -v mpv >/dev/null && command -v ffmpeg >/dev/null; then
	"$(dirname "$0")/make-test-videos.sh" "$w/videos"
	cat >> "$w/prmp.toml" <<TOML
[video]
path = "$w/videos"
mpv_args = ["--vo=null", "--ao=null"]
[tv]
enabled = true
tcp_ports = [17880]
[recordings]
path = "$w/recordings"
max_gb = 2
keep_free_gb = 0
start_early_minutes = 0
end_late_minutes = 0
TOML
	mkdir -p "$w/recordings"
	# Photos: two folders, and one for uploads.
	mkdir -p "$w/photos/A walk" "$w/photos/Town/Night"
	ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc=size=1600x1200:rate=1:duration=5 \
		"$w/photos/A walk/walk-%d.jpg"
	ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=size=900x1200:rate=1:duration=3 \
		"$w/photos/Town/Night/town-%d.png"
	cat >> "$w/prmp.toml" <<TOML
[photos]
enabled = true
path = "$w/photos"
TOML
	# Internet radio: a sound file over HTTP stands in for a station
	# (http://127.0.0.1:17880/radio/test.mp3).
	mkdir -p "$w/videos/radio"
	ffmpeg -hide_banner -loglevel error -y -f lavfi -i sine=frequency=440:duration=120 -ac 2 -b:a 128k \
		"$w/videos/radio/test.mp3"
	cat >> "$w/prmp.toml" <<TOML
[radio]
tcp_ports = [17880]
TOML
	# A TV guide (XMLTV, gzip) around the time of starting, which the
	# player fetches from the same server (LiveServerTest).
	mkdir -p "$w/videos/epg"
	python3 - "$w/videos/epg/guide.xml.gz" <<'PY'
import gzip, sys, time
now = int(time.time())
def t(s):
    return time.strftime("%Y%m%d%H%M%S +0000", time.gmtime(s))
def p(ch, start, stop, title, extra=""):
    return f'<programme start="{t(start)}" stop="{t(stop)}" channel="{ch}"><title>{title}</title>{extra}</programme>'
xml = "\n".join([
    '<?xml version="1.0" encoding="UTF-8"?>',
    "<tv>",
    '<channel id="test.one"><display-name>Something else</display-name></channel>',
    '<channel id="p2"><display-name>Pattern Two HD</display-name></channel>',
    '<channel id="nobody"><display-name>Nobody</display-name></channel>',
    p("test.one", now - 3600, now + 6 * 3600, "Guide now", '<episode-num system="xmltv_ns">0.1.</episode-num>'),
    p("test.one", now + 6 * 3600, now + 12 * 3600, "Guide next"),
    p("p2", now - 3600, now + 12 * 3600, "Pattern two all day"),
    p("nobody", now, now + 3600, "Lost"),
    "</tv>",
])
with gzip.open(sys.argv[1], "wt", encoding="utf-8") as f:
    f.write(xml)
PY
	# Live TV: the test video over HTTP stands in for a channel
	# (http://127.0.0.1:17880/Test_Pattern.mkv).
	python3 -m http.server 17880 --bind 127.0.0.1 --directory "$w/videos" > "$w/http.log" 2>&1 &
	echo $! > "$w/http.pid"
fi
# Lights, if mosquitto is installed: a broker and a fake Zigbee2MQTT
# (ci/fake-z2m.py: two bulbs in a group and a remote).
if command -v mosquitto >/dev/null || [ -x /usr/sbin/mosquitto ]; then
	mq=$(command -v mosquitto || echo /usr/sbin/mosquitto)
	# -p without a configuration file: loopback only, anonymous.
	"$mq" -p 17883 > "$w/mosquitto.log" 2>&1 &
	echo $! > "$w/mosquitto.pid"
	sleep 1
	if command -v mosquitto_pub >/dev/null && command -v python3 >/dev/null; then
		python3 "$(dirname "$0")/fake-z2m.py" 17883 > "$w/fake-z2m.log" 2>&1 &
		echo $! > "$w/fake-z2m.pid"
		for _ in $(seq 25); do grep -q ready "$w/fake-z2m.log" && break; sleep 0.2; done
	fi
	cat >> "$w/prmp.toml" <<TOML
[lights]
mqtt_host = "127.0.0.1"
mqtt_port = 17883
TOML
fi
RUST_LOG=${RUST_LOG:-info,prmpd=debug} "$bin" --config "$w/prmp.toml" --null-output --no-cec --no-display > "$w/prmpd.log" 2>&1 &
echo $! > "$w/prmpd.pid"
for _ in $(seq 50); do
	[ -S "$w/run/admin.sock" ] && grep -q "library scan" "$w/prmpd.log" && exit 0
	sleep 0.2
done
cat "$w/prmpd.log"
exit 1
