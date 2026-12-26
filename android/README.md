# prmp for Android

The remote control for the prmp player, for phones and tablets with
Android 10 or newer. It pairs with the player by QR code and has a tab
for each part the player offers:

- **Now playing**: what plays on the player, with its controls.
- **Music**: albums, artists, playlists, favourites, search and the
  queue; track info, lyrics, smart shuffle and an optional MusicBrainz
  browser.
- **Radio**: internet radio stations, with search and favourites.
- **Films**: films and series from the player's video library, with
  their details and episodes.
- **Live TV**: the channels, the TV guide and recordings.
- **Online videos**: YouTube and other sites, with favourites and
  playlists.
- **Web**: web pages on the TV, with this device as a touchpad and
  keyboard.
- **Lights**: Zigbee lights with rooms, scenes and atmospheres, and
  music lights; also a home-screen widget.
- **Settings**.

Every screen has help (the **?** button). The app is in English and
German. The media notification, the lock screen and the hardware volume
keys control the player too.

## Installing

Every successful build of `main` publishes the app on the
[latest release](https://github.com/hofheinz/prmp/releases/latest) (one
per version, tagged `vX.Y.Z`):

    https://github.com/hofheinz/prmp/releases/latest/download/prmp-android.apk

Open that link on the phone or tablet, allow installing from the browser
when Android asks, and install. Updates install the same way, over the
old version, as long as the APK is signed with the same key (see below).

Then run `doas prmpctl pair` on the player and tap **Scan QR code** in
the app. The scanner is part of the app and asks for camera access once.
Without a camera, use **Enter the code manually** and check that the
fingerprint the app shows matches the one `prmpctl` prints.

## Using it

This section covers the music features and the app as a whole. The help
in the app explains every screen, including films, live TV, radio,
online videos, web pages and lights.

- **Tapping a track** plays the album (or list) from there.
  **Settings → App → Tapping a track** can change that to play the
  track now, play it next, add it to the queue, show the menu or show
  its info. Every track's ⋮ menu has all of these, plus
  **Add to playlist…**, favourites, info, album and artist. Long-press an
  album cover for its menu.
- **Long press** (**Settings → App**): on tracks and albums in the
  library, a long press opens the menu by default. It can also play,
  queue, add to a playlist, add to favourites or show info. In the queue
  and playlists, a long press drags the entry by default. If you choose
  another action, a drag handle (≡) appears at the end of each entry
  instead.
- **Queue and playlists**: swipe an entry right or left. What a swipe
  does can be set: remove, play now, play next, move to the end,
  favourite or info. Long-press and drag to reorder. The queue's top bar
  saves the queue as a playlist.
- **Playlists** live on the player and are shared by all devices. Import
  and export M3U8 files from the Playlists tab in Music and from a
  playlist's menu.
- **Now playing**: the sliders button (or
  **Settings → App → “Now playing” screen**) chooses and orders its
  buttons and shows more details (track number, queue position, next
  track).
- **Sound** (**Settings → Music & sound**, stored on the player): 5.1 surround
  (stereo upmixed for the soundbar, see **Surround sound** below), which
  can be changed while music plays, and loudness normalisation.
- **The TV switching off and on** (**Settings → TV & video**, stored on the
  player): **When the TV switches off during a film or music** chooses
  *Pause*, *Stop* or waking the TV again after its automatic standby.
  **When the TV comes back on** chooses what starts then.
- **Volume keys** (**Settings → App → Volume keys**): the hardware
  volume keys change the output device's volume (like the volume
  buttons in Now playing; usually the TV or soundbar over HDMI-CEC), the
  player's own volume, or this device's. With **Also outside the app**, they also work with the
  screen locked or another app in front, while something plays.
- **MusicBrainz**: **Settings → Music & sound → MusicBrainz in the app** (off by
  default) opens the MusicBrainz links of track info, albums and artists
  in a small browser inside the app: discographies, releases and track
  lists, recordings, works, tags and links, with
  **In your music library** shortcuts. This device then contacts
  musicbrainz.org directly; the player stays offline. When the setting is
  off, the links open musicbrainz.org in the web browser.
- **Lyrics**: from a track's menu, track info or the lyrics button in Now
  playing. Lyrics in the music files (a lyrics tag, or an `.lrc` file
  next to the track) are shown at once.
  **Settings → Music & sound → Lyrics from LRCLIB** (off by default) looks up
  missing ones on lrclib.net when you open them. Results are kept on this
  device and on the player, so each track is looked up only once.
  Time-synced lyrics follow the music; tap a line to jump there.
