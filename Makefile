# Convenience targets. `make apk` builds an Alpine package; run it on Alpine
# as a user in the abuild group with a signing key (see deploy/INSTALL.md).

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' player/Cargo.toml | head -n1)
PKGREL  ?= 0
ABUILD_FLAGS ?=

# Alpine edge (abuild 3.19, December 2026): the packaging step, under
# fakeroot, may not see /tmp, so abuild-sign's mktemp failed there
# ("mktemp: : No such file or directory") and no package was signed.
# Temporary files go to a folder of the build tree instead.
ABUILD_TMP = mkdir -p "$(CURDIR)/dist/tmp" && export TMPDIR="$(CURDIR)/dist/tmp"

.PHONY: build test apk apk-mpv-rpi install clean

build:
	cd player && cargo build --release

test:
	cd player && cargo test --workspace

# Packages the working tree (tracked files, committed or not).
apk:
	@command -v abuild >/dev/null || { echo "abuild not found: doas apk add alpine-sdk"; exit 1; }
	rm -rf dist/local/prmp
	mkdir -p dist/local/prmp
	tree=$$(git stash create); \
	git archive --format=tar.gz --prefix=prmp-$(VERSION)/ \
		-o dist/local/prmp/prmp-$(VERSION).tar.gz $${tree:-HEAD}
	cp deploy/alpine/APKBUILD deploy/alpine/prmpd.* deploy/alpine/prmp.* deploy/alpine/prmp-devices.* deploy/alpine/prmp-bluetooth.* dist/local/prmp/
	sed -i -e 's/^pkgver=.*/pkgver=$(VERSION)/' -e 's/^pkgrel=.*/pkgrel=$(PKGREL)/' dist/local/prmp/APKBUILD
	$(ABUILD_TMP); \
	cd dist/local/prmp && abuild $(ABUILD_FLAGS) checksum && REPODEST="$(CURDIR)/dist/packages" abuild $(ABUILD_FLAGS) -r
	@echo; echo "Packages:"; find dist/packages/local -name '*.apk'

# mpv with the Raspberry Pi's FFmpeg (hardware HEVC decoding on the Pi 5).
apk-mpv-rpi:
	@command -v abuild >/dev/null || { echo "abuild not found: doas apk add alpine-sdk"; exit 1; }
	rm -rf dist/local/prmp-mpv-rpi
	mkdir -p dist/local
	cp -r deploy/alpine/prmp-mpv-rpi dist/local/
	$(ABUILD_TMP); \
	cd dist/local/prmp-mpv-rpi && REPODEST="$(CURDIR)/dist/packages" abuild $(ABUILD_FLAGS) -r
	@echo; echo "Packages:"; find dist/packages/local -name 'prmp-mpv-rpi-*.apk'

# Install or upgrade from the local repository that `make apk` built.
install:
	doas apk add --repository "$(CURDIR)/dist/packages/local" prmp

clean:
	rm -rf dist/local dist/packages
	cd player && cargo clean
