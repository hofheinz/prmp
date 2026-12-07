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
RUST_LOG=${RUST_LOG:-info,prmpd=debug} "$bin" --config "$w/prmp.toml" --null-output --no-cec --no-display > "$w/prmpd.log" 2>&1 &
echo $! > "$w/prmpd.pid"
for _ in $(seq 50); do
	[ -S "$w/run/admin.sock" ] && grep -q "library scan" "$w/prmpd.log" && exit 0
	sleep 0.2
done
cat "$w/prmpd.log"
exit 1
