# prmp

A secure network media player in Rust for the Raspberry Pi 5 that drives a TV and soundbar over HDMI-CEC, with an Android app as its remote control. It started as a small music player and now covers:

- **Music**: Opus, FLAC, Vorbis, MP3, AAC and Audible AAX files, CUE sheets and audiobook chapters; browsing by tags, playlists and favourites, lyrics, an optional MusicBrainz browser, a smart shuffle that learns from a listening history kept on the phone or tablet, and a configurable 5.1 upmix with presets and a speaker test.
- **Films and series**: Blu-ray and DVD images and video files played by mpv (hardware HEVC decoding on the Pi 5), with details looked up by IMDb ID, discs of TV series with their episodes, a display mode that follows the video, and HDR.
- **Live TV**: one channel list, edited in the app, from the provider (IPTV), a FRITZ!Box Cable or the German public broadcasters' streams (a list ships with prmp). Channels are switched in the app, with the TV remote or with a Bluetooth remote paired with the player. There is a TV guide (with the ARD's own programme details for the ARD channels, arte, 3sat and the ZDF's digital channels, and their programmes in the ARD Mediathek; for cable channels from a FRITZ!Box also the guide the broadcasters send in the signal), in the app and on the TV also illustrated like a printed one; live TV can be paused, and programmes can be recorded to a disk on the player.
- **Radio and online video**: internet radio stations, YouTube and other sites through yt-dlp, and a search of the public broadcasters' Mediatheken (ARD, ZDF, arte, 3sat, ORF, Swiss television and more), which says what plays where the player is.
- **Photos**: a folder of photos on the player's computer (JPEG, HEIC, PNG, WebP), put together in albums in the app, with an order, captions, turning and cropping of their own, and shown on the TV as slideshows. What an album does to a photo leaves the photo itself alone. With **prmp Photos**, a desktop program for KDE Plasma, everyone keeps their photos on their own computer, also away from home, and the player gets a copy by itself. New photos on a phone go into that library by themselves at home, and with a QR code on a trip. A photo taken sideways can be turned or cropped there once and for all. One's own albums can be changed on the computer and on one's own phone; albums for everyone can have photos of several people. Photos can be shared from the app, and copied into other programs on the computer. Tutorials in both programs show each way step by step.
- **Web pages**: sites that stream themselves (e.g. football by subscription) open full screen on the TV in a browser that prmpd controls. The phone or tablet is the touchpad and keyboard for it, and a page's stream can be handed to mpv.
- **Information pages**: the weather with graphs and the rain radar, football results and tables, fuel prices and motorway closures (fuel prices, motorways and radar for Germany). Put together in the app, shown over what plays at the press of a button on the remote.
- **Lights**: Zigbee lights through a ConBee stick that prmpd drives itself (or an existing Zigbee2MQTT). Lights follow the music (experimental) or slow atmospheres; lights and remotes, rooms, groups and scenes are set up in the app, and a home-screen widget switches them.
- **Remote controls**: the TV remote works the player over HDMI-CEC, and so does a Bluetooth or USB remote connected to it. Every key can be given a function in the app (a channel, a station, a scene, a jump of some seconds, …), another one when held down, and channel numbers of several digits show on the TV as they are typed.

**Secure by default**: TLS and authentication are always on, each device is paired (with a role), only clients on the local network are accepted, and prmpd runs sandboxed as an unprivileged user (it can also run under your own account).

**Only what you want**: each part can be switched off in the configuration, and the app shows tabs only for the parts that are on. Data fetched online is kept in one metadata folder on the player. The app is in English and German and has help on every screen.

## Installing

- **Player** on Alpine Linux (edge): build it with `make apk` or download it, see [deploy/INSTALL.md](deploy/INSTALL.md).
- **Android app** (Android 10 or newer): [download prmp-android.apk](https://github.com/hofheinz/prmp/releases/latest/download/prmp-android.apk), see [android/README.md](android/README.md).
- **prmp Photos** for the desktop (Arch Linux, CachyOS): see [docs/DESKTOP.md](docs/DESKTOP.md).

prmp is developed with a TV and a 5.1 soundbar on the TV's eARC port, and the app on an Android phone and tablet. Other TVs, monitors and sound systems are covered in [deploy/INSTALL.md](deploy/INSTALL.md#other-tvs-monitors-and-sound-systems).

CI builds all of them on every push to `main` and publishes them as a release named after the version (tag `vX.Y.Z`). Only the newest release, the [latest release](https://github.com/hofheinz/prmp/releases/latest), is kept.

## Documents

| | |
|---|---|
| [deploy/INSTALL.md](deploy/INSTALL.md) | Installing and setting up the player, and what to do when something does not work |
| [android/README.md](android/README.md) | The app: installing, signing, building |
| [docs/DESKTOP.md](docs/DESKTOP.md) | prmp Photos, the desktop program: installing, photos from cards and phones, albums |
| [docs/HANDOVER.md](docs/HANDOVER.md) | Working on prmp: building, testing, releasing, conventions. Start here |
| [docs/DESIGN.md](docs/DESIGN.md) | How it works, and why |
| [docs/HISTORY.md](docs/HISTORY.md) | What changed in each version, with the observations and measurements behind it |
| [docs/API.md](docs/API.md) | The player's interface |
| [docs/METADATA.md](docs/METADATA.md) | The file that tells prmp about a film or a disc |
| [docs/PHOTO-ALBUMS.md](docs/PHOTO-ALBUMS.md) | The files that hold photo albums |
| [docs/STYLE.md](docs/STYLE.md) | The style of the texts, and how the app is operated |

Licence: MIT (see [LICENSE](LICENSE)).
