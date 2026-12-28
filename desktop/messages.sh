#!/bin/sh
# Bring the translations up to date with the texts in the sources: run it in
# this folder after changing one, then translate what is new or "fuzzy" in
# po/*/prmp-photos.po. Needs gettext.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
sed -n 's/.*<text context="\(.*\)">\(.*\)<\/text>.*/i18nc("\1", "\2");/p' src/prmp-photosui.rc |
	sed 's/&amp;/\&/g' >"$tmp/rc.cpp"
xgettext --from-code=UTF-8 --c++ --kde -ci18n \
	-ki18n:1 -ki18nc:1c,2 -ki18np:1,2 -ki18ncp:1c,2,3 -kxi18nc:1c,2 \
	--package-name=prmp-photos --msgid-bugs-address=https://github.com/hofheinz/prmp/issues \
	--no-location -o "$tmp/prmp-photos.pot" "$tmp/rc.cpp" src/*.cpp src/*.h
# No date in it: it would change each time.
sed -i '/^"POT-Creation-Date/d' "$tmp/prmp-photos.pot"
for po in po/*/prmp-photos.po; do
	msgmerge --quiet --update --backup=none --previous "$po" "$tmp/prmp-photos.pot"
	msgattrib --no-obsolete -o "$po" "$po"
	printf '%s: ' "$po"
	msgfmt --check --statistics -o /dev/null "$po"
done
