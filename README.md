# prmp

A minimalist, secure network music player in Rust for the Raspberry Pi 5 that drives a TV and soundbar over HDMI-CEC, plus an Android remote control app.

Status: player (`prmpd`, `prmpctl`) and Android app implemented, with playlists and favourites (M3), a 5.1 upmix and TV-standby handling (M4), and an optional in-app MusicBrainz browser, tablet layouts and a German translation (M5), lyrics (M6), a smart shuffle prototype that learns from a listening history kept on the phone or tablet (M7), a configurable upmix with presets, fine-tuning and a speaker test (M8), FLAC, Vorbis, MP3, AAC and Audible AAX files, CUE sheets, audiobook chapters and a software volume (M9), videos (Blu-ray/DVD images and video files) played by mpv, with details looked up by IMDb ID, and discs of TV series with their episodes (M10), Zigbee lights through a ConBee stick driven by prmpd itself (or an existing Zigbee2MQTT): following the music (experimental, M11), plus adding bulbs and remotes, rooms, groups and scenes from the app, and live TV in one channel list edited in the app, from the provider (IPTV, M12), a FRITZ!Box Cable or the German public broadcasters' streams (a list ships with prmp), switched from the app or the TV remote, with a programme guide and recordings to a disk on the player; data fetched online is kept in one metadata folder on the player; prmpd also runs as an ordinary user, web pages of sites that stream themselves (e.g. football by subscription) open full screen on the TV in a browser prmpd controls, with the page shown on the phone for signing in (0.8.0); each part (music, films, radio, live TV, online video, web pages, lights) can be switched off in its configuration; the app has a home-screen widget for the lights and context help on every screen. Design: [docs/DESIGN.md](docs/DESIGN.md).

- **Player** on Alpine Linux: build with `make apk` or download, see [deploy/INSTALL.md](deploy/INSTALL.md).
- **Android app**: [download prmp-android.apk](https://github.com/hofheinz/prmp/releases/latest/download/prmp-android.apk), see [android/README.md](android/README.md).

Both are built by CI on every push to `main` and published as a release named after the version (tag `vX.Y.Z`); only the newest, the [latest release](https://github.com/hofheinz/prmp/releases/latest), is kept.

Licence: MIT (see [LICENSE](LICENSE)).
