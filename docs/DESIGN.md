# prmp — design document (v0.1, draft)

A minimalist, secure network music player for a Raspberry Pi 5 that drives a
TV + soundbar over HDMI/CEC, plus an extensible Android remote control app.

Status: draft for review. Items marked **[TEST]** depend on the hardware tests
in [`tests/audio-path-test.sh`](tests/audio-path-test.sh); items marked
**[DECIDE]** still need a decision.

---

## 1. Goals and non-goals

**Goals**

- One room, one shared play queue that every client sees and controls.
- Play a local library of tagged `.opus` files (~15 000 files on a USB SSD,
  layout `$LIBRARY/$ARTIST_ALBUM/$FILE`, `cover.jpg` per album folder).
- Browse by tags (artist / album artist / album / release group / genre / year),
  with folders only as a fallback.
- Control TV and soundbar power and volume over HDMI-CEC; show only a black
  screen while playing.
- Optional upmix from stereo to 5.1 (the Q800B's channel layout).
- Strong security by default: TLS always on, authentication always on,
  per-device pairing, accept clients from the local network only.
- Android app (Kotlin, Jetpack Compose) that is easy to extend.
- MIT licence for our own code.

**Non-goals (v1)**

- MPD protocol compatibility.
- Multi-room playback and streaming services.
- Wi-Fi, Chromecast, AirPlay or Bluetooth on the soundbar (ruled out for
  power-saving and security reasons).
- Optical output (ruled out: needs extra hardware, and switching inputs is
  unreliable).
- Remote access from outside the home network. If you ever need it, use a VPN
  (WireGuard/Tailscale) instead of opening a port.

## 2. Reference hardware and audio path

| Role        | Device                                                     |
|-------------|------------------------------------------------------------|
| Player      | Raspberry Pi 5, Alpine Linux aarch64 (kernel 6.18 rpi), Ethernet |
| Library     | USB SSD, mounted read-only for the player                  |
| Display/hub | Samsung QE65S90C (eARC on one HDMI port)                   |
| Speakers    | Samsung HW-Q800B (5.1.2), connected to the TV only, via eARC |
| Client      | Samsung Galaxy S24 (reference), Galaxy Tab S7+ (oldest)    |

### 2.1 Audio path profiles

Audio output and power control form a swappable **output profile** in the
player (`[output] profile = "..."` in the config file).

- **A — `tv-hdmi` (default, works today).** Pi → TV HDMI → eARC → soundbar.
  The TV has to be on and switched to the Pi's input. The Pi shows a black
  screen, and on an OLED black pixels are off, so this uses little power and
  causes no burn-in.
- **B — `soundbar-hdmi` [TEST].** Pi → soundbar HDMI IN, soundbar HDMI OUT →
  TV. Earlier attempts and a third-party report with an S90C failed, probably
  because the TV in standby breaks the HDMI handshake through the passthrough.
  The Pi can rule out one cause: forcing hotplug and loading a fixed EDID (see
  §2.3) keeps its HDMI output alive whatever the sink reports. This takes one
  run of the test script to settle.

Both profiles use the same code. They differ only in which CEC logical
addresses are targeted, the power-on sequence, and the ALSA device.

### 2.2 TV auto-standby (EU 2019/2021)

By default the TV goes to standby 4 h after the last *user* interaction. This
can be accepted, because the player handles it:

- The CEC monitor sees the TV's `<Standby>` broadcast, or a `<Report Power
  Status>` that is no longer "on", while playback is running.
- The configurable reaction (`[cec] on_tv_standby`) is one of `pause`
  (default), `stop`, or `rewake`. With `rewake` the player sends `<Image View
  On>` + `<Active Source>` and resumes. The gap is a few seconds. **[TEST]**
  whether this works and whether the TV accepts it.
- If a *user* switches the TV off (remote control, or `<Standby>` right after a
  `<User Control Pressed>`), the player always pauses. It never fights the
  user.
- The TV's "Auto Power Off" timeout can also be lengthened or disabled in its
  menu, behind an energy warning.

### 2.3 Black screen and stable HDMI audio

- Kernel command line: `video=HDMI-A-1:1920x1080@60D` forces the connector on,
  and `drm.edid_firmware=HDMI-A-1:edid/prmp.bin` loads a fixed EDID captured
  once from the real chain by the test script. With these, ALSA's HDMI audio
  device and its channel map stay available even while the sink is in standby
  or switching inputs.
- The player takes DRM master on `/dev/dri/card*` (Rust `drm` crate), sets a
  1080p mode, and scans out a single black dumb buffer. This removes the
  console, the cursor and any boot messages. Later this surface could show
  "now playing" or a pairing QR code (§5.3), off by default.
- Audio goes directly to ALSA on the vc4hdmi card of the connected port
  (`vc4hdmi0` or `vc4hdmi1`). PipeWire and PulseAudio are not used, for
  bit-exact output and full control of the channel map. The raw `hw:` device of
  vc4-hdmi accepts only `IEC958_SUBFRAME_LE` samples, so `prmp-audio` packs
  IEC 60958 subframes itself (preambles, channel-status block with sample rate
  and channel count, validity/parity bits). This keeps multichannel LPCM and
  bitstream (IEC 61937) output under our control. alsa-lib's `hdmi:` device
  (iec958 plugin) is the fallback.

### 2.4 Multichannel output and upmix

The Pi 5 HDMI output can carry up to 8 channels of LPCM. Whether 5.1 reaches
the Q800B depends on the TV:

- plain ARC carries only stereo PCM or compressed Dolby Digital/DTS;
- **eARC** can carry 5.1/7.1 LPCM. The S90C supports eARC; whether it *passes
  through* multichannel PCM from an HDMI source to eARC (setting *Digital
  Output Audio Format = Pass-Through*, *HDMI-eARC Mode = Auto*) is **[TEST]**.

Fallback if 5.1 LPCM is not passed through: encode the upmixed 5.1 to **Dolby
Digital (AC-3, 640 kbit/s)** and send it as an IEC 61937 bitstream, which every
ARC/eARC chain passes. The AC-3 patents have expired. The encoder would come
from FFmpeg's `libavcodec` (LGPL, dynamically linked) behind a cargo feature.
This step is lossy, so LPCM is preferred.

**Upmixer** (our own Rust DSP, in the `prmp-dsp` crate):

- `stereo` (default): passthrough, no processing.
- `upmix-5.1`: a frequency-domain (STFT) upmixer:
  - centre extraction from the correlated L/R component (adjustable *width*);
  - front L/R keep the residual;
  - surrounds take the decorrelated/ambient component, with a 10–20 ms delay
    and an all-pass decorrelator (adjustable *surround level*);
  - LFE: 2nd-order low-pass at 80–120 Hz from the mono sum, −10 dB.
- Optional later "effects" (room/reverb presets) use the same DSP chain.
- Presets can be switched from the app at run time, without interrupting
  playback.

## 3. Player architecture (Rust)

```
                ┌───────────────────── prmpd ─────────────────────┐
  HTTPS/WSS ───▶│ api (axum + rustls) ── auth ── netfilter guard  │
                │      │                                           │
                │      ▼                                           │
                │  core: queue, playlists, favorites, state, events│
                │      │                 │              │          │
                │  library (SQLite)   player engine    cec         │
                │  scanner+inotify    decode→DSP→ALSA  /dev/cec0   │
                │  covers/thumbnails  gapless, R128    power, vol  │
                │                     display (DRM black)          │
                └──────────────────────────────────────────────────┘
```

Cargo workspace `player/` with crates:

| Crate          | Responsibility |
|----------------|----------------|
| `prmpd`        | Binary: config, service wiring, self-sandboxing (Landlock/seccomp) |
| `prmp-api`     | HTTP/WebSocket API, TLS, auth, pairing, rate limits |
| `prmp-core`    | Queue, playlists, favourites, persistent state, event bus |
| `prmp-library` | Scanner, tag parsing, SQLite index, covers |
| `prmp-audio`   | Ogg/Opus decoding, gapless, ReplayGain/R128, ALSA output |
| `prmp-dsp`     | Upmix, resampling (only if ever needed), filters |
| `prmp-cec`     | Linux CEC ioctl wrapper, power/volume state machine |
| `prmp-display` | DRM black screen |
| `prmpctl`      | Local admin CLI (pairing, revocation, rescan, status) |

### 3.1 Key dependencies and licences

| Purpose | Crate / library | Licence |
|---------|-----------------|---------|
| Async runtime, HTTP | `tokio`, `axum`, `tower` | MIT |
| TLS | `rustls`, `rcgen` (self-signed cert) | Apache-2.0/MIT/ISC |
| DB | `rusqlite` (bundled SQLite) | MIT / public domain |
| Ogg demux | `ogg` | BSD-3 |
| Opus decode | `libopus` via `opus`/`audiopus` | BSD-3 |
| Audio out | `alsa` (alsa-lib, dynamically linked) | MIT / LGPL-2.1 |
| CEC | **Linux kernel CEC API directly** (`ioctl`s via `nix`) | — |
| DRM | `drm` | MIT |
| Images | `image` (thumbnails) | MIT/Apache-2.0 |
| Passwords/tokens | `argon2`, `ring`/`rand` | MIT/Apache-2.0/ISC |

We do **not** use libcec, because it is GPL-2.0 and would pull the binary under
the GPL. The kernel CEC framework (`/dev/cec0`, `/dev/cec1` on the Pi 5) does
everything we need. Everything above is MIT-compatible.

### 3.2 Library

- An SQLite index stored in `/var/lib/prmp/` (on the SD card or the SSD,
  configurable). The first scan of 15 000 files reads only the Ogg headers and
  comment packets (a few KB per file), so it is fast even on USB.
  - Rescans are incremental, by (path, size, mtime). `inotify` picks up
    changes while running.
- Tags read from the Opus `OpusTags` Vorbis comments: `TITLE`, `ARTIST`,
  `ARTISTS`, `ALBUM`, `ALBUMARTIST`, `TRACKNUMBER`/`TRACKTOTAL`,
  `DISCNUMBER`/`DISCTOTAL`, `DATE`/`ORIGINALDATE`, `GENRE`,
  `MUSICBRAINZ_ALBUMID` (release), `MUSICBRAINZ_RELEASEGROUPID`,
  `MUSICBRAINZ_TRACKID` (recording), `MUSICBRAINZ_RELEASETRACKID`,
  `MUSICBRAINZ_ARTISTID`/`ALBUMARTISTID`, `R128_TRACK_GAIN`,
  `R128_ALBUM_GAIN`, and `METADATA_BLOCK_PICTURE` (embedded cover).
  Unknown tags are kept in a key/value table, so the app can show them later.
- **Your tags don't need to change.** The Picard/MPD names are the de-facto
  standard; only their meaning is unintuitive (`MUSICBRAINZ_TRACKID` holds the
  *recording* ID). The API exposes them under clear names: `recording_mbid`,
  `release_track_mbid`, `release_mbid`, `release_group_mbid`.
- Browse hierarchy: Album artists → Release groups → Releases (editions) →
  Tracks (by disc/track). There are also flat views (Artists, Albums, Genres,
  Years, Recently added) and full-text search (SQLite FTS5) over
  title/artist/album.
- Covers: `cover.jpg` from the album folder, else the embedded picture.
  The Pi generates thumbnails (e.g. 256 px and 768 px WebP/JPEG) and caches
  them, and serves them with strong `ETag`s for app-side caching.

### 3.3 Playback engine

- Decode thread → lock-free ring buffer → ALSA writer thread, at 48 kHz (Opus's
  native rate, no resampling) and S32/S16 depending on the sink.
- **Gapless**: honour the Opus pre-skip and end trimming via granule
  positions; the next track is pre-opened and pre-decoded before the end.
- **Loudness**: R128 gain (Q7.8 dB, relative to −23 LUFS), album mode by
  default, track mode in shuffle; configurable target (e.g. −18 LUFS)
  and a true-peak limiter. Volume in software is used only for normalisation.
  The user's volume is the soundbar's, set over CEC.
- Queue: insert/move/remove, shuffle (a shuffled order kept separately, so
  "unshuffle" restores the original), repeat off/all/one, seek, "play next".
- State (queue, position, settings) is persisted, so playback can be resumed
  after a reboot.

### 3.4 CEC power and volume

State machine per device (TV = logical address 0, audio system = 5):

- **On play request**: if the TV is in standby → `<Image View On>`, wait for
  power "on", then `<Active Source>`. If the TV is on *with another active
  source* → refuse with error `tv_in_use`; the app shows "TV in use" with an
  **override** button, which retries with `force=true`.
- Remember which devices *prmp* switched on (`owned_power`).
- **Idle timeout** (default 10 min after stop or pause): send `<Standby>`
  only to the devices in `owned_power`, and only if the Pi is still the active
  source.
- **Volume**: `<User Control Pressed>` Volume Up/Down/Mute to the audio
  system (5) when the soundbar answers, otherwise to the TV (0). Read the
  level with `<Give Audio Status>` → `<Report Audio Status>` (0–100 + mute)
  and push it to the clients as an event.
- Watch other devices' `<Active Source>`, `<Standby>` and `<Routing Change>`
  messages and pause when the user switches away.

## 4. Network API

- **Transport**: HTTPS only (TLS 1.3, rustls), default port `7443`. One
  WebSocket at `/api/v1/events` for live status (state, queue version,
  position, volume, library-scan progress).
- **Versioned**: `/api/v1/...`; JSON; all list endpoints are paginated
  (cursor-based); the queue and playlists carry a version number, so writes
  use optimistic concurrency (`If-Match`).
- Main resources (sketch):

| Method & path | Purpose |
|---|---|
| `GET /api/v1/status` | Player state, current track, position, volume, power |
| `POST /api/v1/player/{play,pause,stop,next,previous,seek}` | Transport |
| `PUT /api/v1/player/options` | shuffle/repeat/replaygain/upmix preset |
| `POST /api/v1/volume/{up,down,mute}` | CEC volume |
| `GET/POST/PATCH/DELETE /api/v1/queue[...]` | Queue editing |
| `GET /api/v1/library/{artists,albums,release-groups,tracks,genres}` | Browse |
| `GET /api/v1/library/search?q=` | Search |
| `GET /api/v1/covers/{id}?size=256` | Cover art |
| `GET/POST/PUT/DELETE /api/v1/playlists[...]` | Playlists; M3U8 import/export |
| `GET/PUT/DELETE /api/v1/favorites/{kind}/{id}` | Favourites |
| `POST /api/v1/pair`, `GET/DELETE /api/v1/devices[...]` | Pairing, device admin |

- An OpenAPI spec (`docs/api/openapi.yaml`) is the source of truth. The Kotlin
  client models are generated from it, so the app and the player can't drift
  apart.
- **Discovery**: optional mDNS `_prmp._tcp`, advertising only the port and the
  certificate fingerprint prefix, no other information.

### 4.1 Favourites and playlists

- Track favourites are keyed by `recording_mbid`, so they apply on every
  release that contains the song. Album favourites are keyed by
  `release_group_mbid`, with an optional pin to a specific `release_mbid`.
  Artist favourites use the artist MBID.
- Files without MBIDs fall back to the library-relative path.
- Playlist entries store `{recording_mbid, release_track_mbid, path}`.
  Resolution prefers the release track, then the recording (best release
  match), then the path. Playlists therefore survive renames and re-encodes.
- All of this lives on the Pi, shared by all clients. M3U8 import/export uses
  paths; MBIDs go in `#EXT-X-PRMP` comment lines.

## 5. Security model

### 5.1 Threats considered

Other devices on the home Wi-Fi (guests, IoT), anything on the internet,
eavesdropping on the LAN, a stolen or lost phone, and bugs in the parsers
(malformed tags or images).

### 5.2 Network restriction (defence in depth)

1. Bind only to the configured home interface (`eth0` or `wlan0`), never
   `0.0.0.0` by default.
2. Accept TCP connections only from **directly connected prefixes** of that
   interface, read live from netlink: e.g. `192.168.x.0/24`, the IPv6 ULA/GUA
   /64 announced by the router, and link-local addresses. Everything else is
   closed before TLS. Extra CIDRs can be allowed in the config.
3. An optional nftables snippet (`deploy/nftables-prmp.conf`) enforces the
   same rule in the kernel.
4. No UPnP or NAT-PMP, ever.

### 5.3 TLS and pairing (authentication is always on)

- At first start, `prmpd` creates an ECDSA P-256 key and a self-signed
  certificate (`rcgen`), stored with mode 0600 in `/var/lib/prmp/tls/`.
- **Pairing**: an admin runs `prmpctl pair` over SSH (optionally the pairing
  screen can also be shown on the TV, §2.3). This shows a QR code plus a short
  code, and is valid for 5 minutes, for one device. The QR code holds
  `prmp://pair?h=<host>&p=<port>&fp=<sha256 of cert>&s=<128-bit secret>`.
  - The app connects with **certificate pinning** to `fp`, so there is no
    trust-on-first-use. It then `POST /pair` the secret plus a device name.
  - The server returns a random 256-bit **device token**. The server stores
    only its hash (SHA-256; the token has high entropy) plus the name, creation
    time and last use.
  - Without a camera: type in the host and a 10-character code (which encodes
    the secret), then confirm the fingerprint shown as words on both sides.
- Requests carry `Authorization: Bearer <token>`; tokens are stored in the
  Android Keystore (encrypted DataStore).
- `prmpctl devices list|revoke`, and `DELETE /devices/{id}` from any paired
  device with the `admin` role. The first device is admin; later ones are
  `control` by default.
- An optional shared password can be set as an extra factor for pairing (as in
  your original request), hashed with Argon2id.
- Rate limiting: pairing has 5 attempts per 5 minutes, after which it locks
  until `prmpctl pair` is run again. Unauthenticated requests are cheap to
  reject and limited per IP.

### 5.4 Hardening the service

- A dedicated `prmp` user, in the groups `audio`, `video` (DRM, CEC) and
  `render`.
- Alpine uses OpenRC, not systemd. The OpenRC service runs `prmpd` as the
  unprivileged user (`command_user`, no capabilities). The process itself drops
  further privileges at start-up: Landlock (read-only on the library, read-write
  only on `/var/lib/prmp`, device access only to `/dev/snd/*`, `/dev/cec*`,
  `/dev/dri/*`), a seccomp syscall allow-list, and `PR_SET_NO_NEW_PRIVS`. This
  works the same under any init system. A systemd unit with the equivalent
  sandboxing options can be shipped for other distributions.
- The library is mounted read-only (`ro,nosuid,nodev,noexec`).
- Parsers are written in Rust; image decoding runs with size and pixel limits.
  The tag and Ogg parsers get `cargo fuzz` targets.
- `cargo audit` and `cargo deny` (licences and advisories) run in CI.

## 6. Android app

- **Kotlin, Jetpack Compose, Material 3**. `minSdk 29` (Android 10, the
  version the Galaxy Tab S7+ shipped with, so it works even without updates),
  `targetSdk` the latest.
- All UI strings in `strings.xml` from day one, so the app can be localised
  later.
- Architecture: single activity, modules
  - `:core:api` — generated OpenAPI client (Ktor or OkHttp + kotlinx.serialization)
    with certificate pinning, WebSocket events;
  - `:core:data` — repositories, Room cache for library pages and covers;
  - `:core:media` — **Media3 `SimpleBasePlayer`** that mirrors the remote
    player in a `MediaSessionService`. This gives the notification and
    lock-screen controls, and with `DeviceInfo.PLAYBACK_TYPE_REMOTE` the
    phone's hardware volume buttons map to CEC volume;
  - `:feature:nowplaying`, `:feature:library`, `:feature:queue`,
    `:feature:playlists`, `:feature:favorites`, `:feature:settings`
    (servers, pairing via CameraX + ML Kit barcode, devices).
- Tablet layout: list-detail panes (adaptive Compose layouts), for the Tab S7+
  and foldables.
- **Online metadata (optional, off by default)**: MusicBrainz and the Cover Art
  Archive, queried *from the app*, never from the Pi, with an on-device cache
  (HTTP cache + Room). It respects MusicBrainz's 1 request/s limit and uses a
  proper User-Agent.
- Extension points: new screens are new feature modules; new server
  capabilities are advertised in `GET /api/v1/status` → `capabilities[]`, so
  the app can hide features an older player doesn't support.

## 7. Repository layout and workflow

```
prmp/
├── player/          Rust workspace (prmpd, prmpctl, crates)
├── android/         Gradle project
├── docs/            DESIGN.md, api/openapi.yaml, tests/, ADRs
├── deploy/          OpenRC service (+ systemd unit), nftables snippet, EDID, config example
├── .github/workflows/  CI: Rust (fmt, clippy, test, audit, deny, aarch64 cross build),
│                       Android (lint, unit tests, assembleDebug)
└── LICENSE          MIT
```

- **[DECIDE]** "Same workflow as OpenScenicRide": this session can't read that
  repository yet. Once GitHub access works, its conventions (branching, CI,
  release process) will be mirrored here.
- Releases: `.deb` for arm64 (cargo-deb) plus a signed APK attached to GitHub
  releases.

## 8. Milestones

1. **M0 – hardware tests**: run `docs/tests/audio-path-test.sh`; decide on B
   and on 5.1 LPCM vs AC-3; capture the EDID.
2. **M1 – headless player**: library scan, play from the queue, gapless, R128,
   ALSA stereo, black screen, CEC power on/off, API + pairing, `prmpctl`.
3. **M2 – app MVP**: pairing, now playing, library browse/search, queue,
   media notification, volume keys.
4. **M3 – playlists and favourites** (server and app), M3U8 import/export.
5. **M4 – upmix 5.1** (+ AC-3 fallback if needed), TV-standby handling.
6. **M5 – polish**: optional online metadata, tablet layouts, localisation
   scaffolding, releases.

## 9. Open questions

- Results of the M0 tests (B passthrough, multichannel over eARC, CEC
  re-wake after auto-standby).
- OpenScenicRide workflow details (see §7).
