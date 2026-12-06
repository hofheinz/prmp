# prmp

A minimalist, secure network music player in Rust for the Raspberry Pi 5 that drives a TV and soundbar over HDMI-CEC, plus an Android remote control app.

Status: player (`prmpd`, `prmpctl`) and Android app implemented, with playlists and favourites (M3), a 5.1 upmix and TV-standby handling (M4), and an optional in-app MusicBrainz browser, tablet layouts and a German translation (M5), lyrics (M6), and a smart shuffle prototype that learns from a listening history kept on the phone or tablet (M7). Design: [docs/DESIGN.md](docs/DESIGN.md).

- **Player** on Alpine Linux: build with `make apk` or download, see [deploy/INSTALL.md](deploy/INSTALL.md).
- **Android app**: [download prmp-android.apk](https://github.com/hofheinz/prmp/releases/download/latest/prmp-android.apk), see [android/README.md](android/README.md).

Both are built by CI on every push to `main` and published on the [“Latest build” release](https://github.com/hofheinz/prmp/releases/tag/latest).

Licence: MIT (see [LICENSE](LICENSE)).
