# prmp — handover

Start here to pick the project up. This file says how the work is done:
building, testing, releasing, the conventions every revision follows, and
where things stand. *What* is built and *why* is in
[`DESIGN.md`](DESIGN.md); the network API in [`API.md`](API.md); the tone
of all texts in [`STYLE.md`](STYLE.md); installing and configuring the
player in [`../deploy/INSTALL.md`](../deploy/INSTALL.md); the app in
[`../android/README.md`](../android/README.md).

State: version **0.8.59**, configuration format **31**, interface version **2**, December 2026.

## 1. What prmp is

A media player daemon (`prmpd`, Rust) on a Raspberry Pi 5 under Alpine
Linux, which drives a TV and a soundbar over HDMI and HDMI-CEC, and an
Android app (Kotlin, Compose) that is its remote control. The player plays
music itself and hands films, live TV, radio, online videos (mpv) and web
pages (Chromium in cage) the display when they play. It also drives Zigbee
lights. Every part can be switched off.

Reading order for the code: `DESIGN.md` §3 (architecture, the map of
prmpd's modules, stored data), §6 (the app's packages and stored data),
§8.15 (where each part lives), then the `//!` comment at the top of each
Rust file and the KDoc of the Kotlin classes, which say what each piece
does and often why.

## 2. Building and testing

### Player (Rust)

Rust stable (the workspace says `rust-version = "1.88"`, edition 2024;
CI uses the latest stable). System packages for tests: alsa-lib headers,
opus-tools, cmake, pkg-config, ffmpeg, mpv and mosquitto (the MQTT test
skips itself without mosquitto). A few tests are `#[ignore]`d and run by
hand: the real-browser test in `web.rs`, a rendering check in
`video/card.rs`, and the upmix measurements in `prmp-audio`
(`cargo test --release -p prmp-audio -- --ignored --nocapture`).

```bash
cd player
cargo fmt
cargo clippy -q --workspace --all-targets -- -D warnings
cargo test -q --workspace
RUSTDOCFLAGS="-D warnings" cargo doc -q --no-deps --workspace
cargo audit
```