- **Smart shuffle**: the ✨ button in the queue (or
  **Settings → Music & sound → Preferences and listening history**) fills the queue
  with tracks weighted by what you listened to. Tracks, albums, artists,
  genres and decades you finish are preferred, skipped ones are avoided,
  and recently played ones are held back. **Adventurousness** evens the
  chances out; **Keep the queue going** adds ten tracks when two are
  left. Each pick shows why it was chosen. **Preferences** shows what the
  app has learned (and how the score is computed), and track info shows a
  track's current score. The listening history stays on this device and
  is never sent to the player. **History** can export it as JSON or CSV,
  switch recording off, or delete it.
- **Surround sound**: **Settings → Music & sound → Surround sound** chooses an
  upmix preset (*Natural*, *Direct*, *Small room*, *Wide stage*,
  *Concert hall*, *Cathedral*, *Vocal*, *All speakers*, *Night*) and
  fine-tunes it with sliders for the centre, front width, surrounds, a
  synthetic room and the subwoofer. Changes are heard while you drag and
  are saved as *Custom*. A speaker test plays noise on each speaker in
  turn. Put the soundbar in its "Standard" sound mode to hear the upmix
  as intended.
- **Interface size**: **Settings → App → Interface size**
  (*Automatic*: larger on tablets).
- **Tablets**: in landscape, the queue stays visible beside the other
  screens (**Settings → App → Queue beside other screens** turns
  this off), and albums show the cover beside the track list.
- **Languages**: English and German, following the system language. On
  Android 13 and later, the language can also be set for the app alone
  (**System settings → Apps → prmp → Language**).
- **Pairing**: if the player cannot be reached, the message names the
  reason (timeout, refused, blocked). On Android 17 and later, prmp needs
  the local network permission ("Nearby devices"), which it asks for.
- **Crash reports**: if the app crashed, it shows the error report at
  the next start; if it did not respond for 5 seconds or more, a report
  of what it was doing. The report stays on this device unless you share it.

## Release signing key (one-time setup)

Android installs an update over an existing app only if both are signed
with the same key. CI signs with the key stored in the repository's
Actions secrets. Without it, every build gets a throwaway key, and you
have to uninstall the app before updating.

Create a key once, on any machine with OpenSSL (for example the Pi):

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout prmp-key.pem -out prmp-cert.pem -days 10000 -subj "/CN=prmp"
openssl pkcs12 -export -inkey prmp-key.pem -in prmp-cert.pem -name prmp \
  -out prmp-release.p12            # asks for a password
base64 -w0 prmp-release.p12 > prmp-release.p12.b64
```

In the GitHub repository, go to
**Settings → Secrets and variables → Actions** and add these repository
secrets:

| Secret | Value |
|--------|-------|
| `ANDROID_KEYSTORE_BASE64` | contents of `prmp-release.p12.b64` |
| `ANDROID_KEYSTORE_PASSWORD` | the password you chose |
| `ANDROID_KEY_ALIAS` | `prmp` |
| `ANDROID_KEY_PASSWORD` | optional: only for a keystore made with `keytool` whose key has a different password |

CI checks the key before building. If a secret is wrong, the job stops
with a message that names it (the values are never printed). To check the
file and password locally, run `keytool -list -keystore prmp-release.p12`.

Keep `prmp-release.p12` and its password somewhere safe (a password
manager), then delete the `.pem` and `.b64` files. If the key is lost,
the app has to be uninstalled once and installed with a new key.

## Building locally

You need JDK 17 or newer and the Android SDK (platform 37.2):

```sh
cd android
./gradlew :app:testDebugUnitTest :app:assembleDebug
```

`app/src/test/.../LiveServerTest.kt` runs the API client against a real
player when `PRMP_E2E_URI` holds a pairing link (see [`ci/`](../ci)).

## Structure

One Gradle module, `app`, in packages:

- `api`: models, and the HTTP client (OkHttp) with certificate pinning
  (`PinnedTls.kt`: the player's self-signed certificate is trusted only
  if its SHA-256 matches the fingerprint from pairing).
- `data`: the paired players (`ServerStore`: their tokens encrypted with
  an Android Keystore key, no backups; one of them active) and
  `PlayerRepository`: WebSocket events, status, queue, commands for the
  active player.
- `media`: a Media3 `SimpleBasePlayer` that mirrors the remote player in
  a `MediaSessionService` (notification, lock screen, remote volume).
- `smart`: smart shuffle and the listening history, kept only on this
  device.
- `widget`: the Lights home-screen widget.
- `ui`: the Jetpack Compose screens, with adaptive navigation (a bar on
  phones, a rail on tablets), and the help viewer. All text is in
  `res/values/strings.xml` (German: `res/values-de/`) and the help pages
  in `assets/help/` (`en`, `de`), for translation.

A table of the packages, and of what the app stores with its format
versions, is in [docs/DESIGN.md §6](../docs/DESIGN.md#6-android-app).
