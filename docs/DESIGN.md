# prmp — design

A secure media player for a Raspberry Pi 5 that drives a TV and its speakers
over HDMI, with an Android app as its remote control. It plays a music
library, films and series, live TV, internet radio, online videos and web
pages, shows information pages, and runs Zigbee lights. Each of these is a
part that can be switched off.

This document describes how prmp works now, and why.

- To work on the project, start with [`HANDOVER.md`](HANDOVER.md): how to
  build, test and release, and the conventions.
- §1–§7: goals, hardware, the player's architecture, the interface, security,
  the app, the repository.
- §8: the parts, one section each. §10 maps each part to its code, help and
  installation notes.
- §9: versions, and how stored data is migrated. §11: open questions.
- [`HISTORY.md`](HISTORY.md): one record per version, with the observations,
  measurements and rejected ways behind the decisions. "(HISTORY 0.8.50)"
  points to one.

---

## 1. Goals and non-goals

**Goals**

- One room, one shared play queue that every device sees and controls.
- Play a local library of tagged music files (tens of thousands on a USB
  disk), browsed by their tags; folders only as a fallback.
- Films, series, live TV and streams on the same TV, with one remote control
  in the app for all of it.
- Photos from a folder on the TV, in albums put together in the app; new ones
  come from the phone by themselves.
- Power and volume of the TV and the soundbar over HDMI-CEC; a black screen
  while music plays.
- Surround sound from stereo, as an option.
- Secure by default: TLS and authentication always on, each device paired on
  its own, clients from the local network only.
- What is stored is never lost to an update: every format has a version, and
  a newer prmp migrates older data.
- An app that is easy to extend. MIT licence for our own code.

**Non-goals**

- Playing in several rooms; the MPD protocol.
- Music streaming services. (Radio stations and online videos play.)
- Wi-Fi, Chromecast, AirPlay or Bluetooth on the soundbar: they would have to
  stay on, for power and for attackers.
- Optical output: it needs extra hardware, and switching inputs is unreliable.
- Access from outside the home network. For that, use a VPN
  (WireGuard, Tailscale) instead of opening a port.

## 2. Hardware, and the path of sound and picture

| Role | Device |
|---|---|
| Player | Raspberry Pi 5, Alpine Linux edge aarch64, wired network |
| Library | A USB disk, read-only for the player |
| Picture | A TV with HDMI-CEC and, best, eARC |
| Sound | The TV's speakers, or a soundbar connected to the TV |
| Remote control | The app on Android 10 or newer; the TV's remote control over CEC; a Bluetooth or USB remote control |