All five must pass before a commit (CI runs the first three with
`--check`/`-D warnings` and `cargo audit`; the doc check is local only).
Hardware paths (ALSA on vc4-hdmi, CEC, DRM, mpv with the Pi's decoders)
cannot be tested off the Pi: design them so that their decisions are
pure functions with unit tests (for example `power::idle_decision`,
`web::history_target`), and log the inputs of each decision, so a report
from the owner can be explained from the log.

`ci/start-test-player.sh` starts a prmpd with a generated library on
loopback (null audio, no CEC, no display), from a configuration in the
*oldest* format, so migration is tested on every CI run.

Packages: `make apk` on Alpine (see `deploy/INSTALL.md`), or CI.

### App (Android)

JDK 17 or newer (CI: 21), Android SDK platform 37.2; minSdk 29,
targetSdk 36. The app's `versionName` is `version` from
`player/Cargo.toml` plus `-$PRMP_BUILD` (CI's run number; `-dev` locally).

```bash
cd android
./gradlew :app:assembleDebug :app:lintDebug :app:testDebugUnitTest
```

- Unit tests: 144 as of 0.8.59 without the Robolectric ones, one skipped (`LiveServerTest`, which runs
  the API client against a real player when `PRMP_E2E_URI` holds a
  pairing link; CI does that in the `android-e2e` job).
- `NowLayoutDragTest`, `PlaybackServiceTest`, `ReorderScrollTest` and
  `AppBarTest` are the Robolectric tests.
  Robolectric downloads its Android runtime from Maven Central when it first
  runs; in a sandbox without that access, leave these tests (and the
  Robolectric dependency) out of a local run, and let CI run them.
- Lint: `app/build/reports/lint-results-debug.xml` lists 14 issues as of
  0.8.40 (known, accepted warnings). A change must not add any. Typical
  catches: `StateFlow.value` read in composition (use
  `collectAsStateWithLifecycle()`), hard-coded strings (use
  `stringResource`/`pluralStringResource`).

## 3. A revision, step by step

1. Investigate and change the code. Add unit tests for the logic.
2. **Version**: in `player/Cargo.toml`, `[workspace.package] version`
   one small step up; then `cargo update -w -q` in `player/` (updates
   `Cargo.lock`). The app follows automatically.
3. **Stored formats**: if the configuration changes, raise
   `CONFIG_VERSION` in `player/prmpd/src/config.rs`, add the migration
   step (in memory when read, and in `--migrate-config`'s rewrite of the
   file's text), and update `deploy/prmp.toml.example` and
   `DESIGN.md` §8.14. Other stores have their own versions
   (`DESIGN.md` §3.5 and §6): raise the version and migrate when the
   format changes; never drop a user's data or settings.
4. **API**: change it consistently (route names, fields, error codes as in
   the rest of `api/`), update `docs/API.md` in the same commit (a test compares the
   routes), the app's `ApiClient` and `Models`, and `prmpctl` where it has
   the command. App and player are updated together, so a new feature needs
   no capability; a new *part* that can be switched off gets one
   (`Off::code` in `parts.rs`, `Part` in the app). A change that breaks an
   app of the version before raises the interface's version.
5. **Texts**: strings in `res/values/strings.xml` and
   `res/values-de/strings.xml`; help pages in
   `android/app/src/main/assets/help/{en,de}/` (each screen's **?** opens
   one; `HelpTest` checks links and that both languages have every page);
   `deploy/INSTALL.md` for anything set up on the player.
6. **Design record**: a new section `### 8.13… <title> (<version>)` in
   `DESIGN.md`, directly before `### 8.14 Versions` (the latest is
   §8.13zzzi for 0.8.59; the next is §8.13zzzj). Say what was observed, what
   the cause was (or is believed to be: say so when unconfirmed), what
   changed, and what was decided against. Update the earlier section that
   describes the same thing, and §9 if something remains to be confirmed.
7. Run the checks of §2 (Rust and Android).
8. **Commit** on `main`:

   ```bash
   git -c user.name=hofheinz -c user.email=hofheinz@users.noreply.github.com commit
   ```

   Message: `0.8.40: <what changed, short>`, a blank line, then one
   bullet per change, saying what and why in the owner's terms.

## 4. Releasing

- `git push origin main` (retry on network errors). CI (`.github/workflows/ci.yml`) runs:
  `player` (fmt, clippy, tests, a release build for the end-to-end
  tests), `audit`, `alpine-aarch64` (the prmp package), `alpine-mpv-rpi`
  (mpv with the Pi's FFmpeg, for Alpine 3.23 and edge), `android` (unit
  tests, lint, the signed release APK), `android-e2e` (the APK on an
  emulator paired with a real prmpd, and the API client against it) and
  `release`.
- `release` publishes "prmp X.Y.Z" with tag `vX.Y.Z` as the latest
  release, with five files: `prmp-android.apk`, `prmp-alpine-aarch64.apk`,
  `prmp-mpv-rpi-alpine3.23-aarch64.apk`,
  `prmp-mpv-rpi-alpine-edge-aarch64.apk` and `SHA256SUMS`. It deletes
  every older release (their tags stay), so only one release exists.
- Checking a release:

  ```bash
  gh api 'repos/hofheinz/prmp/actions/runs?branch=main&per_page=1' --jq '.workflow_runs[0] | .id, .status, .conclusion'
  ```

  ```bash
  gh api repos/hofheinz/prmp/releases/latest --jq '.name+" "+(.assets|length|tostring)'
  ```

  The second must show the new version and 5.
- The repository uses **SHA-256 object IDs**: `actions/checkout` cannot
  fetch it, so every CI job checks out with the `CHECKOUT` script at the
  top of `ci.yml`. Actions are pinned by commit.
- The APK is signed with the release key from the repository secrets
  (`android/README.md`, "Release signing key"); without them CI signs with
  a throwaway key and says so in the release notes.

## 5. Where things stand

- Everything in `DESIGN.md` §8 is implemented. Confirmed in use: 0.8.19
  to 0.8.22, the volume from the app (0.8.24), the Mediathek search
  (0.8.25), the player's own remote (0.8.27), the ARD guide (0.8.29) and
  the guide in the cable signal (0.8.30).
- Not yet confirmed: the idle standby and the web page's back (0.8.10,
  §8.13zn), light routines (0.8.13, §8.13zq), one HDMI signal across
  videos (0.8.23, §8.13zza) and the ordinary sound before the audio
  description (0.8.26, §8.13zzd).
- Open questions and things to confirm on the hardware: `DESIGN.md` §9.
  Planned but not built: `DESIGN.md` §5.5 and §9.
- Experimental parts to be judged by the owner: lights from the music
  (§8.4) and smart shuffle (§8.2).
