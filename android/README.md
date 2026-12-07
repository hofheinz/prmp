# prmp for Android

Remote control for the prmp player: pairing by QR code, now playing,
library (albums, artists, playlists, favourites, search), queue, track info
with MusicBrainz links, settings. The media notification,
lock screen and the hardware volume keys control the player too (volume goes
to the TV/soundbar via HDMI-CEC). Android 10 or newer.

## Installing

Every successful build of `main` publishes the app on the
[latest release](https://github.com/hofheinz/prmp/releases/latest) (one per version, tagged `vX.Y.Z`):

    https://github.com/hofheinz/prmp/releases/latest/download/prmp-android.apk

Open that link on the tablet or phone, allow installing from the browser when
Android asks, and install. Updates install the same way, over the old version,
as long as the APK is signed with the same key (see below).

Then on the player run `doas prmpctl pair` and tap **Scan QR code** in the
app. (The code scanner comes from Google Play services. Without them, use
**Enter the code manually** and compare the fingerprint the app shows with
the one `prmpctl` prints.)

## Using it

- **Tapping a track** plays the album (or list) from there; *Settings →
  Behaviour* can change that to "play now", "play next", "add to queue",
  "show the menu" or "show info". Every track's ⋮ menu has all of these,
  plus *Add to playlist…*, favourites, info, album and artist. Long-press an
  album cover for its menu.
- **Long press** (*Settings → Behaviour*): on tracks and albums in the
  library it opens the menu by default, or plays, queues, adds to a
  playlist, favourites or shows info. In the queue and playlists a long
  press drags the entry by default; choose another action, and a drag
  handle (≡) appears at the end of each entry instead.
- **Queue and playlists**: swipe an entry right or left (configurable:
  remove, play now, play next, move to the end, favourite, info);
  long-press and drag to reorder. The queue's top bar saves it as a playlist.
- **Playlists** live on the player and are shared by all devices; import
  and export M3U8 files from the Playlists tab and a playlist's menu.
- **Now playing**: the ⚙ button (or *Settings → Behaviour*) chooses and
  orders its buttons and shows more details (track number, queue position,
  next track).
- **Sound** (*Settings → Sound*, stored on the player): 5.1 surround
  (stereo upmixed for the soundbar, see *Surround sound* below), which can
  be changed while music plays; loudness normalisation; and what
  happens when the TV switches off during playback (pause, stop, or wake it
  again after its automatic standby).
- **MusicBrainz**: *Settings → Behaviour → MusicBrainz in the app* (off by
  default) opens the MusicBrainz links of track info, albums and artists in
  a small browser inside the app: discographies, releases and track lists,
  recordings, works, tags and links, with "In your library" shortcuts. The
  tablet then talks to musicbrainz.org directly; the player stays offline.
  When it is off, the links open musicbrainz.org in the web browser.
- **Lyrics**: from a track's menu, track info or the Now-playing button.
  Lyrics in the music files (a lyrics tag, or an `.lrc` file next to the
  track) are shown right away. *Settings → Behaviour → Lyrics from LRCLIB*
  (off by default) looks up missing ones on lrclib.net when you open them.
  Results are cached on the device and on the player, so each track is
  looked up only once. Time-synced lyrics follow the music; tap a line to
  jump there.
- **Smart shuffle** (prototype): *Queue → ✨* (or *Settings → Smart
  shuffle*) fills the queue with tracks weighted by what you listened to:
  tracks, albums, artists, genres and decades you finish are preferred,
  skipped ones avoided, recently played ones held back. "Adventurousness"
  evens the chances out; "Keep the queue going" adds ten tracks when two
  are left. Each pick shows why it was chosen, *Preferences* shows what
  the app has learned (and how the score is computed), and track info
  shows a track's current score. The listening history stays on this
  device (never sent to the player); *History* can export it as JSON or
  CSV, switch recording off, or delete it.
- **Surround sound**: *Settings → Sound → Surround sound* chooses an upmix
  preset (natural, direct, small room, wide stage, concert hall, cathedral,
  vocal, all speakers, night) and fine-tunes it with sliders for the centre,
  front width, surrounds, a synthetic room and the subwoofer; changes are
  heard while dragging and saved as "Custom". A speaker test plays noise on
  each speaker in turn. Put the soundbar in its "Standard" sound mode for
  the upmix to be heard as intended.
- **Interface size**: *Settings → Behaviour → Interface size* (automatic:
  larger on tablets).
- **Tablets**: in landscape the queue stays visible beside the other
  screens (*Settings → Behaviour* can turn this off), and albums show the
  cover beside the track list.
- **Languages**: English and German, following the system language; on
  Android 13+ it can also be set for the app alone (*System settings →
  Apps → prmp → Language*).
- **Pairing**: the QR scanner is part of the app (it asks for camera
  access once). If the player cannot be reached, the message now names
  the reason (timeout, refused, blocked); on Android 17 and later, prmp
  needs the *local network* ("Nearby devices") permission, which it asks
  for.
- If the app crashed, it shows the error report on the next start, which you
  can share.

## Release signing key (one-time setup)

Android only installs an update over an existing app if both are signed with
the same key. CI signs with the key stored in the repository's Actions
secrets; without it, every build gets a throwaway key and you have to
uninstall before updating.

Create a key once, on any machine with OpenSSL (for example the Pi):

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout prmp-key.pem -out prmp-cert.pem -days 10000 -subj "/CN=prmp"
openssl pkcs12 -export -inkey prmp-key.pem -in prmp-cert.pem -name prmp \
  -out prmp-release.p12            # asks for a password
base64 -w0 prmp-release.p12 > prmp-release.p12.b64
```

In the GitHub repository go to *Settings → Secrets and variables → Actions*
and add these repository secrets:

| Secret | Value |
|--------|-------|
| `ANDROID_KEYSTORE_BASE64` | contents of `prmp-release.p12.b64` |
| `ANDROID_KEYSTORE_PASSWORD` | the password you chose |
| `ANDROID_KEY_ALIAS` | `prmp` |
| `ANDROID_KEY_PASSWORD` | optional: only for a keystore made with `keytool` whose key has a different password |

CI checks the key before building. If a secret is wrong, the job stops
with a message that names it (the values are never printed). To check the
file and password locally: `keytool -list -keystore prmp-release.p12`.

Keep `prmp-release.p12` and its password somewhere safe (a password
manager), then delete the `.pem` and `.b64` files. If the key is lost, the
app has to be uninstalled once and installed with a new key.

## Building locally

Needs JDK 17+ and the Android SDK (platform 37.2):

```sh
cd android
./gradlew :app:testDebugUnitTest :app:assembleDebug
```

`app/src/test/.../LiveServerTest.kt` runs the API client against a real
player when `PRMP_E2E_URI` holds a pairing link (see `ci/`).

## Structure

One Gradle module, `app`, in packages:

- `api` — models, HTTP client (OkHttp) with certificate pinning
  (`PinnedTls.kt`: the player's self-signed certificate is trusted only if
  its SHA-256 matches the fingerprint from pairing).
- `data` — paired server (token encrypted with an Android Keystore key, no
  backups), `PlayerRepository`: WebSocket events, status, queue, commands.
- `media` — Media3 `SimpleBasePlayer` mirroring the remote player in a
  `MediaSessionService` (notification, lock screen, remote volume).
- `ui` — Jetpack Compose screens; adaptive navigation (bar on phones, rail
  on tablets). All text is in `res/values/strings.xml` for translation.