Other TVs, soundbars and none at all: §8.15. Other computers work as long as
Linux offers DRM/KMS, ALSA and (for the TV's power and volume) a CEC device.

### 2.1 Where the Pi is connected

- **Pi → TV → soundbar over eARC**, which the defaults are made for. The TV has
  to be on and show the Pi's input. While it stands by, it keeps the HDMI
  link's hotplug and its description (EDID, ELD) up, so the sound device stays
  available. 5.1 LPCM reaches the soundbar, and CEC switches both on and off.
  Plain ARC carries only stereo LPCM, or compressed surround sound.
- **Pi → soundbar → TV** was tried and does not work well: when the TV stands
  by, the soundbar follows and drops the link; the Pi then has neither a sound
  device nor a CEC address to wake anything with. Multichannel LPCM also
  arrived as stereo. (HISTORY "M0 test results")

### 2.2 A TV that switches itself off

EU rules make TVs go to standby some hours after the last press of a key, even
in the middle of a film. prmpd takes a standby for automatic only if the TV
was on for at least `[cec] rewake_min_on_minutes` and no key reached the
player in that time; anything else was the user's wish, which it never works
against. What follows an automatic standby is a setting (pause, stop, or wake
the TV and go on), for a film, a recording or music: §8.15. Live TV is never
woken again. Someone who switches the TV off after a long evening looks the
same to the player, and one press of the power key brings the channel back.

### 2.3 The black screen, and sound without a sound server

- While nothing or only music plays, prmpd holds the display itself
  (`prmp-display`: DRM master, one black picture). That hides the console and
  the cursor, and on an OLED TV black pixels are off. It keeps the mode the
  display has, else takes the TV's preferred one, and after a video it clears
  HDR metadata and the colour space mpv may have left set.
- Without CEC (which reports a display that comes and goes as a change of
  address), a look every 30 s finds a TV connected later.
- Sound goes straight to ALSA on the HDMI port in use, without PipeWire or
  PulseAudio, for unaltered samples and control of the channels.
- `[audio]` can name another device, such as a USB sound card. Without CEC, a
  volume computed in software takes the place of the TV's.

### 2.4 5.1 from stereo

`prmp-audio/src/upmix.rs` turns stereo into 5.1 LPCM at 48 kHz, in the
frequency domain. It is off by default (`[audio] layout` and `upmix`), and can
be changed while music plays.

- Blocks of 2048 samples every 512, with windows that give an unprocessed
  signal back exactly. The delay of 32 ms is taken out again, so a track keeps
  its length and gapless playback its joins.
- For each frequency, how alike the two channels are (averaged over about
  150 ms) and how far to one side the sound is decide what it is: what is alike
  goes to the centre, what is not is ambience and goes to the back, delayed
  and decorrelated. A sound in one channel only counts as direct sound.
- A synthetic room (a feedback delay network of eight lines) can be added,
  mostly to the back. Bass goes to the subwoofer below a crossover.
- 16 values in five groups (centre, front, surround, room, subwoofer; `FIELDS`
  has their ranges) make up a setting. Nine presets have names; what is
  changed by hand is kept as `custom`. Presets are stored by name, so a better
  preset reaches everyone who uses it.
- Cost: a few per cent of one core for the heaviest preset.
- A **speaker test** plays noise on one speaker at a time through the normal
  path; it shows whether the soundbar plays each channel on its own. A
  soundbar's own "surround" mode spreads stereo over all speakers by itself
  and hides the difference; its "standard" mode does not.
- How the first version turned out too subtle, and how the presets were
  measured: HISTORY "The 5.1 upmix". A test keeps the presets apart.

## 3. The player's architecture

prmpd is one process (tokio, several threads). In outline:

- **Network side**: `netfilter.rs` drops connections from outside the local
  subnets before TLS (`tls.rs`, rustls). `api/` (axum, one file per part)
  serves `/api/v2`, checks the token (`auth.rs`) and the role, and keeps the
  event WebSockets. The same routes are on a Unix socket for `prmpctl`.
- **The player** (`player.rs` and `player_*.rs`) is the hub. It owns the queue
  and the transport, and decides which *mode* has the TV and the sound: `music`
  (prmpd's own engine, `prmp-audio` → ALSA), or a mode that hands display and
  sound to another program: `video` (films, live TV, recordings, online
  videos: one mpv process, controlled over its JSON socket), `radio` (mpv,
  sound only) and `web` (a browser, driven over the DevTools protocol).
- **One way to start**: `player_start.rs` starts, follows on and ends playback
  for everything. Starting one mode stops the other; afterwards the display
  goes back to the black screen (`display.rs`). One start at a time holds the
  lock `op`. **The newest wish counts**: choosing or stopping something makes a
  `Wish`, and a start whose wish is no longer the newest gives up, whether it
  still waits for the lock, for the TV or for yt-dlp. So taps on this and that
  do not queue up and play one after the other.
- **One way to lie over the picture**: `player_layer.rs` knows which view does
  (the list guide, the illustrated guide, teletext, an information page,
  photos): one at a time, and keys go to it first. `player_page.rs` puts full pages on the
  TV, into mpv's picture or in place of the black screen.
- **Every change** ends in `emit_status()`, which sends the full status to
  every connected app. No client polls for it.
- **The TV** (`power.rs` on top of `prmp-cec`): the CEC thread reports what
  other devices say (standby, active source, keys) to the player.
- **Background work**: library scans and watching the folders (`scan.rs`,
  `watch.rs`), the TV guide (`tv_guide_update.rs`), recordings, lights, and a
  tick every 30 seconds for the idle switch-off and the display.
- **Blocking work** (CEC, SQLite, files, requests to the internet through
  `net.rs`) runs in `spawn_blocking`. Shared state is behind standard mutexes
  that are never held across an `.await`.

The workspace `player/`:

| Crate | Responsibility |
|---|---|
| `prmpd` | The daemon: everything below put together |
| `prmpctl` | The command line: the interface over the admin socket |
| `prmp-bluetooth` | A small service of its own (root) that keeps a Bluetooth remote control's connection (§8.16) |
| `prmp-ogg` | Ogg pages, Opus headers and tags, exact seeking |
| `prmp-media` | Audio files: formats, tags, covers, chapters, CUE sheets, sample-exact decoding |
| `prmp-library` | Music scanner, SQLite index with full-text search, covers in several sizes, pictures of artists |
| `prmp-audio` | Gapless engine, resampler to 48 kHz, gain, limiter, upmix, ALSA |
| `prmp-cec` | HDMI-CEC over the Linux kernel's interface |
| `prmp-display` | Black screen, display modes, EDID, HDR metadata |
| `prmp-lights` | Rooms, scenes, atmospheres, routines, lights that follow the music |
| `prmp-zigbee` | A Zigbee coordinator for ConBee II/III sticks, with a simulated stick for tests |
| `prmp-teletext` | Teletext from a DVB stream and from broadcasters' web pages |
| `prmp-dvb` | Tables of a DVB signal (channels, guide) and a SAT>IP client |
| `prmp-info` | Information pages: reading the sources, and drawing (canvas, fonts, icons), which the TV guide and the photos use too |
| `prmp-photos` | Photos: the library's index, album files, reading and turning pictures |
| `prmp-serve` | Serving photos over the network, for prmpd and `prmp-photosd` alike: the photos' routes, scans, uploads, copies of libraries; databases, files and hashes for both |
| `prmp-photosd` | On people's computers, not on the player: the service with their photo library, and its copy on the player (§8.23, §8.24) |

### 3.1 prmpd's modules

Each file starts with a `//!` comment that says what it does; the larger ones
also say why.

| Area | Files |
|---|---|
| Start-up, paths, configuration | `main.rs` (start-up order, background tasks), `places.rs` (paths of the system or of a user), `config.rs` (every setting, its default and check; migration of older files), `parts.rs` (which parts are switched on, and the message if not), `devices.rs`, `sandbox.rs` |
| Network, security | `api/` (`mod.rs`: callers, errors, reading requests; `serve.rs`: listeners; `status.rs`: status and events; `admin.rs`: the socket; one file per part), `auth.rs`, `tls.rs`, `netfilter.rs` |
| Playing | `player.rs`, `player_start.rs`, `player_video.rs`, `player_tv.rs`, `player_radio.rs`, `player_online.rs`, `player_web.rs`, `player_volume.rs` |
| On the TV | `display.rs`, `player_layer.rs`, `player_page.rs`, `ass.rs` (drawing with mpv's subtitles), `video/card.rs` (messages), `words.rs` (the player's words in both languages) |
| TV power, remote controls | `power.rs`, `player_tvpower.rs`, `input.rs` (Bluetooth and USB), `keys.rs`, `player_keys.rs`, `actions.rs` (what a key can do), `player_remote.rs` (doing it) |
| Music | `scan.rs`, `watch.rs`, `playlists.rs`, `lyrics.rs`, `artist_images.rs` |
| Videos | `video/` (`mod.rs` has an overview) |
| Live TV | `tv.rs` (channels), `tv_guide.rs`, `tv_guide_update.rs`, `xmltv.rs`, `ard_guide.rs`, `dvb_guide.rs`, `guide_images.rs`, `guide_kind.rs`; `screen_guide.rs`, `player_guide.rs` (the list guide), `guide_page/`, `player_guide_page.rs` (the illustrated one), `guide_common.rs`; `recordings.rs`; `teletext.rs`, `player_teletext.rs` |
| Radio, online videos, web | `radio.rs`, `online.rs`, `mediathek.rs`, `srg.rs`, `reach.rs`, `web.rs` |
| Information pages | `info.rs`, `player_info.rs` |
| Photos | `photos.rs` (what is prmpd's own of them; the rest is in the crate `prmp-serve`), `player_photos.rs` |
| Lights | `lights.rs`, `lights/routines.rs` |
| Shared by all | `state.rs` (`state.db`), `metadata.rs` (the metadata folder), `net.rs` (every request to the internet), `job.rs`, `clock.rs`, `util.rs` |

### 3.2 Libraries and licences

| Purpose | Library | Licence |
|---|---|---|
| Async runtime, HTTP | `tokio`, `hyper`, `axum`, `tower` | MIT |
| TLS, certificate, hashes, randomness | `rustls`, `rcgen`, `ring` | Apache-2.0/MIT/ISC |
| Requests to the internet | `ureq` | MIT/Apache-2.0 |
| Databases | `rusqlite` (SQLite included) | MIT / public domain |
| Opus | libopus | BSD-3 |
| FLAC, Vorbis, MP3, AAC | `symphonia` | MPL-2.0 |
| Fourier transform (upmix) | `realfft` | MIT/Apache-2.0 |
| Sound output | alsa-lib, dynamically linked | LGPL-2.1 |
| Display | `drm` | MIT |
| Pictures, drawing | `image`, `tiny-skia`, `ttf-parser` | MIT/Apache-2.0, BSD-3 |
| Photos: scaling, colour profiles | `fast_image_resize`, `moxcms` | MIT/Apache-2.0, BSD-3/Apache-2.0 |
| MQTT (Zigbee2MQTT) | `rumqttc` | Apache-2.0 |
| Sandbox | `landlock` | MIT/Apache-2.0 |

mpv, ffmpeg, yt-dlp, the browser and its compositor are programs of their own,
started when needed.

libcec is not used: it is GPL-2.0 and would put prmpd under the GPL. The
kernel's CEC interface does everything needed. Everything above fits the MIT
licence. MPL-2.0 covers Symphonia's own files only.

### 3.3 Stored data and its versions

The rule: whatever is stored carries a format version, and a newer prmp
migrates older data when it meets it, step by step, without discarding
settings. Interfaces need not stay compatible (§4); stored data must.

The folders are those of the system service, or a user's (XDG) when prmpd runs
as a user (`places.rs`).

| What | Where | Version |
|---|---|---|
| Configuration | `/etc/prmp/prmp.toml` | `version` in the file, `CONFIG_VERSION` in `config.rs` (§9) |
| Devices, queue, settings, playlists, favourites | `state_dir/state.db` | the number of migration steps applied (`MIGRATIONS` in `state.rs`); `db.rs` does this for every database |
| Music index | `cache_dir/library.db` | `SCHEMA_VERSION` in `prmp-library`; a cache, rebuilt by a scan |
| Videos | `state_dir/videos.db` | columns added when missing; a newer `.nfo` reader (`NFO_READER`) reads all `.nfo` files again |
| Channels, recordings, radio, online videos | `tv.db`, `recordings.db`, `radio.db`, `online.db` in `state_dir` | migration steps |
| Where the TV guide comes from | `state_dir/tv-guide-source.json` | `FILE_VERSION` in `tv_guide_update.rs` |
| Web bookmarks | `state_dir/web.json` | `STORE_VERSION` in `web.rs` |
| Lights | `state_dir/lights.json` | `SETUP_VERSION` in `prmp-lights` |
| Zigbee network | `state_dir/zigbee.json` | `STORE_VERSION` in `prmp-zigbee` |
| Notes about videos | `<video>.prmp.toml` ([`METADATA.md`](METADATA.md)) | `format` in the file |
| Photo albums | the metadata folder's `albums/`, or `[photos] albums` ([`PHOTO-ALBUMS.md`](PHOTO-ALBUMS.md)) | `format` in each file |
| Which photos came as uploads; how slideshows look | `state.db` | its migration steps |
| Photo index, small pictures | `cache_dir/photos.db`, `cache_dir/photos/` | a cache, rebuilt by a scan |
| Copies of the libraries on people's computers, and what was deleted from them | `Libraries/<name>/`, `Libraries/.trash/` in the photo library | none: plain files; `format` in the note `.prmp-library.json` of each copy |
| Fetched data: the TV guide, posters, details, lyrics, pictures | the metadata folder (`[metadata] path`), `cache_dir/guide-images/` | plain files, fetched again |
| Key and certificate | `state_dir/tls/` | none; without it, every device must be paired again |
| The browser's profile | `state_dir/web/`, `cache_dir/web/` | the browser's own |

**The metadata folder** holds what was fetched online, by the player or by an
app: details and posters, lyrics, MusicBrainz pages, pictures of artists, the
TV guide. The photo albums are there too. Plain files, in an order
`metadata.rs` describes, apart from the libraries, which prmp never writes to,
but for two folders of the photo library: one for uploaded photos and one for the
copies of people's own libraries. So every device sees them, and they can be backed
up and survive a new installation.

The app's stored data: §6; the desktop program's and its service's: §8.22, §8.23.

## 4. The interface

- **Transport**: HTTPS only (TLS 1.3, HTTP/1.1 and HTTP/2), port 7443 unless
  configured otherwise, JSON under `/api/v2`. Every request but pairing
  carries the device's token (§5.3); some changes are for administrators.
- **Events**: one WebSocket, `/events`, sends the full status first and then
  every change, so all devices show the same. A second one, `/web/pad`,
  carries the touchpad for web pages.
- **Names**: paths are plural nouns, a part's things are under its name; `PUT`
  sets, `POST` does, `DELETE` removes, moving is always `…/move {to}`. What
  changes playback answers the status. A field nobody knows is an error that
  names it, so a misspelt option does not look as if it had worked.
- **Versions**: the interface has a version, in the path. App and player are
  updated together: an app of another version is told so plainly (410
  `old_app`, or "the player needs an update" in the app) instead of half
  working. `GET /status` → `server.capabilities` lists the parts that are
  switched on, and the app shows only those.
- **Two devices at once**: the queue and playlists carry a version; an edit
  names the one it was made on, and is refused if someone else was faster.
- **Errors**: `{"error": "<code>", "message": "<text>"}`. The app has its own
  text for each code, in its language; the message is for prmpctl and the log.
- **prmpctl** uses a Unix socket with the same routes and an administrator's
  rights. Only starting a pairing is there alone.
- There is no discovery: the app learns address, port and certificate from the
  QR code.

All routes, fields, codes and events are in [`API.md`](API.md); a test compares
the routes with the code. The app's models are written by hand against it.

### 4.1 Favourites and playlists

- A favourite track is known by its MusicBrainz recording, so it counts on
  every release that has the song; an album by its release group, an artist by
  their MBID. Files without MBIDs fall back to `path:<path>`, `album:<id>`,
  `name:<name>`. The app computes the same keys to show hearts.
- A playlist's entry holds the recording, the release track and the path, and
  is looked up in this order: release track, recording, path. So playlists
  survive renaming and re-encoding. Title, artist and length are kept too, to
  show what is missing now; a later scan may find it again.
- They live on the player, for all devices. M3U8 files can be imported and
  exported. MBIDs are in comment lines; on import, absolute paths under the
  library's folder become relative, and others match by their last two parts.

## 5. Security

### 5.1 Threats considered

Other devices on the home network (guests, IoT), anything on the internet,
eavesdropping on the network, a stolen or lost phone, other apps on a paired
phone, and faults in parsers and players (malformed tags, pictures, playlists,
streams and web pages).

### 5.2 Who may connect

1. prmpd listens on `[network] listen` (default `[::]:7443`, IPv4 and IPv6).
2. Before the TLS handshake, a connection is accepted only from a subnet
   directly connected to `[network] interface` (read live from the kernel;
   `"*"`: every interface but loopback), from loopback, or from
   `[network] extra_allowed` (for example a VPN). Others are closed at once.
3. Connections are limited: 128 in all, 24 from one address. A request's
   header must arrive within 30 s, also on idle connections; HTTP/2
   connections that stop answering are closed. Refusals are logged at most
   once a minute.
4. No UPnP or NAT-PMP.

### 5.3 TLS, pairing and devices

- At the first start, prmpd creates a key and a self-signed certificate, in
  `state_dir/tls/` (mode 0700). TLS 1.3 only. Every file prmpd creates is
  private (`umask 077`).
- **Pairing**: `prmpctl pair` opens a window for one device
  (`[security] pairing_minutes`) and shows a QR code, the address, a
  10-character code (50 bits, single use) and the certificate's fingerprint.
  The QR code holds
  `prmp://pair?h=<host>&p=<port>&fp=<SHA-256 of the certificate>&c=<code>`.
  - Scanned in the app, the fingerprint is known: the app connects with the
    certificate **pinned**, without trust on first use, and sends the code.
  - The link may also be opened by another app (the camera, a web page): the
    app then shows the address, the fingerprint and the pairing it would
    replace, and pairs only once confirmed.
  - Entered by hand, the app fetches the certificate first and shows its
    fingerprint; the user pairs only if it is the one `prmpctl pair` prints.
  - The answer is a random 256-bit **token**. prmpd stores only its SHA-256.
    Tokens are never logged.
  - Five wrong codes end the window. 20 failed attempts within a minute block
    an address for five minutes.
- The app keeps each player's token encrypted, with a key in the Android
  Keystore that cannot be exported, and outside backups. Every connection to
  the player checks the pinned certificate; unencrypted traffic is off.
- **Roles**: `admin` and `control`. The first device is an administrator, later
  ones are not unless `prmpctl pair --role` says so. Administrators only:
  devices and roles, the channel list, the TV guide's source, the Zigbee
  setup, and web pages on the player itself. The last administrator cannot
  give up the role in the app; `prmpctl devices role` can, as the socket is
  the way back in.
- A changed role or a removed device takes effect at once: its open
  WebSockets are closed.
- **Admin socket**: whoever may open it (mode 0600) administers the player,
  without a token.
- Other apps on a paired phone reach the app's media session (play, pause,
  skip, seek, volume), nothing else. A link shared to the app only fills in a
  dialog.

### 5.4 Limits of the service

- The service runs as its own user without a login, in the groups its devices
  need. prmpd warns when it runs as root. It can also run as an ordinary user.
- **Landlock** (`[security] sandbox`, on by default): before any thread starts,
  prmpd restricts itself and everything it starts to the files and ports its
  configuration needs:
  - read and write: its state, cache and metadata folders, the recordings, the
    admin socket's folder, and the devices for sound, display, CEC, the Zigbee
    stick and hardware decoding;
  - read only: the libraries, the system's folders; in the photo library, the
    folders for uploads and for copies of libraries can be written to;
  - TCP: connections only to the ports the switched-on parts list, listening
    only on its own.
- **The browser** runs in narrower limits of its own, set between `fork` and
  `exec`: only its folders, the devices for picture, sound and input, and the
  ports of `[web]`. prmpd's key, databases and libraries are out of its reach.
  More: §8.13.
- Cookies and headers a web stream needs go to mpv in private files, not on
  its command line, and cookies only to the stream's own host.
- Parsers are written in Rust. Pictures are decoded with limits on size and
  pixels; downloads have size limits and timeouts.
- CI pins its actions by commit and runs `cargo audit`.

### 5.5 Not built

mDNS discovery, a pairing QR code on the TV, a shared pairing password, seccomp,
fuzzing of the parsers, `cargo deny` for licences, an nftables snippet with the
rule of §5.2, a systemd unit, Alpine packages signed with a published key
(they are installed with `--allow-untrusted`).

## 6. The Android app

- **Kotlin, Jetpack Compose, Material 3**, one activity, one Gradle module.
  `minSdk 29` (Android 10); the newest `targetSdk`.
- **One way to operate it**: [`STYLE.md`](STYLE.md), "How the app is operated",
  has the rules (top bar, adding, menus, order, removing, settings, loading,
  state, tabs), and `ui/components` one part for each.
- **Tabs**: Now playing, Music (albums, artists, playlists, favourites, the
  queue), Radio, Films, Live TV, Online videos, Photos, Web, Lights, Settings. A part
  the player does not offer has none. On a narrow window with many tabs, the
  bar shows icons only.
- **Wide windows** (from 960 dp): the queue stays beside the other screens, if
  wanted, and what plays moves from a bar at the bottom into the top bar,
  as height is what they lack. An album shows its cover beside the tracks. Text
  keeps a readable width.
- **Size and looks**: the interface can be scaled; light, dark or as Android;
  colours from the wallpaper or one of five palettes; a black background;
  animations normal, reduced or off.
- **English and German**, as Android is set or for the app alone. All texts are
  in `strings.xml`; the player's own texts on the TV are in `words.rs`.
- **MusicBrainz** (optional, off by default): a browser for artists, release
  groups, releases, recordings and works, asked by the app itself, never by the
  player. What the library has is linked back to it. Requests are at least
  1.1 s apart, as MusicBrainz asks, and name the app.

**State.** `PlayerRepository` holds what the player says: the status from the
events, and lists that are loaded when needed. Screens read it and send
commands; they never guess the new state, except where waiting would be felt
(a slider, a list being sorted): then the change shows at once and is taken
back if the player refuses it. While a film, a recording or an online video is
being started, `startCommand` asks before it starts something else in its
place; not for channels, which one switches through. The parts:

- `Loader` / `Loaded`: something loaded from the player: the value, whether it
  is loading, why it failed. What is shown stays while it is loaded again.
- `Lookup` / `Found`: a search, where only the latest question counts.
- `EditableList`: a playlist (of music or of online videos) that several
  devices change, with edits sent one after the other. Lists where each move
  is a request of its own (the queue, channels, favourite stations, web and
  information pages) use `rememberReordering`.
- `Pager`: long lists, page by page.
- `PlayerRepository.exec`, `ask`, `attempt`: commands; `why` says in the
  user's language what went wrong.

**Packages** (`android/app/src/main/java/io/github/hofheinz/prmp/`):

| Package | Contents |
|---|---|
| (root) | `PrmpApp` (the repository), `MainActivity` (one set of view models per paired player), `CrashLog` and `HangLog` (reports that stay on the device) |
| `api` | `ApiClient` (every route), `Models`, `PinnedTls` |
| `data` | `PlayerRepository`, the parts above, paired players (`ServerStore`), the app's settings (`UiSettings`), lyrics, MusicBrainz, uploading photos (`PhotoUploads`, `PhotoUploadJob`) |
| `media` | `PlaybackService`, `RemotePlayer`: a Media3 session that mirrors the player, for the notification, the lock screen and the volume keys |
| `smart` | smart shuffle: play history, catalogue, scoring (§8.3) |
| `widget` | the lights widget, shortcuts to any screen |
| `ui/…` | one package per area, `components` and `theme`; `MainScaffold.kt` has the navigation, `AppScreen.kt` the screens a shortcut can open |

**The app's stored data** (private, outside backups):

| What | Where | Version |
|---|---|---|
| Paired players (address, fingerprint, encrypted token, name, role) | preferences `servers` | `format` |
| Settings | preferences `ui` | `settings_version` (`UI_SETTINGS_VERSION`), migrated step by step |
| Lights widgets | the widget's preferences | `VERSION` in `LightsWidget.kt` |
| Play history | `history.db`, exported as JSON or CSV | SQLite's `user_version`; `version` in the export |
| Uploading photos: settings, and which photos each player has got | preferences `photo_uploads`, `uploads.db` | SQLite's `user_version`; without the record, the player is asked again |
| Catalogue for smart shuffle | `catalog-<player>.json` | rebuilt from the player |

## 7. The repository

```
prmp/
├── player/          Rust workspace (prmpd, prmpctl, prmp-bluetooth, crates; also
│                    prmp-photosd, the desktop program's service)
├── android/         the app (Gradle)
├── desktop/         prmp Photos, the desktop program (CMake), and its Arch package
├── docs/            HANDOVER.md (start here), DESIGN.md, HISTORY.md, API.md,
│                    METADATA.md (notes about videos), PHOTO-ALBUMS.md (album
│                    files), DESKTOP.md (using the desktop program),
│                    STYLE.md (texts, words, how the app is operated),
│                    tests/ (hardware test script)
├── deploy/          INSTALL.md, Alpine package, example configuration,
│                    channel lists
├── ci/              scripts for the end-to-end tests: a test player with test
│                    media, a made-up Zigbee2MQTT, the app's smoke test
├── .github/workflows/  tests and lints, packages, the app, the release
└── LICENSE          MIT
```

- The repository uses SHA-256 object IDs. CI checks out by hand, as
  `actions/checkout` does not support them.
- prmp is made for Alpine edge only. The package's build runs all tests there,
  with edge's mpv and ffmpeg; the tests that need mpv are skipped where it is
  older than 0.42 (`mpv::OLDEST`).
- Each push to `main` that passes CI publishes release `vX.Y.Z` with the Alpine
  packages, the app, the desktop program and `SHA256SUMS`, under fixed download links
  (`releases/latest/download/<file>`; the desktop program's package has its version
  in its name, which pacman finds in `prmp.db`). Only the newest release is kept; the
  tags of older ones stay.

## 8. The parts

### 8.1 Music: library, formats, playback

The player indexes a folder of tagged files, which it never writes to, and plays
one shared queue from it. The crate `prmp-media` reads files, `prmp-library`
keeps the index, `prmp-audio` plays; `scan.rs`, `watch.rs` and `player.rs` in
prmpd tie them together.

- **Scanning** reads a file again only if its size or time changed, and only its
  headers, so tens of thousands of files on a USB disk are quick. The index can
  be browsed meanwhile. It is a cache: when its schema changes, it is built
  again from the files.
- **A missing disk** must not empty the library. If the folder is missing,
  unreadable, or empty while the index knows tracks, the scan is refused; an
  unreadable subfolder keeps its known tracks.
- **Watching** (`watch.rs`, for music and videos): a change starts a scan after
  5 s of quiet, or after 2 minutes if the changes go on. Hidden files are
  ignored, as some copy programs write to them first. If watching fails, the log
  says why, and scans are manual.
- **Formats** are recognised by their first bytes; the extension only decides
  what the scan looks at. Opus goes through libopus, FLAC, Vorbis, MP3 and
  AAC-LC through Symphonia. MP4 files and ID3 tags have readers of our own, for
  gapless playback and chapters. All tags get their Vorbis names. ALAC, WAV and
  multichannel Opus do not play; other multichannel files are mixed to stereo.
- **CUE sheets**, next to a file or in its tags, make one library track per
  entry: the same file with a start and an end. `FILE` is matched loosely, as it
  often still names the `.wav` the album was ripped to.
- **Audiobooks** with chapters become one track per chapter, too. AAX files are
  decrypted while they play, with the account's activation bytes (`[audible]`);
  without them they are listed but do not play. AAXC does not play.
- **Gapless playback** (`engine.rs`): one thread decodes, one writes to the
  sound card, with about 0.7 s between them. The next track is asked for less
  than a second before the end, so a change of the queue counts until then. The
  encoder's delay and padding are cut off, tracks that follow each other in one
  file go on without a seek, and the resampler keeps its state between tracks.
- **Output**: always 48 kHz, which every HDMI device takes and Opus has anyway;
  other rates go through a windowed-sinc resampler (`resample.rs`). The order is
  loudness, upmix (§2.4), limiter, the player's own volume (§8.15), ALSA. Pause
  closes the sound card, so mpv can have it. If the HDMI device offers fewer
  channels than the layout needs, the player falls back to stereo.
- **Loudness** comes from the R128 or ReplayGain tags, towards `target_lufs`:
  the album's value, or the track's with shuffle on, so that an album keeps its
  quiet pieces quiet.
- **The queue** (`PState` in `player.rs`) is kept over restarts. Its entries
  have IDs of their own, as a track can be in it twice. The shuffled order is
  kept beside the original one; tracks added while shuffling go to random places
  after the current one. Files that do not play are skipped, up to 20 in a row.
- **Several devices**: every change is an event with the queue's version. A
  client that is too slow for the events gets the full status instead of what it
  missed; the app loads what it shows again after each reconnect. Playlists are
  sorted with `EditableList` in the app: an edit shows at once, and edits go out
  one after the other, each with the version the last one returned. Rows have
  keys of their own, as the player numbers entries afresh after each move
  (HISTORY 0.8.8).
- **Covers** come from the album's folder, else from the file. Pictures of
  artists (`prmp-library/src/artists.rs`, `prmpd/src/artist_images.rs`) come
  from the artist's folder. Nothing marks that folder as one, so it counts only
  if more than half of the albums below it are the artist's; without a picture,
  covers are shown. Downloads happen on request only: from the MusicBrainz ID
  (tagged, or of the only artist of that name) over Wikidata to Wikimedia
  Commons, with author and licence. "Nothing found" is remembered too
  (HISTORY 0.7.1).

### 8.2 Lyrics

Lyrics come from the files. An app may add what LRCLIB has, if its user wants
that. They are shown in the app, not on the TV.

- **From the files** (`prmp-library/src/lyrics.rs`): a `.lrc` file next to the
  track, else its tags, synchronised ones first. They are read from the file
  when asked for; the index leaves out long tag values. For a track that is part
  of a file (a CUE sheet, a chapter) the `.lrc` file is not used, as its times
  belong to the whole file.
- **From LRCLIB** (`LrcLib.kt`, `LyricsRepository.kt` in the app): the app asks,
  not the player, so the player needs no internet access for it. It is off until
  the user switches it on for the device, and asks only when lyrics are opened,
  or for all tracks on request. Artist, title, album and length leave the house,
  nothing else.
- **What counts as a match**: first the exact entry, then a search, with at most
  3 s difference in length, as lyrics of another edit would run out of step.
  Synchronised lyrics go before plain ones, and these before "instrumental".
- **Kept on the player**: the app hands the result to the player, which keeps it
  in the metadata folder as `.lrc`, `.txt` or, for "nothing found" and
  "instrumental", `.none` (`prmpd/src/metadata.rs`). So one device asks and all
  have it. A failed request is not remembered. The device keeps no copy. Lyrics
  in the files always win over fetched ones, which can be looked up again or
  removed.
- **Fetching for all tracks** (`MetadataFill.kt`): the player lists the tracks
  nobody has looked up yet, and the app goes through them one at a time, with a
  short pause between, as LRCLIB is a free service.
- **On the screen** (`Lrc.kt`, `LyricsScreen.kt`): the current line stays about
  a third from the top, unless the user has scrolled in the last seconds. A tap
  on a line seeks to it. Several times per line and an `[offset]` are
  understood; times of single words are dropped.
- **Other sources considered**: Musixmatch needs a key and commercial terms and
  gives out parts of lyrics only. Genius offers no lyrics in its interface, and
  its terms forbid reading them from the pages.

### 8.3 Smart shuffle

Smart shuffle fills the queue with tracks the user probably wants to hear, by
what was played and skipped on this device. All of it happens in the app
(package `smart`): what somebody listens to is personal, and the player is
shared. The player only gives out its catalogue and receives a list of tracks.

- **The catalogue** (`prmp-library/src/catalog.rs`): every track with artist,
  album, genre and year, in one answer that names each artist and album once.
  The app keeps it, one file per player, and asks with the version it has.
- **What counts as heard** (`PlayTracker.kt`): the app adds up the time a track
  really played, from the status events. 85 % or the end is "finished", less
  than 40 % is "skipped", the rest "partly". A play during which the app was
  away for longer than the rest of the track is dropped, as nobody can say what
  happened. So plays count only while the app is connected, on screen or through
  its notification.
- **The history** (`PlayHistory.kt`) is a database on the device, outside
  backups. It can be exported, cleared, or switched off. One history serves all
  players, as tracks are known by their MusicBrainz recording, else by path.
- **The score** (`Scoring.kt`) adds up:
  - affinity to the track, artist, album, genre and decade: finished plays count
    for it, skips against it, with a half-life of 30 days. Few plays move it
    little.
  - favourites: the track, its artist, its album.
  - "adventure", a slider of the user: tracks never played get more of a bonus
    the higher it is. Tracks not heard for three months get a small one.
  - a deduction for what was heard lately: the track for days, its artist for
    hours.
- **The draw** is random, with the score as weight, so the best tracks do not
  play every time; more adventure flattens the weights. Tracks in the queue are
  left out, and an artist comes again after three other tracks at the earliest,
  unless there are too few artists.
- **Using it** (`SmartShuffle.kt`): it replaces the queue or adds to it. "Keep
  the queue going" adds ten tracks when two or fewer are left, only while the
  app is connected and "repeat" is off; it acts once per version of the queue,
  so an answer still on its way does not lead to a second batch.
- **Reasons**: for each suggestion the app shows which parts of the score made
  it, and the track info shows the score of any track. Without that, the weights
  could not be judged. They are set by hand (§11).

### 8.4 Films and series

One folder holds disc images (DVD, Blu-ray) and video files; prmp never writes
to it. `prmpd/src/video/library.rs` indexes it in `videos.db`, together with the
places and watched marks, and mpv plays (§8.5). There are no disc menus: the app
offers the titles of a disc instead.

- **Scanning.** A folder that is missing, or empty while the index is not, stops
  the scan: most likely the disk is not mounted, and all videos would be
  forgotten. Videos in a subfolder that cannot be read stay, too. After a scan
  the player reads the titles of all series discs, which numbering needs.
- **What a video is** comes from a metadata file `NAME.prmp.toml` beside it,
  else from a `.nfo`, and what they leave open from its name (`Series-S2D3`;
  `S5+6D1` for a disc of two seasons). Many tools write `.nfo` files, so the
  reader takes any root element, the usual encodings and even a bare IMDb link.
  The app shows what is wrong with a file.
- **Details** (`video/lookup.rs`): facts from Wikidata by IMDb ID, the plot from
  Wikipedia, the poster from the English article, episodes from TVmaze. The
  player fetches them only when asked. If one source does not answer, nothing is
  stored, as a gap would stay for good.
- **State belongs to the file, details to the work.** Copies and discs of a film
  share details and poster under the IMDb ID, but each file has a state key of
  its own (`tt…`, `tt…#2`). When its key changes, because an IMDb ID or a season
  was added, place, numbers and names move along (HISTORY 0.7.9).
- **The titles of a disc** are read from the image itself: `video/dvd.rs` reads
  the IFO files, `video/bluray.rs` enough of the UDF file system to find the
  playlists. mpv takes seconds to open a disc and lists DVD titles only while it
  plays; libbluray leaves out some episodes. A playlist is a title if it lasts
  at least 20 s, plays no clip more than twice (loops and decoys do) and does
  not repeat another. If the playlists cannot be read, mpv opens the disc once,
  unseen. `prmpd --disc-titles IMAGE` prints the result.
- **On a film disc** the app marks the longest title of up to 5 h as the film.
  If others are about as long, it says so: only the user can tell. What the
  user chooses is played; until then, mpv picks a title.
- **Episodes and extras** (`video/series.rs`) are told apart by what the titles
  play, then by length. A title made up of two or more others is "all episodes
  in one"; one that plays mostly the same as an earlier title is a copy. Lengths
  alone decide only where the structure is unknown, as extras can add up to an
  episode by chance. An episode is 0.6 to 2.2 times as long as the season's
  usually are, so a double episode counts. That usual length is the median over
  all discs of the season, checked against the guide's running time, so one odd
  disc does no harm.
- **Numbering.** No source lists the episodes of each disc in a usable way, so
  they are counted over the discs of a season. A number set by the user wins,
  and the count goes on from it. A missing disc is assumed to hold as many as
  the others on average, and the numbers after it are marked as estimated.
  - A disc without a season, or with several, is numbered in runs from the
    titles set by hand, over the end of a season as the guide has it.
  - TVmaze numbers the seasons of some series by year. If none of the discs'
    seasons is in the guide, its episodes are laid over the discs in the order
    of broadcast (HISTORY 0.7.13).
- **The place** (`player_video.rs`) is kept per title and for the disc, from
  30 s on. A title is watched at its end or in the last 5 %, a series disc once
  all its episodes are. Play goes on where the disc stopped, else with the first
  episode not watched; the next ones follow.
- **Metadata files** ([`METADATA.md`](METADATA.md), `video/metafile.rs`) carry
  what the user set and what was looked up to another installation. Title,
  season and disc in them always count; episode numbers, the main title and
  details only where the player has none. The export goes into the metadata
  folder; `prmpctl videos export-metadata --to-library` copies the files to the
  videos.

### 8.5 Video output

Films, channels, recordings and online videos all play in mpv, a program of its
own that prmpd starts for each video and controls over its JSON socket
(`prmpd/src/video/mpv.rs`). prmpd decides beforehand how the TV shows the
picture (`video/picture.rs`), then hands over display and sound. The options:
`deploy/INSTALL.md`, "Video performance on the Raspberry Pi 5".

- **One HDMI signal.** Only one program at a time can drive the display. For
  mpv, prmpd gives up that right (DRM master), but keeps the device open and its
  black picture on the screen (`yield_output` in `prmp-display`). mpv starts in
  the same mode and puts that picture back when it ends. Without the picture the
  kernel would switch the output off or bring back its console, and the TV would
  lose the signal two or three times per video (HISTORY 0.8.23).
- **A sleeping disk** may need 10 to 15 s to spin up. prmpd waits for it before
  the hand-over, by reading a block past the page cache (`video/wake.rs`).
- **Display mode.** mpv sets its mode only when it starts, so with the setting
  *Auto* prmpd chooses before (`choose_mode`): the smallest size the picture
  fits in that has a whole multiple of its rate, for 25 and 30 fps twice the
  rate, for interlaced video the field rate. Only progressive modes of the TV's
  own shape, up to 60 Hz and from 1080 lines up, count: SD modes have no square
  pixels, mpv scales better than most TVs, and each change costs seconds. The
  link's sound formats (ELD) go away with the old mode, so prmpd waits until
  they are back.
- **What the picture is** prmpd learns from a disc's own tables, or by opening a
  file in mpv for a moment, unseen. For a stream it is what the last play
  showed, for an online video yt-dlp's answer (§8.12), for a page's stream its
  manifest (§8.13). An unknown stream gets 1080p at the TV's usual rate.
- **Decoding.** The Raspberry Pi 5 decodes only HEVC in hardware, and only with
  the package prmp-mpv-rpi, which `[mpv] program = "auto"` prefers. All else is
  the CPU's work. Option profiles go by the kind of video: cheap scaling for
  HEVC, more threads for the rest, no deblocking for HD from files and discs.
  Late pictures are dropped only after decoding: a decoder that leaves them out
  turns a short delay into seconds of choppy picture (HISTORY 1.8.0). Streams keep the deblocking, as low bit rates look
  blocky without it. `[mpv] args` wins over a profile.
- **HDR** is converted to SDR, unless `[mpv] hdr_mode` is `"passthrough"`. Then
  the decoded frames go to a display plane untouched, the GPU draws only the
  messages above it, and mpv tells the TV that the picture is HDR, which takes a
  patch in prmp-mpv-rpi. prmpd does so only if the TV announces that kind of HDR
  (PQ or HLG). mpv's own way, `gpu-next`, shows 10-bit video in pink on the Pi 5
  (HISTORY 0.7.23).
- **Sound.** Formats that the HDMI device announces are passed on undecoded; mpv
  decodes the others, which would play as silence. When ALSA restarts a stream
  in place, as after a jump, the Pi's HDMI driver can lose step with the
  receiver, heard as noise and gaps. So prmpd has mpv reopen the output 0.7 s
  after the last jump or change of track, and before going on after a pause.
  An mpv that cannot open the sound device, say because the TV's HDMI link is
  just coming back, lets go of the sound track and plays on in silence. prmpd
  chooses the track again after 0.7 s and then at growing distances for a
  minute, which opens the device (`Mpv::keep_sound`); the log says so, and where
  the sound of every video goes.
- **Black bars** are measured with ffmpeg's `cropdetect` and cut away once three
  looks, 2 s apart, agree on a usual format. That works only for pictures
  decoded in software.
- **For the running video** (`video/view.rs`): deinterlacing, aspect ratio,
  zoom, quality, the sound's delay, mpv's statistics. They end with it. A
  picture switched off stays off for the next ones.
- **Messages** (`video/card.rs`) are cards drawn through mpv's `osd-overlay`, on
  a dark panel, as mpv's outlined text is hard to read on a light picture. The
  guide, teletext, cards and typed numbers have a layer each.
- **From one video to the next** the screen stays black while the next is
  planned. The lock all starts share is free meanwhile, so a stop in between
  counts (`follow_on` in `player_start.rs`).
- **Failures.** An mpv that quits at once is started once more, and a disc image
  that does not open is tried as the other format. prmpd gives up after 60 s
  without playback. The app shows what mpv or yt-dlp said last. mpv writes its
  errors to stdout, the libraries it uses theirs to stderr; prmpd reads both. It
  leaves the parameters of long web addresses out of the log: those of an online
  video contain the connection's public address.

### 8.6 Live TV: channels and streams

A channel is a stream address with a name. mpv plays it like a film, with the
same hand-over of display, sound, power and lights. What differs: the stream
has no end, cannot be sought in, and may break. Live TV needs no video
library. Setting it up: `deploy/INSTALL.md`, "Live TV".

- **One channel list** (`prmpd/src/tv.rs`, in `tv.db`), put together from any
  number of M3U playlists and single channels. A channel's number is its place
  in the list, hidden ones left out. An import that replaces the list
  recognises channels by their address, so they keep their ID, guide pairing
  and whether they are hidden. IDs are never given again: a new channel would
  inherit the guide, recordings and keys of a deleted one. The player
  downloads playlists; the app only while `[downloads]` is off.
- **Addresses** are `udp://`, `rtp://` (multicast), `rtsp://`, `http://` or
  `https://`. The sandbox lets TCP out to `[live_tv] tcp_ports` only.
  `deploy/channels/de-public.m3u` has the public broadcasters' own streams.
  There is no list for cable: a FRITZ!Box Cable writes one itself, and the
  frequencies differ from place to place.
- **Options for mpv** (`video/mod.rs`; `[mpv] args` wins).
  `--rtsp-transport=lavf` lets ffmpeg choose UDP: mpv asks for TCP, which a
  FRITZ!Box refuses. `--demuxer-lavf-analyzeduration=1`: DVB channels announce
  parts that never send, and ffmpeg waits 5 s for them. With 1 s the picture is
  there after about 1.6 s instead of 5.7 s; 0.5 s was slower (HISTORY 0.8.22).
  Every switch starts a new mpv; keeping one would save 0.3 s.
- **Gaps in a broadcast.** What a tuner sends (RTSP, multicast) comes no faster
  than it plays, so after the start mpv holds nothing in reserve but the 0.5 s of
  its sound buffer. By default it stops at the first longer gap and collects a
  full second. `--cache-pause=no` lets it play on: a gap within the sound buffer
  is not seen, a longer one no longer than it has to be, and what it cost is the
  reserve for the next. mpv's own sign for "waiting" goes with it, so prmpd tells
  from the position that a channel waits for data (after 1 s). A stop that can be
  seen goes to the log. Web streams come in pieces ahead of time and keep mpv's
  default (HISTORY 1.2.1).
- **Messages of joining.** A channel is joined between two complete pictures, and
  FFmpeg complains about what it missed and about the data services it does not
  know. For the first 5 s these go to the debug log (`joins_late`).
- **Audio description** is a second sound track, which channels mark in
  different ways: by a flag, a language code or only the title. The player
  starts with the ordinary track, or with `[mpv] audio_description` the other.
- **Several streams from one box.** A FRITZ!Box writes `avm=1` into its
  addresses: such a stream takes the tuner from the one before it, which stays
  open without data. That suits a TV, as the next channel has a tuner at once.
  So only the channel on the TV keeps `avm=1`; recordings, teletext and the
  guide in the cable signal go without (`dvb_guide::alongside`). Streams on one
  frequency share a tuner; with none free the box answers 503 (HISTORY 0.8.50).
- **The guide makes way.** Reading the guide in the cable signal (8.7) takes a
  tuner, too. It stops within a fraction of a second when a channel from the
  box opens, which waits for that up to 2 s (`Tuner` in `dvb_guide.rs`).
- **Switching quickly.** Steps up or down pressed while a channel still opens
  add up to one switch. The channel's banner stands on the black screen at
  once and for 5 s with the picture. The log has the time each switch took.
- **Streams that stop** (`player_tv.rs`). mpv waits for ever, so the player
  looks once a second. "No signal" shows after 10 s without a picture. After
  15 s without one, 8 s at the same position, or when mpv ends, the channel is
  opened again in a new mpv: at once, then after 2, 5, 15 and 30 s. A minute of
  picture sets the count back. The log says what stood still, and whether the
  guide or a recording used the box (HISTORY 0.8.35).
- **Pausing** lets the stream run on into mpv's cache (a quarter of the memory,
  64 MiB to 2 GiB), and Play goes on from there. The player measures how far
  behind live that is by the time spent paused, as mpv's times for DVB streams
  are not reliable; the TV says it from 30 s on. If the cache was full, the
  stream had ended or the TV was off, Play starts the channel live. So does
  choosing the channel again.
- **The last channel**: Back, a "last channel" key and the app switch between
  two channels. Those left with the step keys within 10 s do not count.
- **Numbers on the remote** (`player_keys.rs`): the TV shows the digits with
  the name of their channel. The switch follows after `[input] number_wait`,
  on OK, or once no longer number begins like that. Digits count while a
  channel still opens; while the radio plays they choose favourites.
- **Some TVs keep the channel keys** for themselves. So up and down step as
  well, and OK opens the guide. Any key can be given another function (8.16).

### 8.7 The TV guide: sources

The player fetches the guide and keeps it for all devices, as
`tv/guide.json` in the metadata folder (`tv_guide.rs`): from 30 hours back to
16 days ahead, for the player's channels only. It comes from up to three
sources, which `tv_guide_update.rs` asks one after the other. Their switches
and the result of each update: `GET /tv/guide/source` in `docs/API.md`.

- **When**: never by itself without an address and **Update automatically**.
  With them, once the guide is older than the interval (12 hours unless set),
  checked every ten minutes; after a failure again in 30 minutes, then in twice
  that, up to the interval. Two minutes after the last change to the channel
  list the guide is read again, so that new channels get their programmes.
- **XMLTV** (`xmltv.rs`) is the base: an http(s) address, plain or gzip, read
  as a stream (up to 64 MiB, 768 MiB unpacked), the coming week of it. It has
  the channels of any country, but the free guides are often thin: a few days,
  and little about each programme.
- **ARD** (`ard_guide.rs`): the broadcaster's public interface has the ARD
  channels with their regional windows, and arte, 3sat, KiKA, phoenix, ZDFinfo
  and ZDFneo: long texts, pictures, subtitles, the video in the Mediathek. One
  request a day of the guide brings all channels (about 2 MB), from yesterday to
  eight days ahead. ZDF is not in it, and ZDF's own interface wants a token of
  its website, so it is not used.
- **The cable signal** (`dvb_guide.rs`, crate `prmp-dvb`): the broadcasters send
  a guide along (the event information table, EIT), about a week with long
  texts. ffmpeg drops it, so the crate is a small SAT>IP client that asks for
  three PIDs of a frequency (PAT, SDT, EIT) and reads them until every
  schedule is complete, for up to 75 s. It asks for the frequencies of visible
  channels that ARD does not cover, one after the other, and only while the box
  is free: no channel from it on, no recording running or due within ten
  minutes. What is left over is read once live TV has been off for a minute.
  Measurements at a real box: HISTORY 0.8.30.
- **Which one wins**: for each channel ARD, else the cable signal, on top of
  XMLTV. For every stretch of time the upper source covers, its programmes take
  the place of those that mostly lie in it (`overlay`), so that times that
  differ a little leave no doubles. What only the lower one knows (an episode
  number, a picture) is taken over where title and time say that it is the same
  programme. XMLTV and ARD are stored before the cable signal is read, as that
  takes minutes; channels still waiting keep the details they had. If the
  address fails, ARD goes on top of the stored guide.
- **Matching channels to guide names**: by the guide ID (`tvg-id`, or chosen in
  the app), else by name without case, spaces and "HD", else by the longest
  guide name that the channel's begins with ("WDR HD Beispielstadt" is "WDR").
  Of several entries that match, the one with the most programmes wins. ARD's
  channels go by a table of names, never by a foreign guide ID. In the cable
  signal the PIDs in the address tell the service, else its name does.
- **Kinds** (film, series, news, sport and so on; `guide_kind.rs`) are worked
  out from category, title, episode and length, as each source has its own
  words for them. Where that is unclear there is none: a missing heading in
  the guide is better than a wrong one.
- **Pictures** are the guide's addresses, https only; the app loads them itself.
  Most are full HD and around 600 kB, so with **Small pictures** the player
  makes copies of up to 640 pixels (`guide_images.rs`) for the first 30
  channels and the next two days. Loading 25 channels takes about 150 MB a day.
  It works on one picture at a time and rests twice as long as that took, so
  that music and films do not notice. Apps ask for a copy by an ID that has to
  be in the guide, so nobody can make the player fetch something else.

### 8.8 The TV guide on screen

The guide has two forms: a list of the channels, over the channel playing, and
an illustrated page set like a printed TV magazine. The TV has both, the app
the illustrated one and each channel's programmes as a list. What the keys and
buttons do is in the app's help ("Live TV"); this section says why.

- **The list on the TV** (`screen_guide.rs` draws and moves, `player_guide.rs`
  shows it) is an overlay of ASS text and boxes in the mpv that plays the
  channel. That costs a Pi less than a bitmap while a video plays (HISTORY
  0.8.58). Without a channel the guide key opens the illustrated guide, which
  needs no picture below it.
- **One point in time for all rows.** The list shows eight channels at the same
  moment; left and right move that moment along the programmes of the chosen
  channel. A grid with time across leaves a short programme room for a few
  letters at a size to be read from the sofa. Counting on from "next" in each
  row drifts: after five steps one channel is at 22:00, another at 4:00
  (HISTORY 0.8.36). A programme that ends within ten minutes gives way to the
  one after it.
- **The illustrated guide on the TV** (`guide_page/`, `player_guide_page.rs`)
  shows a part of the TV day, which begins at five, for six channels side by
  side (four on a 4:3 picture). It does not scroll: the arrows turn pages, OK
  starts choosing a programme. `guide_page/layout.rs` fills each column by
  value: times and titles first, then a picture for the longest programme,
  second lines, short texts, more pictures, longer texts. What has no room is
  counted at the foot. The rules are those of the app's `GuideLayout.kt`:
  a change to one has to be made in the other.
- **Drawing pages** (`player_page.rs`, shared with the information pages, 8.14).
  tiny-skia draws a picture of at most 1080 lines. Over a video mpv takes it as
  a bitmap overlay from a file in memory and enlarges it for a 4K picture;
  without one it replaces the black screen. A web page has the display to
  itself, so no page can be shown over it. The page is drawn once, and frame
  and details on a copy, so a key costs little. Pictures come later, four at a
  time, and the last 240 are kept for turning back. mpv draws bitmaps above its
  own texts, so the page shows volume and messages itself.
- **One view at a time** (`player_layer.rs`): list, illustrated guide, teletext
  or information page. Each has one task that draws it, closes it after a
  while without a key, and takes it off the picture; opening and closing change
  what is kept and wake that task. While a view is open the player tells the TV
  by CEC that a menu is on (8.15), as some pass on certain keys only then.
- **Keys**: what an open view has a use for is its own (`action.beside` in
  `actions.rs`: volume, play and pause, record and the like work beside it);
  every other key closes it first and then does its work (8.16).
- **Recording from it** (`guide_common.rs`): the red key plans the chosen
  programme, pressed again it cancels. A running recording ends only with a
  second press within 8 s, as what is missed then is lost. If it fails in the
  first 15 s, the TV says why, while whoever pressed the key is still looking.
- **The illustrated guide in the app** (`ui/tv/GuidePage.kt`, `GuideLayout.kt`,
  `GuidePrint.kt`) scrolls through a whole TV day. Its seven parts begin at the
  same height in all columns, so that the evening is one row across channels.
  A typical column decides the height of a part; one channel with dozens of
  short programmes is cut short instead of stretching the page for all. Texts
  are measured and placed in the background, columns only when they come near.
  A day is one request, with descriptions cut to 400 characters; the details
  fetch the whole one. Titles have the colour of their kind.
- **Search** (`Guide::search`, `ui/tv/GuideSearch.kt`) runs on the player, over
  all days and visible channels: first what has every word in title, subtitle,
  episode, category or year, then what has them in the description.

### 8.9 Recordings

The player records channels to disk as they are sent, as MPEG-TS files, and
plays these like videos. Nothing is converted, so recording takes hardly any
computing power, and a file can be watched while it still grows
(`prmpd/src/recordings.rs`; on with `[recordings] enabled` and a `path`).

- **Planning.** The list is in `recordings.db`. Every two seconds the player
  looks what is due, so recordings need no app, and may be of another channel
  than the one on the TV. With more due than `max_parallel`, the rest waits for
  one to end while its programme lasts. A recording lasts eight hours at most.
- **A recording belongs to one programme**: the one that ends when it ends and
  starts no more than a minute after it. The recording's own start may be
  later, as a programme on air is recorded from the press on. Some guides also
  have an entry that spans two programmes; then the title decides, then the
  later start. App and player follow the same rule (`ui/tv/Recordings.kt`,
  `guide_common.rs`): else both programmes would show the recording, and either
  would cancel it. The same channel with the same start or end planned twice is
  one recording.
- **Multicast** is received by the player itself, with the RTP header taken
  off. The port is shared, so mpv can show the same channel meanwhile. If
  nothing comes for 20 s the log says so, and the recording goes on waiting.
- **Everything else** is copied by ffmpeg, with all sound tracks and subtitles;
  without ffmpeg by mpv, with the one sound track it plays. Three habits of
  ffmpeg matter. DVB channels announce sound tracks that send nothing, and with
  one of these it writes no file at all: only tracks that send are taken, or
  all if none does. Text subtitles do not fit into MPEG-TS: if it gives up over
  them, it is started again without. And for RTSP it refuses the usual option
  for a time limit and has one of its own (`stream_timeout`; HISTORY 0.8.49).
- **Streams that break off**, or whose file has not grown for a minute, are
  opened again as long as the programme lasts. The pieces are joined, and the
  recording says that the stream broke off. Five attempts in a row with less
  than 64 KiB end it.
- **What failed leaves no file.** Less than 64 KiB in all counts as nothing:
  the recording is listed as failed, with the line of ffmpeg's messages that
  names the cause. After a restart in the middle, what there is stays.
- **Space**: before a start and while one runs, the player looks at
  `max_gb` for all recordings and `keep_free_gb` for the disk. At either limit
  running recordings end and are kept, and one that is due fails with the
  reason. Old recordings are never deleted to make room.
- **Files** are named by date, time, channel and title, in characters that FAT
  and NTFS take as well. A note next to each (`.ts.json`) has what the list
  knows; files without an entry are listed from their notes, so a reinstalled
  player has its recordings again.
- **Rights**: any paired device may plan, end and delete. One that runs has to
  be ended before it can be deleted.
- **Tuners**: a recording from a FRITZ!Box leaves the TV's tuner alone (8.6),
  and the guide leaves the box to recordings (8.7).

### 8.10 Teletext

The player reads the teletext of the channel playing and shows it on the TV and
in the app. Pages come in one form, 25 rows of 40 cells, whether they were
broadcast or read from a web site. On by default with live TV
(`[live_tv] teletext`). The crate `prmp-teletext` decodes and reads pages; it
knows neither network nor screen. `prmpd/src/teletext.rs` gets the data.

- **From the web** where the broadcaster has its teletext there: ARD, WDR, NDR,
  SWR, SR and ORF, each with its own markup and a module of its own in the
  crate. The channel's name, or that of the guide channel it is paired with,
  says which (`Site::for_channel`). The web comes first even if the broadcast
  carries teletext as well: a page is there at once and costs a few kB, not a
  second stream. Pages are kept for a minute, missing ones for ten. Needs
  `[downloads]`. ZDF, 3sat and n-tv have taken their sites down.
- **From the stream** for the rest (RTSP, multicast, MPEG-TS over http). ffmpeg
  opens the channel a second time and copies its teletext and subtitle tracks
  only, beside the mpv that plays it. HLS and DASH carry no teletext.
- **From a FRITZ!Box** ffprobe looks once which PIDs of a channel are teletext;
  then only these and the tables are asked for, a few kB/s instead of the whole
  channel. That needs no tuner of its own, as the frequency is the same, and
  goes without `avm=1`, which would take the picture's tuner (8.6). ffmpeg is
  ended politely, so that the box frees what it held.
- **One channel at a time** (`Session`). Reading starts when a page is asked
  for, and ends when another channel's is, or once no one has asked for three
  minutes and the channel no longer plays. Pages arrive in turn as they are
  broadcast, so the first take seconds and the whole set up to half a minute;
  keeping the session while the channel plays saves that wait the next time.
- **The decoder** (`ts.rs`, `packet.rs`, `page.rs`) follows level 1.5 of EN 300
  706: error checks, subpages, national characters, coloured links, double
  height, hidden text. Block graphics are characters of the private use area, so
  a page is text all the way to the app (format: `docs/API.md`, "Teletext").
- **On the TV** (`player_teletext.rs`) a page is ASS boxes and text over the
  channel, on black or over the picture. It is looked at every second and drawn
  again only if it changed. The arrows turn pages, as not every TV passes on the
  channel keys. Where a page has no links, red and green go to the page before
  and after. During live TV the Text key and the colour keys open teletext,
  unless they have been given another function.
- **In the app** (`ui/tv/Teletext.kt`) the cells are drawn on a canvas, in a
  monospaced font fitted to them. A tap on a three-digit number goes to
  that page. The app asks for the page every two seconds while it is shown.
  While teletext of the same channel is on the TV, the TV follows the page
  chosen in the app.

### 8.11 Internet radio

mpv receives and decodes a station, and prmp's own sound engine plays it, like
music (`prmpd/src/radio.rs`, `player_radio.rs`). So volume, gain, surround sound
and the lights work as for a track, and every format mpv knows plays: HTTP and
HLS streams, playlists, ICY titles.

- **Directory.** Stations come from radio-browser.info, which is free and needs
  no key. The player asks it only when someone searches, and only with
  `[downloads]` on. Its servers are volunteers' and come and go, so they are
  looked up by DNS and tried in random order; the one that answered goes first
  the next time. Stations known to be broken are left out, and the most played
  come first. As the directory asks, a station from it that is played is counted
  there.
- **Kept on the player** (`radio.db`): favourites in the user's order, their
  logos and the last 20 stations. A logo is fetched once, when a station becomes
  a favourite, and made small, as sites serve anything from a tiny icon to
  several megabytes. A name the user gave stays when the station is added again.
- **From mpv to the engine** goes raw sound (48 kHz, stereo, float) through a
  named pipe in `cache_dir/radio/`. A full pipe makes mpv wait, so the sound
  device sets the pace and no two clocks drift apart. The pipe is kept small,
  16 KiB, about 43 ms, or a change of station would take longer to hear. When
  nothing comes for 400 ms, the engine fills in silence rather than let the
  device run dry. Streams have no loudness tags, so they play with the gain for
  files without tags.
- **Dropouts.** mpv connects again by itself first. If its stream ends all the
  same, prmpd opens it anew after 1, 2, 4, 8 and 15 s. No sound within 30 s
  counts as a failure, too; a minute of sound sets the count back. After the
  last try the status says `error`, and the apps get `radio_error`.
- **Controls.** A live stream cannot wait, so pause ends mpv and play opens the
  station again. There is nothing to seek in. Next and previous go round the
  favourites, and a number on the remote chooses one by its place. The sound
  device stays open from one station to the next.
- **Sandbox.** The ports mpv may connect to for the radio are in
  `[radio] tcp_ports`, among them those Icecast and Shoutcast stations commonly
  use. A station on another port needs it added.
- **Left out**: recording, timers, what a station will play later, and stations
  that need a sign-in.

Setting up: `deploy/INSTALL.md`, "Internet radio". For the user: help page
`radio`.

### 8.12 Online videos and the Mediatheken search

Videos of YouTube and the other sites yt-dlp knows play in mpv like a film
(`prmpd/src/online.rs`, `player_online.rs`). The programmes of the public
broadcasters have a search of their own (`mediathek.rs`). Both come with
`[online_video] enabled`, which is off by default, as it makes the player
connect to all kinds of sites. Setting up: `deploy/INSTALL.md`, "Online videos".

- **yt-dlp** is a program of its own, run without a shell: what the user typed
  is one argument after `--`, and only http and https addresses pass. At most
  two run at a time, with a limit on time and output. Their files are in
  `cache_dir/yt-dlp`, the ports they may use in `[online_video] tcp_ports`.
- **Asked once, before the start.** For the display mode (§8.5) prmpd must know
  the frame rate, or 25 fps would play at 60 Hz. So it asks yt-dlp the way mpv's
  own hook does and leaves the answer in a file, and the hook need not ask the
  site again. If no answer comes in time, the hook asks itself (HISTORY 0.8.14).
  A video played before is known, and only the hook asks, unless there is a
  cookie file: the hook could not say when it is needed or no longer counts.
- **Not too early.** YouTube sends a video only once the time of the
  advertisement before it has passed, and refuses it until then (HTTP error
  403). yt-dlp knows from when on, and mpv's hook waits for that (since 0.42).
  mpv does not quit meanwhile, so a stop kills it after 0.2 s instead of the
  usual 3 s. A video refused all the same is tried once more, with new addresses
  from yt-dlp.
- **Waiting is shown.** The look-up and that wait take several seconds, in which
  nothing would seem to happen and people would tap again. So the TV shows a
  card with the title (on the black screen first, then in mpv, which takes the
  display at once), and the app a circle, the title and a stop button in its
  bar. Both count down the wait, whose length mpv's hook logs (`video.wait_ms`).
  The same video chosen again is ignored. Next and previous during a look-up are
  added up, and only the video they lead to is asked for: each question to the
  site counts towards its limit.
- **Format.** YouTube has no HEVC, so the Pi decodes in software. At each size,
  1080p first, the default takes VP9 at 30 fps, else H.264: YouTube's H.264
  looks clearly worse, while VP9 at 60 fps and AV1 are too much work (HISTORY
  0.8.12, 1.8.0).
  If a video has none of these, prmpd takes the best up to 1080p.
- **In pieces.** YouTube slows a connection down that asks for a whole video at
  once. yt-dlp names the size of the pieces to ask for (10 MiB), mpv's hook
  passes it on, and FFmpeg does so from version 8.1 on. prmp-mpv-rpi has FFmpeg
  7.1, for the Pi's decoder, and carries a patch for it (HISTORY 1.8.0). When
  the data run out all the same, mpv collects 4 s before it goes on, rather than
  stop again at once.
- **Live streams.** yt-dlp's answer says whether a video is live, not the list
  it came from. prmpd plays one HLS format with picture and sound together, as
  mpv gives up when one stream of a pair does not open. Pausing works as with
  live TV (§8.6).
- **Lists.** Next and previous step through whatever list the video came from.
  Only a playlist goes on by itself: the next result of a search is nothing one
  chose. A video that fails is reported and skipped, five in a row at most.
  YouTube's question whether one is a robot stops the list at once: every video
  would fail, and more tries make YouTube stricter.
- **Cookies** of a signed-in browser (`[online_video] cookies`) get past that
  question. YouTube may block an account that asks much, so prmpd asks as a
  guest first and signs in only if yt-dlp's error says that this may help. After
  the question about robots it signs in at once for three hours, which spares
  each video a refusal. If the site offers no usable format when signed in,
  prmpd asks as a guest. If the question comes even so, the sign-in in the file
  does not count: the app says that it has expired (`cookies_expired`), and mpv
  is not started to ask once more. yt-dlp writes the file back, so each run gets
  a fresh copy.
- **Kept on the player** (`online.db`): favourites, playlists (some copied from
  an online one, and updated only when asked), the history, and the place in
  videos of 10 min or more.
- **Mediatheken.** The search asks MediathekViewWeb, one index of all
  broadcasters, rather than the interface of each, which change without notice.
  Of each programme it shows the best quality, and versions with audio
  description, sign language or clear speech only if asked for. What it finds
  are plain media files, which play without yt-dlp, as does any address that
  ends in `.mp4`, `.m3u8` or the like.
- **Swiss television** (`srg.rs`) is asked beside that index, which has only the
  programmes of SRG that play everywhere: its own public interface, for Play SRF,
  RTS, RSI and RTR (`[online_video] mediathek_srg`). yt-dlp plays them from the
  programme's page. A programme that both have is shown once, and the parts of a
  broadcast only if the whole is not found as well.
- **What plays where the player is** (`reach.rs`). Broadcasters send many
  programmes only to their own country, and no index says so reliably. So the
  player asks each video's server for its first byte, twelve at a time, and marks
  what is refused (`blocked`); SRG's interface says it itself. The app leaves these
  out unless told otherwise. What is gone is not listed at all. Answers count for three hours. A server that does not answer in time
  says nothing, and the programme stays unmarked. prmpd only finds out what its
  place allows; it does nothing to get around it.
- **Pictures** are not in that index. The player fetches them from the
  programme's page, for the ARD from its interface, only over https and from
  public host names, and keeps them in memory only (HISTORY 0.8.25).
- **Left out**: signing in other than by the cookie file, downloads, and
  recommendations.

### 8.13 Web pages

Some sites stream only in a player of their own behind a sign-in. For these,
prmpd shows a web page on the TV (`prmpd/src/web.rs`, `player_web.rs`), in
Chromium inside `cage`, a small Wayland compositor. Streams with copy protection
(DRM) do not play. Off by default; setting up: `deploy/INSTALL.md`, "Web pages
on the TV".

- **Control** is Chromium's DevTools protocol over a pipe; a port would be open
  to every program on the player. prmpd's script runs in each frame in a world
  of its own, which the page does not see. The browser starts empty and opens
  the address once prmpd watches it, so no early stream is missed.
- **Like a video.** Opening a page ends what plays, and anything that starts
  closes the page. The display mode is `[web] mode` or the nearest the TV has,
  by default 1080p at 50 Hz, as a Pi draws pages in 4K too slowly.
- **Choose, then watch.** Pages play previews by themselves, so prmpd leaves a
  page alone until the user says "watch"; or, if so set, until a video plays.
  The video that counts is the one started or touched last, else the largest.
  For full screen prmpd presses the site's own button or shows the video, or
  does what is set for the page. Browsers allow full screen only after real
  input, so a click comes first, with the middle button: players take a left
  click for pause.
- **Handing over to mpv** (*Play outside the browser*). prmpd notes the requests
  for HLS and DASH manifests with their headers. On "watch" it takes the stream
  of the chosen video's frame, closes the browser and plays the stream in mpv:
  more smoothly, and with the display mode and picture options of films. From
  the manifest it picks the best variant within `[web] stream_limit`, by default
  up to 1080p for what the CPU decodes. Cookies go to mpv in files only prmpd's
  user can read, as a command line is visible to all.
- **The touchpad.** The page is on the TV only, and the phone is a touchpad for
  it. Showing the page on the phone, too, does not work: it is too small to hit
  anything, and taking the pictures makes the page on the TV change its size
  (HISTORY 0.8.2). prmpd keeps the pointer's place, the script draws it, and
  clicks are real browser input. Moves come over a WebSocket; those that pile up
  are added together, and scrolling is spread over the frames (HISTORY 0.8.3).
  After a click the app learns whether a text field has the focus, and opens its
  keyboard.
- **Page size.** Pages are made for a desk and look small from a sofa.
  `[web] zoom` sets Chromium's own zoom: it lays the page out anew and is kept
  for each site (HISTORY 0.8.5).
- **No questions.** Offers to translate or to save a password, and requests for
  the camera, notifications and the like are switched off in the profile. The
  browser draws them outside the page, where neither pointer nor keys get to.
  Downloads are refused.
- **Sandbox** (`browser_paths`). On top of prmpd's rules the browser has
  narrower ones: its own folders, the devices for picture, sound and input, the
  system's files to read, TCP to `[web] tcp_ports`. Libraries, keys and the
  admin socket are out of reach. Addresses of the player itself open only for an
  administrator, as services there may be meant for the player alone.
- **Kept on the player**: the pages (`web.json`) and the browser's profile.
  Every paired device uses its sign-ins.

### 8.14 Information pages

Pages with the weather, football results, fuel prices and motorway closures, put
together in the app and shown on the TV at the press of a button, over a film or
channel or in place of the black screen. The crate `prmp-info` reads the
providers' answers, holds the pages, moves through them and draws; it knows
neither network nor screen, so all of that is tested with made-up answers.
`prmpd/src/info.rs` asks the providers and keeps the answers and the settings,
`player_info.rs` brings a page to the TV.

| What | From | Asked again after |
|---|---|---|
| Forecast | Open-Meteo, else DWD | 15 min |
| Rain radar, warnings (Germany) | DWD | 5 min, 10 min |
| Football | OpenLigaDB | 30 s during matches, up to 30 min |
| Two Regionalliga divisions | SWR Text, WDR Text | 1 to 30 min |
| Fuel prices | Tankerkönig, with the user's own key | 5 min |
| Motorways | Autobahn GmbH | 5 min, roadworks 30 min |

- **Only while looked at.** A page on the TV or open in the app asks for what is
  due; otherwise nothing is fetched. Pages with the same place or league share
  an answer. After a failure the player waits 30 s, then longer. What is known
  stays for some hours and shows its age. The providers learn the player's
  address, places rounded to about 100 m, leagues and motorways.
- **The weather has two sources**, as Open-Meteo counts requests by internet
  address and refuses beyond a limit, which an address shared by many reaches
  without prmp (HISTORY 0.8.40). In Germany the forecast of the Deutscher
  Wetterdienst (DWD) takes its place then; it comes through Bright Sky, like the
  radar and the warnings. It gives hours only, so days, symbols and the sun's
  times are worked out from them. Its past hours are measured at the nearest
  station, which may stand on a mountain: values from more than 300 m above or
  below the place are replaced.
- **How long it rains** comes from the radar's cells around the place
  (`Radar::outlook`): from the first wet picture until it stays dry for 30
  minutes, so a gap between two showers does not count as the end. If the rain is
  still there in the radar's last pictures, the hourly forecast gives the end, in
  the words "until about"; if the forecast does not know of the rain, it is "until
  at least" the last picture. Narrow parts have a shorter form of the line rather
  than one that is cut off.
- **Football is as fast as its volunteers**: goals are typed in by hand. Between
  whole answers only the time of the last change is asked for. Two divisions
  that the database lacks are read from teletext (8.10), with names completed
  from the table. Favourite teams are kept by name, as a club has different
  numbers in league and cup. Clubs have a disc in their colours, as crests are
  trademarks.
- **Motorways** can only be asked for by number, not by place. The crate's own
  map says which ones are within the radius; the nearest 24 are asked for. An
  entry that applies at certain times only is shown from half a day before.
- **Drawing** (`view/`, `canvas.rs`): a layout of 1920×1080 made with tiny-skia,
  readable from the sofa. Base map and fonts are in the binary, so no map server
  has to be asked; their sources and licences are in
  `player/crates/prmp-info/data/README.md`, and the last line of each page names
  the providers. A page is drawn anew every minute, or when an answer comes; the
  radar moves in steps of ten minutes, from an hour ago to two hours ahead. The
  way onto the TV is that of the illustrated guide (8.8).
- **In the app** the same picture comes from the player (`GET /info/image`),
  with areas to tap (`GET /info/views`): one design, and nothing to draw twice.
  While a page is on the TV, app and remote move the same page.
- **Settings** are made in the app and kept in `state.db`, not in `prmp.toml`:
  up to four pages with up to four parts. Each page can have its own key. The
  key for the fuel prices is sent to Tankerkönig only and never given back; the
  API says whether there is one. `[info_pages] enabled` switches all of it off,
  and it needs `[downloads]`.

### 8.15 The TV over HDMI-CEC: power and volume

`prmp-cec` speaks CEC through the kernel's `/dev/cecN`; what the messages mean
is worked out in `msg.rs` without a device, so it is tested without a TV.
`prmpd/src/power.rs` decides when to switch the TV, `player_tvpower.rs` what
its going off and coming on does to playback, `player_volume.rs` what it shows
of the volume. The settings: INSTALL.md, "Switching the TV off and on".

- **Before something plays**, the TV has to be on and show the player. One in
  standby is woken; playback starts `[cec] power_on_delay_ms` after it is on,
  as the eARC link takes that long and the start would be lost. If the TV is on
  and another device is known to be shown, the start is refused (`tv_in_use`);
  the app asks, and repeats it with `force`. If none is known, the player takes
  the TV: one switched with its own remote often says nothing about it. What
  plays ends only once the TV is ready. Going on to the next video, channel or
  station asks nothing.
- **What the TV shows** is known only from messages about inputs. The last one
  is kept through the TV's standby. A route to the receiver or soundbar the Pi
  is plugged into counts as the player's.
- **Without playback** for `[display] idle_off_minutes` (paused counts as well,
  an open information page does not), `<Standby>` goes out, then the picture
  goes off. Some TVs obey only the device they show, hence this order (HISTORY
  0.8.10); a TV without CEC sees no signal and sleeps by itself. It does not
  matter who switched the TV on, but a TV that shows another device stays on.
  If it is not known what it shows, the player asks; without an answer it
  switches off only a TV it switched on itself. The log line `idle: CEC …`
  says how it was decided.
- **The TV goes off** when it says so, when another device sends `<Standby>`
  and the TV then does not say it is on, or when its hotplug is gone for 8 s,
  as some TVs leave without a word. Another input or one of the TV's own apps
  counts the same (`pause_on_source_change`). Live TV, radio and web pages
  stop; for a film, a recording or music that plays, `tv_standby` decides.
  Waking the TV again (`rewake`) follows only a standby the TV itself reported,
  after hours without a key (§2.2). It stays a guess, as a TV keeps its power
  key to itself. A channel that is just being opened is waited for and then
  stops, too; a number typed, or a step to the next channel that still waits,
  is dropped.
- **The TV comes on**: `tv_on` decides if something was on before, else
  `tv_on_idle`. Live TV, radio and web pages start afresh, never paused where
  they were. If the TV says which input it shows, the player's starts at once,
  and another one waits until the TV shows the player; if it says nothing,
  `tv_on_wait_ms` counts. prmpd must have seen the TV off, so a restart with
  the TV on starts nothing.
- **Is it really on?** Before any of this starts, the TV is asked. A start
  switches on a TV that is off, and a TV says things that sound like coming on
  without being on: as it shuts down, it may select the player's input once
  more, and in standby it may ask which device is shown. In the first 8 s after
  the TV went off its word is not acted on; the question comes after them. If
  the answer is no, what was on waits for the next time. A TV that never
  answers is believed, except in those 8 s.
- **The app's button for the TV** starts the same without waiting or asking; for
  5 s after the standby it sent, a TV counts as off whatever it says.
- **Volume**: CEC has louder, quieter and mute, no level to set. Each key is
  released at once: with a second in between, steps were lost (HISTORY "M0 test
  results"). Keys go to the TV, which passes them on to its soundbar; if it
  does not acknowledge them, to the soundbar; if neither does, they change the
  player's own volume until one of them answers. The player's own volume (the
  app's volume keys can change it with CEC, too) lies under the TV's: if it is
  mute or at 0, the TV has nothing to make louder. So louder and mute, meant for
  the TV, first make the player heard again.
- **A soundbar that went to sleep.** Many go to standby after some minutes
  without sound, such as during a slideshow. The TV wakes them only when it comes
  on itself; what plays next stays silent, and no volume key helps. So prmpd
  notes, once nothing has been heard for 20 s, whether the soundbar is on and
  plays the TV's sound (`<Give Device Power Status>`, System Audio Mode). When
  sound comes back after a minute or more, it looks again, and asks a soundbar
  that left to play (`<System Audio Mode Request>`, which takes it out of standby;
  then the key Power On). One that was off before the silence stays off: someone
  listens through the TV. The log says each step (`power.rs`, `Silence`).
- **The volume on the TV** is a card over videos, web pages and information
  pages. The device that took the key is asked for its level. Many refuse; the
  card then says only which way it went. Whether the TV shows a bar of its own
  cannot be found out, hence the setting `[audio] volume_on_tv`.
  Over music and radio nothing is shown: there the screen stays black.
- **Other TVs**: a Panasonic TV passes most keys on only to a device that gives
  Panasonic's vendor ID, and it acknowledges volume keys without acting on
  them, so these go to the soundbar first (HISTORY 0.8.20, 0.8.24). Other TVs
  get no vendor ID, as it might change what they do. A display that never had
  a CEC address, such as a monitor, is never "off".
- **Access**: Alpine's mdev leaves the CEC device to root, anew at each boot;
  the service `prmp-devices` gives it to the group `video`. A line in
  `/etc/mdev.conf` is no way, as that file belongs to another package and mdev
  reads no other (HISTORY 0.8.37).

### 8.16 Remote controls and keys

Keys come from the TV's remote over CEC (§8.15) and from remotes connected to
the player itself (`prmpd/src/input.rs`). Both go through one task
(`player_keys.rs`), so a key means the same whichever way it comes. `keys.rs`
has the keys' names and tells short presses from long ones, `actions.rs` is the
table of what a key can do, `player_remote.rs` does it.

- **Over CEC** only those keys arrive that the TV passes on. It keeps its power
  key, and many TVs keep the volume keys and their guide key. What they send to
  a soundbar cannot be overheard either: the Pi's adapter sees no messages
  between other devices. Some TVs pass on arrows and colour keys only to a
  device with a menu open, so the player says it has one while something lies
  over the picture; to a Panasonic TV it says so always, unless the TV asks
  otherwise (HISTORY 0.8.21).
- **Remotes of the player's own** have none of these limits. prmpd looks every
  2 s for input devices, as a Bluetooth remote that slept comes back as another
  one. It takes every one on Bluetooth, or those that `[input] devices` names (a
  USB remote has to be named), and alone (`EVIOCGRAB`), or the console and the
  browser would act on the keys too.
- **What a press does**, the first of these that applies:
  1. A number being typed, a guide, teletext, an information page or a web page
     on the TV take the keys they use. Most other keys close the guide, teletext
     or information page; actions marked `beside` (volume, lights) do not.
  2. What the key is assigned to, in the app or with `prmpctl keys` (stored in
     `state.db`), else in `[input] keys`.
  3. Its usual function, which depends on what is on (`usual()`): OK opens the
     guide with a channel on, else it is play/pause.
- **Every key has a name**, also one prmp does not know: Linux's name or a code.
  The log names a key that does nothing. Assignments are text, such as
  `channel:Kassel`, and looked up at the press, so they follow a channel that
  gets another number.
- **Long presses**: a key acts when it is pressed, unless holding it has a
  function of its own; then a short press acts on release. Not every TV says
  when a key is released. Until one has, its remote has no long presses.
- **Keys do not wait for each other**: one that takes longer than 0.4 s goes on
  by itself while the next has its turn. While something starts, a key whose
  meaning depends on what is on waits for it; volume, stop and lights do not
  (HISTORY 0.8.43).
- **Numbers** are typed for channels, or for the favourites while the radio
  plays. The player goes there after `number_wait`, with OK, or at once if no
  longer number begins that way. The number shows on whatever the TV has: video,
  web page, information page or black screen.
- **Interface**: `/keys` (API.md) gives the assignments and all actions with
  their names, so the app needs no list of its own. **Press a key**
  (`/keys/learn`) hands the next press to who asked, and it does nothing else.
- **Staying connected**: some Bluetooth remotes answer about once a second and
  ask for a connection that counts as lost after 4 s. A hand around the remote
  is enough to end it, and they do not call again until they are put into
  pairing mode; the player cannot call them. So the service `prmp-bluetooth`
  raises that time to 32 s, the most Bluetooth allows, for devices that could
  miss fewer than ten answers. BlueZ cannot change it for a running connection,
  so the service asks the kernel, as root at first and then as `nobody` (HISTORY
  0.8.44). Keys pressed during a break arrive together after it.
- **Saying goodbye**: when Bluetooth stops, Linux switches the adapter off
  without waiting until a resting remote has heard that the connection ends. To
  the remote it is lost, and it stays away. `prmp-bluetooth goodbye`, run before
  that, gives it its own short time back, ends the connection and waits for the
  confirmation. With the 32 s still set, a remote heard the goodbye and stayed
  away all the same (HISTORY 0.8.45, 0.8.46).

### 8.17 Lights: rooms, scenes, remotes

The Lights tab controls Zigbee lights: rooms, groups, scenes, the lights' remote
controls. The network they are in is described in §8.19, what makes them change
by themselves in §8.18. The code is in `prmpd/src/lights.rs` (`LightsCtl`),
`prmp-lights/src/setup.rs` and the app's `ui/lights`. Without `[lights]` and a
way to the network, the player has no lights, and the app no tab.

- **Two stores that cannot disagree**: devices, their names, groups and members
  are kept by the network alone. `lights.json` has only what a Zigbee network
  does not know: which groups are rooms, the remotes of each room, scenes,
  palettes, running atmospheres, routines. It refers to groups by ID and to
  devices by their hardware address, so renaming breaks nothing. A change is
  made on a copy, written to disk, and only then used.
- **A room** is a Zigbee group with a mark. A light is in one room at most;
  putting it in another takes it out of the first. Plain groups may cross rooms.
  Atmospheres and routines are for rooms only.
- **Names** follow Zigbee2MQTT's rules (no `/`, `+`, `#`, unique among devices
  and groups), as they are used as addresses, whichever way the network is
  reached. A device renamed is renamed in the music lights' settings as well.
- **Scenes** are kept by the player, not in the lights: which light has which
  brightness and colour, as they were when the scene was saved. Recalling one
  sends each light its own values. So scenes work with every light and can be
  shown and changed without asking the lights. The scene recalled last is marked
  until the lights are changed otherwise.
- **States**: a command is taken as done at once, so a slider does not jump, and
  corrected by what the lights report. Events are limited to one every 500 ms
  while a slider moves. A light that is switched off at the wall reports
  nothing, so an open screen asks again every 10 s.
- **Remotes** are bound to the player's stick, not to the room's lights, and the
  player does what the button says: on, off, dim, step through the scenes. Some
  remotes keep a single binding, so the player would otherwise not hear them;
  and a remote's room can be changed without touching the lights. The price is
  that remotes need the player to run (HISTORY 0.6.10).
  - Battery remotes sleep, and binding needs them awake. If it fails, the
    assignment stays, the app says so, and the player tries again at the next
    press of a button.
  - A press that reached a group directly is not repeated by the player, and the
    remote is bound to the stick again.
  - Switching off the room that follows the music switches the music lights off
    too; else the effect would switch the lights on again.
- **Other keys**: a key of the TV's or the player's own remote control can do
  the same (§8.16). Without a room it acts on the room of the music lights, else
  on all rooms.
- **Adding** devices is open for three minutes and only while the app's screen
  is open. Changing the network (adding, renaming, removing, groups, remotes)
  needs an administrator and is done one step at a time; switching, scenes and
  atmospheres are for every paired device.
- **The widget** (`widget/LightsWidget.kt`) has buttons for lights, rooms,
  scenes, atmospheres and routines, chosen on the device. Each widget keeps to
  the player it was set up for, whichever player the app shows. It is refreshed
  by events while the app is connected, else every 30 minutes.

### 8.18 Lights: music, atmospheres and routines

Lights can follow the music, drift through the colours of a palette
(atmospheres), or do something at a time of day (routines). `prmp-lights` does
all three in one task (`lib.rs`), which knows what has which light. What runs is
kept in `lights.json` and goes on after a restart.

**One budget.** Changes that repeat go through one queue with at most 12
messages a second for the whole network; a change by hand or a scene goes
straight out. Quick changes to the music are dropped when late or too many, as a
late flash is worse than none; others wait. All go to each light by itself,
never to a group: a group command is a broadcast that every router repeats and
remembers for about 9 s in a small table. More than about one a second fills it
within seconds, and then everything is late (HISTORY 0.6.10).

**Music** (`analysis.rs`, `effects.rs`, `palette.rs`). Other ways considered,
such as a Hue bridge: HISTORY "Lighting from the music".

- The audio engine hands over each block before it is heard, about 170 ms ahead
  and before the volume. The analysis finds loudness, three bands, onsets, and
  the tempo with how sure it is.
- A change is sent a little ahead of its sound, as a light needs time to react.
  How much depends on the lights and the soundbar, so it is set by eye, with a
  click and a flash (`testrun.rs`).
- Colours come from the cover, without greys and stronger than there, as a pale
  colour looks white on a light. Radio keeps the last ones.
- Four effects: *Cover colours* changes with the track, *Breathing* follows the
  loudness once a second at most, *Beat* pulses, *Mood* changes every few
  seconds. *Beat* goes by the predicted beats if the tempo is sure enough, else
  by strong onsets. It never makes more than 2.5 flashes a second, as guidance
  on photosensitivity is to stay below three.
- **Pacing**: a light still busy with a change gets the next ones further apart
  (300 ms to 2 s). The rate test shows how many changes a light takes.
  *Breathing* and *Beat* do not ask for the acknowledgement that all other
  changes do (§8.19), as a repeat would come too late.
- Before the music takes the lights, their states are saved; they get them back
  4 s after the last sound, or when a video or a web page starts.

**Atmospheres** (`atmosphere.rs`): each light fades to another colour of the
palette and to a brightness between two levels, at its own pace, so that a room
never changes all at once. The speed goes from a change a minute to one every
2 s, but all atmospheres together keep to 4 changes a second. A light switched
off by hand stays off. A scene, a colour for the room or switching it off ends
the atmosphere; dimming the room dims it. The palettes that come with prmp are
stored like the user's, so they can be changed, deleted and brought back.

**Routines** (`routine.rs`, `prmpd/src/lights/routines.rs`): a wake-up light,
going to sleep, a scene, an atmosphere, or off; on days of the week, once, or by
hand (HISTORY 0.8.13).

- **Time** is the system's local time. What was missed is not made up for, but a
  fade under way starts where it should be. A Raspberry Pi may start with a
  wrong clock, so the app warns while it is not synchronised.
- **Fades** go in steps of 2 to 20 s, each a slow transition in the light
  itself. Brightness follows a square, as the eye notices small steps in the
  dark. The wake-up light starts orange and becomes white; a light gets its
  colour before it goes on, so it does not flash in the last one.
- **Who wins**: whoever changes a room by hand ends its routine. "On" at a
  remote during a wake-up means "I am up": the lights go to the end at once.
  Lights that follow the music wait until it gives them back. A routine that is
  only tried puts everything back.

### 8.19 The Zigbee network

prmpd runs the Zigbee network itself, with a USB stick that has deCONZ firmware
(ConBee II or III). Or it uses a Zigbee2MQTT that is there already. The first
way needs no Node.js, no MQTT broker and no second configuration. It is a
deliberately small part of what Zigbee2MQTT does: devices that keep to the
standard clusters work, and there is no database of the peculiarities of single
models. Whoever needs that uses the second way.

- **One interface for both** (`prmp-lights/src/z2m.rs`, `native.rs`): both speak
  Zigbee2MQTT's terms (names, `set` payloads, names of actions), so rooms,
  effects, the API and the app are the same. Over MQTT the player cannot tell
  whether a light is still busy, so pacing, delivery without acknowledgement and
  the delivery statistics are missing there. MQTT is not encrypted; the broker
  belongs on the same machine.
- **The stick** (`prmp-zigbee/src/proto.rs`, `link.rs`) speaks frames over a
  serial port and takes one command at a time. It is looked up once at the
  start, as the sandbox (§5.4) only leaves the devices open that were there: a
  stick that comes back under the same name is opened again, one plugged in
  later needs a restart.
- **The network** (`net.rs`) is formed at the first start, with random IDs and a
  random key. They are kept with the devices and groups in `zigbee.json`
  (private, as it holds the key). At each start the stick's network is compared
  with it and formed again with the same values if something differs, so paired
  devices stay. A file that cannot be read leaves Zigbee off: a network formed
  anew would lose every device. The channel can only be changed while no device
  is paired.
- **What the stick needs** and does not say: a transmit option "network
  security" on every frame, else a ConBee III drops it; the well-known link key
  of the Zigbee alliance, written at every start, else devices find the network
  but never get its key; an endpoint description; and for joining, a request to
  the stick itself besides the broadcast, which some firmware always reports as
  failed. ConBee III firmware with a known fault in joining is named in the log.
  How this was found: HISTORY 0.6.1.
- **Devices** are asked for their endpoints, maker, model and colours when they
  join. What they are follows from their clusters. An interview that fails is
  repeated when the device announces itself again, and at the next start.
  Remotes are bound to the stick (§8.17).
- **Delivery**: changes by hand, scenes, atmospheres and fades ask the light for
  an acknowledgement, and the stick repeats them if none comes, which can take a
  second. Quick changes to the music do without: the radio's own confirmation
  comes within milliseconds, and a late repeat would only disturb. Group
  commands cannot be acknowledged.
- **One lane per light**: its changes go out in order, one at a time. What waits
  is merged, the later value wins; so a slider leaves one waiting command, not
  fifty. Commands relative to the light's state, such as "toggle", are not
  merged.
- **Diagnostics** (`diag.rs`) are always counted: failures by cause, how long
  confirmations take, each device's signal, the last problems. The app and
  `prmpctl lights diagnostics` show them.
- **Tests**: `sim.rs` is a stick made of software that behaves like the ConBee
  III, with its refusals. `ci/fake-z2m.py` stands in for Zigbee2MQTT in the
  end-to-end tests.

### 8.20 The app beyond its tabs

What belongs to no single part of the player. How the app is built is in §6,
how it is operated in STYLE.md.

- **Before the player answers**, only Now playing and Settings are there. Which
  other tabs there are is known only from the player's first status, and the
  settings can pair or choose another player. A connection lost later keeps the
  tabs and what they show, under a note that offers to try again.
- **Versions of app and player**: the interface has its version in its path
  (`/api/v2`), and each side speaks only that one, as both are updated together.
  A newer player answers an older app with 410 `old_app` and a text the app
  shows. An older player does not know the path (404), and the app says that the
  player needs an update. It keeps trying, so the note goes once both match.
  Within a version, the app ignores fields and events it does not know.
- **Several players**: each pairing has a number of its own; pairing a player
  whose certificate is known replaces its entry (`ServerStore`). The app
  operates one at a time. Switching forgets the old one's state, and
  `MainActivity` keys all screens and view models by the pairing, so nothing of
  one shows up with the other. What this device keeps for itself (its settings,
  the listening history) counts for all of them.
- **Settings** have four tabs, ordered by what a setting is about, not by where
  it is stored; a note says whether it counts for all devices or for this one.
  The app's own are in `UiSettings`, the others are options of the player.
  **TV & video** is left out for a player that has no picture, no keys and no
  information pages.
- **Now playing** arranges its buttons in rows set by hand (`NowLayoutScreen`),
  the same for music, videos, live TV, radio and web pages; each leaves out what
  it lacks. The widest row decides how large all buttons are, and only if it
  does not fit at the smallest size does it wrap (`TransportSizes`).
- **Notification and lock screen** come from a Media3 session that mirrors the
  player (`media/`). It offers no stop: Media3 sends one when the notification
  is swiped away, and some headsets when they are switched off, and either would
  turn the TV black for everyone. Swiping it away ends the session on this
  device alone.
- **Volume keys** change what the volume buttons change, the player's own
  volume, or this device's (`VolumeKeys`). In the app the activity takes them;
  outside, the session does, as a remote volume. Volume by CEC has no level, so
  Android's slider is held in the middle, where both directions work.
- **Shortcuts**: the launcher's widget list has one entry, **prmp screen**, for
  an icon to any screen of `AppScreen`. The icon holds the screen's `key`, not
  its route, so a key never changes. The app goes there once the player has said
  that it offers the screen, and gives up after 15 s.
- **The lights widget** keeps to the player it was set up for, and stores lights
  and rooms by their ids, so new names show up. A tap asks for the current
  state, shows the expected one and switches. Android takes a broadcast of over
  10 s for an app that hangs, so a tap gives up after 7 s and looks at the
  result later, outside it. Without a connection of its own, the widget also
  asks when the device is unlocked or joins a network, and every half hour.
- **Lists sorted by hand** (`Reorderable.kt`): the handle drags a row and takes
  the finger's moves before swipes and scrolling see them, or these would end
  the drag. At an edge, the list scrolls by itself. The menu moves a row to
  either end, TalkBack by one place. The new order shows at once and goes back
  if the player refuses it. Playlists have versions, so quick edits of one go
  out one after the other, each with the version the last returned
  (`EditableList`).
- **Help** is Markdown in `assets/help/`, one file per topic and language, in
  English where a language has none. `HelpTest` checks that all languages have
  the same topics, that links and **?** buttons lead somewhere, and that every
  page can be reached from the index.

### 8.21 Photos

Photos from a folder of the player's computer: browsed in the app or the desktop
program (§8.22), put together in albums, shown on the TV as a slideshow, and brought
there from the phone or a memory card. The
crate `prmp-photos` holds the index, the album files and the reading of pictures;
it knows neither network nor screen. The crate `prmp-serve` makes a service of it,
the same in prmpd and on people's computers (§8.23). `prmpd/src/photos.rs` adds what
only the player has, `player_photos.rs` the slideshow.

- **The player never changes a photo; an album is a playlist.** `[photos] path` is a
  folder with folders in it, in any order the user likes; prmpd writes only into the
  two folders in it that are meant for that, uploads and copies. An album is a small
  text file apart from it, with the paths of its photos in their order and, for
  each, a caption, a turn and a crop. So a photo can be in many albums, each time
  cut differently, and costs nothing, and the original stays as it is; other
  programs may arrange the photos as they do now. The format is meant for other
  programs too, and has a document of its own:
  [`PHOTO-ALBUMS.md`](PHOTO-ALBUMS.md). The files are the only truth: prmpd
  watches their folder and reads them again when anything changes them.
- **Folders show what is there**: a folder can be looked at and shown on the TV
  as it is, sorted by date, name or change. What takes a hand (order, captions,
  turning, cutting) belongs to albums. An album made of a folder remembers it, and
  offers what is new there; what was taken out of the album does not come back.
- **A photo that moves is found again.** An album keeps each file's size and a
  hash of its beginning beside its path. If the path is gone, the index is
  asked for that hash. A file written over in its place is shown, and called
  changed, as a crop might no longer fit.
- **The index** (`cache_dir/photos.db`) reads the first part of each file: width
  and height, which way is up, when it was taken. A scan looks only into files that
  are new or changed, so it takes seconds; it runs at the start, and when the
  folder changes.
- **Reading a photo** (`picture.rs`): JPEG at a half, quarter or eighth of its
  size where that is enough, then turned upright, scaled, and brought from the
  camera's colours (Display P3 on many phones) to sRGB. HEIC and AVIF are taken
  apart in Rust (`heif.rs`: tiles, turns, colour profile) and their HEVC or AV1
  pictures decoded by ffmpeg, which prmp needs for videos anyway, rather than by a
  library of its own. The app asks for four sizes at most, so the same small
  pictures (kept in `cache_dir/photos/`, up to 1.5 GB) serve every device.
- **For other programs** a photo leaves as a file in full size (`export.rs`, `GET
  /photos/file`), as the album or folder shows it: its own file if nothing was done to
  it, otherwise one made for this with the ways of §8.24, which stays nowhere. HEIC and
  AVIF become JPEG then, and also on request, as many programs and websites do not take
  them. What the camera noted goes along, the place too: whether to give that away
  is for the person who shares the photo, and the help says so.
- **On the TV** photos are drawn straight to the black screen, in the display's own
  resolution, not in the 1920×1080 of the pages. The next photo is read while one
  is shown, and one passes into the next over about a second, computed on three
  cores (`BlackScreen::mix`). Music and the radio go on; a film, a channel or a web
  page ends for the photos, and starting one ends them. While photos are shown the
  TV does not go off as idle, unless the show has been paused for an hour.
- **From the phone**: the app asks which photos the player lacks, and sends those as they
  are, one after the other. prmpd writes each next to its place, compares its SHA-256, looks whether it is a photo at all and only
  then gives it its name, in `Uploads/<device>/<year>-<month>/`. It remembers the
  hashes (`photo_uploads` in `state.db`), so a photo deleted or moved on the player
  does not come again, unless the sender says `again`. It never writes over a file: a
  second one of the same name becomes `… (2).jpg`. A sender may name another folder
  within `Uploads`, with or without one for each month in it (the desktop program does,
  when its user has no library of their own: their name, by month), and send the raw files and films that belong to photos
  (`is_companion`): they are kept beside them, and otherwise left alone.
- **Which files are there already** is answered for the size and the hash of the
  first 64 KiB (`POST /photos/uploads/known`), the same fingerprint as in an album. A
  card with thousands of photos is compared in seconds, without reading them whole,
  and a photo is recognised however it came into the library and whatever it is called.
- **The app's side of it** (`PhotoUploads`, `PhotoUploadJob`) is three jobs of
  Android's own scheduler: one waits for new photos, one uploads as soon as there is
  a network, and tries again later if the player is not there (away from home), and
  one looks a few times a day for what was missed. It keeps by Android's number of
  each photo what is done, so a photo is read once. Android gives apps photos
  without the place they were taken at, unless they ask for it
  (`ACCESS_MEDIA_LOCATION`): the app does, as the library is the user's own archive.
- **Room for videos**, which phones keep among their photos. What counts as a photo
  is decided in one place (`head.rs`: the file's name, its first bytes, its size and
  date), and everything after it asks for an entry's picture, not for its format. A
  video would be one more kind there, with a picture out of it for the lists (by
  ffmpeg, as for HEIC), a slide that hands the display to `player_video.rs` for its
  length, and one more question to Android's media store in the app. Neither the
  album files nor the uploads would change: an album that names a file prmp does not
  know keeps the entry and leaves it out of the show.
- **Out of the app** (`PhotoExport`) go photos to other apps by Android's share sheet or
  the clipboard, or into the photos of the device. For the first two, the app fetches
  them into its cache, as JPEG where they are HEIC, and other apps may read just these
  (`FileProvider`); a day later they are removed. The third writes to Android's media
  store, for which no permission is needed, into `Pictures/prmp`, which the uploads
  leave out: otherwise the photos would go in circles.
- **In the app**, the albums of one's own library can be changed like those for everyone,
  those of others only looked at and shown (`PhotoAlbum.ours`; §8.23 has the rules). As
  the way of the photos is not to be guessed from what
  one sees, the Photos tab explains it: a card until it was read once, and a page with
  a drawing (`PhotoGuide.kt`) and the state of each copy.
- **Not built**: those videos; faces, places, stars and search; writing
  an album out as a folder of finished pictures.

### 8.22 prmp Photos, the desktop program

A program for photos, in `desktop/`: C++20 with Qt 6 Widgets and KDE
Frameworks 6, as Gwenview and Dolphin are made. Using it: [`DESKTOP.md`](DESKTOP.md).

- **Two sides, one interface.** The user's own library is on this computer, looked
  after by `prmp-photosd` (§8.23); the player has its copy, those of others and the
  albums for everyone. Both answer the same requests, so one class (`Player`) speaks
  with either, and everything that shows or changes photos and albums is given the
  side it works on (`Side`). Each side can be missing: without a player the program
  has the own library, without a library of one's own it manages the player's, like the
  app. The player's certificate is pinned; the pairing is in `~/.config/prmp-photosrc`
  (mode 0600, `Version` in it), and the service gets it from the program.
- **Explaining itself.** The way from card to TV is new to most people, and half of it
  happens unseen. So the first start is an assistant (`SetupDialog`) that begins with
  a drawing of that way, then asks for folder, name, code, and which folders are for
  others too (before the first photo is copied); the same explanation
  with the daily steps is in the menu (`Workflow`, F1); the status bar says at any time
  how the copy is doing (`CopyStatus`), in words that say what happens next; and
  wherever something cannot be shown or done, the message says why and what to do.
- **One window**: albums, folders and cards in a sidebar (`Sidebar`), photos as tiles
  (`PhotoView`, a list view with a model over what the side sent) or one of them
  large with its caption and crop (`PhotoPage`). Pictures are fetched for what is seen,
  and the last ones kept in memory (`Thumbs`). Several thousand photos in a folder are
  no trouble.
- **Folders and files** of the own library are moved, renamed and put into the trash by
  the program itself (`Files`, KIO), not by the service: with the desktop's progress,
  its trash and its undo, as in Dolphin. A photo and what belongs to it (raw file, film,
  sidecar of the same name) go together. The service sees the change, finds the photos
  again for the albums, and the copy follows.
- **Changing an album** sends the album's version along; if someone was faster, the
  other side refuses, and the program shows the album as it is now. **Undo** puts back
  what the last change took away: the program remembers the entries as they were, and
  sends them again on the condition that the album still is what the change made of it.
- **Turning and cropping** are the same buttons and keys in an album and in a folder,
  and mean two things: in an album, how this album shows the photo; in a folder of the
  own library, the photo's file itself (§8.24). Each can be switched off in the settings.
  The one for files explains itself before the first time, and that is when it is
  switched on. In both, the page with the frame says in a line what the crop is for.
- **Copy** (`Outgoing`) puts photos on the clipboard as files, for folders, e-mails and
  chats, and a single one also as a picture, for documents and picture editors. Photos
  of the own library that no album turns or crops are there already; others come from
  `GET /photos/file` into the program's cache, and are removed after a day.
  `KSystemClipboard` takes them also if another window has come to the front meanwhile.
- **Scrolling while something is dragged** (`DragScroll`): near an edge, the photos and
  the sidebar scroll, the faster the nearer, up to about two heights a second. Qt does
  this only within 16 pixels of the edge, and so slowly that nobody notices.
- **Copying from a card** (`ImportDialog`, `CopyJob`): the program reads size,
  beginning and date of every photo on it, asks the library which it knows, and sends
  the chosen ones, three at a time, so that small files do not wait for each other's
  answers. The card is opened for reading only. The copying is a KDE job, so Plasma
  shows it with its other jobs. If it breaks off, copying again goes on where it was,
  since what arrived is known.
- **An album that changes while it is copied** to the player, because somebody is
  arranging it, is sent once more at once (`Copier::send_one`), instead of being
  counted among the files that could not be copied.
- **A slideshow** on this computer (`Slideshow`) is a window as large as the screen, with
  time, fade, captions and order as set for the library; it keeps the screen on. On the
  TV it is the player's; if photos of it are not there yet, the service copies these
  first, and the program starts the show as soon as the first ones have arrived.
- **In Plasma**: a Solid action (`prmp-photos-copy.desktop`) puts an entry into the
  *Disks & Devices* window for every storage with a file system, as the system's own
  entries do, and a service menu (`prmp-photos-folder.desktop`) one into Dolphin.
  Plasma mounts the card and starts the program with its folder; a program that runs
  already takes that over (`KDBusService`). Solid is also asked for the cards in the
  sidebar, and to let them go.
- **Texts** are English in the source and German in `po/de/`, in the words of the app
  (gettext through KI18n). Which photos are turned or cropped how is worked out in
  `crop.cpp`, by the same rules as in the app and the player; each has tests for them.
- **As a package for Arch Linux** (`desktop/arch/PKGBUILD`), which CachyOS takes too:
  the program, its service and the service's systemd unit.
  Qt 6 and KDE Frameworks 6 keep their binary interfaces stable, so a rolling
  distribution's updates do not break it. A Flatpak or an AppImage would run anywhere,
  but cannot put entries into Plasma's *Disks & Devices* and Dolphin's menu, and
  would bring a second copy of Qt. A release holds pacman's index beside the package
  (`prmp.db`), so it is a repository, and the program is updated with the system.

### 8.23 A library on each computer, and its copy on the player

Several people share a player. Each has a laptop with prmp Photos, and photos come
from phones and cameras. The aims: everyone can order their photos anywhere, also away
from home; new photos arrive with as little effort as possible; the TV shows photos and
albums whether a laptop is on or not.

```
At home     phone ──► player: inbox ──► laptop: library ──► player: copy ──► TV, app
On a trip   phone ──► laptop: library                  (copied once back home)
Anywhere    memory card ──► laptop: library
```

- **Each library has one owner: the person's laptop.** Photos and folders are changed
  there and nowhere else, so two versions of them never have to be reconciled, which is
  what makes syncing hard. The player holds a copy, always there for the TV and the app;
  phones only deliver. (One laptop for each person: a second would be a second owner.)
  Only albums can be changed at both ends, see below: small text files, of which two
  versions can be kept.
- **The library is ordinary folders**, by default the user's folder for pictures. prmp
  Photos, Dolphin, digiKam and others can all order it. Albums are the same small files
  as ever ([`PHOTO-ALBUMS.md`](PHOTO-ALBUMS.md)), in the folder `Albums` of the
  library, so that they move and are backed up with it.
- **`prmp-photosd`, a service on the laptop**, does what must go on without a window:
  it knows the library, takes in new photos and keeps the copy. It is the same code as
  in the player (the crate `prmp-serve`: scans, small pictures, albums, taking files
  in) and speaks the same interface, on this computer only: a port of 127.0.0.1 and a
  token, both written to a file in the user's runtime folder that only the user can
  read. So prmp Photos works with the laptop's library and with the player's by one and
  the same code. systemd starts it with the session.
- **The copy** is compared by path, size and time of change, as rsync does. The laptop
  decides what is to be done, the player does it: files that moved are moved there (size,
  time and fingerprint must agree), files that are gone go, new and changed ones are
  sent with their SHA-256. Album files first, then the photos of an album that is to be
  shown now, then the latest. It runs when something changed and when the player is
  reached again; nothing is kept about the other side that could be wrong.
- **What belongs to the copy**: photos, the raw files and films beside them, and albums.
  Folders can be kept on the laptop only; what was copied of them before is then deleted
  on the player for good, not kept in its trash.
- **On the player** the copies are in `[photos] libraries` (`Libraries/anna/…`), a folder
  of the photo library that prmpd may write to, as it may to the one for uploads. The
  device that made a copy is the only one that may change it, but for its albums. They
  are read from its `Albums` folder and appear beside the player's own ones as
  `anna:Summer 2026`.
- **Albums with photos of several people** are the player's own albums, as they always
  were: every photo it has can be in them. They can be changed at home only.

**Safeguards**, since files are deleted by a program here:

- What goes from the copy, or is replaced by another version, is kept for 30 days in
  `Libraries/.trash/anna/<date>/`.
- If the library's folder is not there, or empty although it was not before (a disk that
  is not mounted), nothing is done at all.
- If more than 20 files and more than a tenth of the copy would go, nothing goes until
  the user has said so: delete them on the player too, or bring them back from there.
- The player writes a file beside its place, compares the hash, and only then gives it
  its name. The copy keeps the time of change of the original.
- A new laptop asks before it takes over a copy that another one made, and can fetch
  the library from it.
- It is a copy, no backup: what is deleted and not missed for 30 days is gone.

**Photos from phones** reach a library in two ways. Neither changes or deletes anything
on the phone, and a photo that comes both ways is there once.

- **At home, by way of the player.** The app sends new photos to the player's folder for
  uploads by itself, as in §8.21. That folder is an inbox: `Uploads/<sender>/…`, a
  sender being a phone (or whoever sends from a computer without a library). Each sender
  belongs to one library, noted beside its copy (`senders` in `.prmp-library.json`); the
  phone's app or prmp Photos says to which. The laptop's service looks into its inbox
  whenever it compares, and every two minutes besides, which is one small request.
- **The laptop decides, the player does it**, as for the copy. For each file of the
  inbox the service asks its own library by fingerprint. If the library does not know
  it, it fetches the file and puts it into the folder for its month. If the library has
  it, the player moves its file from the inbox to the place the photo has in the copy:
  so nothing is sent back, albums find it again, and at no time is it missing on the
  player. If it came once and has been deleted since, it goes to the trash. What is
  to stay on the laptop only is deleted from the inbox.
- **Nothing of the inbox is touched while a question is open** (many files gone, a
  library that is not there): a photo that seems to be deleted might only be out of reach.
- **On a trip, directly.** *From a phone* in prmp Photos shows a QR code: a link
  `prmp://photos` with the laptop's addresses, port, the fingerprint of its certificate
  and a key. The app reads it, asks what the library lacks and sends that. For this the
  service opens a second door, the only one it has to the network (`receive.rs`): TLS with a
  certificate made for the occasion, the key as the token, and only the routes a sender
  needs, none that shows or changes a photo. It closes with the window, or a minute after
  the program has gone. Its port is always 7444, so that a firewall can be told.
- **The app's side of it** (`PhotoHandover`) works without a player and without being
  paired: it is in Settings → App, on the pairing screen, and in the Photos tab. It goes
  only to addresses in a network the phone is part of (`LocalNetwork.way`), over that
  network's own sockets, as Android prefers mobile data to a Wi-Fi without internet, and
  past any proxy. A link that another app opens is asked about first, as anyone can make
  one. If the computer stops answering, the app tries for half a minute, then says so and
  offers to go on. Each photo arrives whole or not at all.
- **Which photos are missing** is asked by fingerprint (`POST /photos/uploads/known`), on
  both ways, and the app keeps the fingerprints it has read. So the player does not
  take a photo again that has come to it with a library's copy.
- **New**: what came in the last 30 days, from cards and phones, latest first. The
  service knows it from the list of files it has taken in, wherever they were moved since.

**Albums of a library are changed on the laptop and in the app.**

- **Who may**: the laptop, and each device whose uploads belong to the library (its
  `senders`). So one statement, "this phone is Anna's", covers both, and a tablet that
  everyone uses belongs to nobody and changes albums for everyone only. The app asks in
  an album of a library, until someone has answered. This keeps people from changing
  others' albums by mistake; it does not stop them, as any paired device may make the
  statement.
- **An album of a library has photos of that library only**, or some that wait for it in
  the inbox; those are found by their fingerprint when they have moved. Otherwise the
  laptop would have albums with photos it does not have.
- **The player keeps what the laptop had.** Before the first change it puts the text of
  the album file as it was into `Libraries/anna/.prmp-changed/<album>.json`. What was
  changed is always told from that text and the file as it is now, never from a list of
  changes that could go astray. As long as the note is there, the player refuses to
  replace or remove the album file, whoever asks: a laptop with an older program can
  destroy nothing.
- **The laptop reconciles.** With each comparison it asks for these albums, and has three
  texts: before, there, here. Changed on one side only: that version counts, also if it
  was deleted. Deleted on one side and changed on the other: the changed one counts.
  Changed on both: the laptop's stays, and the other becomes an album of its own,
  "Summer (phone)", as only a person can say which order of photos is the better one.
  Then it says which text it has seen; if the album has been changed again meanwhile,
  that is the next change. The comparison does not mind where a photo is, as both sides
  move photos.
- It happens after photos have moved and come in, and not while a question is open. prmp
  Photos hears of a change at once and has the laptop's service look; without a window
  the service asks every two minutes.

**Explanations.** The way of a photo has several parts on two or three devices, and
nobody has it in mind from the start. So each program explains it in three depths, in
the reader's words: a drawing of the way (*How prmp Photos Works*, *How photos get
here*), tutorials, and the help pages or DESKTOP.md. A tutorial is one errand in four or
five steps. It stays beside what it speaks of (a panel in prmp Photos, which can point
at the button it means; a bar at the bottom in the app, which leads back), and remembers
its step. It says what to do and lets the user do it; it presses nothing itself.

