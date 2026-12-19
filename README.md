# prmp

A secure network media player in Rust for the Raspberry Pi 5 that drives a TV and soundbar over HDMI-CEC, with an Android app as its remote control. It started as a small music player and now covers:

- **Music**: Opus, FLAC, Vorbis, MP3, AAC and Audible AAX files, CUE sheets and audiobook chapters; browsing by tags, playlists and favourites, lyrics, an optional MusicBrainz browser, a smart shuffle that learns from a listening history kept on the phone or tablet, and a configurable 5.1 upmix with presets and a speaker test.
- **Films and series**: Blu-ray and DVD images and video files played by mpv (hardware HEVC decoding on the Pi 5), with details looked up by IMDb ID, discs of TV series with their episodes, a display mode that follows the picture, and HDR.
- **Live TV**: one channel list, edited in the app, from the provider (IPTV), a FRITZ!Box Cable or the German public broadcasters' streams (a list ships with prmp); switched from the app or the TV remote, with a programme guide, pausing, and recordings to a disk on the player.
- **Radio and online video**: internet radio stations, and YouTube and other sites through yt-dlp.
- **Web pages**: sites that stream themselves (e.g. football by subscription) open full screen on the TV in a browser prmpd controls; the phone is a touchpad and keyboard for it, and a page's stream can be handed to mpv.
- **Lights**: Zigbee bulbs through a ConBee stick driven by prmpd itself (or an existing Zigbee2MQTT): following the music (experimental) or atmospheres, plus adding bulbs and remotes, rooms, groups and scenes from the app, and a home-screen widget.

Security comes first: TLS and authentication always on, each device paired (with roles), clients from the local network only, and prmpd sandboxed (it also runs as an ordinary user). Each part can be switched off in the configuration, and the app's tabs follow; data fetched online is kept in one metadata folder on the player. The app (English and German) has context help on every screen. Design: [docs/DESIGN.md](docs/DESIGN.md).

- **Player** on Alpine Linux: build with `make apk` or download, see [deploy/INSTALL.md](deploy/INSTALL.md).
- **Android app**: [download prmp-android.apk](https://github.com/hofheinz/prmp/releases/latest/download/prmp-android.apk), see [android/README.md](android/README.md).

Both are built by CI on every push to `main` and published as a release named after the version (tag `vX.Y.Z`); only the newest, the [latest release](https://github.com/hofheinz/prmp/releases/latest), is kept.

Licence: MIT (see [LICENSE](LICENSE)).
