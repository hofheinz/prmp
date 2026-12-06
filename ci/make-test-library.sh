#!/bin/sh
# Create a tiny tagged Opus library for end-to-end tests: two albums.
# Usage: make-test-library.sh DIR   (needs python3 and opusenc)
set -eu
dir=$1
mkdir -p "$dir"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 - "$tmp" <<'PY'
import math, struct, sys, wave
for i, f in enumerate([220, 330, 440]):
    with wave.open(f"{sys.argv[1]}/t{i}.wav", "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(48000)
        frames = b"".join(struct.pack("<hh", s, s) for s in
                          (int(8000 * math.sin(2 * math.pi * f * n / 48000)) for n in range(48000 * 3)))
        w.writeframes(frames)
PY
enc() { # album artist title track wav out
	opusenc --quiet --album "$1" --artist "$2" --title "$3" --tracknumber "$4" \
		--comment "ALBUMARTIST=$2" --comment "DATE=2001" "$5" "$6"
}
mkdir -p "$dir/Alpha_First Album" "$dir/Beta_Second Album"
enc "First Album" "Alpha" "One" 1 "$tmp/t0.wav" "$dir/Alpha_First Album/01.opus"
enc "First Album" "Alpha" "Two" 2 "$tmp/t1.wav" "$dir/Alpha_First Album/02.opus"
enc "Second Album" "Beta" "Three" 1 "$tmp/t2.wav" "$dir/Beta_Second Album/01.opus"