**Planned**: a phone on a USB cable as a place to copy from, like a memory card.

### 8.24 Turning and cropping a photo for good

A photo taken sideways, or with a finger in its corner, is to be put right once, not in
every album. That changes the photo's file, so it happens only where the photos have
their owner: on the computer, in the own library, at the user's request. The player and
the app never do it; the copy follows as it does for any changed file.

- **Who does it**: the laptop's service (`edit.rs`; `POST /library/change`), with the crate
  `prmp-photos` (`change.rs`) for the files. It has what is needed for that: the readers
  of all formats, the index, the albums.
- **Turning loses nothing.** For JPEG, HEIC and AVIF only the note is changed that says which
  way is up (`Orientation` in Exif, and in XMP if it is there; `irot`): every program heeds
  it, and it takes a few milliseconds. PNG and WebP have no such note that all heed; they
  are written anew without loss.
- **Cropping writes the picture anew.** A JPEG is encoded with the tables of the file
  itself, and from the edge of a block, so that the blocks are the old ones and come out as
  they were but for rounding; it looks the same and has the size it should. HEIC
  and AVIF are decoded by ffmpeg and encoded by `heif-enc` (libheif) in high quality,
  with the depth and colours of the old file. Exif (time, place, camera) and the colour
  profile stay, in a JPEG also XMP and IPTC. Small pictures within the file go, as they
  would show the old one, and so do depth maps, brightness maps for HDR and films inside
  a photo.
