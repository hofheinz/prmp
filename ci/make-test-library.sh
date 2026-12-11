#!/bin/sh
# Create a tiny tagged Opus library for end-to-end tests: two albums, a
# picture of one artist.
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
enc() { # album artist title track wav out [opusenc options...]
	a=$1 ar=$2 t=$3 n=$4 wav=$5 out=$6
	shift 6
	opusenc --quiet --album "$a" --artist "$ar" --title "$t" --tracknumber "$n" \
		--comment "ALBUMARTIST=$ar" --comment "DATE=2001" "$@" "$wav" "$out"
}
# The first album carries MusicBrainz IDs (made up), for the MBID lookup.
mb="--comment MUSICBRAINZ_ALBUMID=11111111-1111-4111-8111-111111111111 --comment MUSICBRAINZ_ALBUMARTISTID=22222222-2222-4222-8222-222222222222"
mkdir -p "$dir/Alpha_First Album" "$dir/Beta_Second Album"
# shellcheck disable=SC2086
enc "First Album" "Alpha" "One" 1 "$tmp/t0.wav" "$dir/Alpha_First Album/01.opus" $mb \
	--comment MUSICBRAINZ_TRACKID=33333333-3333-4333-8333-333333333333
# shellcheck disable=SC2086
enc "First Album" "Alpha" "Two" 2 "$tmp/t1.wav" "$dir/Alpha_First Album/02.opus" $mb
# Synced lyrics next to the first track.
printf '[ti:One]\n[00:00.50]First line\n[00:01.50]Second line\n' > "$dir/Alpha_First Album/01.lrc"
enc "Second Album" "Beta" "Three" 1 "$tmp/t2.wav" "$dir/Beta_Second Album/01.opus"
# A picture of Beta next to its album (artist.png; LiveServerTest).
python3 - "$dir/Beta_Second Album/artist.png" <<'PY'
import struct, sys, zlib
w = h = 16
raw = b"".join(b"\x00" + bytes([200, 40, 40]) * w for _ in range(h))
def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) \
    + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PY
