# Convenience targets. `make apk` builds an Alpine package; run it on Alpine
# as a user in the abuild group with a signing key (see deploy/INSTALL.md).
# `make arch` builds the desktop program for Arch Linux and CachyOS; run it
# there (see docs/DESKTOP.md).

VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' player/Cargo.toml | head -n1)
PKGREL  ?= 0
ABUILD_FLAGS ?=
MAKEPKG_FLAGS ?=

# Alpine edge (abuild 3.19, December 2026): the packaging step, under
# fakeroot, may not see /tmp, so abuild-sign's mktemp failed there
# ("mktemp: : No such file or directory") and no package was signed.
# Temporary files go to a folder of the build tree instead.
ABUILD_TMP = mkdir -p "$(CURDIR)/dist/tmp" && export TMPDIR="$(CURDIR)/dist/tmp"

.PHONY: build test apk apk-mpv-rpi arch install clean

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

# The desktop program for Arch Linux and CachyOS, not as root: the package,
# and the files that make its folder a repository for pacman. From tracked
# files, committed or not.
arch:
	@command -v makepkg >/dev/null || { echo "makepkg not found: this needs Arch Linux or CachyOS, with base-devel"; exit 1; }
	mkdir -p dist/arch/repo
	tree=$$(git stash create); \
	git archive --format=tar.gz --prefix=prmp-$(VERSION)/ -o dist/arch/prmp-$(VERSION).tar.gz \
		$${tree:-HEAD} desktop player/Cargo.toml LICENSE
	sed -e 's/^pkgver=.*/pkgver=$(VERSION)/' desktop/arch/PKGBUILD >dist/arch/PKGBUILD
	cd dist/arch && PKGDEST="$(CURDIR)/dist/arch/repo" PKGEXT=.pkg.tar.zst \
		makepkg --syncdeps --cleanbuild --force $(MAKEPKG_FLAGS)
	cd dist/arch/repo && repo-add prmp.db.tar.gz prmp-photos-$(VERSION)-*.pkg.tar.zst && \
		mv prmp.db.tar.gz prmp.db && mv prmp.files.tar.gz prmp.files
	@echo; echo "Package:"; ls dist/arch/repo/prmp-photos-$(VERSION)-*

# Install or upgrade from the local repository that `make apk` built.
install:
	doas apk add --repository "$(CURDIR)/dist/packages/local" prmp

clean:
	rm -rf dist/local dist/packages
	cd player && cargo clean