- **The old file goes to the trash** of the desktop whenever something is lost, so also
  another program can bring it back. A turned photo needs no copy: turned back, it is the
  same photo.
- **Carefully**: the new file is made beside the old one, read again and measured, and only
  then takes its name, if the old one is still the one that was read. It keeps the old
  one's permissions, the tags and stars that KDE notes beside a file, and its time of
  change but for five seconds: for a photo that does not say when it was taken, that time
  is all there is, and five seconds are enough for the index and the copy to notice.
  Photos in folders or files without the right to write, and animated pictures, stay as
  they are, and prmp Photos says how many and why.
- **Undo** (`POST /library/undo`) brings back content and time of the files, from the trash or by
  turning back, if nobody has changed them since, and the albums as they were. The
  service remembers the last 50 changes while it runs.
- **Albums follow** (`Albums::follow`). An album that has turned the photo for itself goes
  on showing it that way up, as it was turned for a reason; one that has not shows it
  turned as the file is now. A crop of its own is worked out anew to show the same part,
  as far as the photo still has it, and else goes. The entry gets the size and
  fingerprint of the new file. Without this each such photo would be marked as changed
  (§8.21).
- **A changed photo is no new one.** What came in, and is known so that it does not come
  again from the card or the phone, is noted by fingerprint; the service notes beside it
  what the file has become (`became` in `state.db`), so *New* still has it.
