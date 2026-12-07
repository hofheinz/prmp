#!/bin/sh
# Start prmpd for end-to-end tests (null output, no CEC/display, loopback).
# Usage: start-test-player.sh WORKDIR PRMPD_BINARY
set -eu
w=$1
bin=$2
mkdir -p "$w/state" "$w/cache" "$w/run"
"$(dirname "$0")/make-test-library.sh" "$w/music"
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
TOML
fi
# Lights, if mosquitto is installed: a broker and a fake Zigbee2MQTT with
# two bulbs (retained, as Zigbee2MQTT publishes them).
if command -v mosquitto >/dev/null || [ -x /usr/sbin/mosquitto ]; then
	mq=$(command -v mosquitto || echo /usr/sbin/mosquitto)
	printf 'listener 17883 127.0.0.1\nallow_anonymous true\npersistence false\n' > "$w/mosquitto.conf"
	"$mq" -c "$w/mosquitto.conf" > "$w/mosquitto.log" 2>&1 &
	echo $! > "$w/mosquitto.pid"
	sleep 0.5
	if command -v mosquitto_pub >/dev/null; then
		bulb='"type":"Router","definition":{"vendor":"IKEA","model":"LED2109G6","description":"TRADFRI bulb E27 CWS 806 lm","exposes":[{"type":"light","features":[{"name":"state"},{"name":"brightness"},{"name":"color_xy"}]}]}'
		mosquitto_pub -p 17883 -r -t zigbee2mqtt/bridge/devices -m "[{\"friendly_name\":\"Coordinator\",\"type\":\"Coordinator\",\"ieee_address\":\"0x00\"},{\"friendly_name\":\"Sofa\",\"ieee_address\":\"0x01\",$bulb},{\"friendly_name\":\"Shelf\",\"ieee_address\":\"0x02\",$bulb}]"
		mosquitto_pub -p 17883 -r -t zigbee2mqtt/bridge/groups -m '[{"friendly_name":"Living room","id":1,"members":[{"ieee_address":"0x01"},{"ieee_address":"0x02"}]}]'
		mosquitto_pub -p 17883 -r -t zigbee2mqtt/Sofa -m '{"state":"OFF","brightness":100}'
		mosquitto_pub -p 17883 -r -t zigbee2mqtt/Shelf -m '{"state":"ON","brightness":60,"color_temp":370}'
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
