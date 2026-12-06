# prmp for Android

Remote control for the prmp player: pairing by QR code, now playing,
library (albums, artists, search), queue, settings. The media notification,
lock screen and the hardware volume keys control the player too (volume goes
to the TV/soundbar via HDMI-CEC). Android 10 or newer.

## Installing

Every successful build of `main` publishes the app on the
[“Latest build” release](https://github.com/hofheinz/prmp/releases/tag/latest):

    https://github.com/hofheinz/prmp/releases/download/latest/prmp-android.apk

Open that link on the tablet or phone, allow installing from the browser when
Android asks, and install. Updates install the same way, over the old version,
as long as the APK is signed with the same key (see below).

Then on the player run `doas prmpctl pair` and tap **Scan QR code** in the
app. (The code scanner comes from Google Play services. Without them, use
**Enter the code manually** and compare the fingerprint the app shows with
the one `prmpctl` prints.)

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