- **Two ways, two switches** (*Turning and Cropping* in the settings). For files, prmp Photos
  asks before the first time and explains the difference; only then is it on. Who wants
  their files left alone switches it off, and the buttons are grey in folders.

## 9. Versions

- Player, app and desktop program share one version, `version` in
  `player/Cargo.toml` (Gradle and CMake read it). Each revision raises it a small
  step. CI adds its build number to the app's version name.
- **The interface** has its own version (§4), raised when an app of the version
  before would no longer work.
- **The configuration file** has a format `version`. prmpd migrates an older
  file step by step in memory when it reads it, and says so in the log.
  `prmpd --migrate-config` rewrites the file, keeping its comments and a copy of
  the old one (`prmp.toml.v<N>`); the package does this on an upgrade. It moves
  a setting together with the comment lines right above it, follows a symbolic
  link to the file it points to, and refuses to write a file that would lose a
  setting. What each format changed: HISTORY, last chapter.
- **Other stored data**: §3.3 and §6.

## 10. Where each part lives

A part can be switched off in the configuration (`enabled`); the app then has
no tab and no settings for it.

| Part | Configuration | prmpd and crates | App (`ui/…`) | Design | Help | INSTALL.md |
|---|---|---|---|---|---|---|
| Music | `[music]`, `[audio]`, `[audible]` | `player.rs`, `scan.rs`, `playlists.rs`, `lyrics.rs`; `prmp-media`, `prmp-library`, `prmp-audio` | `library`, `playlists`, `queue`, `nowplaying`, `info`, `lyrics`, `smart` | §2.4, §4.1, §8.1–§8.3 | `music`, `queue`, `playlists`, `lyrics`, `smart-shuffle`, `surround` | Music |
| Films and series | `[video]`, `[mpv]`, `[display]` | `video/`, `player_video.rs` | `videos` | §8.4, §8.5 | `videos`, `videos-series` | Films and series, Video performance |
| Live TV, guide, recordings, teletext | `[live_tv]`, `[recordings]`, `[downloads]` | `tv*.rs`, `*guide*.rs`, `guide_page/`, `recordings.rs`, `teletext.rs`; `prmp-dvb`, `prmp-teletext` | `tv` | §8.6–§8.10 | `tv`, `recordings`, `teletext` | Live TV |
| Internet radio | `[radio]` | `radio.rs`, `player_radio.rs` | `radio` | §8.11 | `radio` | Internet radio |
| Online videos | `[online_video]` | `online.rs`, `mediathek.rs`, `srg.rs`, `reach.rs`, `player_online.rs` | `online` | §8.12 | `online` | Online videos |
| Web pages | `[web]` | `web.rs`, `player_web.rs` | `web` | §8.13 | `web` | Web pages on the TV |
| Information pages | `[info_pages]`, `[downloads]` | `info.rs`, `player_info.rs`; `prmp-info` | `pages` | §8.14 | `info-pages` | Information pages |
| Photos | `[photos]` | `photos.rs`, `player_photos.rs`; `prmp-photos`, `prmp-serve`; `prmp-photosd` | `photos`; `desktop/` | §8.21–§8.24 | `photos`, `photo-libraries` | Photos; DESKTOP.md |
| TV power, CEC, volume | `[cec]`, `[display]`, `[audio]` | `power.rs`, `player_tvpower.rs`, `player_volume.rs`; `prmp-cec`, `prmp-display` | `settings` | §2.2, §2.3, §8.15 | `settings`, `troubleshooting` | Switching the TV off and on, Other TVs |
| Remote controls | `[input]`, `[cec]` | `input.rs`, `keys.rs`, `actions.rs`, `player_keys.rs`, `player_remote.rs`; `prmp-bluetooth` | `settings` | §8.16 | `remote-keys` | A remote control of the player's own |
| Lights, Zigbee | `[lights]` | `lights.rs`, `lights/`; `prmp-lights`, `prmp-zigbee` | `lights`, `widget` | §8.17–§8.19 | `lights`, `lights-…` | Lights |
| Pairing, security | `[network]`, `[security]` | `auth.rs`, `tls.rs`, `netfilter.rs`, `api/`, `sandbox.rs` | `pairing`, `settings` | §5, §8.20 | `pairing` | After installing |

