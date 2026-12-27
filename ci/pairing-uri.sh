#!/bin/sh
# Start a pairing on the test player and print its prmp:// link with the
# host replaced by $1 (127.0.0.1 for the host, 10.0.2.2 for the emulator).
set -eu
w=$1
host=$2
curl -sf --noproxy '*' --unix-socket "$w/run/admin.sock" -X POST http://localhost/api/v2/pairing |
	python3 -c 'import json,sys; print(json.load(sys.stdin)["uri"])' |
	sed "s/h=[^&]*/h=$host/"
