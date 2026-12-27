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
  music lights.
- **Settings**.

On Android's home screen it offers a widget for the lights and shortcuts
to any of its screens.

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
the app. The scanner asks for camera access once. Without a camera, use
**Enter the code manually** and check that the
fingerprint the app shows matches the one `prmpctl` prints.

## Using it

Every screen has help; the pages are also readable here:
[music](app/src/main/assets/help/en/music.md),
[queue](app/src/main/assets/help/en/queue.md),
[playlists](app/src/main/assets/help/en/playlists.md),
[lyrics](app/src/main/assets/help/en/lyrics.md),
[smart shuffle](app/src/main/assets/help/en/smart-shuffle.md),
[surround sound](app/src/main/assets/help/en/surround.md),
[radio](app/src/main/assets/help/en/radio.md),
[films](app/src/main/assets/help/en/videos.md),
[live TV](app/src/main/assets/help/en/tv.md),
[online videos](app/src/main/assets/help/en/online.md),
[web pages](app/src/main/assets/help/en/web.md),
[lights](app/src/main/assets/help/en/lights.md),
[settings](app/src/main/assets/help/en/settings.md) and
[troubleshooting](app/src/main/assets/help/en/troubleshooting.md).

What the app does by itself, apart from the player:

- It connects to the paired player only. **MusicBrainz in the app** and
  **Lyrics from LRCLIB** (both off by default, in **Settings → Music &
  sound**) let it ask musicbrainz.org and lrclib.net directly.
- The listening history for smart shuffle stays on the device. It can be
  exported, switched off and deleted in the app.
- If the app crashed or did not respond, it shows a report at the next
  start. The report stays on the device unless you share it.
- On Android 17 and later it needs the permission for the local network
  ("Nearby devices"), which it asks for.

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

One Gradle module, `app`. Its packages, the parts the screens are made of,
and what the app stores (with the format versions) are described in
[docs/DESIGN.md §6](../docs/DESIGN.md#6-the-android-app); how its screens
behave, in [docs/STYLE.md](../docs/STYLE.md). All text is in
`res/values/strings.xml` (German: `res/values-de/`), and the help pages in
`assets/help/` (`en`, `de`).