## 11. Open questions

Not confirmed on the hardware yet, or to be judged by someone who sees and
hears it:

- Does waking the TV work after its own automatic standby (§2.2), not only
  after one sent by the player?
- Does the TV go to standby after the idle time instead of showing "no
  signal"? The log line `idle: CEC …` says how it was decided. (HISTORY 0.8.10)
- The surround presets: which work with a soundbar's "standard" mode, and how
  do they compare with its own "surround" mode (§2.4)?
- Lights that follow the music (§8.18), and how smoothly the wake-up light
  rises on real lights at the lowest levels.
- Smart shuffle's scoring (§8.3), with real listening histories.
- Ending a recording takes a second press of the record key (§8.8): a safeguard,
  or in the way after a press by mistake?
- One HDMI signal across videos (§8.5): does the TV still sync anew when the
  channel changes? (HISTORY 0.8.23)
- Photos (§8.21): how smoothly one passes into the next in 4K, and real phones'
  HEIC files (10 bits, HDR), which were tried with made-up ones only.
- Photo libraries on computers (§8.23): how long the first copy of a real collection
  takes over Wi-Fi, a laptop that sleeps in the middle of it, and whether "more than
  a tenth" is the right measure for asking before files go from the copy.
- Photos turned and cropped for good (§8.24), with files from many phones and cameras.
- The ordinary sound before the audio description on every channel (§8.7).
  (HISTORY 0.8.26)

Not built: §5.5, and lyrics on the TV.
