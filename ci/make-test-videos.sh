#!/bin/sh
# Create a tiny video library for end-to-end tests: one clip with two audio
# tracks, subtitles and two chapters, with a Kodi .nfo file.
# Usage: make-test-videos.sh DIR   (needs ffmpeg)
set -eu
dir=$1
mkdir -p "$dir"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf ';FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=30000\ntitle=Opening\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=30000\nEND=60000\ntitle=Finale\n' > "$tmp/chapters.txt"
printf '1\n00:00:01,000 --> 00:00:05,000\nHallo\n' > "$tmp/subs.srt"
ffmpeg -hide_banner -loglevel error -y \
	-f lavfi -i testsrc=size=320x180:rate=25:duration=60 \
	-f lavfi -i sine=frequency=440:duration=60 -f lavfi -i sine=frequency=660:duration=60 \
	-i "$tmp/subs.srt" -i "$tmp/chapters.txt" \
	-map 0:v -map 1:a -map 2:a -map 3:s -map_metadata 4 -map_chapters 4 \
	-c:v libx264 -preset ultrafast -c:a aac -c:s srt \
	-metadata:s:a:0 language=deu -metadata:s:a:1 language=eng -metadata:s:s:0 language=deu \
	"$dir/Test_Pattern.mkv"
cat > "$dir/Test_Pattern.nfo" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<movie>
  <title>Test Pattern</title>
  <plot>Colour bars &amp; two tones.</plot>
  <year>1981</year>
  <uniqueid type="imdb">tt0082096</uniqueid>
</movie>
XML
