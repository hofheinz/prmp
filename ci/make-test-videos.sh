#!/bin/sh
# Create a tiny video library for end-to-end tests: one clip with two audio
# tracks, two subtitle tracks (one forced) and two chapters, with a Kodi .nfo
# file, and a DVD of a series.
# Usage: make-test-videos.sh DIR   (needs ffmpeg; dvdauthor and genisoimage
# for the DVD)
set -eu
dir=$1
mkdir -p "$dir"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf ';FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=30000\ntitle=Opening\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=30000\nEND=60000\ntitle=Finale\n' > "$tmp/chapters.txt"
printf '1\n00:00:01,000 --> 00:00:05,000\nHallo\n' > "$tmp/subs.srt"
printf '1\n00:00:01,000 --> 00:00:59,000\nFremde Worte\n' > "$tmp/forced.srt"
# Subtitles: German, and German "forced" (only the parts in another language).
ffmpeg -hide_banner -loglevel error -y \
	-f lavfi -i testsrc=size=320x180:rate=25:duration=60 \
	-f lavfi -i sine=frequency=440:duration=60 -f lavfi -i sine=frequency=660:duration=60 \
	-i "$tmp/subs.srt" -i "$tmp/forced.srt" -i "$tmp/chapters.txt" \
	-map 0:v -map 1:a -map 2:a -map 3:s -map 4:s -map_metadata 5 -map_chapters 5 \
	-c:v libx264 -preset ultrafast -c:a aac -c:s srt \
	-metadata:s:a:0 language=deu -metadata:s:a:1 language=eng \
	-metadata:s:s:0 language=deu -metadata:s:s:1 language=deu -disposition:s:0 0 -disposition:s:1 forced \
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

# A disc of a TV series (if dvdauthor and genisoimage are installed): a
# "play all" title, three episodes of 20 s and a short extra.
if command -v dvdauthor >/dev/null && command -v genisoimage >/dev/null; then
	for i in 1 2 3; do
		ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc=size=720x576:rate=25:duration=$((19 + i))" \
			-f lavfi -i "sine=frequency=$((300 * i)):duration=$((19 + i))" -target pal-dvd -aspect 16:9 "$tmp/ep$i.mpg"
	done
	ffmpeg -hide_banner -loglevel error -y -f lavfi -i "color=c=blue:size=720x576:rate=25:duration=4" \
		-f lavfi -i "sine=duration=4" -target pal-dvd "$tmp/extra.mpg"
	cat > "$tmp/dvd.xml" <<XML
<dvdauthor dest="$tmp/DVD">
  <vmgm/>
  <titleset>
    <titles>
      <video format="pal" aspect="16:9"/>
      <pgc><vob file="$tmp/ep1.mpg"/><vob file="$tmp/ep2.mpg"/><vob file="$tmp/ep3.mpg"/></pgc>
      <pgc><vob file="$tmp/ep1.mpg"/></pgc>
      <pgc><vob file="$tmp/ep2.mpg"/></pgc>
      <pgc><vob file="$tmp/ep3.mpg"/></pgc>
      <pgc><vob file="$tmp/extra.mpg"/></pgc>
    </titles>
  </titleset>
</dvdauthor>
XML
	VIDEO_FORMAT=PAL dvdauthor -x "$tmp/dvd.xml" >/dev/null 2>&1
	genisoimage -quiet -dvd-video -udf -V TEST_SERIES -o "$dir/Test_Series-S1D1.iso" "$tmp/DVD"
	cat > "$dir/Test_Series-S1D1.nfo" <<'XML'
<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>
<show>
<title>Test Series</title>
<plot>Three short episodes.</plot>
<year>1995</year>
<season>1</season>
<disc>1</disc>
<uniqueid type="imdb">tt0112178</uniqueid>
</show>
XML
fi
