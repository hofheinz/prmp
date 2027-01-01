# prmp — history

What changed in each version and why: what was observed, what the cause was,
what was tried, measured and decided against. How prmp works now is in
[`DESIGN.md`](DESIGN.md), which points here where a decision has a longer
story.

The records are as they were written at the time, oldest first; only the
references between them were adapted. A later record may have changed what an
earlier one describes, and names of files, routes, settings and commands are
those of that version (the interface's names changed in 0.8.59). "0.8.40" in
the text means the record of that version here, "DESIGN §5" a chapter of the
other document. A new version's record goes before the last chapter.

**Contents**

- [Before 0.6: milestones](#before-06-milestones)
- [0.6.0](#060) Metadata folder; running as a user; films: .nfo diagnostics; home-screen widget
- [0.6.1](#061) Watching the libraries, keeping clients in step; Zigbee network setup
- [0.6.4](#064-devices-and-stalled-playback) Devices and stalled playback
- [0.6.10](#0610-remotes-through-prmpd-music-without-broadcasts) Remotes through prmpd, music without broadcasts
- [0.6.11](#0611) Atmospheres and widget scenes; episodes across discs and metadata files; online video
- [0.7.1](#071) Internet radio; pictures of artists
- [0.7.3](#073-picture-remote-keys-and-disc-titles) Picture, remote keys and disc titles
- [0.7.4](#074-fixes) Fixes
- [0.7.5](#075-fixes) Fixes
- [0.7.6](#076-fixes-and-remote-control-from-the-shell) Fixes and remote control from the shell
- [0.7.7](#077-switching-from-one-video-to-the-next) Switching from one video to the next
- [0.7.8](#078-continuous-atmosphere-speed-search-in-the-lists) Continuous atmosphere speed, search in the lists
- [0.7.9](#079-copies-and-discs-of-one-film) Copies and discs of one film
- [0.7.10](#0710-episode-numbers-on-discs-without-a-season) Episode numbers on discs without a season
- [0.7.11](#0711-tabs-before-the-player-answers-signing-on-alpine-edge) Tabs before the player answers; signing on Alpine edge
- [0.7.12](#0712-discs-of-several-seasons) Discs of several seasons
- [0.7.13](#0713-guides-that-number-seasons-by-year) Guides that number seasons by year
- [0.7.15](#0715-a-recording-belongs-to-one-programme) A recording belongs to one programme
- [0.7.16](#0716-youtube-playlists) YouTube playlists
- [0.7.17](#0717-parts-switched-on-one-by-one-one-channel-list-the-tv-woken-again) Parts switched on one by one, one channel list, the TV woken again
- [0.7.18](#0718-the-programme-guide-on-the-tv) The programme guide on the TV
- [0.7.19](#0719-other-tvs-and-soundbars-pausing-live-tv) Other TVs and soundbars; pausing live TV
- [0.7.20](#0720-fixes) Fixes
- [0.7.21](#0721-options-for-videos-from-files) Options for videos from files
- [0.7.22](#0722-on-screen-messages-as-cards) On-screen messages as cards
- [0.7.23](#0723-hdr-to-the-tv) HDR to the TV
- [0.7.25](#0725-the-tv-switched-off-and-on) The TV switched off and on
- [0.7.28](#0728-a-sleeping-disk-before-a-film) A sleeping disk before a film
- [0.8.0](#080-web-pages) Web pages
- [0.8.1](#081-choose-then-watch) Choose, then watch
- [0.8.2](#082-the-touchpad) The touchpad
- [0.8.3](#083-smooth-touchpad-quiet-browser) Smooth touchpad, quiet browser
- [0.8.4](#084-a-web-streams-own-display-mode) A web stream's own display mode
- [0.8.5](#085-page-zoom-stream-limit) Page zoom, stream limit
- [0.8.6](#086-the-audit-before-10) The audit before 1.0
- [0.8.7](#087-plurals) Plurals
- [0.8.8](#088-reordering-playlists-and-the-queue-button) Reordering playlists, and the queue button
- [0.8.9](#089-several-players-in-one-app) Several players in one app
- [0.8.10](#0810-idle-standby-before-the-picture-stops-web-history) Idle standby before the picture stops; web history
- [0.8.11](#0811-channel-numbers-on-one-line) Channel numbers on one line
- [0.8.12](#0812-online-videos-in-vp9-deblocking-kept-for-streams) Online videos in VP9, deblocking kept for streams
- [0.8.13](#0813-light-routines) Light routines
- [0.8.14](#0814-online-videos-the-picture-before-the-start) Online videos: the picture before the start
- [0.8.15](#0815-mpvs-stream-warnings-in-the-log) mpv's stream warnings in the log
- [0.8.16](#0816-teletext) Teletext
- [0.8.17](#0817-youtubes-bot-check-teletext-from-more-sites) YouTube's bot check, teletext from more sites
- [0.8.18](#0818-black-between-online-videos-autoplay-for-playlists) Black between online videos, autoplay for playlists
- [0.8.19](#0819-fritzbox-channels-over-rtsp) FRITZ!Box channels over RTSP
- [0.8.20](#0820-panasonic-tvs-remote-keys-and-standby) Panasonic TVs: remote keys and standby
- [0.8.21](#0821-panasonic-tvs-the-menu-shown) Panasonic TVs: the menu shown
- [0.8.22](#0822-faster-channel-switches) Faster channel switches
- [0.8.23](#0823-one-hdmi-signal-across-videos-why-the-browser-ended) One HDMI signal across videos; why the browser ended
- [0.8.24](#0824-regional-channel-names-cec-volume-with-panasonic-tvs-teletext-log) Regional channel names; CEC volume with Panasonic TVs; teletext log
- [0.8.25](#0825-mediathek-search) Mediathek search
- [0.8.26](#0826-audio-description-keys-the-tv-keeps) Audio description, keys the TV keeps
- [0.8.27](#0827-a-remote-control-of-the-players-own) A remote control of the player's own
- [0.8.29](#0829-the-ard-programme-guide-on-top) The ARD programme guide on top
- [0.8.30](#0830-the-guide-in-the-cable-signal) The guide in the cable signal
- [0.8.31](#0831-waiting-for-the-guide-documents-brought-up-to-date) Waiting for the guide; documents brought up to date
- [0.8.32](#0832-programme-details-on-the-tv-players-without-a-library-the-tv-coming-on-with-nothing-on) Programme details on the TV, players without a library, the TV coming on with nothing on
- [0.8.33](#0833-volume-on-the-tv-tv-off-the-last-channel) Volume on the TV, TV off, the last channel
- [0.8.34](#0834-tv-on-and-the-guide-sooner) TV on, and the guide sooner
- [0.8.35](#0835-channels-that-stop) Channels that stop
- [0.8.36](#0836-other-times-in-the-guide-on-the-tv) Other times in the guide on the TV
- [0.8.37](#0837-access-to-hdmi-cec-at-each-boot) Access to HDMI-CEC at each boot
- [0.8.38](#0838-live-streams-among-the-online-videos) Live streams among the online videos
- [0.8.39](#0839-the-power-button-after-a-start-migration-and-enabled) The power button after a start; migration and `enabled`
- [0.8.40](#0840-information-pages) Information pages
- [0.8.41](#0841-settings-with-tabs-favourite-teams) Settings with tabs; favourite teams
- [0.8.42](#0842-who-switched-it-on) Who switched it on?
- [0.8.43](#0843-live-tv-before-the-guide-keys-that-do-not-wait) Live TV before the guide; keys that do not wait
- [0.8.44](#0844-a-bluetooth-remote-control-that-stays-connected) A Bluetooth remote control that stays connected
- [0.8.45, 0.8.46](#0845-0846-a-proper-goodbye-to-bluetooth-devices) A proper goodbye to Bluetooth devices
- [0.8.47](#0847-keys-that-can-do-anything) Keys that can do anything
- [0.8.48](#0848-numbers-in-sight-a-phone-that-stops-nothing-an-app-that-answers) Numbers in sight, a phone that stops nothing, an app that answers
- [0.8.49](#0849-recordings-from-a-fritzbox) Recordings from a FRITZ!Box
- [0.8.50](#0850-several-streams-from-a-fritzbox-at-once) Several streams from a FRITZ!Box at once
- [0.8.51](#0851-illustrated-tv-guide-and-home-screen-shortcuts) Illustrated TV guide and home-screen shortcuts
- [0.8.52](#0852-small-pictures-and-a-better-search-for-the-tv-guide) Small pictures and a better search for the TV guide
- [0.8.53](#0853-the-illustrated-tv-guide-on-the-tv) The illustrated TV guide on the TV
- [0.8.54](#0854-lists-scroll-while-an-item-is-dragged-to-their-edge) Lists scroll while an item is dragged to their edge
- [0.8.55](#0855-more-room-for-the-illustrated-tv-guide) More room for the illustrated TV guide
- [0.8.56](#0856-every-information-page-in-the-list-of-key-functions) Every information page in the list of key functions
- [0.8.57](#0857-audit-before-100-first-part-faults) Audit before 1.0.0, first part: faults
- [0.8.58](#0858-audit-before-100-second-part-one-way-instead-of-several) Audit before 1.0.0, second part: one way instead of several
- [0.8.59](#0859-audit-before-100-third-part-one-language-for-the-interfaces) Audit before 1.0.0, third part: one language for the interfaces
- [0.8.60](#0860-audit-before-100-fourth-part-one-way-to-operate-the-app) Audit before 1.0.0, fourth part: one way to operate the app
- [0.8.61](#0861-audit-before-100-fifth-part-the-documents-and-what-writing-them-found) Audit before 1.0.0, fifth part: the documents, and what writing them found
- [1.0.0](#100-the-first-complete-release) The first complete release
- [1.0.1](#101-a-tv-switched-off-stays-off) A TV switched off stays off
- [1.0.2](#102-youtube-videos-that-take-their-time) YouTube videos that take their time
- [1.0.3](#103-mpv-042-and-alpine-edge-only) mpv 0.42, and Alpine edge only
- [1.0.4](#104-until-an-online-video-starts) Until an online video starts
- [1.0.5](#105-the-cookie-file-for-youtube) The cookie file for YouTube
- [1.0.6](#106-how-long-it-rains) How long it rains
- [1.1.0](#110-photos) Photos
- [1.1.1](#111-sound-that-comes-back-larger-buttons-for-the-slideshow) Sound that comes back, larger buttons for the slideshow
- [1.2.0](#120-prmp-photos-for-the-desktop) prmp Photos for the desktop
- [1.2.1](#121-a-soundbar-that-sleeps-and-no-stop-after-a-channel-has-come) A soundbar that sleeps, and no stop after a channel has come
- [1.3.0](#130-a-photo-library-on-everyones-own-computer) A photo library on everyone's own computer
- [1.3.1](#131-the-sidebar-stays-where-it-is) The sidebar stays where it is
- [1.4.0](#140-photos-from-phones-and-tutorials) Photos from phones, and tutorials
- [1.5.0](#150-ones-own-albums-in-the-app-too) One's own albums, in the app too
- [1.6.0](#160-photos-put-right-for-good) Photos put right for good
- [1.7.0](#170-photos-for-other-programs) Photos for other programs
- [1.8.0](#180-swiss-television-and-online-videos-without-stops) Swiss television, and online videos without stops
- [The configuration file's format, version by version](#the-configuration-files-format-version-by-version)

## Before 0.6: milestones

1. **M0 – hardware tests** ✅ (2026-12-06): A confirmed, including 5.1 LPCM.
   B is not viable as tested. See “M0 test results”.
2. **M1 – headless player** (implemented; hardware test of ALSA, CEC and
   DRM pending): library scan, play from the queue, gapless, R128,
   ALSA stereo, black screen, CEC power on/off, API + pairing, `prmpctl`.
   Deferred: mDNS announcement, seccomp, `If-Match` on queue edits, optional
   password factor, inotify-driven rescans.
3. **M2 – app MVP** (implemented; tested against prmpd in CI, including an
   emulator run of the release APK): pairing, now playing, library
   browse/search, queue, media notification, volume keys.
4. **M3 – playlists and favourites** (implemented): playlists and
   favourites in `state.db` (DESIGN §4.1) with versioned edits (`If-Match`), M3U8
   import/export (API and `prmpctl playlist import/export`). App: playlists and
   favourites in the library, "Add to playlist", save the queue, track info
   with MusicBrainz links, configurable tap and swipe actions, drag to
   reorder the queue and playlists, configurable "Now playing" buttons
   (since 0.6.15 in explicit rows: stored as `now_rows`, rows separated by
   `|`; the editor shows the rows as one list with row breaks, so a button
   is dragged into another row, or moved by tapping it; the screen picks
   the largest button sizes at which every row fits and leaves empty rows
   out; app settings version 4 splits the former single list about as it
   wrapped on a phone).
   An in-app MusicBrainz browser belongs to M5 (online metadata).
5. **M4 – upmix 5.1 and TV standby** (implemented; listening test on the
   soundbar pending): STFT upmixer with three presets, switchable live from
   the app; layout, preset, loudness normalisation and the TV-standby
   reaction as player options in the app's "Sound" settings; re-wake only
   after an automatic standby, with notices to the app (DESIGN §2.2, DESIGN §2.4).
6. **M5 – polish** (implemented): in-app MusicBrainz browser (optional,
   off by default) linked back to the library, tablet layouts (queue side
   panel, two-column albums), German translation with per-app language,
   lint in CI.

7. **M6 – lyrics** (implemented, “Lyrics”): lyrics from `.lrc` files and tags,
   optional LRCLIB lookups cached on the device and the player, a lyrics
   screen that follows synced lyrics. TV display is still open.
8. **M7 – smart shuffle** (prototype, “Smart shuffle”; to be tuned together): play
   history on the device, explainable scoring, queue fill and top-up,
   preferences overview, export.
9. **M8 – configurable upmix** (implemented, DESIGN §2.4; listening test pending):
   nine presets (natural, direct, small room, wide stage, concert hall,
   cathedral, vocal, all speakers, night), sixteen parameters fine-tuned
   live from the app and kept as "Custom", a synthetic room (FDN reverb)
   for the surrounds, a speaker test. App: navigation fix (the rail always
   switches screens), interface size scaled to the device.
10. **M9 – more formats and outputs** (implemented, “Other inputs and outputs”): FLAC, Ogg
    Vorbis, MP3, AAC (M4A/M4B) and Audible AAX besides Opus, with
    MusicBrainz tags from Vorbis comments, ID3v2 and MP4 atoms; CUE sheets
    (one file per disc) and audiobook chapters as gapless library tracks;
    a resampler to 48 kHz; a software volume for setups without CEC.
11. **M10 – video** (implemented, “Other inputs and outputs”): a separate library of Blu-ray/DVD
    images and video files with Kodi `.nfo` details, played by mpv under
    prmpd's control (display, audio and remote hand-over, tracks,
    chapters, resume), details and posters looked up by IMDb ID on request.
12. **M11 – lighting** (implemented, experimental, “Lighting from the music”; to be judged by
    eye on the real bulbs): Zigbee bulbs through a Zigbee stick and
    Zigbee2MQTT; colours from the cover, brightness from the loudness or
    pulses on predicted beats, sent ahead by a calibrated lead; lights
    restored after the music and during videos. Since 0.3.0 prmpd drives
    the ConBee itself (“Managing the Zigbee network: devices, rooms, groups, scenes”), Zigbee2MQTT stays an option.
13. **M12 – live TV** (implemented, “Live TV”): IPTV channels in mpv, the
    TV guide, recordings.

After M12 the work went by version instead of milestone: each version's
record is in 0.6.4–0.8.10. Larger parts added that way: internet radio
(0.7.1), online video (0.6.11), the programme guide on the TV (0.7.18),
HDR (0.7.23), web pages (0.8.0–0.8.5), several players in one app
(0.8.9). The audit before 1.0 (0.8.6) reviewed naming, security, other
TVs and Android devices.

### M0 test results (2026-12-06)

Alpine Linux 3.25 (aarch64, kernel 6.18.55-rpi), Pi on HDMI-A-1
(`vc4hdmi0`, `/dev/cec0`). Test script: `docs/tests/audio-path-test.sh`.

| Check | A (Pi → TV) | B (Pi → soundbar → TV) |
|---|---|---|
| Stereo, TV on | ✅ | ✅ |
| 5.1 LPCM, TV on | ✅ correct speakers (soundbar shows "TV eARC") | ❌ front L/R only |
| Audio with TV in standby | ❌ (expected) | ❌ connector disconnected, ALSA open fails (−524) |
| CEC `<Standby>` to TV | ✅ TV and soundbar both go off | ✅ |
| CEC wake: `<Image View On>` + `<Active Source>` | ✅ TV on, switched to the Pi, sound | ❌ TV opened its home screen; the Pi had no valid physical address |
| CEC wake of soundbar only | — | ❌ (sent unregistered, from `f.f.f.f`) |
| Volume via TV (0) | ✅ | ✅ |
| Volume via soundbar (5) | ✅ (2 of 3 steps) | ✅ |
| `<Give Audio Status>` | no reply from 5, Feature Abort from 0 | same |

The CEC monitor capture needs root and was not recorded. The EDID dumps were
missed because of a script bug (now fixed).

**The last B experiment (optional, low odds).** It would show whether the Pi
can keep its side of the link alive while the soundbar has hotplug down:
force the connector on (`video=HDMI-A-1:1920x1080@24D`, note the `D`), load
the soundbar's EDID as firmware (`drm.edid_firmware=HDMI-A-1:edid/soundbar.bin`),
then, with the TV off, switch the soundbar on with its own remote, choose
HDMI and play. Even if audio then works, the CEC physical address would still
be invalid while hotplug is down, so waking the soundbar would need a
workaround. Given that, and the missing 5.1 in B, A stays the default.

### The 5.1 upmix (M4, M8, 0.6.16)

**Implementation (M4)**, `prmp-audio/src/upmix.rs`:

- STFT with N = 2048 and hop 512 (75 % overlap) at 48 kHz, √Hann analysis
  and synthesis windows, so that unprocessed signals are reconstructed
  exactly. The 1536-sample (32 ms) latency is compensated: the first output
  frames are dropped and the tail is flushed at the end of the stream, so a
  track keeps its exact length and gapless playback is unaffected.
- Per bin: smoothed inter-channel coherence φ and balance b (exponential
  smoothing over frames). Centre weight `w = centre · φ² · (1 − |b|)^width`;
  the centre gets `w·(L+R)/2` (×√2), the fronts keep `L − w·mid`, `R − w·mid`.
- Surrounds: `√(1 − φ)` of each side (the ambient part) at the preset's
  level, delayed by 12 ms and decorrelated by two Schroeder all-passes with
  different delays per side.
- LFE: the mid signal through a 2nd-order Butterworth magnitude response at
  100 Hz, −10 dB. The soundbar's bass management keeps its own crossover.
- Presets: `natural` (centre 0.8, width 2, surrounds −6 dB), `wide` (0.5, 3,
  −3 dB), `vocal` (1.0, 1, −9 dB). The default comes from `[audio] upmix`;
  the app's choice is stored in the state DB. Switching the preset is
  picked up by the running chain within one hop; switching between stereo
  and 5.1 restarts the output at the current position (new ALSA channel
  count).
- Tests check exact reconstruction and alignment, centre extraction from a
  mono signal, hard-panned signals staying in the fronts, uncorrelated noise
  reaching the surrounds, LFE content, and frame-exact flush.
- Still to do on the hardware: a listening test of the presets on the
  soundbar.

**Why the M4 upmix sounded subtle** (investigated after the first listening
report). Three causes, the first two in our code:

1. The surrounds got only the *uncorrelated* part of L/R, `√(1 − φ)`, at
   −6 dB, and the fronts kept everything. Most studio mixes are highly
   coherent (φ ≈ 0.8–0.95 in most bins), so the surrounds ended up some
   15–20 dB below the fronts: correct "ambience", but hardly audible.
2. The bin statistics were smoothed over only ≈ 50 ms. With so few frames
   the coherence of truly uncorrelated sound reads high (≈ 0.4), so even
   less was classified as ambience. Also, a bin present in only one channel
   (hard-panned) has an undefined coherence that read as 0, i.e. as
   ambience.
3. The soundbar: in its "Surround" mode (and in the joint mode with the TV) it
   spreads *stereo* over all its speakers by itself. Comparing "stereo
   through the soundbar's upmix" with "our 5.1" therefore changes little.
   In "Standard" mode the soundbar plays discrete 5.1 as it comes.

**M8 – configurable upmix.** Changes: smoothing τ ≈ 150 ms; unbalanced bins
count as direct sound; ambience can be *moved* to the back (`steer`) rather
than only copied; and new controls (all live, ranges from
`UpmixParams::FIELDS`):

| Group | Fields |
|---|---|
| Centre | `centre` (amount), `width` (focus), `centre_db` |
| Front | `front_width` (M/S width), `steer` (ambience out of the fronts) |
| Surround | `surround_db`, `ambience` (×), `direct` (plain L/R, "all-channel stereo"), `surround_delay_ms` |
| Room | `room_db` (off ≤ −60), `room_s` (RT60), `room_predelay_ms`, `room_damping`, `room_front` |
| Subwoofer | `lfe_db`, `crossover_hz` |

The room is an 8-line feedback delay network (Householder feedback, one-pole
damping per line, line lengths 29–83 ms, output normalised so the level
hardly depends on the decay time) fed with the front mix; two decorrelated
outputs go to the surrounds and, scaled by `room_front`, to the fronts.
Cost: about 120× real time for the heaviest preset on one x86 core, so a few
per cent of one Pi 5 core.

Presets: `natural`, `direct` (no upmix: front L/R only, for A/B
comparisons), `small_room`, `wide`, `hall` (RT60 2.2 s), `cathedral` (5 s),
`vocal`, `all_channel` (party), `night` (centre, little bass and surround).

*More pronounced presets (0.6.16).* After a listening report ("a small
difference") the presets were measured on a pulsed, music-like signal
(`upmix::measure`, `cargo test --release -p prmp-audio preset_levels --
--ignored --nocapture`): the hall's reverb tail in the gaps was 21 dB below
the dry front sound, the cathedral's 18.5 dB, the small room's 39 dB, and
apart from the tail the surround level hardly differed from `natural`. Now:
rooms about 8 dB louder (`hall` −1 dB, `cathedral` 0 dB, `small_room`
−7 dB) and more of them in front (0.35/0.5/0.15), more ambience behind;
tails −12.7, −10.1 and −27.5 dB, surrounds 4–5 dB louder than `natural`.
`wide` has wider fronts (1.6) and its surrounds about 10 dB above
`natural`'s; `vocal` a +5 dB centre and narrower, drier fronts. Peaks stay
well below the −0.3 dB limiter after the upmix. Presets are stored by name,
so the new values apply at once; custom settings keep their own values.
A test (`presets_differ_clearly`) keeps the differences.
`PUT /player/options` takes `upmix` (a preset or `custom`) and/or
`upmix_params` (individual values; the result is stored as `custom`);
`GET /player/upmix` lists presets, fields and the stored custom values.

### Lyrics (M6)

Sources, in this order:

1. **Local**: a `LYRICS`/`UNSYNCEDLYRICS` Vorbis comment in the Opus file, or
   an `.lrc` file next to it. The player serves them
   (`GET /library/tracks/{id}/lyrics`); no network, no privacy cost.
2. **LRCLIB** (`lrclib.net`), optional and off by default, queried from the
   *app* (the player stays offline). It is free, needs no API key, and
   returns plain and time-synced (LRC) lyrics for artist, title, album and
   duration (`GET /api/get?artist_name=…&track_name=…&album_name=…&duration=…`,
   with `/api/search` as a fallback). The content is community-contributed.
   Alternatives were considered and rejected: the Musixmatch API (needs a
   key, commercial terms, only partial lyrics on the free tier) and Genius
   (its API has no lyrics text; scraping breaks its terms).

Privacy: a lookup tells LRCLIB the artist and title. So lookups happen only
when lyrics are opened (no background prefetching unless enabled), and every
result, "not found" included, is cached for good. The cache can also be
handed to the player (`PUT /library/tracks/{id}/lyrics`, stored in
`state.db`), so other devices and the TV never need to look the track up
again; the player itself still never goes online. The cache can be cleared
in the app. Lyrics are only displayed, never exported or shared.

As implemented: the player reads `.lrc` files (up to 256 KiB) and the tags
`LYRICS`, `SYNCEDLYRICS`, `UNSYNCEDLYRICS` from the file on request (long
lyrics are not kept in the library index). The cache is the `lyrics` table
of `state.db`, keyed like favourites (recording MBID, else path); a row with
no text records "looked up, none found". `DELETE /lyrics` clears it. The
app keeps its own cache in its private storage and needs a refresh (⟳) to
look a track up again. LRCLIB results are accepted only if their length is
within 3 s of the track's.

Display: a "Lyrics" screen and Now-playing button. With synced lyrics the
current line is highlighted and follows the playback position (which the
app already interpolates), and tapping a line seeks there. Showing lyrics on
the TV (rendering text into the DRM buffer of `prmp-display`, e.g. with
`ab_glyph`) can come later.

### Smart shuffle (M7, prototype)

**Implemented (prototype).** What follows is the original proposal; the
prototype implements it as below, and the numbers are meant to be tuned.

- **Catalogue**: `GET /library/catalog` lists every track compactly
  (`[id, key, title, artist, album, genre, year, duration_s]`, strings in
  tables; about 60 bytes per track). The app caches it by `version`
  (`?version=` returns `{"unchanged": true}` while current). The player
  learns nothing about what is liked: it only receives track IDs to queue.
- **Recording** (`smart/PlayTracker.kt`): from every status event the app
  adds up the actual playing time of the current queue item (seeks and
  pauses do not count). When the item changes, the play is *finished*
  (reached the last 4 s or ≥ 85 % heard), *skipped* (< 40 % heard) or
  *partial*. Under 1 s, or after the app was away longer than the rest of
  the track, nothing is recorded. Plays are stored with names, album ID,
  genre and year in `history.db` (app-private, excluded from backups and
  device transfer). Export: JSON or CSV through the system file picker.
- **Scoring** (`smart/Scoring.kt`): signals +1 / +0.3 / −1, decayed with a
  30-day half-life; per track, album, artist, genre and decade the
  preference is (pos − neg) / (pos + neg + 1.5), so a few plays only move
  it a little. Score = 1.0·track + 0.9·artist + 0.6·album + 0.5·genre +
  0.3·decade + favourites (track 1.0, artist 0.7, album 0.5) + 0.6·
  adventurousness for unplayed tracks + 0.25 if not played for 90 days −
  2.5·e^(−days/2) since the last play − 0.6·e^(−hours/4) since the artist
  was last heard.
- **Drawing**: weighted sampling without replacement (exponential race),
  weight e^(score/T) with T = 0.25 + 1.25·adventurousness; tracks already
  in the queue are left out, and the same artist is kept three tracks
  apart (relaxed only when there are too few artists).
- **App**: *Queue → ✨* or *Settings → Smart shuffle*: fill (replace and
  play, or append; 10–100 tracks), "keep the queue going" (adds ten when two
  are left), the reasons for each pick, a preferences overview (preferred
  and most-skipped artists, albums, genres, decades, tracks with their
  weights, plus the formula in words), the recent plays, export and delete.
  Track info shows how smart shuffle would score that track now.
- **Open for discussion**: the weights and thresholds; whether skips right
  after a manual queue jump should count; plays from other devices (the
  player could keep a short "recently played" list); whether to learn time
  of day; "more like this" seeds (an album, an artist).

Original proposal:

- **Data stays on the device**: the app records play events from the
  status stream (track started, how much of it played, skipped, finished,
  favourite changes) in a local database in its private storage. It is
  never sent to the player or anywhere else. It can be exported to a file
  (JSON/CSV, through the system file picker) and deleted.
- Limitation: the app sees only what is played while it is connected
  (normally the case, thanks to the media session during playback). Plays
  from other devices or while the app is closed are missed; a small
  in-memory "recent plays" list on the player could close the gap, if
  wanted.
- **Scoring** (a first idea): per track, exponentially decaying counts
  (half-life about 30 days) of finished plays minus skips, aggregated over
  track, album, artist, genre and decade; a bonus for favourites; a novelty
  bonus for tracks not played for a long time or never; a penalty for
  recent plays. Tracks are drawn by weighted random choice, with an
  "adventurousness" setting (the temperature), and the same artist is kept
  apart by a few tracks.
- **Queue**: "Smart shuffle" fills the queue with N tracks and can top it
  up when it runs low.
- **Explanations**: each suggested track can show why it was picked, in
  plain words ("Artist X: 12 of 14 plays finished, +0.8"; "not played for 3
  months, +0.3"; "skipped twice last week, −0.4"). An overview page shows
  the current preferences (top artists, genres and decades with their
  weights), and the settings that shape them.

### Other inputs and outputs (M9, M10)

Until M9 the player assumed Ogg Opus files, the HDMI output with CEC and
the black screen. The code is already split along those lines (`prmp-ogg`
decodes, `prmp-display` and `prmp-cec` are separate crates), so the plan is
to widen each seam without changing the reference setup.

**Audio formats (M9, implemented).** The crate `prmp-media` probes and
decodes every format behind one interface (`probe`, `open`, `Decoder`);
the file's first bytes, not its extension, choose the reader.
- *Decoding*: Opus keeps its own path (libopus, exact pre-skip and end
  trimming). [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0,
  pure Rust) decodes FLAC, Ogg Vorbis, MP3 (with LAME/Xing gapless
  information) and AAC-LC. MP4 files (`.m4a`, `.m4b`, `.mp4`, `.aax`) are
  read by our own small box parser, which feeds Symphonia's AAC decoder and
  handles the encoder delay (edit list, else `iTunSMPB`). WAV/AIFF and ALAC
  are not included (rare in tagged libraries; easy to add later).
- *Resampling*: the engine stays at 48 kHz. Other rates go through a
  polyphase windowed-sinc resampler (Kaiser window, 32 zero crossings,
  better than 80 dB SNR in the tests), which keeps its state from one
  track to the next of the same rate, so 44.1 kHz albums stay gapless.
  The upmixer, R128 gain and the output are unchanged.
- *Tags*: Vorbis comments (Opus, FLAC, Vorbis), ID3v2.2–2.4 (`TXXX` frames
  under Picard's names, `UFID` for the recording ID, `USLT` lyrics, `APIC`
  covers) and MP4 atoms (`©nam`, `aART`, `trkn`, `----:com.apple.iTunes:…`,
  `covr`) are mapped to the same fields, so MusicBrainz IDs work in every
  format. The track info in the app shows the format.
- *One file per disc with a CUE sheet*: the scanner reads `.cue` files
  (UTF-8 or Windows-1252; `FILE`, `TRACK`, `INDEX 01`, `TITLE`,
  `PERFORMER`, `REM` including `REM MUSICBRAINZ_*`), also when embedded as
  a `CUESHEET` tag. The sheet's `FILE` name is matched to the audio file
  next to it, also when it names the original `.wav` and the rip is a
  `.flac` with the same stem. Each `TRACK` becomes a library track with a
  segment (`seg_start`, `seg_end` in samples) of that file and the path
  `file#n`, which is also its favourite/playlist key. Tags come from the
  sheet, falling back to the file's own.
- *Gapless segments*: consecutive tracks of the same file continue in the
  same decoder without a seek, so the output is bit-identical to playing
  the whole file (tested); a seek into a segment lands sample-exactly for
  FLAC and within the codec's frame (with a pre-roll) for lossy codecs.
- *Audiobooks*: chapters of M4B/AAX files (a chapter text track or a Nero
  `chpl` box) become tracks of an album named after the book, with genre
  "Audiobook", so they can be browsed, resumed and queued like music.
- *Audible AAX*: the samples are AES-128-CBC encrypted with a key derived
  from the account's four *activation bytes*. prmp decrypts them in
  process (the scheme FFmpeg implements for `-activation_bytes`; checked
  against FFmpeg in the tests), so no FFmpeg is needed on the Pi. The
  activation bytes are a server-side secret: `[audible] activation_bytes`
  in `prmp.toml`, or better `activation_bytes_file` pointing to a file
  readable only by the service. They are never logged or sent to the app.
  prmp does not obtain them; without them AAX files are listed but do not
  play. AAXC (the newer per-title key format) is not supported.

**Outputs (M9, implemented).** The existing switches already make the
output generic: `audio.device` takes any ALSA PCM (a USB or HAT DAC as
well as `hdmi:`), `cec.enabled` and `display.black_screen` are
independent, and the layout can be stereo. New is `audio.volume`:

| Value | Volume buttons and media keys in the app |
|-------|------------------------------------------|
| `auto` (default) | CEC if it is enabled and works, else software |
| `cec` | key presses to the TV or soundbar, as before |
| `software` | a level 0–100 in the player (2.5 dB steps, 100 = 0 dB, 50 = −25 dB), applied after R128 gain and upmix with a short ramp; kept across restarts |
| `none` | hidden (an amplifier with its own volume knob) |

The status reports `volume: {kind, level, muted}`; the app shows the
level for software volume and the phone's volume keys and lock-screen
slider set it directly.

*The player's own volume and the phone's volume keys (0.6.13).* Since
0.6.13 the player has its own volume whatever `audio.volume` says: with
software volume it is that volume; with CEC (or none) it is a level on
top of the TV's (`trim` in the saved player state, default 100 = 0 dB,
so nothing changes until it is used; a software level saved earlier is
not taken over). It applies to music and to mpv like the software
volume, and the status reports it as `volume.player: {level, muted}`.
`POST /volume/{cmd}?target=player` changes it, `?target=tv` sends the
key to the TV by CEC (bad request without CEC); without `target` the
command goes where `audio.volume` says, as before. The app's setting
*Volume keys* (app settings version 2) chooses where the phone's keys go:
the player's own volume (default), the TV or soundbar by CEC, or this
device (the keys are left to Android). In the app the activity takes
them in `onKeyDown`/`onKeyUp` (Compose does not consume them), so they work on every
screen; held keys repeat, mute is sent once, and a short note at the top
shows the player's level (or "TV: louder"). *Also outside the app*
(default on) makes the media session report remote playback with that
volume, absolute for the player's own volume, relative for CEC, so the
keys work on the lock screen too while the player plays; off, or with
"this device", the session reports local playback and the keys stay
with the phone. *Since 0.6.15* (app settings version 4) the keys go by
default to the *output device*, exactly like the volume buttons on Now
playing: the command without `target`, i.e. the TV or soundbar by CEC, or
the software volume (whose level the note and the lock-screen slider then
show); a player without volume control leaves the keys to the phone. The
choices are now output device, the player's own volume and this device;
the migration turns the former "player's volume" default and "TV" into
the output device. Network outputs (Snapcast, AirPlay, UPnP
renderers) stay out of scope, as do an ALSA mixer control and
bit-perfect output at the file's rate.

**Video (M10, implemented).** Video stays with mpv, which plays Blu-ray
and DVD images and video files well on the Pi 5. prmpd *manages* mpv
rather than decoding video itself (mpv is GPL but runs as a separate
program, so prmp's licence is unaffected).
- *Library*: a separate folder (`video.path`), scanned for `.iso` images
  and video files (mkv, mp4, m4v, avi, webm, ts, m2ts, mov, mpg) into
  `videos.db` in the state directory. Whether an image is a Blu-ray or a
  DVD is read from its file system (`BDMV` or `VIDEO_TS`); if mpv cannot
  open it as one, the other is tried. A Kodi-style `ABC.nfo` next to
  `ABC.iso` (`<movie>` with `<title>`, `<originaltitle>`, `<plot>`,
  `<year>`, `<uniqueid type="imdb">`) gives the details, else the file
  name ("Title (1999)"). The reader takes any root element (Kodi writes
  `<movie>`, `<tvshow>`, `<episodedetails>`, other tools `<show>` and
  more), finds tags at any depth and in any letter case (skipping
  `<actor>`, `<set>` and similar subtrees), and also takes an IMDb ID
  (`tt` and 7–10 digits) from `<imdbid>`, `<id>` or an IMDb link in the
  text. Besides `ABC.nfo`, the only video of a folder may use `movie.nfo`,
  `tvshow.nfo` or `<folder>.nfo`. A newer reader re-reads every `.nfo`
  once (`PRAGMA user_version`); state and stored details move along when
  a video's key changes because its `.nfo` now gives an IMDb ID. Posters: `ABC-poster.jpg`, `ABC.jpg`, or
  `poster.jpg`/`folder.jpg` in a folder with only that video. Rescans are
  incremental by size and modification time of the image and the `.nfo`.
- *More details on request*: the player looks the IMDb ID up in Wikidata
  (property P345: director, cast, genres, countries, running time, first
  release) and reads the Wikipedia summary in the user's language; the
  English article's lead image is usually the poster. It makes these
  requests only when an app asks (`POST /videos/{id}/lookup`, the
  "fetch all" job `/videos/lookup_missing`, one video after the other;
  or `prmpctl video lookup|lookup-missing`), never on its own, and not
  at all with `[downloads] enabled = false`; it stores the result in the
  metadata folder (0.6.0), so every device sees it. A poster is added,
  not replaced, unless a different pick corrects an earlier one. Keyed by
  the IMDb ID, the cache survives renaming. Without an IMDb ID in the
  `.nfo`, the app has the player search Wikidata by title
  (`GET /videos/lookup/search`: `<title> haswbstatement:P345`, again
  without a trailing year if that finds nothing), the user picks the
  film, and its IMDb ID is kept in the stored details. Until 0.6.13 the
  apps made these requests themselves and uploaded the result
  (`PUT /videos/{id}/details`, `/poster`, still accepted); the stored
  JSON is the same.
- *Playback*: `POST /videos/{id}/play` pauses the music, wakes the TV
  (as for music), releases the black screen (only one process can be DRM
  master) and starts `mpv --bluray-device=ABC.iso bd://` (libbluray's main
  title, or `bd://N` for a main title the user chose; `dvd://` and
  `--dvd-device` for DVDs) full screen on the DRM output
  (`--vo=gpu --gpu-context=drm`), with its audio on the same ALSA device
  (`--audio-device=alsa/hdmi:…`) and AC-3/E-AC-3/DTS passed through to the
  soundbar (`mpv.audio_passthrough`), but only the formats the HDMI
  device announces in its ELD (ALSA control "ELD", read at each start):
  the Pi's HDMI driver checks only rates and channels, so a format the
  device cannot decode (DTS on many TVs and soundbars) would play as
  silence; mpv decodes those itself. The music engine closes the ALSA
  device when paused, so the two never hold it at the same time. prmpd
  controls mpv over its JSON IPC socket and follows position, pause,
  audio/subtitle tracks, chapters and disc titles, and whether playback
  actually moves (`core-idle`): while mpv seeks or waits for data the
  video state is `buffering` and the position is not extrapolated. A seek
  answers once mpv has jumped (at most 1 s later), so the returned status
  shows the new position. Where mpv refuses to set a chapter (DVDs with
  some versions), prmpd seeks to the chapter's start instead. When mpv
  exits, prmpd takes the display back, retrying for up to 10 s while the
  kernel still holds it (meanwhile its console may show). Between two
  videos or channels prmpd takes the black screen back at once, mpv opens
  its window immediately (`--force-window=immediate`), and the init
  script clears tty1 and hides its cursor, so a gap shows black rather
  than the console. Since 0.8.23 the black screen is kept (without DRM
  master) while mpv plays, so the output stays on (0.8.23).
- *Audio after seeks and track changes*: vc4-hdmi can lose the IEC958
  framing when ALSA restarts the stream in place (a seek or an audio track
  switch: prepare/start without closing the PCM), which sounds like
  regular noise–silence bursts; closing and reopening the device fixes it
  (raspberrypi/linux#7118, kernel fix in #7751). prmpd therefore has mpv
  reopen its audio output (`ao-reload`) 0.7 s after the last seek or
  audio/chapter/title change (debounced), gives mpv a 0.5 s audio buffer
  (unless `mpv.args` sets one) and logs mpv's `ao`/`spdif` warnings.
  Continuing after a pause is such a restart too (vc4-hdmi cannot pause a
  stream, so mpv drops it on pause and starts it again in place on
  continue): since 0.7.1 prmpd reopens the output while still paused and
  only then continues, so the sound starts on a fresh device. Without a
  picture (see *Picture off*) mpv's clock is the sound, and `ao-reload`
  alone would drop the buffered 0.5 s (the sound jumps ahead); there prmpd
  holds playback still, reopens, seeks back exactly to where it was (in
  this order: seeking first and reopening after still jumps, measured with
  mpv 0.37) and continues. The short internal pause is not shown in the
  status. Pause, picture and audio reopening are serialised per mpv run.
- *Main title of a film disc*: guessed from the title lengths (the longest
  title of at most 5 h, since decoy or looping playlists can be longer);
  when other titles are within 2 s of it (decoy playlists on copy-protected
  discs, or several cuts) the titles API says so (`main_ambiguous`). Only
  lengths are known (no playlist reader), so such titles cannot be told
  apart automatically. The app lists a disc's titles on request (a Blu-ray
  is opened by mpv once to read them), plays any of them, and can make one
  the main title (`PUT /videos/{id}/main_title {title|null}`), which Play
  then uses.
- *Transport*: while a video plays, the existing commands go to mpv:
  play/pause/toggle, seek, stop; next/previous move by chapter (previous
  first returns to the chapter start; presses within 350 ms are added up
  into one jump, since bursts of chapter changes upset the audio on some
  Blu-rays), the TV remote's arrow keys seek by
  ten seconds. `POST /video/select` chooses the audio track, subtitles
  (or none), a chapter or a disc title, and switches the picture off and on
  (`picture`, capability `video_picture`): off sets mpv's `vid=no`, so the
  sound plays on while mpv's window (`--force-window`) stays black on the
  TV, and `sub-visibility=no` (mpv would draw the subtitles on the black
  window; `--sub-visibility=no` for runs started without picture). On again
  restores the previous video track and seeks exactly to the current
  position (held paused meanwhile, audio reopened before continuing):
  mpv would otherwise start the picture only at the next key frame of the
  data it has read ahead, which on Blu-rays could mean black until the
  user seeks (reported; with local test files mpv 0.37 refreshes by
  itself, so the seek is a safeguard there). Live TV is not sought; its
  picture comes with the next key frame. Each mpv run plays one file, so prmpd keeps the switch and starts what
  follows in the same video session (the next episode, the next video of an
  online list, another channel or video started while one plays) with
  `--vid=no`, until it is switched on or video playback ends (stop, the end,
  music); the next session starts with picture. A video without sound
  refuses it. On the admin socket: `prmpctl video picture [on|off]`.
  Software volume sets mpv's volume; with CEC the soundbar's volume is
  used as for music. Starting music ends the video.
- *Play/pause audit (0.7.1)*: reports of a play button that did not
  change, of chopped sound after a few presses (also with the picture off)
  that only a seek cured, and of the picture not coming back after picture
  on. Findings, app button to mpv: (1) `POST /player/pause|play|toggle`
  answered with a status read right after mpv acknowledged `set pause`,
  before mpv's `pause` property event arrived, so the answer still said
  "playing"; when it arrived after the websocket event "paused" the app
  went back to "playing" and stayed there (no further event). (2) `toggle`
  decided from that reported state too, so a quick second press could
  repeat the first. (3) Every continue restarted the ALSA stream in place
  (the vc4-hdmi problem above), and only a seek reopened the device; more
  presses meant more chances to lose the framing. (4) Play also asked the
  TV over CEC when the video was already playing. Changes: pause and play
  are explicit target states on the player (`Mpv::set_paused`: mpv's
  `pause` asked directly, nothing done if it is there already, otherwise
  the change, audio reopened before continuing, and the answer only once
  mpv reports the new state, at most 1 s); `toggle` reads mpv's `pause`
  directly; Play on a playing video does nothing (no CEC, no audio
  restart); the app sends pause or play by what the player last reported,
  disables the button until the answer, and keeps the newest status by
  `seq`. State itself (`loading`/`playing`/`paused`/`buffering`) is still
  derived from `pause` and `core-idle`, which mpv reports reliably;
  `--video-sync` and audio filters are not involved (prmpd sets neither).
  Real-mpv tests (`video::mpv` tests, `--ao=null`) cover rapid pause/play
  round trips (reported state, one audio reopening per continue, none for
  a no-op), continuing without picture at the paused position (fails
  without the fix: a 0.5–0.7 s jump), picture off/on with subtitles hidden
  and frames back at once without a visible pause, and the subtitle modes.
  Not verifiable here: the vc4-hdmi noise itself (needs the Pi, HDMI and a
  receiver).
- *Subtitles at the start* (0.7.1): a player setting `subtitles` (`off`,
  `forced`, `on`; `PUT /player/options`, `status.subtitles`, kept in the
  player state like `tv_standby`, capability `subtitle_default`; default
  `forced`; `prmpctl video subtitles`). `off` starts mpv with `--sid=no`;
  `on` with `--subs-fallback=yes --subs-fallback-forced=no
  --subs-with-matching-audio=yes` (full subtitles in `--slang` order, else
  any; mpv 0.37 would otherwise prefer a forced track in the sound's
  language even when `--slang` names a full one). `forced` starts with
  `--sid=no` and prmpd picks the track itself once mpv has listed the
  tracks: a forced track in the language of the selected sound, else in
  the first of `subtitle_languages` that has one (language codes compared
  across ISO 639-1/-2), else a lone forced track without language, else
  none; when the user changes the audio track, the forced track follows
  unless a full track was chosen. mpv's own options for this differ
  between versions (`--subs-with-matching-audio` became a choice with
  `forced` after 0.37), so prmpd does not rely on them. Forced subtitles
  that exist only as forced events inside a full track (common on
  Blu-ray PGS) are not found this way. `mpv.args` with `--sid` or
  `--subs-fallback` overrides the setting. Every mpv run (next episode,
  next online video, channel) takes the setting anew; the subtitle menu
  changes the track of the running video as before.
- *Resume*: where a video stopped is kept (with the disc title); within
  the last 5 % (credits) or at the end it counts as watched. The app
  offers "Resume at 1:02:03" and "From the start". While the video (or
  one of its disc titles, an episode, an online video, a recording) plays,
  its play buttons in the app follow the playback instead (0.6.18):
  "Pause · 0:12:34" / "Continue · 0:12:34" pause and continue where it is,
  "Now playing" opens the transport, and list rows say "Playing now"; so
  a button never jumps back to the position stored when playback started.
- *Starting*: until mpv plays, nothing of the video is in the status
  (ending the previous video, reading a disc's titles, switching the TV on
  and opening the file or stream take seconds). Meanwhile the status
  carries `starting: {kind, id, name, phase}` (kind `video`, `channel`,
  `recording` or `online`; id the video's, channel's or recording's
  number or the online address; phase `preparing`, `tv`, `opening`),
  set by a guard in each start path and gone (with a status event) on
  success or failure. The app's Now playing shows the name, a spinner and
  the phase ("Switching on the TV…"), then "Opening…" while mpv loads.
- *Status*: `mode` is `"video"` and `video` holds the title, state,
  position, duration, tracks, chapters, disc titles, `recording` (the
  recording's id, when one plays), `picture` (false
  while the picture is off) and `decoder` (0.7.1: `hwdec`, `codec`,
  `width`, `height`, `pixfmt`, `fps`, `dropped`, `decoder_dropped`,
  `delayed`, from mpv's `hwdec-current`, `video-format`, `video-params`,
  `container-fps` and frame drop counters; absent without a picture). The
  drop counters cause a status event only every 50 frames. prmpd logs one
  line per video with the decoding, and warns when a picture of 2160 lines
  (or HEVC 1080p in 10 bits) is decoded in software (the Pi 5's only
  hardware decoder, HEVC, needs FFmpeg's V4L2 request API). Each status
  carries `seq`, counting up per prmpd run: the app ignores a status older
  than the one it shows (the answer to a command can arrive after the event
  for the same change, or the other way round), and starts again at 0 when
  its event socket (re)connects; the app shows a
  video "Now playing" screen and a Videos tab (only if the player reports
  the `video` capability).
- *Sandbox*: mpv runs inside prmpd's Landlock sandbox: it can read the
  video folder and system files, write only its socket and caches in
  prmpd's state and cache directories, and has no network access.
  Encrypted Blu-rays need libaacs and keys in `/etc/xdg/aacs/`. For
  hardware decoding it may also use the V4L2 decoder devices
  (`/dev/video*`, `/dev/media*`), `/dev/dma_heap` and (read-only) udev's
  database in `/run/udev`.
- *Which mpv*: `[mpv] program = "auto"` (default; config version 10
  turned the old default `/usr/bin/mpv` into it) picks
  `/usr/lib/prmp-mpv/mpv` from the optional package prmp-mpv-rpi when it
  is installed, else Alpine's `/usr/bin/mpv`. prmp-mpv-rpi is mpv 0.40
  linked statically against FFmpeg 7.1 with Raspberry Pi OS's patch
  (`--enable-v4l2-request --enable-sand`), the only way to reach the Pi 5's
  HEVC decoder (rpi-hevc-dec, stateless V4L2) until upstream FFmpeg has
  V4L2 request support. CI builds it in the job `alpine-mpv-rpi` for
  Alpine 3.23 when its APKBUILD changes (cached by the recipe's hash) and
  for edge also weekly, since edge's library versions move (an edge build
  failure does not hold up the release; that file is then missing); both
  are attached to each release. Its sources are pinned by checksum. The service
  `prmp-devices` (until 0.8.36: `start_pre` of `prmpd`) gives the `video`
  group the decoder devices and DMA heaps, which some device managers
  leave to root.
- *Output mode and profiles* (0.7.2, `video/picture.rs`): mpv reads
  `--drm-mode` only when its video output starts, and changing the option
  later does not restart it (only a change of `vo` would, a reinit with a
  visible gap). So prmpd decides before mpv starts, from what it knows of
  the source: Blu-ray playlists' stream tables (STN: coding type, video
  format and frame-rate codes, HEVC dynamic range), the DVD title set's
  video attributes (NTSC/PAL, interlaced), or for files a short mpv run
  (`--vo=null --ao=null --pause --aid=no --sid=no`, the `track-list`'s
  `demux-w/h/fps` and codec; cached by path and mtime). The modes come
  from the connector (prmp-display, the same output as the black screen;
  no DRM master needed) and are passed as `--drm-device`, `--drm-connector`
  and `--drm-mode=WxH@R`, which mpv matches to 0.01 Hz with the same
  formula (clock / htotal / vtotal). Auto takes the smallest progressive
  mode the picture fits in (1088 lines fit in 1080), then a refresh rate
  that is a whole multiple of the picture rate (25/30 fps prefer twice the
  rate, so interlaced video is shown field by field), else one of the same
  1000/1001 family, else the TV's preferred rate. Streams: no mode (mpv's
  default, the preferred one). The setting is player state
  (`video_mode`), like `subtitles`.
  Profiles are fixed rules, not load-adaptive: codec HEVC with prmp's
  mpv → `hevc`, any other software decoding → `software`, HDR on an SDR
  output → `hdr`. Options of profiles known at the start go on mpv's
  command line before `[mpv] args` (and those `args` set themselves are
  left out). Once mpv reports the decoder (`hwdec-current`,
  `video-params/gamma`) missing profiles are added with `set` while
  playing. The status reports `video.output` {mode, setting, profiles}.
  OSD: commands over IPC default to `no-osd`, so seeks are sent as
  `["osd-msg-bar", "seek", …]` and pause/continue/chapter changes are
  followed by `show-progress`; `--osd-on-seek=msg-bar`,
  `--osd-duration=2500` and `--osd-bar-align-y=0.85` come before
  `[mpv] args`.
- *Series on disc*: a `.nfo` with `<show>` (or `<tvshow>`) and `<season>`,
  `<disc>` marks a disc of a TV series; without them a name like
  `Show-S2D3.iso` gives season and disc. The discs of a series share
  details and poster (by IMDb ID) but each keeps its own state.
  - *Titles*: mpv 0.37 does not list DVD titles (and plays on past the
    end of a chosen one), so prmpd reads them itself: `VIDEO_TS.IFO` is
    found by its signature near the start of the image, its title table
    gives each title's title set (whose IFO starts at a sector counted
    from `VIDEO_TS.IFO`) and the set's PTT and PGC tables give the
    length. That takes a few sectors and is cached per image. Blu-ray
    titles are its playlists (0.6.9, see below); only if they cannot be
    read do they come from mpv (`disc-title-list`), opened once without
    picture or sound when the app first asks, or seen while playing.
  - *Episodes*: titles that a run of consecutive other titles adds up to,
    and that are clearly longer than each, are "play all"; the rest
    around the typical length of the long titles (0.5–2.2 × the median,
    so double episodes count) are episodes, in disc order, except exact
    duplicates; everything else is an extra. Episode numbers continue
    over the earlier discs of the season in the library ("counted"); if
    one is missing, it is assumed to hold the average ("guessed"); the
    app can set the first number (`PUT /videos/{id}/episodes`). See
    8.13d for the count over discs (0.6.11) and for how episodes are
    told from extras since 0.6.12 (by the disc's structure and the
    season's episode length).
  - *Playing*: a DVD title is played with `--end` at its length, so it
    stops there. After an episode ends, the next episode of the disc
    starts (the display stays with mpv). Resume and watched are kept per
    title as well as per disc; "continue" picks the title where the disc
    stopped, else the first episode not watched. The status names the
    title, the episode and how many follow.
  - *Episode guides*: the player asks TVmaze (`/lookup/shows?imdb=`,
    `/shows/{id}/episodes`: free, no key, CC BY-SA) for names, air dates
    and summaries of the seasons in the library and stores them with the
    series' details, next to what Wikidata knows of the series.
- Not included: video files in the music queue (videos are played one at
  a time, from the Videos tab), and
  menus of Blu-ray/DVD discs (BD-J needs Java; DVD menus would need a
  remote-controlled cursor). Upmix and R128 apply only to music.

**Order.** Formats and outputs (M9) and video (M10) are done; lighting
(M11) is next.

**Blu-ray playlists (0.6.9).** On some series discs libbluray (and so
mpv's `disc-title-list`) lists no titles, so only `bd://` played: mpv's
choice, one episode. prmpd now reads the titles itself
(`video/bluray.rs`): a minimal UDF reader (anchor at sector 256, the
partition and logical volume descriptors, type 1 partition maps, the
metadata partition of UDF 2.50 with its mirror, sparable maps taken as
physical; file entries and extended file entries with short, long or
embedded allocation descriptors and their continuations; file
identifiers in 8- or 16-bit OSTA Unicode) finds `BDMV/PLAYLIST`, and each
`.mpls` gives its play items (clip, in and out time at 45 kHz) and entry
marks (chapters). Titles are the playlists of at least 20 s that play no
clip more than twice (loops, decoys), each sequence of clips once (the
lowest number); a title's id is the playlist number, played as
`bd://mpls/<n>` (`Target::BlurayPlaylist`). Since playlists are told
apart by their clips, two episodes of exactly equal length are both
episodes here (on DVDs the second counts as a duplicate). Switching
titles while playing restarts mpv with the other playlist; when mpv
chose the title (`bd://` on a film disc) the playing playlist is the one
as long as mpv's title. `prmpd --disc-titles IMAGE` prints what is read.
The reader was checked against libudfread (it reads the test images the
same) and images written by genisoimage and mkudffs (1.02, 2.01); real
Blu-ray images are still to be tried.

The title cache (`disc_titles`) has a format 2, `{v, source:
ifo|playlists|mpv, reader, titles}`; format 1 was the bare list. A
Blu-ray whose titles came from mpv (format 1, or format 2 from an older
reader) is read again; its per-title state (resume, watched, the main
title, the disc's resume title) moves to the playlist of the same length
(±0.5 s, only where that is unambiguous on both sides); state that
cannot be placed is dropped rather than left on a playlist number that
means another title.

Episode numbers can be set per title (`PUT
/videos/{id}/titles/{title}/episode {episode}`, capability
`title_episodes`; table `title_episode`): a number makes the title an
episode with that number; the episodes after it count on from it, those
before it up to it (the first title with a number gives the disc's
first episode);
0 makes an episode an extra; null removes the setting. Setting the
first episode of the disc replaces the numbers (not the zeros).
`Titles` reports `playlists` and `episodes_set`; episodes are ordered by
number. TVmaze (keyless, by IMDb ID) already supplies names and summaries
per season and number; TheTVDB and TMDB would need API keys.

### Lighting from the music (M11, experimental)

The goal: lights in the room follow the music — colours that fit the
track (from the cover or the mood), brightness that follows loudness, and,
if it works reliably, pulses on the beat. Everything stays in the local
network; no cloud accounts.

**Options**

| | Philips Hue Bridge (v2 or Pro) + Entertainment API | Zigbee USB stick on the Pi + Zigbee2MQTT | IKEA Dirigera/Tradfri gateway |
|---|---|---|---|
| Latency | ~20–60 ms, steady (DTLS UDP stream to the bridge, which sends Zigbee groupcasts) | 100–300 ms per command, varies; groups help | 200 ms+ via its local API |
| Update rate | 25–50 Hz streamed, up to ~10 bulbs per area at full rate | ~10 messages/s for the whole network before it gets unreliable | low |
| Bulbs | Hue, and many other Zigbee bulbs paired to the bridge (not in entertainment areas unless Hue certified) | almost any Zigbee bulb (Hue, IKEA, …) | IKEA |
| Pi stays offline | yes (bridge is local; set up once with the Hue app) | yes, no extra hub | yes |
| Effort | moderate (DTLS-PSK client, area setup in the Hue app) | larger (MQTT broker, Zigbee2MQTT on Node.js, or a Rust Zigbee stack) | small, but too slow for rhythm |

Rhythmic effects need low and *steady* latency; plain Zigbee commands
are neither (each command is a mesh message, with retries). The Hue
Entertainment API exists for exactly this (games, films, music sync) and
is the recommendation for beat-synced light. A Zigbee stick is fine for
slow scenes (colour per track, gentle loudness changes) and avoids extra
hardware; that can be the second backend.

**How it fits in prmpd**
- *Analysis on the player*: the engine already sees every sample shortly
  before it reaches the HDMI output. A light-analysis tap computes, per
  10 ms frame, the loudness (short-term, from the R128 filter), the energy
  in a few bands (bass/mid/high from the STFT the upmixer already runs) and
  an onset/beat detector (spectral flux with adaptive threshold, tempo
  tracking by autocorrelation so beats can be *predicted*).
- *Latency compensation*: what makes it look rhythmic is that the light
  changes when the sound is heard. The output path has a known delay
  (ALSA buffer + the soundbar's processing, which can be measured once
  with a phone microphone, or set by ear with an offset slider), and the
  light path has its own (bridge + Zigbee). Because playback is from
  files, prmpd can analyse *ahead* of what is heard: it schedules each
  light event at `play time of the beat − light latency`, using the
  predicted beat grid, so even 100–200 ms of light latency can be hidden.
  Precomputing beats per track at scan time (stored like R128 values) is
  an option if live analysis is too heavy.
- *Colours*: a palette per track from the cover (k-means on the album art,
  already loaded for the app), or per genre/mood; brightness follows
  loudness; beats give short pulses or move a colour across the lights in
  the order they stand around the room (left/right like the speakers).
- *Settings in the app*: backend and pairing (press the bridge's button),
  which lights/area, effect (scene per track, ambient, pulse, chase),
  intensity, latency offset with a test pattern (click + flash) to
  calibrate by eye, and "off while video plays".
- *Safety*: a cap on flash rate and brightness change (photosensitivity),
  off by default, lights restored to their previous state when stopped.

**Plan**: first a prototype with a Hue bridge (if available) or a Zigbee
stick: per-track colour scenes, then loudness, then beats with the
calibrated offset; judge by eye whether the beats look right before
building the full settings.

**Implemented (M11)**. The design assumes Zigbee bulbs and a Zigbee USB
stick on the Pi, without a Hue bridge. A vendor's gateway is too slow for
rhythm, so the bulbs are paired to **Zigbee2MQTT** on the Pi (a ConBee
stick, adapter `deconz`), with Mosquitto on `127.0.0.1` as broker.
The crate `prmp-lights` does the rest:

- *Tap*: the engine's output thread hands each block (before the software
  volume, so loudness does not depend on it) with the time it will be
  heard: now + the ALSA delay (about 170 ms of buffer). That lookahead
  already covers most of the bulbs' latency.
- *Analysis* per 10 ms hop: loudness, bass/mid/high energy (biquads),
  onsets by spectral-flux-like energy rise with an adaptive threshold,
  tempo by autocorrelation of the onset curve (60–180 BPM, weighted towards
  120) and the beat phase by a comb, giving a beat grid with a confidence.
- *Colours*: k-means on a 48-pixel thumbnail of the cover, greys dropped,
  similar hues merged; a warm white without a cover.
- *Effects*: **Cover colours** (one colour per bulb per track, 2 s fade),
  **Breathing** (brightness from loudness relative to the track average,
  at most 2.5 changes/s) and **Beat** (a peak on predicted beats when the
  grid is confident, else on strong onsets; at most 2.5 pulses/s; colours
  move on every 8 beats). Intensity scales brightness and swing.
- *Timing*: every command is scheduled at `heard − lead`; the lead (default
  120 ms) is set in the app by eye. Late pulses (> 60 ms) are dropped; a
  token bucket keeps the whole network below 12 messages/s. A Zigbee group
  moves several bulbs with one message.
- *Hand-back*: the bulbs' states (from Zigbee2MQTT's reports, requested
  with `/get`) are saved when the music starts driving them and restored
  4 s after the audio stops, when a video starts, or when the bulbs are
  deselected or the feature switched off.
- *API*: `GET/PUT /lights` (settings, status with tempo, bulbs and groups
  from `bridge/devices` and `bridge/groups`), `POST /lights/identify`
  (blink, then restore), `POST /lights/permit-join` (admin devices). An
  event `{"type":"lights"}` tells other clients about changes.
- *Sandbox*: Landlock allows outgoing TCP to the configured MQTT port
  only.

Tested: the analysis on synthetic drum loops (tempo ±2 BPM, beats within
30 ms), the effects' rates and the restore with a real broker and a fake
Zigbee2MQTT, and the app's API calls against prmpd in CI. Not tested: real
bulbs; the lead needs to be found by eye with the soundbar.

**Tests and diagnostics (0.6.8).** With real bulbs the Beat effect pulsed
only now and then. Three tools find out why, and set the lead:

- *Sync test*: the engine plays a generated signal (`Engine::signal`:
  mono on the front pair, with its own tap) of a 1 kHz click per second
  for a minute; with each click the lights flash (254, then 1 after
  250 ms, transition 0), sent at `click heard − lead`. The click times
  come from the signal's plan and the time its first frame is heard
  (from the tap), and each flash is scheduled only shortly before it is
  due, so a lead changed in the app applies from the next flash. The
  user moves the lead until flash and click coincide.
- *Rate test*: steps of 1, 2, 4 and 8 changes per second (8 each,
  brightness 220/40, a 1.2 kHz or 800 Hz click with each). Every change
  is sent as music is (0.6.9: without APS acknowledgement, see below;
  before, with one) and timed
  (`Network::set_checked`); 0.8 s after each step the lights are asked
  for their level (`read_level`), which must be the last one sent.
  Results per step: due, sent, acknowledged, failed by cause, late,
  skipped, acknowledgement latency, read-back.
- *Statistics, always counted*: the lights runtime counts its commands
  (sent, dropped as late, dropped over the budget, delayed) and what the
  effects made of the music (onsets, strong onsets, pulses on predicted
  beats and on onsets, skipped as too close), with the beat grid's tempo
  and confidence. The Zigbee network (`prmp_zigbee::diag`) counts every
  frame: delivered or not by cause (no APS ack 0xA7, no MAC ack 0xE9,
  channel busy 0xE1, no route, no confirm, …), the stick's confirm
  latency (median, 90 %, max), per device with its last LQI/RSSI, waits
  for a free slot in the stick, disconnects, and the last 50 problems
  (failures, deliveries slower than 500 ms).
- *Debug mode* (`POST /lights/debug {on}`, ends after 30 min): each
  problem is sent to the app at once as `{"type":"lights_problem",
  target, what}` and shown as a message.

The statistics showed the likely cause on paper already: a pulse needed a
grid confidence of 0.3 or an onset of strength 0.5 (1.5 times the
adaptive threshold), and an onset is only known when analysed, often
later than `heard − lead`, so its pulse was dropped as late. Onset pulses
now need strength 0.35 and, when analysed too late for the full lead, go
out at once (counted as "behind the lead") rather than being dropped.

**Prompt delivery (0.6.9).** The diagnostics on a real ConBee III with
a bulb next to it showed lost frames, changes not confirmed, the
bulb taking no changes for seconds, and single changes late. In the
driver: each change was its own task, all sent with an APS
acknowledgement; a frame held its slot in the stick until the bulb's
acknowledgement (or the stick's repeats) came, later frames found no
free slot and waited up to 2 s, and a repeated frame arrived late. A
confirm that could not be read was only tried again at the next state
change or the 5 s poll, and a lost answer held up every command for 3 s.
Now:
- Music changes (`Delivery::Prompt`, `Z2m::set_music`) go without APS
  acknowledgement: the radio's MAC acknowledgement and repeats only,
  confirmed within milliseconds (no MAC ack: 0xE9). They wait at most
  4 × 50 ms for a free slot and 1 s for the confirm. Changes from the
  app and restoring the lights stay acknowledged.
- Each light or group has a lane: its changes go out in order, one at a
  time; changes that arrive meanwhile are merged into the last waiting
  one (later values win, colour replaces colour temperature, brightness
  or colour after "off" switch on, toggles are not merged). Counted as
  `merged`.
- The command timeout is 1.5 s; after a failed read of an indication or
  confirm the flags are read again after 50 ms (up to 20 times), and
  the state is polled every second while confirms are awaited.
Bulbs themselves remain the limit (Trådfri bulbs take a few changes a
second); more mains-powered bulbs strengthen the mesh but do not speed
up one bulb, and an IKEA gateway would add its own latency (CoAP over
DTLS) on the same radio. Tested against the simulator, which now answers
an unreachable device with 0xE9 when no APS acknowledgement was asked
for.

API: `POST /lights/test {kind: sync|rate|stop, force}`, `GET
/lights/diagnostics` (settings, status, music statistics, the running or
last test, Zigbee statistics), `POST /lights/diagnostics/reset`; on the
player `prmpctl lights diag [--reset] [--watch]` and `prmpctl lights test
sync|rate|stop`. The app has a screen for all of it behind the music
lights' settings. Tested: the test plans and click signal, the scheduling
against the lead, the signal playback in the engine, and a rate test end
to end against the simulated stick (acknowledged, read back, restored;
unreachable: every change and the read-back fail, problems reported).

### Managing the Zigbee network: devices, rooms, groups, scenes

Setting up bulbs through Zigbee2MQTT's own frontend is awkward on a TV
box that never goes online, so the app has a **Lights** tab that does the
day-to-day management through prmpd.

**Model.** Zigbee2MQTT stays the single source of truth for devices,
names and group membership; prmpd keeps only what Zigbee2MQTT has no place
for, in `state_dir/lights.json` (written atomically):

- per group id: whether it is a **room** (a light is in at most one room;
  other groups may cross rooms), the **remotes** assigned to it (by IEEE
  address, so renames do not break them) and its **scenes**;
- a scene is a name and, per member IEEE address, the Zigbee2MQTT `set`
  payload that restores it (state, brightness, colour as xy or colour
  temperature), captured from the last reported states.

Entries for groups or devices that disappear from Zigbee2MQTT are pruned.
Which lights follow the music (“Lighting from the music”) is stored as before, plus an optional
room: then the room's members and its group are used.

**Requests.** prmpd sends Zigbee2MQTT's bridge requests
(`bridge/request/…` with a `transaction`, answered on `bridge/response/…`,
15 s timeout): `permit_join`, `device/rename`, `device/remove` (with
`force` for devices that do not answer), `device/bind`/`unbind`,
`group/add`, `group/remove`, `group/rename`, `group/members/add`/`remove`.
`bridge/event` (joined, interview, left) and `bridge/info` (permit-join
countdown) are passed to the app as `{"type":"zigbee", …}` events, which
the add-device guide follows live. Names are checked before they reach
Zigbee2MQTT (1–64 characters, no `/ + #`, not `0x…`, not `bridge`).

**Remotes.** Since 0.6.10 prmpd acts on a remote's buttons itself, for
the remote's room (see "Remotes through prmpd" below). Assigning a remote
to a room binds it to the coordinator (`device/bind` to `Coordinator`)
and out of any group. Battery remotes are often asleep; a failed bind is
reported, can be retried after a button press, and is retried by itself
at the next one. Button presses arrive as `action` in the remote's state.

**API** (all under `/api/v1`):

| Request | What | Role |
|---|---|---|
| `GET /lights` | settings, status, devices (kind, features, state, room), groups (members, room, remotes, scenes, combined state), permit-join seconds left | any |
| `POST /lights/control` | `{target, state, brightness, color:{hex}, color_temp, transition}` for a light or group by name | any |
| `POST /lights/groups/{id}/scenes/{sid}/recall` | recall a scene | any |
| `POST/PUT/DELETE /lights/groups/{id}/scenes[/{sid}]` | save the current state as a scene, rename or recapture, delete | any |
| `POST /lights/permit-join` | `{seconds}`, 0 stops | admin |
| `PUT /lights/devices/{ieee}` | `{name}` or `{room}` (lights move between rooms; remotes are re-bound) | admin |
| `DELETE /lights/devices/{ieee}?force=` | remove from the network | admin |
| `POST /lights/devices/{ieee}/bind` | bind a remote to its room again | admin |
| `POST /lights/groups`, `PUT/DELETE /lights/groups/{id}` | create (`{name, room, members}`), change name, members (IEEE) or room flag, delete | admin |

Errors from Zigbee2MQTT map to 502, a missing answer to 504 and a missing
broker to 503.

**App.** Room cards with switch and dimmer; a room screen with each
light's switch, dimmer and colour (colour wheel or white temperature),
scenes, members and remotes; a device screen (details, signal, battery,
last button, rename, room, remove); a three-step guide for adding a bulb,
a remote or another device, with reset instructions per kind, a
three-minute search and naming and room choice as soon as the device has
joined; a list of plain groups. The music settings moved behind the Lights
tab's menu.

**Tests.** Unit tests for the parsing of Zigbee2MQTT messages, events and
the store; `ci/fake-z2m.py` imitates Zigbee2MQTT (devices, groups, all
bridge requests used, a bulb that joins during permit-join) for prmpd's
tests and the app's live API test against the real prmpd.

**Built-in coordinator (0.3.0).** Setting up Zigbee2MQTT (Node.js,
Mosquitto, its YAML) proved too fiddly, so prmpd can drive the stick
itself (`lights.zigbee_device = "auto"`, crate `prmp-zigbee`). It is a
deliberately small subset of what Zigbee2MQTT does:

- *Link*: the deCONZ serial protocol (SLIP frames with checksum, 115200
  baud) of the ConBee II/III firmware: parameters, network state, APS
  data requests, confirms and indications, polled via the device-state
  flags; the firmware watchdog is fed every four minutes.
- *Network*: on first start prmpd forms a network (coordinator, random PAN
  ID, extended PAN ID and network key, channel `zigbee_channel`) and keeps
  it with the devices, names, endpoints and groups in
  `state_dir/zigbee.json` (mode 0600). If the stick holds other network
  parameters, prmpd's are written back.
- *Devices*: a device announcement starts an interview (active endpoints,
  simple descriptors, Basic cluster vendor and model, colour capabilities
  and colour-temperature range). Lights are recognised by the On/Off,
  Level and Color Control clusters; remotes by On/Off/Level/Scenes client
  clusters, which are bound to the coordinator. No device database: what
  follows the standard clusters works, quirks of single models do not.
- *Control*: Zigbee2MQTT's `set` payloads (state, brightness, colour as xy
  or hex, colour temperature, transition) become ZCL commands, to a device
  or a group (multicast); attribute reports and reads update the state.
  Remote commands become Zigbee2MQTT-style action names (`toggle`,
  `brightness_up_click`, `arrow_left_click`, ...).
- *Management*: permit join (coordinator and broadcast), rename (only in
  the store), leave/remove (forced for unreachable devices), groups via the
  Groups cluster, binding remotes to groups or (0.6.10) the coordinator.
  Relative level changes (`brightness_step`, `brightness_move`, with
  `"stop"`) become Step/Move/Stop with on/off.
- *Front*: `prmp-lights` keeps its interface; its `Z2m` dispatches either
  to MQTT or to the built-in network, whose requests mirror Zigbee2MQTT's
  bridge requests, so `lights.rs`, the API and the app are unchanged.
- *Sandbox*: the stick's resolved device path is added to Landlock's
  read-write list; the `prmp` user is in `dialout`. A stick that comes
  back under the same path after replugging is reopened.
- *Tests*: unit tests for framing, ZDO/ZCL and payload conversion; a
  simulated stick (`sim.rs`, a socket pair with simulated bulbs and a
  remote) drives formation, joining, interview, control, groups, binding,
  actions, removal, unplugging and a restart. Not tested yet: real
  hardware; `lights.zigbee_log_frames` logs every frame for diagnosis.

### In-app help

Each screen has a **?** button in its top bar that opens a help page
about that screen; pages link to each other and to an index. The pages are
small Markdown files in `android/app/src/main/assets/help/<language>/`
(`#` title, `##` headings, bullets, `**bold**`, links to other topics),
rendered by a small parser in the app, so they can be edited without
touching code. English is the fallback for missing translations. A unit
test checks that every language has the same topics, that every page
parses, that every link and every topic used by a **?** button exists, and
that every page can be reached from the index.

### Live TV (IPTV, M12)

Channels that the provider sends over the home network (Init7, for
example, as multicast) play in mpv like videos, so the hand-over of
display, audio device, power and lights is the same. `[live_tv] enabled = true`
turns it on; it works without a video library.

- *Channel list*: imported from the provider's M3U playlist, either with
  `prmpctl live-tv import FILE` or from the app, which downloads the playlist on
  the phone (the player stays offline) or reads a file, and sends it to
  `POST /tv/channels/import` (admin devices). Only stream URLs are taken
  (udp, rtp, rtsp, http, https); name, logo (http(s) only) and group come
  from `#EXTINF` (`tvg-logo`, `group-title`, `tvg-name`) or `#EXTGRP`. The
  list lives in `state_dir/tv.db`; importing again keeps the id and the
  hidden flag of channels with the same URL. Channels are numbered in list
  order, hidden ones skipped. Since 0.7.17 it is one list from any number
  of sources (importing can add instead of replace), edited channel by
  channel, and importing again also keeps a guide ID set by hand when the
  playlist has none (0.7.17).
- *Watching*: `POST /tv/play` starts mpv with the stream; next/previous
  (app, remote) step through the visible channels, wrapping around; seeking
  is refused. Switching restarts mpv on the new stream (about a second)
  without giving the display back. The video status carries the `channel`.
  A channel without a picture after 10 s gives a `tv_no_signal` error event
  (mpv keeps waiting, the user can switch on; since 0.8.35 the channel is
  opened again, 0.8.35).
- *Remote (HDMI-CEC)*: CH+/CH− switch channels (and start TV with the last
  channel); up/down do the same while TV is on, since not every TV passes
  the channel keys on; the number keys choose a channel by number after a
  1.5 s pause.
- *Sandbox*: multicast needs no TCP; for http/rtsp channels the ports go
  into `[live_tv] tcp_ports` (Landlock allows connections only to listed ports).
- *RTSP*: mpv runs with `--rtsp-transport=lavf` (since 0.8.19):
  RTP over UDP first, as a FRITZ!Box requires, TCP as ffmpeg falls back.
- *App*: a top-level tab Live TV (0.6.0; before, a part of the Video tab):
  channels with logos, groups and search;
  admin devices import the list and choose the channels shown. Now playing
  shows the channel, with channel up/down instead of seeking.
- *Programme guide (0.5.0; fetched by the player since 0.6.14)*: an XMLTV
  file (plain or gzip-compressed). Until 0.6.13 each app fetched it when
  switched on there and uploaded the result; that left the job to
  whichever phone happened to have it on (several, or none). Now an admin
  device sets the address on the player (Settings → Online → TV guide;
  the app suggests the TV7 EPG data for Swiss channels, an XMLTV file
  rebuilt nightly, github.com/mathewmeconry/TV7_EPG_Data; any XMLTV
  address works), and the player fetches it only when asked ("Update
  now", `POST /tv/guide/update`) and, if "Update automatically" is
  switched on, whenever its guide is older than the chosen interval
  (3–168 h, default 12; looked at every 10 minutes, the first time a
  minute after start, and at once when the address or schedule changes;
  a guide from another address counts as missing; after a failure it
  waits 30 minutes, doubling up to the interval, before trying again). Without an address, with automatic
  updates off (the default) or with `[downloads] enabled = false` it
  fetches nothing by itself. The address, the schedule and the last
  attempt are kept in `state_dir/tv-guide-source.json` (`version` 1).
  `prmpd/src/xmltv.rs` reads the file as a stream (quick-xml; at most
  64 MiB downloaded and 768 MiB unpacked; UTF-8 or ISO-8859-1), pairs
  guide channels with the player's by the playlist's `tvg-id` (kept as
  `epg_id`) or by name (letters and digits, without "HD"/"UHD"/"4K", an
  "@SD"-like variant and a ".ch"-like country), turns `episode-num`
  (`xmltv_ns` counted from 0, `onscreen` as it is) into "S2 E5", fills a
  missing stop with the next start, and keeps 3 h back to 7 days ahead.
  The result goes through the same check as an upload (known channels,
  sane times, clipped texts) and is kept 30 h back (12 h until 0.8.36) to 16 days ahead in
  `<metadata>/tv/guide.json` (0.6.0; was `state_dir/tv-guide.json`).
  `GET /tv/guide/source` shows the address, schedule, the stored guide's
  time and source, whether an update runs, the last attempt (time, error
  or how many programmes for how many channels, of how many channels in
  the guide) and the next scheduled one; `PUT /tv/guide/source` (admin)
  changes `url`, `auto`, `every_hours`; events `{"type":"tv_guide",
  "running":…}` at the start and end of an update and `tv` when the guide
  changed; capability `tv_guide_source`. `PUT /tv/guide` (any paired
  device; at most 48 MiB) still takes a guide prepared elsewhere, as the
  apps sent it until 0.6.13. Served:
  `GET /tv/channels` adds the next three programmes per channel and when
  the guide was fetched; `GET /tv/guide?channel=&from=&to=` lists one
  channel's programmes; `DELETE /tv/guide` (admin) removes it (the
  address stays). `prmpctl live-tv guide [show|set URL --auto on|off
  --every H|update]` does the same on the player. The app's settings
  format 3 hands a guide switched on in an older app over to the player
  once: on the first connection to a player without an address, an admin
  device sends its address with `auto` on; the local setting is dropped
  either way. The list shows now/next with progress, a per-channel guide
  by day with descriptions, and Now playing the programme on air; the TV
  shows channel and programme on switching (mpv `show-text`).

- *Recordings (0.6.0)*: `[recordings] path` switched them on; since
  config version 19 (0.8.6) `[recordings] enabled` does, like the other parts. A planned
  recording (`POST /recordings` with channel, start, stop, title; from the
  guide, or "record the rest" of what runs) is started by a 2 s scheduler
  `start_early_minutes` before and ended `end_late_minutes` after the
  programme (at most 8 h). The stream is stored as sent: for `udp://@` and
  `rtp://@` channels prmpd joins the multicast group itself (socket2,
  `SO_REUSEADDR`/`SO_REUSEPORT`, so mpv can show the same channel at the
  same time), strips RTP headers and writes the MPEG-TS packets; other
  URLs are copied by `ffmpeg -map 0 -c copy -f mpegts` when ffmpeg is on
  the PATH (all tracks), else by `mpv --stream-record` (the selected
  tracks; only key frames decoded, `--vd-lavc-skipframe=nonkey`, since with
  no frames at all mpv misses the end of the stream). Up to 0.6.12 this was
  `mpv --stream-dump`, which for HLS stores only the playlist (about 1 kB,
  "done" after a second): since 0.6.13 finished recordings under 64 KiB
  are removed when prmpd starts and listed as failed. A stream that ends
  early or does not grow for 60 s is opened again while the programme
  lasts (5–30 s apart; the pieces are appended, MPEG-TS can be joined),
  and five attempts in a row with almost nothing fail the recording; a
  recording with breaks is kept as done with a note. Load: one UDP socket
  (or one ffmpeg copying) and sequential writes of 1–2.5 MB/s per
  recording, no decoding with ffmpeg; a USB 3 SSD writes
  >300 MB/s. Before and during a recording the space is checked against
  `max_gb` (all recordings) and `keep_free_gb` (the disk); a recording
  that would exceed either ends as `failed` with the reason, and no more
  than `max_parallel` run at once. A channel sending nothing for 20 s
  fails the recording too. The list (`state_dir/recordings.db`) has the
  states scheduled, recording, done, failed; recordings running when
  prmpd stopped are marked done with what they got. Files are named
  `YYYY-MM-DD HH.MM Channel - Title.ts` with a `.ts.json` note, and
  notes found without a database entry are adopted (after a reinstall).
  `GET /recordings` (list, space, the one playing), `POST
  /recordings/{id}/stop`, `DELETE /recordings/{id}`, `POST
  /recordings/{id}/play` (resume position kept per recording); event
  `recordings`; capability `recordings`. The app lists them under Live TV
  and has a record toggle next to every programme in the guide and for the
  programme on air in Now playing; it matches planned and running
  recordings from `GET /recordings` by channel and end time (the start of
  a programme on air is when recording was asked for).

## 0.6.0

### Metadata folder

Until 0.5.0 each phone kept its own copies of data fetched online (lyrics,
MusicBrainz pages); film details and posters were in the player's state.
Now the player keeps all of it in one folder of plain files,
`[metadata] path` (default `state_dir/metadata`), which is meant to be
backed up and survives reinstalls; the libraries are never written to:

- `video/imdb/<tt…>/details.json`, `poster.jpg|png` (films and series by
  IMDb ID, shared by all discs of a series), `video/files/<video path>/…`
  (videos without an IMDb ID);
- `music/<track path without extension>.lrc` (synced), `.txt` (plain) or
  `.none` (looked up, nothing found / instrumental), with the source in the
  first line;
- `musicbrainz/<kind>/<mbid>.json` (pages the app showed);
- `artists/<MBID or name>/image.jpg|png` and `info.json` (pictures of
  artists the player downloaded when asked, with author and licence, or
  "nothing found" / "removed"; 0.7.1);
- `tv/guide.json`;
- `export/<video path without extension>.prmp.toml`: metadata files of
  the videos, written on request (0.6.11, see 8.13d).

Phones fetch lyrics and MusicBrainz pages online and store the result on
the player (`PUT /library/tracks/{id}/lyrics`, `PUT
/metadata/musicbrainz/{kind}/{id}`); film and series details the player
downloads itself when asked (0.6.14, “Other inputs and outputs”; before, phones uploaded them
with `PUT /videos/{id}/details|poster`). Every other phone then reads it
from there, so each item is fetched once for the household. Settings →
Online → "Fetch all metadata now" fills the folder in one run (the
player's job for films and series with an IMDb ID and no details,
`POST /videos/lookup_missing`; lyrics of tracks never looked up,
`GET /lyrics/missing`, from the phone). prmpd moves the old
places (video_details in videos.db, the posters folder, the lyrics table,
tv-guide.json) into the folder once. A later version may offer the folder
as a source next to the libraries' own files.

### Running as a user

prmpd chooses its configuration: `--config`/`PRMP_CONFIG`; else, for a
user other than root, `$XDG_CONFIG_HOME/prmp/prmp.toml` if it exists or if
`/etc/prmp/prmp.toml` does not; else `/etc/prmp/prmp.toml`. A
configuration outside `/etc` puts the default state, cache and admin
socket in the XDG directories (`$XDG_STATE_HOME/prmp`,
`$XDG_CACHE_HOME/prmp`, `$XDG_RUNTIME_DIR/prmp/admin.sock`); prmpctl finds
that socket. The Landlock sandbox works the same for any user. See
INSTALL.md for the trade-offs.

### Films: .nfo diagnostics

A `.nfo` that is not used is now reported: the video carries `nfo` (the
file read) and `nfo_problem` (unreadable, neither XML nor an IMDb link, no
IMDb ID), shown in the app and logged. Files in UTF-16 (with or without
BOM) and Latin-1 are decoded; manual rescans re-read every `.nfo`, not only
changed ones (a file whose timestamp did not change, or that became
readable only after a permissions fix, was skipped before).

### Home-screen widget

An Android app widget (RemoteViews, no extra library) with one button per
chosen light, room or group (kept per widget on the phone by IEEE address
or group id, so renames follow). A tap reads the current state
(`GET /lights`) and sends the opposite (`POST /lights/control`); buttons
show on/off/unknown. Widgets are redrawn after a tap, every 30 min, and
on `lights` events while the app is connected.

## 0.6.1

### Watching the libraries, keeping clients in step

prmpd watches the music and video folders with inotify (the `notify`
crate, recursive). Changes (created, written, moved, removed; not access
times, not hidden partial files such as rsync's, not prmpd's own state,
metadata and recordings folders) start the usual incremental scan once
nothing changed for 5 s, at the latest 2 min after the first change; a
running scan delays it. The scans announce themselves as before
(`library`/`videos` events), so open apps reload. Where inotify is not
available (some network file systems) or the watch limit
(`fs.inotify.max_user_watches`) is reached, prmpd says so in the log and
rescans stay manual. Landlock does not restrict inotify.

Every change made through the API is announced over the event socket
(`status`, `queue`, `library`, `favorites`, `playlists`, `videos`, `tv`,
`recordings`, `lights`, `devices`, and since 0.6.1 `lyrics` with the
track). Apps hold the socket only while in the foreground; after a
reconnect they reload everything shown, since events sent meanwhile were
missed.

### Zigbee network setup

Compared with zigpy-deconz, formation lacked three things: the trust
centre link key (`ZigBeeAlliance09`, parameter 0x19 with the stick's
address), which bulbs need to receive the network key when joining; the
coordinator's NWK address 0x0000; and an endpoint descriptor in the
stick's first slot (parameter 0x13: endpoint 1, HA, configuration tool).
Also, like zigpy-deconz, the security mode is no longer written on a
ConBee III (firmware platform 0x09). The link key and endpoint are
written on every start, so a network formed by an earlier version is
fixed without forming it anew. Permit-join is logged.

The actual cause of bulbs not joining on a ConBee III (0.6.2): APS data
requests were sent without the transmit option "use network key
security" (0x02), which zigpy-deconz sets on every frame. The ConBee III
(EmberZNet underneath) drops such frames with confirm 0xA7, among them
the Mgmt_Permit_Joining_req broadcast, which on this firmware is what
opens the network (writing parameter 0x21 alone does not). The link
layer now sets the option on every request; the simulator drops
unsecured frames like the stick; a failed permit-join broadcast is
reported to the app instead of searching in vain. Formation now pauses
2 s between leaving and starting the network, as zigpy-deconz does.

That did not suffice (0.6.3): the broadcast still came back with 0xA7,
and closing joining on that failure made things worse. Now a failed
broadcast is only a warning and the stick's own permit (0x21) stays
open; the request carries trust-centre significance 0, as zigpy sends
it. A network the stick already runs is checked at every start (NWK
address 0x0000, designed coordinator, our network key) and the result
logged with the security mode; if anything is off it is formed afresh
with the stored parameters. The Zigbee store (`zigbee.json`) now has a
`version` (2): a store without one comes from 0.6.2 or earlier, whose
networks on a ConBee III could run with the security mode written, so
the network is formed afresh once (same PAN, channel and key, so paired
devices stay) and the store is marked version 2.

Still no join with 0.6.3 (0.6.5). Zigbee2MQTT users see the same on
ConBee III firmware 0x2653…–0x2655…: the permit-join broadcast fails
with ApsNoAck (0xA7), and joining starts only when the request goes to
the coordinator alone (Koenkk/zigbee2mqtt#29711). Parameter 0x21 does
not open this firmware's stack. So `permit_join` now first sends the
Mgmt_Permit_Joining_req unicast to 0x0000 and waits for the stick's
Mgmt_Permit_Joining_rsp (logged: accepted, refused with status, or no
answer), then broadcasts to routers as before; the broadcast's failure
is only a warning when the stick did not accept. The simulator behaves
like that firmware: the broadcast fails, the unicast to itself is
answered and recorded.

The answer to that unicast (0.6.6) on firmware 0x26510900: the stick
passes the request up to the host as an indication and answers 0x80
(NOT_SUPPORTED), so on this firmware parameter 0x21 is what opens it
(read back and logged now); the broadcast still fails with 0xA7. The
stick's firmware changelog lists "Fixed a bug relating to failed join
and rejoin attempts" for 0x26540900, so prmpd warns about ConBee III
firmware older than the current stable 0x26550900 and INSTALL.md
describes the update.

With firmware 0x26550900 (0.6.7) the stick's own ZDO answers the
unicast itself, with 0x80, INV_REQUESTTYPE (not NOT_SUPPORTED as
assumed before): 0.6.3 had switched trust-centre significance to 0
after zigpy, while the specification wants it always 1 (as
zigbee-herdsman sends it). It is 1 again; the simulator refuses 0 like
the stick. The broadcast's 0xA7 is likely harmless: the older
zigbee-herdsman that users report working on ConBee III ignored it and
opened joining with parameter 0x21 alone. Parameter 0x21 cannot be read
back (status 4). To rule out radio trouble, a `lights.zigbee_channel`
other than the stored one now moves the network there while no device
is paired (same PAN and key); with paired devices it stays and warns.

## 0.6.4 Devices and stalled playback

Running as a user, mpv started but showed nothing, and without HDMI
output mpv never reported a position, so the app showed "loading"
indefinitely. Missing groups were the first suspect (`render` does not
exist on every Alpine system, and `/dev/cec0` was already `video`), so
the cause is still open; the checks below make it visible.

The cause (0.6.6): the TV was in standby and had dropped HDMI hotplug,
so the CEC adapter had no physical, hence no logical address;
`wake_tv` failed with "not connected" and prmpd played without power
control, into a TV that was off. The Linux CEC framework lets an
unconfigured adapter (without `CEC_CAP_NEEDS_HPD`) transmit from
Unregistered to the TV (header 0xF0), which is enough for
`<Image View On>`. prmpd now does that, waits up to 20 s for the
kernel to claim an address after hotplug, then makes itself the active
source. Now prmpd checks at
start that it can open the DRM nodes, sound devices, CEC device and
Zigbee stick and logs each one it cannot open with the group to join;
and an mpv run that has not started playing after 60 s is ended with
an error (`video_error`) instead of loading for ever (and not retried as
the other disc format).

## 0.6.10 Remotes through prmpd, music without broadcasts

**Remotes through prmpd.** IKEA Trådfri remotes keep a single binding.
The interview binds them to the coordinator (so prmp hears the buttons);
binding them to the room's group as well then failed or was ignored, and
on/off had no effect although the buttons arrived. Now prmpd translates
a remote's actions for its room: `on`/`off` and `toggle` (off if any
light of the room is on) go to the room's group; `brightness_*_click`
steps by 40 (0.3 s), `*_hold` moves at 80/s until `*_release` stops it
(then the lights are read back); the arrows step through the scenes as
before. Switching the music room off with a remote also turns the music
lights off, so the effects do not switch it on again. Indications sent
to a group (a remote still bound to one) are flagged (`group: true` on
the action): their on/off/level part is not repeated (the lights acted on
it), and the remote is rebound to the coordinator while it is awake.
`lights.json` got a format `version` (2): loading a version-1 file
marks every remote in a room for that rebinding (`rebind`), done at its
next button press, and writes the file back.

**Music without broadcasts.** The user's report: fine for 10–15 s, then
growing delays and losses, while manual switching works. A group command
is an APS groupcast, i.e. a network broadcast; routers keep each
broadcast in their broadcast transaction table (some 8–16 entries,
~9 s), so a sustained rate above about one per second fills it and
everything, unicasts included, is then delayed or lost: exactly the
10–15 s onset. So effects that follow the music address each light by
unicast (`Effects::each`); groups remain for track colours, scenes,
switching and remotes. Further:

- *Pulse* sends one command per light and beat (alternately up with
  transition 0 and down with a fade of 0.8 periods) instead of two.
- *Ambient* changes at most once a second (was 2.5/s), with 1 s fades.
- *Adaptive pacing* (prmp-lights `Runtime::paced`): each light has a
  gap between music changes (300 ms – 2 s). A change for a light whose
  previous one is still in its lane (`Z2m::busy`, own coordinator only)
  is dropped and the gap grows ×1.5; each change sent shrinks it by
  25 ms. Diagnostics: `dropped_pace`, `slowed`, `pace_ms`.
- *Mood* (new effect): every 6 s each light fades over 6 s to its cover
  colour (rotating one light on every third change), mixed by up to 35 %
  × intensity towards warm (more bass than treble, from the ~2 s band
  averages) or cool, at 1/2–1 × the base brightness by the ~2 s loudness
  against the track's average (±6 dB). A jump of 6 dB brings the change
  forward (at least 1.5 s after the last, 1.5 s fade). About 10 commands
  a minute per light, sent acknowledged (not droppable).

## 0.6.11

### Atmospheres and widget scenes

**Atmospheres.** Without music, a room's lights can drift slowly through
a palette ("Jungle", "Ocean", …). A runner per room (`prmp-lights`
`atmosphere::Drift`, driven by the lights runtime's 250 ms tick) gives
each light its own rhythm: every period T (slow 20 s, medium 10 s, fast
5 s; since 0.7.8 a continuous speed from 60 s to 2 s, see 8.13m; each
time × 0.8–1.2) the light fades over that period to another
colour of the palette (not its own, and where the palette allows not a
neighbour's in the room's order) and to the other end of its breath:
alternately the brightness (1–254, the peak) and brightness × (1 − depth),
± 6 %. The first change after a start switches the light on and fades
over 2 s, the lights 0.4 s apart; after it each light waits 2 s plus a
random part of T, so the lights fall out of step. Colours keep their hue
and saturation at full value (the bulb's level is the brightness).

*Zigbee budget* (see 8.13b): every change is a unicast to one light,
never a group command (a broadcast), sent acknowledged (`Z2m::set`, not
droppable) through the runtime's queue and token bucket; one change per
light per period, i.e. 3–15 a minute (since 0.7.8 1–30, and at most 4
a second for all atmospheres together, see 8.13m). Unit tests check unicast only,
the rate bound over ten minutes per speed, palette use, neighbours, the
fade lasting until the next change, and breathing; an integration test
against the simulated stick checks that the frames are unicasts with APS
acknowledgement and that nothing follows a stop.

*Interplay.* Lights the music (or a test) drives are left alone: the
runner pauses them and, once the music has restored them (its saved
state is the atmosphere's last colour), goes on 1 s later (staggered)
without switching them on. A light reported off is skipped (switched off
by hand); the others go on. Stopping restores nothing: the lights stay as
they are. Switching the room off (app, widget, `POST /lights/control` on
the room's group, or a remote's off/toggle), colouring the room or
recalling a scene (app, widget, remote arrows) stops the atmosphere;
dimming the room or a remote's brightness click sets its brightness. A
scene recalled right after a stop is sent 300 ms later, after a change
that may still be under way.

*Palettes.* Built in, with fixed IDs that the app translates: `jungle`
(greens, a little yellow and teal), `desert` (sand, amber, ochre, warm
orange), `ocean` (deep blue, cyan, teal, slate), `sunset`, `fire` (fast)
and `aurora`, each with its speed, brightness and depth as defaults. The
user's own (`custom-N`, a name, 2–8 colours, the same defaults) are kept
in `lights.json` with the atmosphere running per room, so it resumes
when prmpd starts. `lights.json` is now format 3; the migration from 2
adds empty palettes and no running atmosphere. (Since 0.6.12 the
built-in ones are stored too, see below.)

*API* (any role, like scenes; the first two also on the admin socket):

| Request | What |
|---|---|
| `GET /lights/atmospheres` | `{palettes, rooms: [{id, name, atmosphere}]}` |
| `POST /lights/groups/{id}/atmosphere` | `{palette, speed?, brightness?, depth?}` starts or changes a room's atmosphere (unset: the palette's); the lights JSON |
| `DELETE /lights/groups/{id}/atmosphere` | stop it |
| `POST /lights/palettes` | `{name, colors: ["#rrggbb"], speed, brightness, depth}`; the lights JSON with `palette` (its ID) |
| `PUT/DELETE /lights/palettes/{id}` | change or delete one (since 0.6.12 a built-in one too; deleting stops atmospheres with it and drops it from shortcuts) |
| `POST /lights/palettes/restore`, `POST /lights/palettes/{id}/restore` | (0.6.12) bring back all built-in palettes or one: deleted ones return in their place, changed ones are reset; the user's own stay (the first also on the admin socket) |
| `PUT /lights/groups/{id}/shortcuts` | (0.6.12) `{palettes: [id]}`: the palettes a room offers on the rooms overview, in order (known IDs, rooms only) |
| `POST /lights/groups/{id}/next-scene` | `{step: 1 or −1}`: the next or previous scene, like a remote's arrows; the lights JSON with `scene` |

`GET /lights` adds `palettes` (`[{id, name, colors, speed, brightness,
depth, builtin, renamed, changed}]`) and per group `atmosphere`
(`{palette, name, speed, brightness, depth, paused}`, `paused`: the music
has its lights), `scene` (the scene last recalled, until its lights are
changed by hand; not kept over a restart) and `shortcuts` (0.6.12).
Every change emits the `lights` event. On the player: `prmpctl lights
atmosphere [list|start ROOM PALETTE [--speed --brightness
--depth]|stop ROOM|restore]`.

*App.* A room's page has an Atmosphere section (palette chips, speed,
brightness, breathing, stop; "paused while the music plays"); room cards
show the running one; the Lights tab's menu leads to Atmospheres, the
palette list with an editor (name, colours with the lights' colour
picker, defaults; built-in ones can be copied).

*Editable defaults and overview shortcuts (0.6.12).* The built-in
palettes are ordinary palettes now: `lights.json` format 4 stores them
(seeded with their fixed IDs, ahead of the user's own), so they can be
changed, renamed and deleted like any other; at most 40 palettes in all.
`atmosphere::builtin()` remains the defaults that "restore" brings back:
a deleted one returns after the built-in ones before it, a changed one
is reset, the user's own are not touched, running atmospheres follow.
The migration from 3 seeds the built-in palettes and keeps the user's
own, `next_palette` and the running atmospheres (their IDs still
resolve). On loading, running atmospheres and shortcuts whose palette is
gone are dropped (and written back). The app names a built-in palette by
its ID in its language while `renamed` is false (the server compares
with the built-in name; the editor sends the name only when it was
edited), so "Ocean" stays "Ozean" in German until the user renames it.
`ocean` is called "Ocean" in the app now (was "Ocean and rain").

Each room has `shortcuts`, palette IDs it offers on the rooms overview:
on the player in `lights.json` like scenes, so every phone sees the same
(not an app preference: a household shares rooms, and the chips are the
room's quick actions like its scenes). Default none, to keep the overview
calm; the running atmosphere is shown as a chip as well when it is not
among them, so it can be stopped there. On the room card the chips
follow the scene chips (palette dots and name; tap starts, tap on the
running one, outlined, stops). They are chosen on the room's page under
Atmosphere, "On the overview" (a checklist in palette order). Deleting a
palette or making the room a plain group drops its shortcuts. A widget
button for a deleted palette shows as unknown (grey) and does nothing.

**Widget.** Besides switching lights, rooms and groups, a button can
recall a scene of a group (amber while it is the one last recalled),
step to a group's next scene, or start and stop an atmosphere of a room
(amber while it runs). The configuration screen lists the switches, then
per group its scenes and "next scene", then per room the palettes; the
chosen buttons are ordered with arrows. The stored buttons got a format
version (`version` in the widget's preferences, as `settings_version`):
format 2 adds the kinds `scene`, `next_scene` and `atmosphere` with
`group`, `scene` and `palette`; migrating from 1 gives group buttons
their `group`.

### Episodes across discs and metadata files

**Episode numbers over the discs of a season.** A disc's first episode
number used to be counted over the earlier discs only when all of them
were in the library and none had numbers of its own; otherwise it was
guessed as 1 + (n − 1) × (episodes on this disc), which missed on most
discs n > 1 (a missing or unreadable disc, a last disc with fewer
episodes, numbers set on an earlier disc being ignored, discs named only
by their files not grouped). Now (`VideoLibrary::season_start`,
`count_over_discs`):

- The discs of a series and season are those with the same IMDb ID (else
  the same title, ignoring case) and season, by their disc number. A
  series disc named only by its file (`Some_Show - S1D2.iso`) is now
  called after what comes before season and disc ("Some Show"; else the
  folder), so its discs belong together (the app groups them the same
  way, by IMDb ID or title).
- Disc n starts at 1 + Σ over discs 1…n−1 of their episodes of the
  season, each disc classified as its own page shows it (`classify_titles`
  plus the numbers set per title). A disc with numbers of its own (a
  first number, or numbers per title) restarts the count: the next disc
  starts after its highest episode, whatever came before. Numbers set on
  the disc itself always win.
- A disc missing from the library, or whose titles cannot be read, counts
  as the rounded average of the known discs of the season (all of them,
  this one included); the result is then `guessed`, else `counted`.
- `GET /videos/{id}/titles` reports `episode_basis`: per earlier disc
  (from disc 1 or the last disc with numbers set) `{disc, video?,
  episodes, first, last, from: set|counted|guessed}`, `video` absent for
  a disc not in the library. The app shows it below "Episodes" ("Disc 1:
  1–4, Disc 2: 5–8?"; a tap on an estimate opens "Number the
  episodes…").
- Nothing is stored for the count: the titles of every disc are cached
  in `disc_titles` (by size and modification time of the image, so a
  changed image is read again), classifying them takes microseconds, and
  the count is made when a disc's titles are asked for, so it follows
  added, removed and renumbered discs at once (clients reload on the
  `videos` event that every change sends). After each scan prmpd reads
  the titles of series discs not read yet (IFO or playlists, a few
  sectors each, on the scan's blocking thread); images that cannot be
  read are remembered (in memory, by size and time) and not tried again.

**Episodes of another season.** `PUT /videos/{id}/titles/{title}/episode
{episode, season?}`: a season other than the disc's makes the title an
episode of that season (a special, a pilot of the next season). It is
shown as "Season 2, episode 5", sorted after the disc's own episodes,
and left out of the disc's numbering and count. Table `title_episode`
got a column `season` (NULL: the disc's season; added on open like the
other columns). The app's per-title dialog lists the season's episodes
from the episode guide ("5 · The Name", with the title of the disc that
holds each one now), a season chooser when the guide knows several
seasons, and fields for season and number; "No episode" and "Count
automatically" as before. Capability `metadata_files` says the player
takes `season` (and the other things here).

**Metadata files.** One file per video, `NAME.prmp.toml` next to
`NAME.iso` (or `NAME.mkv`), with what is known about it and rarely
changes, and nothing about its use (no resume positions, watched marks,
play counts). TOML rather than JSON: one value per line, so `diff` shows
changes; comments; multi-line text without escapes; easy to write by
hand; prmpd reads TOML already. The format has a version (`format`);
readers take what they know of newer files (and say so) and ignore
unknown keys. Example (a DVD of a series):

```toml
# prmp metadata file (format 1). It replaces a .nfo file next to the
# video, with the same name and the ending .prmp.toml. ...
format = 1
kind = "series"
title = "Star Trek: Voyager"
year = 1995
imdb = "tt0112178"
tvmaze = 1851
season = 2
disc = 3
plot = "Pulled to the far side of the galaxy."

[details]
label = "Star Trek: Voyager"
description = "American science fiction television series"
genres = ["science fiction television series"]
duration_min = 45

[[titles]]
id = 0
length_ms = 10626000  # 2:57:06
role = "play_all"

[[titles]]
id = 1
length_ms = 2650500  # 44:10
role = "episode"
episode = 7
name = "Elogium"
airdate = "1995-09-18"
summary = """
Voyager encounters space-dwelling lifeforms ..."""

[[titles]]
id = 5
length_ms = 2600000  # 43:20
role = "episode"
episode = 1
season = 1
```

- Top level: `format`, `kind` (`film` or `series`), `title` (the
  series' name for a series disc), `original_title`, `year`, `imdb`,
  `tvmaze`, `season`, `disc`, `plot`. `[details]`: what was looked
  up and the player stores (`label`, `description`, `summary`, `genres`,
  `directors`, `cast`, `countries`, `duration_min`, `release_date`,
  `language`, `wikidata`, `wikipedia_url`), under the app's own names.
- `[[titles]]`: for a series disc every title the player lists, with
  `id` (DVD title from 0, Blu-ray playlist number, or mpv's number),
  `length_ms` (to find the title again: by id if the length agrees
  within a second, else the only title of that length), `role`
  (`episode`, `play_all`, `extra`), `episode` (left out where the
  numbering is only guessed), `season` (another season only), and the
  episode's `name`, `airdate` and `summary` from the episode guide. For
  a film disc only the main title, if one was chosen (`role = "main"`).
- *Reading*: when scanning, `NAME.prmp.toml` (any case) next to the
  video takes precedence over any `.nfo` and over the file name; the
  video's `nfo` field names it, `nfo_problem` reports a file that is not
  TOML or has no `format` (the `.nfo` is then not read either) or a newer
  format. Its own fields go into `videos` as a `.nfo`'s do. Then, after
  the scan: episode numbers per title (0 for a title the file calls no
  episode that the player would take for one) and the main title, but
  only where nothing was set on the player for that disc; details only
  where none were looked up (stored with `"source": "file"`; files of
  other discs of the series then add their episodes). So a fresh install
  is seeded from the files, and settings made in the app later win over
  them. `.nfo` reader version 4 reads every file once (for the new files
  and the series names from file names).
- *Writing*: `POST /videos/export_metadata {id?}` (also on the admin
  socket, `prmpctl video export-metadata [--id N] [--to-library]`;
  Settings → Online → "Export metadata files" in the app) writes the
  files into the metadata folder, `export/<video path without
  extension>.prmp.toml`, mirroring the library; unchanged files are not
  rewritten, and a full export removes files of videos no longer there.
  The answer lists `folder`, `library`, `written`, `unchanged`,
  `removed`, per file `{id, video, file, nfo}` (the `.nfo` it replaces)
  and `failed`. prmpd never writes into the library (its Landlock
  sandbox gives it read-only access there), so the files are copied by
  the user: `cp -r <metadata>/export/. <video folder>/`, or prmpctl
  `--to-library`, which copies them with the rights of whoever runs it
  and lists the `.nfo` files that are now no longer read and can be
  deleted. No configuration option was added.
- Not in the files: posters (they stay in the metadata folder or next to
  the video), resume positions, watched marks, the title cache.
**Episodes and extras (0.6.12).** The rule above took extras for
episodes on some discs. On the fifth disc of the first season of an old
series on Blu-ray two extras of about 25 minutes added up to the length
of the four 50-minute episodes (within the 2 % "same length"), so all
four were "play all", and the extras, the only titles left, became the
episodes. Now (`series.rs`):

- *Structure first.* The readers keep what each title plays
  (`dvd::Segment`): a Blu-ray playlist its clips with in and out time, a
  DVD title the cells of its program chains (title set, first and last
  sector, playback time; a chain without a cell table counts as a
  whole). A title is "play all" if other titles lie wholly inside it
  (≥ 95 % of each), at least two of them (the largest ones, each content
  once), none more than 70 % of it (an episode followed by a preview is
  no "play all"), together ≥ 80 % of it. This holds for episodes as
  ranges of one big clip too, and for a DVD "play all" chain that plays
  the cells of the episode chains. A title that plays ≥ 85 % of what an
  earlier one plays (seamless branching: other effects, credits,
  language) is a copy and an extra. With structure the lengths are not
  added up at all.
- *Lengths only* (titles from mpv): the run of consecutive titles adding
  up to a "play all" must be of similar titles (the longest at most 2.2
  × the shortest, so double episodes still count), and a "play all" has
  no title within 10 % of its length: several titles of that length are
  episodes, and the run a coincidence.
- *The episodes' length* (`EpisodeLength {typical_ms, min_ms, from}`,
  reported by `GET /videos/{id}/titles` as `episode_length`): each disc
  of the season gives its typical length (the median of its titles of
  at least 40 % of the longest, without "play all" and copies); the
  season's is the median over its discs (the upper one for an even
  count), so one disc that went wrong does not decide; like the
  numbering it follows the discs in the library at once. If the app
  looked up the episode guide, TVmaze's `runtime` of the season's
  episodes (already stored with the details as `runtime_min`; the
  slot length: 60 for episodes of 42–55 minutes, 30 for 20–25) gives a
  range, 0.6–1.1 × the median runtime: each disc's typical length is
  taken from its titles in that range if it has any. `from` is `guide`
  (the season's length lies in that range), `season` (several discs) or
  `disc`.
- *Roles*: "play all" candidates no longer than 1.5 × the typical length
  are episodes after all (an episode whose parts are titles too); titles
  from 0.6 × (and, with the guide, at least 0.6 × the runtime) to 2.2 ×
  the typical length (double episodes) are episodes; the rest are
  extras. The lower bound was 0.5 × before.
- *Count*: with the guide, `season_count {guide, discs, episodes}` says
  how many episodes the guide lists for the season and the discs of the
  season in the library hold (those whose titles are known); the app
  warns when the discs hold more. The count is not used to choose the
  episodes: discs may be missing, and DVD order differs from the guide's
  on some series. No online database lists the titles per disc
  usefully: TVmaze knows nothing of discs; TheTVDB has a "DVD order"
  (DVD season and episode numbers; its old API had a disc id, rarely
  filled in), needs an API key and does not give title lengths;
  dvdcompare.net lists the contents and running times of many releases
  but has no API.
- *Again on upgrade*: classification was never cached (it runs on each
  request from the cached titles), but the titles were cached without
  their structure. Reader version 2 (`bluray::READER`, now for DVDs
  too) keeps the segments (`segs: [[src, start, end, ms]]` per title in
  `disc_titles`); titles cached by an older reader are read again from
  the image (after the first scan, for all series discs). Title ids stay
  the same (DVD title numbers, playlist numbers), so resume positions,
  watched marks, episode numbers set per title and main titles stay
  where they were; if an image cannot be read any more, the old titles
  are kept. `prmpd --disc-titles` prints the roles of DVD titles too.

### Online video

The question was whether YouTube and other online videos can play
through mpv, with search, favourites and playlists, in a tab of their
own. They can: mpv has a hook that hands a web page's address to
[yt-dlp](https://github.com/yt-dlp/yt-dlp), which knows how to get the
streams of YouTube and about a thousand other sites. This is the one
feature that makes the player itself go online, so it is strictly opt-in.

- *Configuration* (format version 7): `[online_video] enabled = false`;
  `yt_dlp` (default `yt-dlp` from PATH; Alpine package `yt-dlp`, kept up
  to date since sites change often); `format`, the yt-dlp format
  selection, by default
  `bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]`
  (H.264 only; since 0.8.12 VP9 up to 1080p at 30 fps first, 0.8.12); `tcp_ports` (443, 80) and
  `search_results` (20). Without `enabled` nothing changes: no capability,
  no routes that answer, no ports in the sandbox.
- *Playback*: `Target::Online(url)` starts mpv as for a film, with
  `--ytdl=yes --ytdl-format=<format> --ytdl-raw-options=no-playlist=
  --script-opts=ytdl_hook-ytdl_path=<yt_dlp>,ytdl_hook-try_ytdl_first=yes
  -- <url>`, so mpv's own hook resolves the streams (separate video and
  audio, headers, HLS) and the hand-over of display, audio device, power
  and lights is the film path. The status has `mode: "video"`, so the
  app's video screen, seeking, pause and audio/subtitle tracks work;
  `video.online` adds `{url, channel, thumbnail, live, index, count, list,
  playlist, is_playlist}`. Next/previous step through any list (previous
  more than 5 s into a video goes back to its start); with a single video
  they move by chapter as for films. Since 0.8.18 only a
  playlist (`is_playlist`: one of ours, an online playlist resolved by
  prmpd, or `entries` the app marks with `is_playlist`) goes on to its
  next video by itself, and only while the player-wide option
  `online_autoplay` (`PUT /player/options`, unset: on) is on; search
  results, favourites and history stop after each video. A video of a
  playlist that cannot be played is reported (`video_error`) and skipped
  (at most five in a row). The next run after one ended (next video,
  another try, next episode) keeps the display black while it is planned
  (the yt-dlp lookup) and only then hands it to mpv. Where a video of at least 10 minutes stopped is kept (as for
  films: not in the first 30 s, forgotten in the last 5 %).
- *yt-dlp from prmpd*: search is `yt-dlp --flat-playlist -J --
  "ytsearchN:<query>"`, and "what is this address" (`resolve`) is the same
  with the address (`--playlist-items 1:500`). prmpd runs yt-dlp directly,
  never through a shell; the query or address is a single argument after
  `--`, so it cannot become an option; addresses must be http(s) (no
  `file:`), at most 2048 characters, without spaces or control
  characters. At most two run at once, each with a timeout (30 s search,
  60 s resolve), `--cache-dir` in prmpd's cache directory. Results give
  url, id, title, channel, duration, live and a thumbnail address of about
  320–640 pixels; the apps load thumbnails from the web themselves (the
  phone is online anyway). Errors return yt-dlp's `ERROR:` line
  (`online_error` 502, `online_timeout` 504, `online_unavailable` 503 when
  yt-dlp cannot be started).
- *Playing an address*: `POST /online/play` takes `{item}` (as listed: no
  lookup; `kind: playlist` is expanded), `{url}` (resolved first: a
  video plays, a playlist plays all, from the video a `watch?v=…&list=…`
  address names), `{playlist, index}` (ours) or `{entries, index, name}`
  (a list from the app), with `resume` (default true) and `force`.
- *Storage*: `state_dir/online.db` (SQLite, `PRAGMA user_version` steps
  as in `state.db`), shared by all paired devices: favourites (videos or
  online playlists, by address), playlists (name, ordered entries, at most
  500, a version for `If-Match` as with music playlists), the history (the
  last 200 videos, by address) and resume positions (the last 500).
  Entries are stored as the JSON the API shows, so a newer app or yt-dlp
  field needs no schema change. Changes are announced as `{"type":
  "online", "what": "favorites"|"playlists"|"history"}`.
- *API* (any paired device, like music playlists): `GET
  /online/search?q=&limit=&kind=video|playlist` → `{query, kind, results:
  [item]}`; `GET
  /online/resolve?url=` → `{item, entries, start}`; `POST /online/play`;
  `GET/POST /online/favorites` (`POST` an item; answers it with `fav_id`),
  `DELETE /online/favorites/{fav_id}`; `GET/POST /online/playlists`
  (`{name, entries}` or `{source, name?}`, 0.7.16), `GET/PUT/DELETE
  /online/playlists/{id}`, `POST …/entries {entries, index}`, `DELETE
  …/entries/{index}`, `POST …/move {from, to}`, `POST …/update`; `GET /online/history`, `DELETE /online/history[?url=]`.
  An item is `{url, title, id, channel, duration_ms, thumbnail, kind:
  video|playlist, live, resume_ms}`. Capability `online_video`. The same
  routes are on the admin socket for `prmpctl online
  search|play|save|update|favorites|playlists|history`.
- *Sandbox*: with the feature on, `tcp_ports` join Landlock's
  `connect_tcp` list (mpv's and yt-dlp's connections; DNS is UDP), and
  `/lib` is readable (as for videos) besides `/usr` (Python). yt-dlp and
  mpv's hook get `HOME`, `XDG_CACHE_HOME` and `TMPDIR` in prmpd's cache
  directory, the only place they can write. Newer yt-dlp versions want a
  JavaScript runtime for YouTube (Deno or Node.js, under `/usr`).
- *App*: a top-level tab Online (only with the capability): search with
  results (thumbnail, title, channel, duration; tap plays, a menu adds to
  the favourites or a playlist, or plays from the start), Favourites,
  Playlists (create, rename, delete, reorder by dragging, play all or
  from an entry), History, and "Play address" (paste a link: a video
  plays, a playlist can be played or saved). Sharing a link from the
  YouTube app or a browser to prmp opens the same dialog. Now playing
  shows the thumbnail, the channel and the position in the list.
- *Bot check and cookies* (0.8.17): yt-dlp's `ERROR:` line
  reaches the app also when mpv's hook ran yt-dlp (read from mpv's
  stderr, `[ytdl_hook] ERROR: …`), and YouTube's "sign in to confirm
  you're not a bot" is explained in plain words; a list is not skipped
  through then. `[online_video] cookies` names a Netscape cookie file;
  yt-dlp writes back the file it is given, so each run gets its own
  copy in the cache directory (`--cookies`, removed afterwards), and mpv's
  hook one copy (`--ytdl-raw-options-append=cookies=…`). The sandbox
  reads the file itself.
- Not included: signing in to sites (besides the cookie file; private or
  age-gated videos fail with yt-dlp's message), downloads, and YouTube's
  recommendations or channel browsing (a channel's address plays its
  videos as a playlist).

## 0.7.1

### Internet radio

A top-level Radio item next to Music: search a directory of stations,
keep favourites, play a station through the player's own sound output.
As with online videos, the player itself goes online, but only for what
the user asks for: a station while it plays, the directory when the
user searches, a logo when a station becomes a favourite.

- *Directory*: [radio-browser.info](https://www.radio-browser.info), free
  and without a key. Its servers are found as its documentation asks:
  the addresses of `all.api.radio-browser.info`, each named by its
  reverse lookup, in random order, with `de1`, `de2` and `fi1` as a fallback
  when DNS gives none; the next server is tried when one fails. Requests
  go through the download client (`net.rs`: prmp's User-Agent, timeouts,
  size limits) and only with `[downloads] enabled = true`, else
  `downloads_off`. Search is `/json/stations/search?hidebroken=true&
  order=clickcount&reverse=true&limit=N` with `name`, `countrycode`,
  `language` and `tag` (`tagExact`); playing a directory station counts a
  click (`/json/url/{stationuuid}`, as the directory asks apps to). A
  station is `{name, url, uuid, homepage, favicon, country, countrycode,
  language, tags, codec, bitrate, hls}` (`url` is the directory's
  `url_resolved`), plus `fav_id`, `has_logo` and `played` where the
  player knows them; results are deduplicated by stream address.
- *Storage*: `state_dir/radio.db` (SQLite, `PRAGMA user_version`):
  favourites (ordered; the station as JSON, unique by address; adding a
  station that is there already updates it and keeps the user's name),
  their logos (fetched once in the background when a station with a
  `favicon` becomes a favourite: PNG, JPEG, GIF, WebP, ICO or BMP, at most
  2 MB downloaded and 256 KiB kept; larger PNG and JPEG logos are scaled
  to 256 pixels) and the last
  20 stations played. Changes are announced as `{"type": "radio", "what":
  "favorites"|"recent"}`.
- *Playback through the music engine*: mpv receives the stream (HTTP,
  HLS, .m3u/.pls playlists, ICY titles; Icecast and Shoutcast) and decodes
  it into a named pipe: `--no-video --ao=pcm --ao-pcm-file=<fifo>
  --ao-pcm-waveheader=no --audio-format=float --audio-samplerate=48000
  --audio-channels=stereo --network-timeout=20 --stream-lavf-o=reconnect=1,
  reconnect_streamed=1,reconnect_delay_max=4`. prmpd reads the pipe
  (opened read-write and non-blocking, so it neither blocks nor ends while
  mpv opens or reopens it; 16 KiB pipe buffer) into a *live source* of the
  engine (`prmp_audio::live_channel`: blocks of interleaved stereo float
  through a channel four blocks deep). The engine plays it like a track
  without a length: gain, upmix, limiter, software volume and the
  lights' tap work as for music, and mpv is paced by the output (a full
  pipe blocks its writes), so no clock drift and no buffer grows. When
  no data comes for 400 ms the engine fills 20 ms steps with silence, so
  the output never underruns into an error; the session ends when the
  source closes. Measured on the development machine (a stand-in station
  serving MP3 at 128 kbit/s over HTTP with ICY titles, real mpv, output
  paced in real time): first sound 80–110 ms after starting mpv on a
  local stream; about 0.5 s of sound between mpv and the output (engine
  queue and pipe); mpv uses about 0.4 % of a core while playing. An
  earlier engine test feeding a live source measured 1.5 s of sound in
  989 ms with 515 ms queued.
- *Titles*: mpv's `metadata` property gives `icy-title` (else
  `artist - title`), `icy-name` and `icy-br`; mpv applies ICY titles at
  the time they are heard. The status has `mode: "radio"` and `radio:
  {station, title, stream_name, codec, bitrate, state, error}` with
  `state` loading, playing, buffering, reconnecting, paused or error
  (the top-level `state` stays the music's, as during a video).
- *Reconnecting*: mpv (ffmpeg) reopens a dropped HTTP connection itself;
  when mpv ends anyway, or nothing was heard 30 s after starting, prmpd
  starts it again after 1, 2, 4, 8 and 15 s; a run of a minute resets the
  count. After that the status shows the error and an `error` event
  (`radio_error`) says why.
- *Transport*: the radio replaces whatever plays (music pauses and keeps
  its place, a video or channel ends, a lights test or speaker test ends
  the radio). Pause stops the stream (mpv quits; play starts it again);
  next/previous step through the favourites (wrapping); seeking is
  refused; stop ends it. On the TV remote (CEC) CH+/CH− and the arrows
  step through the favourites and number keys choose one by its place
  while the radio plays, as they choose channels during TV.
- *Configuration* (format version 9): `[radio] enabled = true` (needs mpv;
  no capability without it), `tcp_ports = [80, 443, 8000, 8080, 8443,
  8888, 9000]` (the ports Icecast and Shoutcast streams use; Landlock
  allows outgoing TCP only to listed ports, so a station on another port
  needs it added), `directory = "auto"` (or one server's host name).
  Version 8 files get the section with its comments on migration.
- *Sandbox*: the pipes live in `cache_dir/radio/` (left-over ones are
  removed at start), mpv's IPC socket in `state_dir`; `/lib` is readable
  for mpv as for videos.
- *API*: see the table in DESIGN §4; capability `radio`. The same routes are on
  the admin socket for `prmpctl radio search|play|stop|favourites|recent`
  (`play` takes a favourite's number, a directory id or a stream address).
- *App*: the top-level item Radio after Music (only with the capability)
  with Favourites (tap plays; drag handles reorder; rename, move to the
  top, remove; "+" adds or plays a stream address), Search (a name and
  chips for the device's country and a few genres; tap plays, the star
  keeps it) and Recent. Now playing shows the station's logo and name, the
  ICY title, the state, a favourite star, previous/next favourite,
  play/pause, stop and the volume; the mini player and the media session
  (notification, lock screen) show station and title. Station logos are
  shown only for favourites, from the player: the app loads nothing from
  the directory or the stations itself.
- *Names*: with Radio added, the tabs are Now playing, Music, Radio,
  Films, TV (was Live TV), Online videos (was Online), Lights, Queue and
  Settings, so each names what it plays.
- Not included: recording radio, timers, a station's schedule or
  podcasts; stations that need a sign-in.

### Pictures of artists

The Artists tab and the artist screen show a picture of each artist,
without going online unless asked:

- *From the folders* (the scan notes them, schema version 3 of the index,
  table `dir_images`; a format-2 index gets the table without a rescan
  from scratch): Kodi's and Jellyfin's names. `artist.jpg|jpeg|png` or
  `folder.jpg|jpeg|png` in the artist's folder, i.e. the folder above an
  album folder (above `CD1`, `Disc 2`, … of a multi-disc album), taken
  only if most albums under it are the artist's: never the library root, a
  genre folder or a folder of compilations of several artists. Else
  `artist.jpg|png` in one of the artist's album folders (`folder.jpg`
  there is the album's cover). `fanart.jpg|png` in the artist's folder is
  a wide backdrop for the artist screen. This is worked out once after
  each scan, in memory.
- *Without a picture*: up to four album covers of the artist (newest
  first, `covers` in the list). Rows and tiles show the newest one in the
  round place of the picture; the artist screen shows four as a 2×2
  collage (or the one). Nothing is generated on the player: the covers
  are the albums' cached thumbnails.
- *Downloaded, only on request* (`[downloads] enabled`, no setting of its
  own): "Look up picture" on the artist screen, "Choose picture…" (from a
  list), "Remove picture", Settings → Online → "Fetch all metadata now"
  (artists without any picture, never looked up), or `prmpctl artist
  picture NAME` / `pictures-missing`. The source is Wikimedia Commons,
  whose files are under free licences: the artist's MusicBrainz ID (from
  `MUSICBRAINZ_ALBUMARTISTID`, picked by the user, or the only MusicBrainz
  artist of exactly that name — several bands called "Nirvana" make the
  app offer a choice) → the Wikidata item with that ID (P434) → its image
  (P18, preferred rank first) → Commons' description (author, licence,
  page) and a copy 1000 px wide. Author, licence and a link to the page
  are shown under the picture. MusicBrainz is asked at most once a
  second; all requests carry the player's User-Agent. The picture and
  `info.json` go to the metadata folder (`artists/<MBID or name>/`), so
  every phone sees them; the music folders are never written to. A
  downloaded picture is shown instead of the folder's (it was asked for);
  removing it shows the folder's again and keeps the artist out of
  "fetch all missing". "Nothing found" is remembered the same way.
- *Serving*: `GET /library/artists/image?name=&size=` like covers
  (thumbnails 128–1024 px cached in the cache folder, strong `ETag`); the
  list says `has_image` and `image_version`, so the app asks only for
  pictures that exist and reloads changed ones. Events: `artist_image`
  (one artist's picture changed), `artist_images` (the job's progress);
  a scan's end reloads the list anyway.
- *Layout*: the Artists tab follows the albums' tiles/list setting (round
  pictures with the name below, or rows with a round picture), so the
  app's settings did not change.

## 0.7.3 Picture, remote keys and disc titles

- *Output mode, revised* (`video/picture.rs`, `choose_mode`): letting the
  TV scale SD (576p50) looked worse than mpv's scaling and every mode
  change costs the TV a few seconds, so auto now only picks among the
  TV's progressive modes of its own shape (the preferred mode's aspect
  within 3%), at most 60.5 Hz, and from 1080 lines up where the TV has
  them: the smallest size class the picture fits (8 lines of slack),
  then larger, then smaller ones. The rate comes first: each multiple of
  the picture rate (interlaced: field rate, then frame rate; 24.5–31 fps:
  twice, then once; else 1–5×) is tried in every size class before the
  1000/1001 neighbour of the chosen class, then the preferred mode. An
  unknown rate keeps the preferred refresh at that size.
- *Mode change on the black screen*: prmpd's own framebuffer
  (prmp-display, `BlackScreen::set_mode`) switches the connector to the
  chosen mode before it hands the display to mpv, so the TV resyncs
  while the screen is black and mpv starts in a mode already set. HDMI
  audio is unreliable for a moment after a mode change (the ELD drops
  out), so prmpd waits 1.5 s and then until the ELD is back (at most
  4 s) before it decides on passthrough; if mpv still exits at once after
  a switch, it is started once more after 2 s.
- *Streams remember their format*: live TV channels and online videos
  have no format before they play; once mpv reports the video track,
  prmpd keeps it per URL (`mpv/streams.json` in the cache folder, at
  most 1000), and the next start of that channel uses it for the mode.
  Online videos are looked up before their first play (0.8.14).
- *software-hd*: with software decoding above 720 lines,
  `--vd-lavc-skiploopfilter=all --vd-lavc-fast` (until 0.7.2 in
  `software`, so SD lost picture quality it did not need to; since
  0.8.12 the deblocking is skipped only for files and discs, in
  `software-hd-local`, 0.8.12).
- *Black bars* (`video/view.rs`, `mpv.rs` `remove_black_bars`): mpv's
  `lavfi-cropdetect` filter is added under its own label while the video
  plays; prmpd reads `vf-metadata/<label>` every 2 s and crops
  (`video-crop`, mpv ≥ 0.38; else a `lavfi-crop` filter) once the
  result is the same several times in a row (automatically 3 times, from
  10 s on, at most 45 tries; on request twice, from 2 s), the bars are at
  least 4% of the picture, nearly symmetric, and the picture left has a
  usual aspect ratio (4:3, 16:9, 1.85, 2.35, …): a dark scene is not a
  bar. Then the filter is removed. The filter cannot read hardware
  frames, so this works only for software-decoded video (all DVDs).
  Setting `black_bars` (player state): `never`, `dvd` (default) or
  `always`.
- *Picture controls* (`POST /video/select`, capability `video_view`):
  `deinterlace` (no, auto, yes; mpv before 0.38 has no auto and gets
  yes), `aspect` (auto, 16:9, 4:3, 1.85:1, 2.35:1 →
  `video-aspect-override`), `zoom` (normal, bars = remove the black
  bars now, fill = `panscan` 1), `quality` (fast: bilinear scaling, no
  deband; normal: the options mpv started with; high: spline36/mitchell
  and deband; costs GPU time, so not for 4K), `audio_delay_ms` (±5000)
  and `info` (mpv's statistics page on the TV). Each also takes `cycle`.
  They hold for the running mpv; the status reports `video.view`. mpv
  confirms each change on the TV (`show-text`).
- *Remote keys* (player state `remote_keys`, capability `remote_keys`;
  replaced in 0.8.47):
  the CEC keys up, down, left, right, select, volume up/down, mute and
  the colour keys (red, green, yellow, blue; since 0.8.16) and back
  (since 0.8.33) can each be given an action: none, play_pause, stop, next, previous,
  seek_back, seek_forward, seek_back_minute,
  seek_forward_minute, volume_up, volume_down, mute, channel_up,
  channel_down, picture, subtitles, audio_track, deinterlace, aspect,
  zoom, quality, info, osd, shuffle, repeat, guide, teletext,
  tv_power, channel_previous, info_page, info_page_2 … info_page_4 (0.8.40). Keys not assigned do what they did. Many TVs keep the volume keys for themselves or the soundbar
  and never pass them on over CEC.
- *Disc titles* (`video/library.rs`): a title can hold several episodes
  (`PUT /videos/{id}/titles/{title}/episode {episode, season?, count}`,
  1–20; column `title_episode.count`): a double-length pilot that the
  episode guide lists as Part 1 and Part 2 is one title, episodes 1–2,
  and the numbering after it counts on from 3. Its name is then made of
  the guide's names ("Pilot (1)" + "Pilot (2)" → "Pilot"; else both
  joined). A title can also be named by hand (`PUT …/titles/{title}/name
  {name|null}`, table `title_name`, capability `title_names`), for any
  case the guide does not fit. Both go into the metadata file
  (`episode_count`, `title_name`) and are read back from it if the
  library has none.
- *Configuration version 12*: only the comment on `[mpv.profiles]`
  changed (it names software-hd); migration replaces the old comment.
  Versions 10 and 11 changed `[mpv]` (`program = "auto"`, the profiles).

## 0.7.4 Fixes

- *Guide*: several guide channels can match one channel of the player by
  name ("SRF 1" and "SRF 1 HD"); their programmes were merged, and where
  the feeds' times differ by a minute or two every programme showed twice.
  Now each channel takes the guide channel with the most programmes
  (`xmltv::one_source`); an upload drops a programme that starts inside
  one of the same title.
- *Information on the TV*: prmpd writes it itself, `show-text` with mpv's
  property expansion renewed every second (format, size, hardware
  decoding, the TV's mode, dropped frames, sound and A/V sync, cache),
  instead of toggling mpv's statistics script (Lua and its key bindings),
  which stayed invisible on the Pi.
- *App*: starting a film, title, episode or recording leaves the screen
  where it was started (Now playing is a tap away); which recording plays
  comes from the status (the list's own note only without one), and an
  item that is about to be replaced no longer shows as playing; the dialog
  for a title's episode scrolls on small screens; a disc's summary in the
  series list uses a title's own or combined name.
- *Widget*: labels follow renames on the player; configuring it drops
  buttons whose target is gone and has a remove button; it is redrawn
  after a tap (again 3 s later), on unlocking the phone (while the app's
  process lives) and on every lights event while the app is connected.
- *Releases*: the release job deletes all older releases (and their
  files) once the new one is published; the tags stay.

## 0.7.5 Fixes

- *Information on the TV*: commands over mpv's JSON IPC are not expanded
  unless prefixed with `expand-properties`; without it the text was shown
  with its `${…}` as written (0.7.4). More basic: mpv's text (libass)
  needs a font, and without one it draws only the bar and its symbols
  (built-in font), no position, messages, statistics or text subtitles.
  The package now depends on `font-dejavu`; prmpd logs a warning when it
  starts mpv for the TV and finds no font file.
- *Now playing*: videos, live TV and radio arrange their buttons in the
  rows set for Now playing (`NowButtonRows`), leaving out those they do
  not have. A video's play/pause carries the 10 s skips on both sides (not
  live TV), its volume the picture switch (a row of its own when the
  volume is hidden); the radio's favourite is the station's star. The
  layout button is on every Now playing view.

## 0.7.6 Fixes and remote control from the shell

- *TV in use*: prmpd asked whenever it had not seen itself become the
  active source. After the TV had been switched to the Pi with its own
  remote, or came back from standby, nobody answers Request Active Source,
  so it asked although the TV showed the Pi. Now it asks only when another
  source is known (`BusState::other_source()`: the active source, else the
  last route seen, `last_route`, which survives Standby and is cleared by
  that device's Inactive Source); otherwise it claims the TV. A route to a
  device the player is plugged into (a soundbar or receiver: `1.0.0.0` for
  the player at `1.1.0.0`) counts as the player. A start no
  longer ends what plays before the TV is ready: films, recordings,
  channels, online videos and stations first prepare the TV (only when
  nothing is on screen) and only then stop the current video, so a refused
  or failed start leaves it playing. Requests that fail are logged (server
  errors as warnings, refusals such as `tv_in_use` as information), and the
  decision about the TV is logged with the source it saw; a takeover that
  still does not start shows up there.
- *Remote keys*: the actions `seek_back_minute` and `seek_forward_minute`
  jump 1 min in videos and music (`video_skip` for videos; the 10 s actions
  use the same path).
- *prmpctl* controls playback on the admin socket, which now also serves
  the player routes (`api::control_routes()`): `play [--force]`, `pause`,
  `toggle`, `stop`, `next`, `previous`, `seek POS` (`1:23:45`, `+30`,
  `-1:00`, `+5m`), `volume up|down|mute`; `video list [WORDS]`, `video play
  ID [--title N] [--from-start]`; `live-tv play CHANNEL`, `live-tv
  programmes CHANNEL [--hours N]`; `recordings` (list), `recordings add
  CHANNEL [TITLE WORDS] [--at TIME] [--for LENGTH | --until TIME] [--name
  NAME]`, `recordings cancel|delete|play ID`. A channel is its number, name
  or a unique part of the name. `recordings add` with title words plans the
  next programme in the guide whose title or subtitle contains them, without
  words the programme on at `--at` (default now); `--for`/`--until` record a
  stretch of time without the guide. Times are local: `20:15` (the next
  one), `tomorrow 20:15`, `24.12. 20:15`, `2026-12-24 20:15`, `+30m`.
  Deleting a running recording is refused with `409 recording` (was a
  500); prmpctl shows the server's message instead of its JSON.

## 0.7.7 Switching from one video to the next

- *Symptom*: switching from a recording to live TV sometimes failed with
  "mpv could not play it"; trying again worked. The message comes when mpv
  ends before playing without giving a reason. mpv quits like that, at
  once, when its video output cannot start (`--force-window=immediate`
  opens it before anything else: "Error opening/initializing the VO
  window"). The likely cause: after one mpv exits, the kernel can hold
  the display for a moment longer (the black screen's comment already
  noted this), and prmpd started the next mpv at once.
- *Waiting for the display*: between two mpv runs prmpd now takes the
  black screen back and waits (at most 4 s, `Display::acquire_settled`)
  until it gets it, and only then hands the display to the next mpv; for
  a direct switch, the next episode, the other disc format and the next
  online video. It waits only if the black screen has worked before and
  the error is a busy output, not a missing one.
- *Trying once more*: if mpv still quits without having played and
  without a reason (no `end-file` error), prmpd starts it once more, after
  waiting for the display again. If mpv dies before prmpd connects to it,
  it is started once more too (before 0.7.7 only right after a display
  mode change).
- *mpv's reasons*: mpv ran with `--no-terminal`, which also silences its
  error messages, so the log had no `mpv:` lines (contrary to the hint in
  the "has not started playing" warning). It now runs with `--quiet
  --input-terminal=no`: errors go to stderr, are logged (as information
  until playback starts, then as debug, since a damaged stream makes the
  decoder complain often), and the last ones become the reason when mpv
  gives none ("mpv could not play it: …").
- mpv no longer hands channels, recordings and files to yt-dlp when they
  fail to open (`--ytdl=no` except for online videos), which only delayed
  the error.

## 0.7.8 Continuous atmosphere speed, search in the lists

*Atmosphere speed.* The three steps (slow, medium, fast) became a
number from 0 (very slow) to 1 (very fast), set with a slider. The
period T of a light's change is spread evenly over the ratio from 60 s
to 2 s: T = 60 s · (2/60)^speed, so each step of the slider makes the
lights the same factor quicker, at the slow end as at the fast. The old
steps lie on the scale: slow 20 s ≈ 0.32, medium 10 s ≈ 0.53, fast 5 s
≈ 0.73. The speed is rounded to 0.001.

*Reserve at the fast end.* "Very fast" must stay comfortably within what
the bulbs and the network take, so three limits act together:
- 2 s per light is the shortest period: half as many changes per light
  as the music's Ambient effect sends, which the bulbs have handled for a
  long time without locking up (each change is two ZCL frames,
  move-to-level and move-to-colour, both acknowledged).
- A light whose last change has not left the queue or is still being
  sent (`z2m.busy`, the coordinator's lane for it) gets its next change
  250 ms later instead of a second one queued behind it; the status JSON
  counts these (`waited` per atmosphere). So a slow bulb or a congested
  network delays the drift instead of filling the bulb's buffer.
- All running atmospheres together send at most 4 changes a second
  (`ATMOSPHERE_RATE`, a third of the runtime's token budget of 12
  commands a second): a room with many lights, or several rooms, get a
  longer period (`atmosphere::within_rate`: T ≥ lights / 4 s, e.g. 15
  lights: at least 3.75 s), and the music's effects and remotes keep
  their headroom.

*Storage and API.* `lights.json` is format 5: palettes and running
atmospheres store the speed as a number; the migration from format 4
turns "slow", "medium" and "fast" into the numbers of 20, 10 and 5 s
(and the file is rewritten). The API's `speed` (palettes, a room's
atmosphere, `GET /lights`) is the number; the old names are still
accepted on input, as the migration needs them anyway. `prmpctl lights
atmosphere start … --speed 0.6` and the palette commands take the
number; their lists show it. The log says how often each light changes
("speed 0.527: a change every 10.0 s").

*App.* The room's Atmosphere section and the palette editor have a
slider from "Very slow" to "Very fast" with the resulting period ("every
10 s"), sent when released; the palette list shows the period.

*Search in the lists.* Every list of the library that had no search has
a magnifier in its top bar that opens a filter field above the list
(`ui/components/ListSearch.kt`, kept over rotation): the list shows
what contains every typed word in one of its fields, in any order,
ignoring case and accents (NFD without combining marks, ß as ss). Films
search title, original title, year and file name (not the folders above
it; a series' discs match as one entry); recordings title and channel;
online favourites and history title and channel, online playlists their
name; radio favourites and recent stations name, country, language and
genres (while filtered, favourites cannot be dragged); the music
playlists by name and the music favourites by title, artist, album and
year. On the Playlists and Favourites tabs of Music the magnifier
filters the list; on the others it opens the library search as before.
The live-TV channel list uses the same field (a number alone is a
channel number). Searching the web (online videos, radio directory)
stays on its own tab. An empty result says that nothing matches.

## 0.7.9 Copies and discs of one film

*Symptom.* Files with the same metadata (the same IMDb ID: a film
twice, as DVD and as Blu-ray, or on two discs without a season) shared
one playback state: the state key was the IMDb ID (with season and disc
only for series discs), so a position set while playing one showed on
the others.

*Rule.* Playback state belongs to a file; what describes the work
belongs to the work.
- State (position, resume title, watched, main title, first episode,
  per-title state, episode numbers and names of titles) is keyed per file:
  `videos.skey` is the old key (IMDb ID, `:sN`/`:dN` for series discs, or
  `path:…`) for the first file that has it, and `KEY#2`, `KEY#3`, … for
  further files with the same metadata (`own_state_key`). A file keeps
  its key as long as it fits its metadata; files gone are dropped before
  the scan indexes new ones, so a renamed or moved file finds its old key
  free and keeps its state, as before.
- Migration: each scan gives files that still share a key (every library
  before 0.7.9 with copies) keys of their own (`separate_shared_state`);
  the first indexed keeps the old key and its state, the others start
  unwatched. The log names them.
- Details and posters stay keyed by the IMDb ID (or path), shared by the
  copies.
- Numbering episodes across a season's discs takes discs of the same
  kind first, so a season on DVD and on Blu-ray is numbered within each
  set.

*Library entries (app).* Videos are grouped by `Video.groupKey`: the
IMDb ID; without one, a series' discs by title (as before) and a film's
files by title and year (a film without a year stands alone, so files
that merely share a name are not merged). A group of one film is a
plain film; anything else (a series, even with one disc, or a film with
several files) is one entry that opens the group screen (the series
screen, generalised): series discs by season as before, a film's files
in one list, Blu-ray before DVD before files, by disc. A row reads
"Disc 2", with the kind where the group has several kinds or the file
has no disc number ("Disc 1 · Blu-ray", "DVD"), and the file name where
two rows would read alike; films show where they were stopped. Tiles
and rows of a film group show year, kinds and "N discs" (or "N videos"
when files are among them); a tick once all are watched. Tapping a row
opens that file's own page (play, resume, titles). The player does not
go on to a film's next disc on its own.

## 0.7.10 Episode numbers on discs without a season

A series disc with a disc number but no season (the season is not
known, the disc holds pilots, or episodes of several seasons) was
counted like a season: one sequence over all such discs of the series,
"Episode 23" without a season, and a title set to another season (S2E5)
numbered only itself. Discs with a season keep their numbering (8.13d).

*Runs.* On a disc without a season every title set (season and episode,
or an episode without a season) starts a run: the episode titles after
it count on from it up to the next title set; those before the first one
set count back from it (as far as there are episodes before it). A title
holding several episodes counts for each.

*Season ends.* With the episode guide looked up (not one from a metadata
file, which lists only its own episodes), counting follows the guide's
regular episodes in order (seasons 1 and on, `EpisodeOrder`): after the
last episode of season 1 comes S2E1, and back. An episode the guide does
not list (a special, a number beyond the guide) counts on within its
season; past the guide's end the last season goes on.

*Counted over discs.* With nothing set on the disc, its first episode is
the one set for the disc, else counted from the series' first episode
(S1E1 by the guide, else 1) over the earlier discs without a season, as
over a season's discs (a disc with numbers set restarts the count after
its last episode; a missing disc is assumed to hold the average). This
only if the series has no disc with a season in the library and the disc
has a number: a disc without a season next to discs with one holds
pilots, extras or a mix, so its titles stay unnumbered until one is set
(the app says so and offers to set the first episode title). The basis
(`episode_basis`) gives `first_season`/`last_season` for such discs; the
app shows "Disc 1: S1 E1–4, Disc 2: S1 E5 – S2 E2".

*Also.* The episode length that tells episodes from extras comes, for
such a disc, from the guide's running times over all regular seasons.
Metadata files leave out guessed numbers on such discs too (every number
there has a season, which before meant "set").

*Tests.* Black-bar detection gave up for good when mpv reported
`video-params` with the size but not yet the aspect (seen in about one
test run in four, and possible on the Pi too); it now asks again for up
to 10 s. A file mpv cannot play may end without its `end-file` reaching
prmpd; the test asks only that it did not start (as playback does).

## 0.7.11 Tabs before the player answers; signing on Alpine edge

*Tabs.* The app's tabs follow what the player offers (its
`capabilities`). Until it has answered once (no status yet: the app
started without reaching it, or was paired with another player), nothing
is known of it, so only Now playing and Settings are shown: Music too
would promise a library the app cannot show. Now playing then says
"Connecting to the player…" or "Not connected to the player", without
its queue button (the queue is a tab of Music); the banner above offers
to retry. A later loss of connection keeps the last status, and with it
the tabs, so a short dropout does not rearrange the screen. If the tabs
go away (paired with another player) while another tab is open, the app
goes back to Now playing.

*Alpine edge.* With abuild 3.19 (December 2026) the packaging step, run
under fakeroot, does not see `/tmp` in a container, so `abuild-sign`'s
`mktemp` failed there ("mktemp: : No such file or directory": busybox
names no path when the folder is missing) and no package could be signed
(the edge build of prmp-mpv-rpi failed in 0.7.10). `make apk` and `make
apk-mpv-rpi` set `TMPDIR` to `dist/tmp` in the build tree. The edge
build is now required for a release: each release replaces the previous
one, and the Pi on edge cannot use the 3.23 build.

## 0.7.12 Discs of several seasons

A disc that ends one season and begins the next is named `S5+6D1`
(`s05+06 d01` and the like too; the last season must be greater than
the first): seasons 5 to 6, disc 1 of the discs of these seasons. Discs
are numbered per season range, so `S5D3`, `S5+6D1`, `S5+6D2`, `S6D1` is
the order in the series (the app sorts by first season, then last
season). The library keeps `last_season` next to `season` (new column;
`NFO_READER` 5 reads every disc's name again); a metadata file has the
optional key `last_season` (no new format: older readers ignore it, as
for any unknown key). An .nfo names the seasons with one `<season>`
each (direct children of the root; first = lowest, last = highest);
there is no Kodi convention for this. A single .nfo season takes the
name's `+6` only if it names the same first season. The state key gets `+6` after the season,
so such a disc keeps its own state.

*Numbering.* Such a disc is numbered like one without a season (0.7.10):
a title set starts a run, earlier titles count back, counting goes over
a season's end by the guide's episode order. A number set without a
season is one of the first season (the server stores the disc's season
as none, as on any disc). With nothing set, it starts after the discs
of its first season alone: the count over them as for a disc after
their last one, then on over the earlier discs of the same range (as
for discs without a season). The discs of season 6 alone start after
the last disc ending with season 6 (highest first season, then disc):
after its last episode if that is of season 6, else at 1; that is
exact if the disc's own numbers are (set or counted). The two counts
call each other only towards earlier seasons (a disc 5–6 asks for the
start of season 5, which asks for a disc ending with 5), so they end.
The note under Episodes names such discs with their seasons ("Seasons
5–6 · disc 1: S5 E7 – S6 E2"; DiscEpisodes gains `seasons`), the
season's count against the guide includes the episodes before the
season's first disc, the episode guide is fetched for all seasons of
such discs, and the status reports the playing episode's own season
(`episode_season`) so Now playing does not show "Season 5, episode 2"
for an episode of season 6.

## 0.7.13 Guides that number seasons by year

TVmaze numbers the seasons of some series by year (Columbo, IMDb
tt1466074: seasons 1968, 1971, … 2003; 69 episodes, no season 0 or 1).
The lookup kept only the guide's episodes of the discs' seasons, so such
a series got none. Now it keeps all of them if the guide has none of the
discs' seasons. If none of the series' disc seasons is a guide season, the
titles carry a `series_order`: the guide's regular episodes sorted by
(season, number), i.e. broadcast order, laid over the disc seasons from
the lowest on. Season *s* holds as many as its last episode number on the
discs (the last disc of several seasons starting with *s*, else counted
over its own discs as for a disc after them, 0.7.12), and starts after the
seasons before it; a season without discs ends the layout (its size is
unknown). On discs of several seasons nothing rolls over (the guide
has no such seasons): their episodes count on in the first season until
a title sets the next. So a season's end is the highest of its
episodes over all discs holding it and its own discs, and a season only
on such discs without episodes of its own takes no places (0.7.14: the
layout stopped at Columbo's discs 6+7, the only discs of season 7).
Such discs starting a season count exactly if a disc of the season
before is in the library. `exact` is false if any of those numbers is
estimated. The app
renumbers the guide's episodes into the disc seasons by it, so names,
summaries, the per-title picker and the metadata export work as for a
guide with the discs' seasons; a note on the disc's page says so, with
episodes on the discs against the guide. A guide that has some disc
seasons is not laid out (the seasons may only be split differently); if
it lacks the disc's season the note says which. The layout reads every
disc of the series; it is kept per series while the database's
`total_changes()` and the details' hash stay the same, since a series
page asks for each disc.

## 0.7.15 A recording belongs to one programme

The app shows a recording at the guide's programme it was made from: same
channel, same end, and its start within the programme (a programme on air
is recorded from the moment asked for). Some guides also hold an entry
that starts earlier and ends with the next programme ("News; then Film"):
the film's recording fitted both, both showed it, and cancelling the
earlier one cancelled the film's. Now a recording belongs to one of the
programmes it fits: those with its title, of them the one that starts
last. The guide itself is left as it is (cutting such entries at the next
programme would shorten a real umbrella entry).

## 0.7.16 YouTube playlists

The online search found only videos (`ytsearchN:` is YouTube's search
with its "videos only" filter), so the playlists channels publish could
only be reached by pasting their address. Now:

- *Search*: `GET /online/search?q=&kind=playlist` (default `video`) runs
  yt-dlp on YouTube's results page with the playlist filter,
  `https://www.youtube.com/results?search_query=<q>&sp=EgIQAw%3D%3D`
  (`--flat-playlist -J --playlist-items 1:<n>`; the query
  percent-encoded, still one argument after `--`). Entries are
  `kind: playlist` items (address `…/playlist?list=…`, title, channel,
  thumbnail; YouTube gives no video count there); anything else on the
  page is dropped. The answer carries `kind`.
- *Keeping one*: `POST /online/playlists` takes `{source, name?}` besides
  `{name, entries}`: prmpd resolves the address (as `/online/resolve`)
  and creates a playlist of its videos (at most 500; playlists inside it,
  as a channel's list of playlists has, are left out; none left is an
  `online_error`), named as online unless a name is given. The playlist
  remembers `source` (online.db schema 2 adds the column; older files are
  migrated on opening, their playlists without one) and `GET` shows it.
- *Updating*: `POST /online/playlists/{id}/update` fetches the source
  again and replaces the entries with its videos as they are now (name
  kept, version raised, so an app editing the old list gets a conflict).
  Local reordering is lost then; it is an explicit action, not automatic.
- *App*: the search tab has the chips Videos / Playlists; a playlist's
  menu (search, favourites) has "Save as playlist", as does the address
  dialog (it now saves through `source` too, so such playlists can be
  updated). Saved playlists show "from youtube.com"; their screen's menu
  has "Update from online playlist". Both take a moment (the app waits up
  to 150 s, as for other downloads by the player) and report when done.
- *prmpctl*: `online search --playlists`, `online save <url> [--name]`,
  `online update <id>`; `online playlists` shows the source.

## 0.7.17 Parts switched on one by one, one channel list, the TV woken again

*Each part can be switched off.* A player for radio and TV alone needed a
music path all the same, and the app showed a Music tab with nothing in
it. Config version 13 gives `[music]`, `[video]` and `[lights]` an
`enabled` switch, as `[radio]`, `[live_tv]` and `[online_video]` had:

- `[music] enabled` (default true; a path is required only then): when
  false prmpd opens no library watcher, does not scan on start, keeps
  the music path out of the sandbox, drops music from a restored queue,
  and leaves the capabilities `queue`, `library`, `covers`,
  `mbid_lookup`, `lyrics`, `catalog`, `playlists`, `favorites`, `formats`
  and `artist_images` out of `/server/info`; `POST /library/rescan`
  answers 404 `no_music`, `prmpctl rescan music` says the library is off.
- `[video] enabled` (default false) and `[lights] enabled` (default
  false) replace "a path is set" and "zigbee_device or mqtt_host is set";
  enabled without them is a configuration error.
- The migration 12→13 sets each switch from what the old file did
  (`video.enabled` if a path was set, `lights.enabled` if Zigbee or MQTT
  was), `music.enabled = true`, and writes them with a comment right
  under the section header (adding the section if it was missing).
  `migrate_text_to`/`migrate_table_to` take the target version, so the
  tests of older steps still check their own output.
- The app shows the Music tab only with the `library` capability (and
  the queue beside Now playing only with `queue`); a player without
  music opens on Now playing. The other tabs already followed the
  capabilities.

*One channel list from several sources (“Live TV”).* A FRITZ!Box Cable
(6591/6660/6690) passes the DVB-C channels it receives without encryption
on as RTSP (`rtsp://192.168.178.1:554/?avm=1&freq=…&msys=dvbc&…&pids=…`)
and lists them in `http://192.168.178.1/dvb/m3u/tvhd.m3u`, `tvsd.m3u`
and `radio.m3u`; the frequencies differ by region, so prmp ships no
FRITZ!Box list but points to these (INSTALL.md, the example
configuration). The public broadcasters' own HLS streams (Das Erste, ZDF,
3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo, tagesschau24, ARD alpha and
the 17 regional programmes, since 0.8.33 also WDR's ten regions besides
Cologne; addresses from the iptv-org and Kodinerds lists, all on the
broadcasters' CDNs) ship as `deploy/channels/de-public.m3u`, installed
to `/usr/share/doc/prmp/channels/`, each with a `tvg-id` for the usual
XMLTV guides and a group (Hauptprogramme, Dritte Programme). The list
itself:

- `POST /tv/channels/import?mode=add|replace` (default replace, as
  before): `add` appends the channels whose URL is not in the list yet
  and leaves the others alone; the answer counts `added` besides
  `channels`, `kept`, `removed`, `skipped`.
- `POST /tv/channels` `{name, url, group?, epg_id?, logo?, index?}` adds
  one (at `index`, default the end); `PUT /tv/channels/{id}` changes
  `name`, `url`, `group`, `epg_id`, `logo` (`""` clears) or `hidden`;
  `POST /tv/channels/{id}/move` `{to}` moves one (index counted without
  it, clamped); `DELETE /tv/channels/{id}` removes it. A URL already in
  the list is refused with its place, the same checks as the import
  apply (scheme, logo http(s), at most `MAX_CHANNELS`). All on the admin
  socket and for admin devices (`ListAdmin` extractor), event `tv`,
  capability `tv_edit`.
- Imports, added channels and changed names or guide IDs are stamped
  (`kv` 'changed'). With
  automatic guide updates on, the scheduler fetches the guide again
  two minutes after such a change (once; not while the guide is newer
  than the change), so new channels get their programmes without
  waiting for the interval.
- The guide keeps the list of its own channels (`guide_channels`: id and
  up to three names, at most 10 000) in `guide.json`;
  `GET /tv/guide/channels` serves it with the channels each is paired
  with now (the same `Matcher` as the update). Names that do not match
  (a FRITZ!Box calls BR Fernsehen Süd "BR Süd HD") are paired by hand by
  setting the channel's guide ID to one of these.
- App: the Channels screen imports with the choice "Add to the list" /
  "Replace the list", adds a channel by address, and lists the channels
  with the switch, a drag handle (the reorder helper of the radio
  favourites) and a menu (Edit, Move to top, Remove); the edit dialog
  picks the guide ID from a searchable list of the guide's channels.
  Without `tv_edit` (an older player) it is the list of switches as
  before.
- prmpctl: `live-tv import FILE [--add]`, `add NAME URL [--at N --group
  --guide-id --logo]`, `edit CHANNEL [--name --url --group --guide-id
  --logo]`, `move CHANNEL PLACE`, `remove`, `hide`, `show`, and
  `live-tv guide channels [WORDS]`; `list` shows places, guide IDs and
  hidden channels.

Guide sources besides TV7 (Swiss): any XMLTV address works, for German
channels for example the free epgshare01 files (no guarantee they keep
updating), or a guide built at home with iptv-org/epg or WebGrab+Plus
from the broadcasters' sites. The DVB EIT that the FRITZ!Box stream
carries (PID 18, now/next for the multiplex tuned, schedules sometimes)
would be a guide without the internet; not done, since it covers only
the channels of the multiplex being watched, and only while one is.

*The TV switched off with its own remote did not come back from the
app.* What happened: a film or channel playing when the TV goes to
standby is paused (`tv_standby`), but still counted as on screen, so
starting something else skipped waking the TV (the picture was "already
there"); and prmp-cec believed the TV off until it reported its power
status, which some TVs do not do on their own when switched on by their
remote. Now:

- `Player::on_screen()` is false while the CEC bus says the TV is in
  standby (`Power::tv_off()`), so playing anything wakes it first
  (`prepare_blocking`, as from a black screen).
- A live channel resumed after standby starts again from live (mpv
  reopened) instead of unpausing a stream that went stale.
- The TV sending Routing Change, Set Stream Path or Request Active
  Source means it is on: prmp-cec marks it so and emits
  `TvPower(On)`, so the state follows a TV switched on by its remote.
  Not verified: whether mpv's DRM output survives every TV's HDMI
  hotplug while paused; a reopened channel does not depend on it.

## 0.7.18 The programme guide on the TV

A first, text-only guide on the TV screen, driven by the TV remote over
CEC, as a set-top box's channel list. Built on a branch (`screen-guide`)
so that it can be dropped without touching `main`.

- *Drawing*: prmpd draws into the mpv that shows the channel, with mpv's
  `osd-overlay` command (format `ass-events`, a 1920×1080 canvas that
  mpv scales, overlay id 47): a dark panel with a header (title, now or
  next, place in the list, the clock), eight channels around the
  highlighted one (number, name, start, title, and a progress bar for
  what runs now or "in N min" for what comes next; the channel playing
  marked), the highlighted channel's programme (times, title, episode,
  subtitle and description in two lines, what comes before or after)
  and a line of key hints. Texts are cut to fit and clipped to their
  column; `{`, `}` and `\` from guide data cannot become ASS codes.
  `screen_guide.rs` holds the list, the keys and the drawing (pure, unit
  tested); `player_guide.rs` connects them to the player. Its few words
  are German if `[mpv] audio_languages` (else `subtitle_languages`)
  starts with German, else English. Times are local (`localtime_r`).
- *Keys*: while a channel plays, OK opens it (unless OK is assigned to
  an action); the guide key (CEC 0x53) and Samsung's channel list key
  (0x96) open it too and start the channel watched last if nothing
  plays; the action `guide` can be assigned to a key. While open, the
  guide takes up/down (one channel, around), CH+/CH− (a page), left/right
  (now/next), OK (switch to the channel, or close on the one playing) and
  Back (Exit 0x0d, Samsung's Return 0x91); the guide key closes it. Any
  other key closes it and then does what it always does (the number keys
  switch channels). It closes by itself 30 s after the last key, and
  when the channel's mpv ends. With the guide closed, Info (0x35) shows
  the channel banner again; in the guide it opens the programme's details
  (0.8.32).
- *CEC menu status*: while the guide is open prmpd tells the TV
  `<Menu Status> activated` (and answers `<Menu Request>` so), and
  `deactivated` when it closes; TVs pass the navigation keys on to a
  device that shows a menu. For a Panasonic TV the menu counts as shown
  all the time (0.8.21).
- *API*: `POST /tv/screen-guide {"key": open|close|toggle|up|down|
  page_up|page_down|left|right|ok|back|info}` answers `{"open"}` (capability
  `tv_screen_guide`); `prmpctl live-tv screen KEY`. The app offers the
  action "TV guide on the TV" for the remote keys.
- *Not yet*: a guide over a black screen (nothing playing: TV starts
  first; since 0.8.53 the illustrated guide does that, 0.8.53), more than
  now and next (since 0.8.36), recording from it (since 0.8.53),
  the radio's stations. A real TV's keys were not tried; the
  drawing was checked with mpv on a virtual 1920×1080 screen.

## 0.7.19 Other TVs and soundbars; pausing live TV

prmp was built and tried on one setup (a TV, a soundbar on its eARC
port, the Pi on the TV's first HDMI port). 0.7.19 went through what
relied on it, for another TV and soundbar or a TV without one.

- *CEC off on the TV* (it is often off by default, and named Anynet+,
  Bravia Sync, SimpLink, EasyLink, Viera Link, …): a message to the TV is
  not acknowledged. prmpd then plays without switching the TV on or to
  the player (a warning in the log) instead of failing, as before.
- *A TV that does not answer power queries* (some never send `<Report
  Power Status>`): prmpd waited 20 s for "on" at every start. It now
  marks such a TV as silent after the first unanswered wake and waits
  6 s from then on; any answer clears the mark.
- *Volume*: the configured target (TV, 0, by default) is tried first;
  when it does not acknowledge, the other one (audio system, 5) is tried,
  and the one that worked is kept (logged). With neither, the API says
  that CEC on the TV is probably off. On the original setup the TV
  answers as before.
- *Audio layout*: a TV without a soundbar (or with a stereo one) has an
  ELD with 2 PCM channels. A 5.1 layout (`[audio] layout`, upmix) then
  played the front pair only or nothing; the engine now plays stereo when
  the HDMI device takes fewer channels than the layout (logged; the
  sink factory reports the ELD's channel count). The original setup's ELD has
  6 channels, so 5.1 stays.
- *Passthrough without an ELD*: if the device announces nothing (an old
  TV, a missing ELD) only AC-3 is passed through, which any ARC receiver
  decodes, instead of every configured format; an audio device that is
  not HDMI or S/PDIF (a USB DAC, analog) gets no passthrough at all.
- *Second HDMI port*: with `[display] connector` set to `HDMI-A-2` (or
  found there) and the audio device and CEC device left at their defaults,
  prmpd uses `vc4hdmi1` and the CEC adapter of that port (found via
  sysfs; else `/dev/cec1`).
- *A receiver between the Pi and the TV*: the Pi's physical address is
  then below the receiver's (e.g. 1.1.0.0 behind 1.0.0.0). `<Routing
  Change>`, `<Routing Information>` and `<Set Stream Path>` to a path on
  the way to the player now count as "the TV shows the player", so such
  a setup does not pause. A route elsewhere (the user's soundbar's own
  inputs) is ignored as before.
- *`<Standby>` from another device*: some TVs do not send their own
  standby to all; a soundbar or receiver does. Since 0.7.19 such a
  standby, if the TV's own does not follow within 3 s, makes prmpd ask
  the TV's power status; if it is off, playback pauses (or stops, with
  `stop` as the standby action) as for the TV's own standby.
- *No black screen*: if the TV was off when prmpd started (no mode), the
  black screen is now created when the display comes up (hotplug),
  unless mpv has the display.
- *Wi-Fi*: a `[network] interface` without an address (e.g. `eth0` on a
  Pi on Wi-Fi) is warned about at start.
- Not changed: the key mapping (Samsung's codes are in addition to the
  standard ones), `<Menu Status>` (sent only while the guide is open),
  `power_on_delay_ms` and `rewake_min_on_minutes` (kept; tuned on the
  original TV), volume kind `auto` (CEC whenever a CEC device opens).

**Pausing live TV.** Pausing a channel left it to mpv's cache, which
behaves differently per source (tried with mpv against local HLS, UDP and
a SAT>IP-like RTSP server):

| source | cache by default | after a long pause, Play … |
|---|---|---|
| HLS | yes | plays the cached part, then jumps to live with a glitch |
| UDP / HTTP-TS | yes | plays the cached part, then the stream ends (mpv exits) |
| RTSP (SAT>IP, FRITZ!Box) | no | a few seconds, then frozen: the server ended the session (no keepalives while paused) |

0.7.19 makes this one rule, the same for every source:

- Channels are played with `--cache=yes` (mpv keeps reading while
  paused, so RTSP keepalives continue) and a buffer of a quarter of the
  memory, 64 MiB–2 GiB (`--demuxer-max-bytes`): on a 4 GB Pi about 10
  minutes of an HD channel at 13 Mbit/s, on an 8 GB Pi about 20; more of
  an SD or web stream. mpv fills it only while paused. Both can be
  overridden in `[mpv] args`.
- Play after a pause continues where it was paused (time-shifted). When
  30 s or more behind, the TV shows "N min behind live" for 3 s (how
  far: measured by prmpd since 0.7.20).
- If the buffer filled up while paused (`demuxer-cache-state`: forward
  bytes at the limit, or the stream ended), Play starts the channel live
  again, and the banner says "Live (paused too long)". Also when the TV
  was switched off in the meantime.
- Choosing the channel that plays again (list, number key, guide, app)
  goes to live if it is paused or 30 s or more behind; otherwise it does
  nothing, as before.
- Not done: seeking back in live TV (beyond what the buffer holds) and
  a time-shift indicator in the app; recording covers the long case.

## 0.7.20 Fixes

- *Behind live, measured by prmpd*: 0.7.19 took how far a paused channel
  is behind live from mpv's `demuxer-cache-state` (`cache-duration`). On
  the Pi in use the message never came. A likely reason:
  mpv reports the stream with the least time cached, and a DVB stream's
  subtitle or teletext track holds little (it could not be reproduced
  with mpv 0.40 and a test stream with sound and picture only). prmpd now
  counts the time mpv was paused since the channel started, which is
  how far behind live it plays (the source sends in real time). mpv's
  cache is still asked whether the buffer ran full (then: live). Each
  Play after a pause logs `TV: "…" continues N s behind live (mpv holds
  M s, X of Y MiB)`.
- *Lights changed by a remote*: prmpd told its clients "lights" only
  when devices or groups changed, so neither the app nor the widget
  heard of a room switched with a remote. Since 0.7.20 a remote's button
  sends the event at once, and again 3 s after the last press, once the
  room's lights were asked for their state (a remote still bound to its
  group switches them without prmp).
- *Widget*: redrawn when the phone joins a network (coming home: a
  refresh away from home leaves the buttons grey, and nothing retried
  before), and on every unlock unless drawn in the last 3 s (was 30 s).
  Still only while the app's process lives (Android does not start it
  for either; the half-hourly update remains), and the app's event
  connection is open only while the app is in use.

## 0.7.21 Options for videos from files

`[mpv] file_args` (config version 14) are mpv options only for videos
read from files: the library's films, DVD and Blu-ray images, and
recordings; not live TV, radio or online videos. They follow `args`.
Written for an external HDD that clicks on each new read: there, a large
cache read in bursts (`--cache=yes`, `--demuxer-max-bytes=1GiB`,
`--demuxer-hysteresis-secs=30`, `--demuxer-max-back-bytes=128MiB`)
means fewer reads. Set in `args`, the same options also replaced live
TV's own buffer (0.7.19), which prmpd sizes only when `args` set none.
The migration 13 → 14 adds the commented example to `[mpv]`.

## 0.7.22 On-screen messages as cards

mpv's own OSD text (white with a thin outline) was hard to read on light
pictures. prmpd now draws its messages itself, in the style of the
on-screen guide (0.7.18): a rounded dark panel (slightly more transparent
than the guide's), an accent stripe on the left, an upper-case accent
kicker, a bold title and grey details. `video/card.rs` renders a `Card`
as ASS events on the 1920×1080 canvas; `Mpv::show_card` sends it as
`osd-overlay` 48 at z 20 (above the guide's 47) and a timer clears it
unless a newer card replaced it. Cards appear only when mpv's on-screen
display is on (`osd`). The words follow the guide's language.

- Play / pause and seeks: a ▶ or ❚❚ icon, the title (the channel's number
  and name for live TV), for files the chapter ("Chapter 7 / 28 · name")
  and a progress bar with the elapsed and remaining time; for live TV
  "Live" or "N min behind live". Seeks use `no-osd` and show the card
  once mpv has restarted playback at the new position. A pause card stays
  4 s, a play card 2.5 s.
- The channel banner on a channel switch: the number as a badge, the
  name, the programme with the time left, its start/stop as a bar, the
  next programme, and notes such as "Live (paused too long)" (5 s).
- Settings (subtitles, audio track, aspect ratio, zoom, deinterlacing,
  picture quality, audio delay, black bars): a small card, its width
  fitted to the text.

## 0.7.23 HDR to the TV

Until 0.7.22 mpv always converted HDR films to SDR (tone mapping, profile
`hdr`): `--vo=gpu` cannot tell the TV the signal is HDR. mpv can only with
`--vo=gpu-next --target-colorspace-hint=yes`, and on the Pi 5 gpu-next
shows any 10-bit video as a pink picture (hardware, copied or software
decoding alike; 8-bit DVDs and Blu-rays work).

The way that works: the decoded frames (SAND, 10 bit) go unconverted to a
DRM plane of their own (`--gpu-hwdec-interop=drmprime-overlay`, the video
on the primary plane, the GPU's OSD on the overlay plane above), as Kodi
does on the Pi. mpv 0.40 tells the TV nothing on that path, so
prmp-mpv-rpi carries a patch (`mpv-drm-video-colorspace.patch`):

- `--drm-video-colorspace=yes`: the connector's `HDR_OUTPUT_METADATA` and
  `Colorspace` follow the video's own parameters (`vo->params`) instead of
  the renderer's output, which is unset when the GPU renders no video.
  mpv's existing code then checks the TV's EDID and commits the change
  with a mode set when it changes.
- The video plane gets the video's matrix and range (`COLOR_ENCODING`,
  `COLOR_RANGE`), e.g. BT.2020 for UHD, instead of the driver's BT.709.

prmpd (`[mpv] hdr_mode = "passthrough"`, config version 15; default
`"convert"`) uses this path for a film it knows to be HDR before mpv
starts (Blu-ray: the playlist's stream attributes; files: the probe now
waits for the first decoded frame), if the TV announces PQ in its EDID
(HDR static metadata block; prmp-display reads it from sysfs) and the mpv
in use lists the option (`--list-options`, asked once). The options
(`picture::PASSTHROUGH_ARGS`) come after all others, `--vo=gpu` among
them since 0.7.24 (the overlay path exists only there, also when `args`
name gpu-next); the OSD is drawn
for a PQ/BT.2020 target, so that its white is SDR white, not the TV's
peak. The `hdr` profile is then not used.

## 0.7.25 The TV switched off and on

Until 0.7.24 switching the TV off paused whatever played, live TV and
radio included, and switching it on brought back a paused stream (or, with
a long enough cache, minutes-old live TV). Now it behaves like an old TV
set (module `player_tvpower.rs`):

- **Off** (the TV's standby, or another device's when the TV then stays
  silent): live TV and radio stop, playing or paused; nothing is received
  or cached. A film, a recording or music pauses (`tv_standby`: or
  stops, or the TV is woken again after its automatic standby; a live
  stream woken again starts afresh). prmpd remembers what was on (a
  paused film counts, paused music does not). The TV's standby comes as
  a report and a broadcast: reports within 30 s are one "off".
- **On**, however long it was off, by `[cec] tv_on` (or the app's setting,
  stored in the player's state): `"live_tv"` (default) starts live TV on
  the last channel whatever was on (radio too; a film keeps its paused
  position); `"resume"` starts live TV or radio afresh, and leaves a film
  or music paused; `"blank"` (0.7.26) starts nothing and stops what still
  waits (a paused film keeps its position), so the TV shows a blank
  screen. Without live TV, radio stays radio. Nothing was on: `[cec]
  tv_on_idle` decides (0.8.32; before, nothing started).
  Nothing ever comes back as a paused live stream. Something the
  user started meanwhile is left alone.
- **Whose TV**: a TV that comes on usually says which input it shows in
  the same messages (`<Routing Change>`, `<Set Stream Path>` to us,
  `<Active Source>`). Our input: start at once. Another one: wait; if the
  TV later selects ours, start then. A TV that says nothing: start after
  `[cec] tv_on_wait_ms` (default 0, at least 300 ms for messages that
  follow), unless another device becomes active source meanwhile; a larger
  value avoids taking the TV from a device that is slower to claim it.

- **Another input** (0.7.27): the TV switching to another input or one of
  its own apps (`<Active Source>`, `<Routing Change>` or `<Set Stream
  Path>` elsewhere, e.g. to `0.0.0.0`) counts as "off" (with `[cec]
  pause_on_source_change`, default true; it never re-wakes), and the TV
  showing our input again as "on": the same `tv_on` comeback. Until then
  the TV's own switch only paused what played. A TV that switches to its
  own apps without saying so on the bus is not noticed. Already away (another
  input, then standby): what was on is kept.

Config version 16 documents both keys (comments only).

## 0.7.28 A sleeping disk before a film

mpv takes the display only once it has opened the file and found its
video; from prmpd's release of the black screen until then the kernel
shows its console. Usually that is a moment, but a USB hard disk that has
spun down answers only after 10–15 s. Before handing over the display for
a local file or disc image (or folder), prmpd now reads one 64 KiB block
from the middle of the file from the disk itself (`O_DIRECT`, or after
`POSIX_FADV_DONTNEED` where the file system has no direct I/O), so the
disk spins up while the black screen is still shown (`video/wake.rs`).
A wake-up of a second or more is logged.

## 0.8.0 Web pages

Some sites stream live themselves, in their own player, behind a sign-in
(e.g. football matches by subscription), with no stream address of their
own to give mpv. prmpd therefore shows such pages on the TV in a browser
(modules `web.rs`, the browser, and `player_web.rs`, the session):

- **Browser**: Chromium in kiosk mode in `cage`, a Wayland compositor for
  one full-screen program, started on the display prmpd released (like
  mpv's hand-over). A small shell script inside cage first sets the display
  mode with `wlr-randr` (`[web] mode`, default 1920x1080@50: a Pi draws a
  page at 4K too slowly), then runs the browser. The profile (sign-ins,
  cookies) lives in `state_dir/web`; output goes to `web/browser.log`.
  Sound goes to `[audio] device` (`--alsa-output-device`).
- **Control** over the DevTools protocol on a pipe (`--remote-debugging-
  pipe`: fd 3 in, fd 4 out, NUL-separated JSON) rather than a TCP port, so
  the sandbox needs no extra port and nothing else on the machine can
  drive the browser. prmpd attaches to the page (and, with auto-attach, to
  frames of other origins in their own processes) and runs one script
  (`PAGE_JS`) in an isolated world of each frame: it finds the main video
  (the largest shown), plays, pauses, sets its volume, reports the state.
  The page itself does not see that script.
- **Full screen**: once the video plays (up to three tries, 4 s apart;
  stops trying if the user leaves full screen), per bookmark: `auto`
  clicks the player's own full-screen button (a button near the video
  named "full screen"/"Vollbild"/…), or else full-screens the video or the
  frame it plays in from the page; `video` full-screens the video itself;
  `key:K` presses a key; `click:SELECTOR` clicks an element; `off`.
  Full screen needs a user activation: a script's `click()` is not one, so
  prmpd first sends a real (trusted) input, a middle-button click on the
  video (`Input.dispatchMouseEvent`, at the video's place on the page
  through any frames: players take a left click to pause), then runs the
  script within the activation's time.
- **Hand-over to mpv** (bookmark `play = "mpv"`): the browser only loads
  the page; prmpd watches its network requests for an HLS or DASH
  manifest (`.m3u8`, `.mpd`), takes the request's headers (cookies,
  referrer, user agent), closes the browser and plays the stream in mpv
  like a channel (`--http-header-fields-append` etc.). For providers who
  allow it; it gives mpv's picture and sound settings. A video playing
  that way remembers its bookmark (`Active.web`), so TV on/off treats it
  as the page.
- **The app** is a touchpad for a pointer on the TV (0.8.2) and sends
  text, keys, back/reload and addresses (`POST /web/input`): signing in
  and choosing a match happen with the phone. The TV remote
  (CEC) navigates: arrows, OK (Enter), CH± (page up/down), digits,
  Back/Exit (leave full screen, else go back), play/pause/stop.
- **Bookmarks** in `state_dir/web.json` (name, url, fullscreen, play),
  with `/web/bookmarks` like the radio favourites; `/web/play` opens a
  bookmark or an address (neither: the last one). Status `web` and mode
  `"web"`; capability `web`; the event `{"type":"web","what":"bookmarks"}`.
- **Like a video**: opening a page ends a video, another page or the
  radio and pauses music; anything else starting closes the page. TV off
  (or another input) closes it; TV on brings it back with `tv_on =
  "resume"`, or with `"live_tv"` when there is no live TV. The browser
  exiting by itself is reported (`web_ended`).
- **Sandbox**: Landlock gives the browser what it needs (`/tmp`,
  `/dev/shm`, `/dev/input`, the seat socket, fonts) and TCP connections to
  `[web] tcp_ports` (default 80 and 443) only. DRM-protected streams
  (Widevine) do not play.

Config version 17 adds `[web]` (`enabled` false, `browser`, `compositor`,
`randr`, `mode`, `args`, `tcp_ports`). `prmpctl web list|open|add|remove|
fullscreen|watch` manage it from the shell.

## 0.8.1 Choose, then watch

With 0.8.0 a page took over as soon as any video played. Many sites play
previews or promotions in the background, so prmpd went full screen (or
handed a stream to mpv) with the wrong video. Since 0.8.1 a page opens in
**browse** mode and the user says when to watch:

- **Browsing**: no full screen, no hand-over, whatever plays. The app
  opens its touchpad when a page opens; the user signs in and chooses
  with it (clicks, scrolling, typing). `POST /web/input` answers
  `{"field": "text"|"password"|null}` after a click, a key or text: the kind
  of input field now focused (in any frame, only if the page has focus),
  so the app opens the keyboard by itself (hidden text for passwords).
- **Watching**: `POST /web/watch` (app: *Watch on the TV*; TV remote: ▶
  while browsing; `prmpctl web watch`) takes over. With `play = "mpv"` it
  hands the chosen video's stream to mpv (error "no stream on the page
  yet" if none); otherwise it plays the chosen video (error "no video on
  the page yet"), goes full screen as set and starts playback as usual.
  Leaving full screen, or no stream turning up after a hand-over, returns
  to browsing. Status `web` has `watching` and `handoff`.
- **The chosen video**: `PAGE_JS` notes, per document, when each video
  started playing (`playing`, captured) and the last pointer press with
  its target. A video's *recent* time is the later of its start and a
  press on it or up to four of its ancestors (a play button over the
  video). The main video is ranked by (recent, shown, area), across frames
  by (recent, playing, area). So the video the user started or tapped
  last wins over a preview that started by itself earlier; with none
  touched, the largest playing one.
- **The chosen stream**: every manifest request is kept with its frame
  and the time first seen (`responseReceived`, up to 50). The hand-over
  takes the streams of the chosen video's frame (else all), the last
  burst of them (requests less than 3 s apart) and of that burst the first
  one: a player loads its master playlist first, then the variants. A
  promo's stream that started earlier, or in another frame, is not taken.
- **Bookmark `start`**: `confirm` (default) as above; `auto` keeps the
  0.8.0 behaviour (take over as soon as a video plays) for pages without
  previews. `web.json` got `"version": 2`; a version 1 file is migrated
  (every bookmark `confirm`) and saved. `prmpctl web add --auto`.

Why not the whole site on the phone: sign-ins and cookies would then live
in two browsers, and providers limit devices and parallel streams; the
mirror of the TV's own browser keeps one session and needs no new parts.

## 0.8.2 The touchpad

0.8.0 and 0.8.1 showed the page on the phone as screenshots, to tap on.
On a phone the page was tiny and hard to hit, and `Page.captureScreenshot`
with a scaled clip makes Chromium briefly resize the page to draw it: the
TV switched between two sizes several times a second. Since 0.8.2 the
page is shown only on the TV and the phone is a touchpad for a mouse
pointer there (as with a phone used as a laptop's touchpad):

- **The pointer** lives in prmpd (`Pointer`: position and the page's
  size in CSS pixels, the button held). `PAGE_JS` `cursor` draws it: a
  `prmp-pointer` element (an arrow in a closed shadow root, inline styles
  with `!important`, no pointer events) shown as a manual popover, so it
  lies in the top layer above the page and above full screen (it is shown
  again when the full-screen element changes, as later top-layer entries
  lie above earlier ones). It hides after 5 s without moving and when the
  player takes over. The command answers the page's size, so the pointer
  stays on the page.
- **Input** (`POST /web/input`): `move: [dx, dy]` in widths of the page
  (so the same stroke moves as far on any screen; a real `mouseMoved`, so
  menus open under the pointer), `click: true`, `button: true|false`
  (press, release: a drag; moves in between carry the button),
  `scroll: [dx, dy]` (a wheel event at the pointer: the list or frame
  under it scrolls). Clicks, a release, keys and text answer the focused
  field as before. All go to the page's top frame; Chromium routes them
  into frames. `tap`, the old single `scroll` number and `GET /web/screen`
  are gone.
- **The app**: one finger moves (gain 0.6 page widths per pad width when
  slow, up to 3.5 times that when fast), a tap clicks, two fingers scroll
  (3 page pixels per dp, the page following the fingers), a long press
  (with a vibration) holds the button until the finger lifts. Requests go
  one at a time in order; moves (or scrolls) made while one is under way
  add up into the next, so the pointer keeps up on a slow network, and a
  click is never overtaken by a later move.

## 0.8.3 Smooth touchpad, quiet browser

- **The browser's own prompts** ("translate this page?", "save password?",
  "restore pages?", a site asking for notifications) are drawn by the
  browser outside the page: input sent over the DevTools protocol goes to
  the page, so neither the pointer nor a key (Escape) reaches them. prmpd
  writes the profile's settings before each start (`quiet_profile`,
  merged into `profile/Default/Preferences`, the rest kept):
  `translate.enabled`, `credentials_enable_service`,
  `credentials_enable_autosignin`, `profile.password_manager_enabled`,
  `autofill.profile_enabled`, `autofill.credit_card_enabled` false;
  `profile.exit_type` "Normal", `profile.exited_cleanly` true (prmpd ends
  the browser by force); notifications and location blocked (2). A real
  pointer (a virtual input device for cage) would reach them, but needs
  `/dev/uinput` for prmpd; not done.
- **A stream for the touchpad**: `GET /web/pad` (WebSocket, same role as
  `/web/input`). The app sends each input as it happens (the JSON of a
  `/web/input` body, on a socket without Nagle's algorithm) and never
  waits; prmpd gives them to the page in order, merging the moves (and the
  scrolling) that piled up while the page was busy. Clicks, releases, keys
  and text are answered with `{"field": …}` 150 ms later, without holding
  up the moves after them; bad or refused inputs with `{"error": …}`
  (moves and scrolling quietly). `POST /web/input` stays for single inputs
  (keys, text, addresses from the app).
- **Pointer**: prmpd keeps its world in the top frame (re-made when the
  document changes) and calls the function `PAGE_JS` leaves there
  (`window.__prmp.run`) instead of sending the whole script; the mouse
  event and the drawing go out together. On the TV the pointer glides to
  each new place (a 70 ms CSS transition of its transform, on the
  compositor), so steps between updates do not show.
- **Scrolling**: the page applies each wheel event at once (measured:
  one 120 px event every 120 ms moves in 120 px jumps; 15 px every 16 ms
  moves 15 px each frame). prmpd therefore gives scrolling out over frames:
  every 16 ms a wheel event with 35 % of what is left (the rest when 4 px
  or less), so even input comes out at its pace and a late burst is
  spread over about 0.1 s. A two-finger flick on the phone goes on
  scrolling (the speed it ended with, slowing by e^-3t) until slow or the
  pad is touched.

## 0.8.4 A web stream's own display mode

A stream handed from a web page to mpv played in the TV's preferred mode
(3840x2160@60 on a 4K TV): its address carries a new token each time,
so no picture was remembered for it, and the Automatic video mode stayed
as it was. The Pi 5 then decodes H.264 in software *and* scales every
frame to 4K, and drops frames.

Before the hand-over, prmpd now reads the stream's manifest with the
page's headers (cookies, referrer, user agent; at most 4 s, 2 MB):

- **HLS master playlist**: the `#EXT-X-STREAM-INF` variants, attributes
  `BANDWIDTH`, `RESOLUTION`, `FRAME-RATE`, `CODECS` (quoted, with commas)
  and `VIDEO-RANGE` (PQ, HLG: HDR).
- **DASH**: the video `Representation`s, with `width`, `height`,
  `frameRate` ("50", "30000/1001"), `bandwidth`, `codecs`, inherited from
  their `AdaptationSet`.

The variant with the highest bandwidth is the one mpv plays
(`--hls-bitrate=max`); its size, frame rate, codec (RFC 6381 → mpv's
names: avc1 → h264, hvc1/hev1 → hevc, av01 → av1, vp09 → vp9) and range
become the plan's `picture::Source` (`Videos::plan_for`). The display
mode (`choose_mode`) and the picture profiles then follow as for a film:
1920x1080 at 60 fps plays at 1920x1080@60, the TV scales it up. A media
playlist (no variants) or an unreadable manifest leaves the mode as it
is. The plan is marked `once`: the tokenized address is not remembered
in `streams.json`.

## 0.8.5 Page zoom, stream limit

**Page zoom.** cage draws at the display mode's full size with a scale of
1, so a page laid out for 1920 (or 3840) CSS pixels is small from the
sofa. Options: Chromium's `--force-device-scale-factor` (fixed for the
browser's life, a restart to change), CDP's `Emulation.setDeviceMetricsOverride`
(per page target, popups and new tabs need it again; the window and the
emulated viewport can disagree), an output scale in the compositor (cage
has none), CSS `zoom` from the page script (breaks layouts and the
pointer's coordinates), or Chromium's own page zoom. The last is used: it
re-lays the page out (`devicePixelRatio` and `innerWidth` follow, as on a
HiDPI screen), Chromium remembers it per site in the profile, and it
changes at once:

- The default is the profile preference `partition.default_zoom_level`
  (`{"x": level}`, "x" the default storage partition; zoom = 1.2^level),
  written with the other quiet settings at each launch from `[web] zoom`:
  `"auto"` is the Chromium step nearest to height/864 (a 1536x864 screen:
  125 % at 1080 lines, 250 % at 2160; at least 100 %), from the mode for
  web pages or else the TV's preferred mode.
- Changes are Chromium's accelerators Ctrl+plus, Ctrl+minus, Ctrl+0 (back
  to the default) sent with `Input.dispatchKeyEvent`. The browser, not
  the page, handles them only with `nativeVirtualKeyCode` set as well
  (measured: without it the page gets the key and nothing zooms). The zoom
  then reads as `devicePixelRatio` (cage's scale is 1) once it changed
  (polled for up to 600 ms).
- `/web/input` and the pad take `{"zoom": "in"|"out"|"reset"|"get"}` and
  answer `{"zoom": percent}`; `prmpctl web zoom`; the touchpad's key row
  has −, the percentage (back to the default) and +. The pointer keeps its
  place on the screen: its page coordinates scale by the old over the new
  zoom.

**Stream limit.** With the variants of a stream known (0.8.4), mpv need
not take the largest: an H.264 stream in 2160p is decoded in software on
the Pi 5 and cannot keep up. `[web] stream_limit`: `"auto"` allows any
size for what is decoded in hardware (HEVC with prmp's mpv for the Pi:
`Videos::decodes_in_hardware`) and up to 1920x1080 for the rest; `"none"`;
or `WxH[@R]` (either orientation; R the highest frame rate). Of the allowed
variants the one with the highest bandwidth is played (none allowed: the
smallest), and when a better one was left out, mpv gets
`--hls-bitrate=<its bandwidth>`: mpv takes the variant with the highest
bitrate not above it (`hls_bitrate <= opts->hls_bitrate` in its track
order; FFmpeg's DASH demuxer sets the same `variant_bitrate`). The plan's
source is that variant, so the Automatic display mode follows it.

The `[web] mode` (for pages) was considered as the limit, as suggested;
it is kept apart because it is about Chromium's drawing load, while the
limit is about mpv's decoding: a 4K HEVC stream plays well in 4K even when
pages are drawn in 1080p.

Config version 18 (17 → 18: `zoom` and `stream_limit` documented in
`[web]`; nothing renamed).

## 0.8.6 The audit before 1.0

A review of the whole project before 1.0: language, names, security,
documentation, other TVs and Android devices. What changed, and what was
kept on purpose:

**Language.** The help pages, the app's texts and the docs follow one
style (docs/STYLE.md: short sentences, the reader as "you"/"du",
the UI's own words quoted, *italic* for choices, **bold** for buttons and
settings). One glossary: *Now playing* / *Läuft gerade*, *Films*, *Live
TV*, *TV guide*, *display mode* / *Anzeigemodus*, *Reiter*, *Taste*,
*Ansicht*. The help renders *italic*, and a test rejects markup it cannot
show.

**Names.**
- Settings has an *Online* section (lyrics, MusicBrainz pages, the TV
  guide, fetching details, metadata files); what happens when the TV
  switches off and on sits under *Behaviour*, as the help says. A note
  under a section heading says where its settings live (*Sound* and
  *Video*: on the player, for all devices; *Appearance*: this device);
  the two TV items in *Behaviour* add "for all devices" to their value.
- `[recordings] enabled` (config version 19): every part with a tab is
  switched on by `enabled`, as the example's header says; 18 → 19 sets
  it from the path (a section without a path stays off). Config errors
  name `[section] key` as it is written in the file.
- prmpctl: `remove` (alias `revoke`) as the app's *Remove device*,
  `online favourites` (alias `favorites`) as `radio favourites`, `video
  key ok`, `video view deinterlace off|auto|on`, the web pages are
  *saved pages*, `--force` takes the TV over from another *input*.
- API: one code per kind of failure: `no_videos` (no more `no_video`),
  503 `web_error` for every browser failure (was 400 in input, zoom and
  full screen), 400 for a poster size not offered (as for covers), 403
  before a body is read on admin routes, 500 `internal` when a paired
  device cannot be stored (was 403 `no_pairing`, counted as a failed
  attempt). Zigbee failures are `zigbee_unreachable`, `zigbee_timeout`
  and `zigbee_error` for the stick and for Zigbee2MQTT alike (were
  `no_broker`, `z2m_timeout`, `z2m_error`). `POST …/scenes` takes no
  `capture` (it always stores the state now). The API keeps its own names where the UI says otherwise
  (`bookmarks` for saved pages, `select` for OK): they are not shown.

**Security** (DESIGN §5 is rewritten as built): the Landlock sandbox now covers
every thread and child (set up before the tokio runtime), the browser has
a narrower domain of its own, revoked devices lose their WebSockets at
once, connections are limited, pages on the player itself are for admin
devices, a stream's cookies reach mpv through private files, `prmp://`
links pair only once confirmed, and CI pins its actions, runs `cargo
audit` and publishes SHA256SUMS. Kept on purpose: control devices change
shared state (the queue, the guide's lyrics, video details, lights)
because a household shares one player; the channel list with its stream
addresses is readable by every paired device (the app plays from it);
a sandbox that cannot be set up (an old kernel) is logged, not fatal.

**Robustness.** A source that jumps past a segment's end ends the
segment (it panicked in a slice); an unreadable Zigbee store keeps Zigbee
off with an error instead of forming a new network over the stick's old
one (every paired device would have had to join again); Zigbee request
IDs are taken under one lock and give up after 256; next and previous on
a web page do nothing (they moved the music queue); the listening
history's CSV prefixes texts that a spreadsheet would run as formulas.

**Other TVs and monitors** (INSTALL.md, *Other TVs, monitors and sound
systems*): a display without CEC addresses is not taken for a TV that is
off; a TV that drops hotplug without a CEC standby counts as off after
8 s; the black screen comes back after hotplug and clears HDR metadata
mpv left behind; HLG is told from PQ (each needs the TV to announce it);
`[audio] volume = "auto"` lets the player's own volume stand in while
neither TV nor soundbar takes CEC volume; web streams are capped at the
TV's largest mode; other outputs are switched off for the browser.

**Other Android devices.** Navigation is a bar when the tabs do not fit
the rail's height, labels show only where they fit (the icons then name
the tabs for TalkBack); keyboard and gesture insets; landscape *Now
playing* by aspect ratio (foldables, small tablets); the interface size
keeps Android 14's non-linear font scaling; blocked permissions lead to
the app's settings; times follow the 12/24 hour setting; arrow keys stay
left-to-right in right-to-left languages; devices without a file picker
or browser get a message. Not done: plurals (done in 0.8.7),
mouse-wheel scrolling on the touchpad, OEM battery savers (documented in
the help), IPv6 zone indices.

## 0.8.7 Plurals

Every count shown with a word is a `<plurals>` resource, so "1 track" and
"3 tracks" each read right, and a language with more forms (Polish,
Russian, Arabic) can be added without changing the code. A text with
several counts ("3 artists, 1 album, 12 tracks", the light diagnostics'
lines) is a template whose parts are plurals of their own, put together by
`plural()` (`ui/Format.kt`); the noun of "N of M changes" follows M.
Numbers that count nothing (a season, a brightness, kbit/s, ms) stay plain
texts, marked for lint. `StringsTest` checks that every language has the
same texts and plurals with the same placeholders, and that every plural
has its "other" form.

## 0.8.8 Reordering playlists, and the queue button

Dragging an entry of a playlist sometimes stopped while the finger was
still down, or the held title jumped to another place. Three causes:

- **The row's swipe took the drag over.** With "long press to reorder",
  the drag was detected around the swipe row (`SwipeRow`), which sees each
  move first; a small sideways movement started a swipe, and the drag
  ended. Once a drag has started (after the long press, or past the touch
  slop on a handle), `ui/components/Reorderable.kt` now takes every change
  in the *initial* pass, before the row's swipe, its taps and the list's
  scrolling, and consumes it; only lifting the finger ends the drag (a
  second finger still down carries on). This holds for the queue too.
- **Rows were keyed by their index.** The player numbers a playlist's
  entries 0, 1, 2… again after every move; a reload that arrived during
  the next drag gave the held row's key to another title. Rows now carry a
  key of their own (`PlaylistRow`); a reload keeps the keys of the same
  entries (same track, path and title, repeated ones in order:
  `keyRows`, tested in `KeyRowsTest`).
- **Quick moves in a row conflicted.** Each move carried the version
  shown, which the move before had already changed: the player answered
  412, and the app went back to its order. `PlaylistViewModel` now shows a
  move or removal at once, numbered as the player numbers it, and sends
  the edits one after the other, each with the version the one before
  returned. Loads that started before an edit are dropped; after the last
  edit (or one that fails, which drops the edits still waiting) the
  playlist is loaded again. Dropping an entry shows the new order in the
  same frame, so the list never flashes the old one.

The queue button of Now playing switched to Music with its saved screens
restored (as a tap on Music does), so it showed the album, artist or
playlist Music was left on instead of the queue. It now closes them again
and shows the Queue tab.

## 0.8.9 Several players in one app

One app can be paired with several players (a living room and a bedroom,
say) and operates one of them at a time; Settings → Players lists them
and switches between them.

- **Storage** (`data/ServerStore.kt`, format 2): the private preferences
  "servers" hold any number of pairings, each with a number of its own
  (`id`), and `active`, the one operated. Pairing the same player again
  (the same certificate fingerprint) replaces its pairing and keeps its
  number; another player is added. Format 1, the one pairing of the
  preferences "server" before 0.8.9, becomes pairing 1, operated, and the
  old preferences are removed.
- **One operated player** (`PlayerRepository.server`, one of `servers`):
  its client (`api`), the event socket, status, queue and favourites are
  the operated player's. Switching (`switchTo`) closes the socket, drops
  that state and connects to the other player; answers and events of the
  old one that arrive later are ignored (they come from another client).
  Forgetting the operated player operates the first other one, or shows
  the pairing screen when none is left.
- **Screens start afresh.** `MainActivity` keys the main scaffold by the
  pairing's number and gives it a `ViewModelStore` of its own
  (`PlayerViewModels`, kept across rotation): on a switch the old
  player's screens, navigation and view models are dropped, so nothing
  loaded from one player shows with, or is sent to, another. The app then
  shows Now playing of the new player.
- **Names.** The player reports its host name as `server.name` (before
  0.8.9 always "prmp"); the app keeps it with the pairing and shows it,
  unless a name was given on this device (Rename, kept only here), else
  the address.
- **What is per player, what is shared.** Everything stored on a player
  (library, playlists, lights, its settings) and this device's role
  there are per player. The app's own settings ("For this device only")
  apply to every player. The smart-shuffle history is one: plays are
  matched by MusicBrainz recording id, else the path in the library, not
  by the player's track ids. Its catalogue cache is per player
  (`catalog-<id>.json`, dropped with the pairing; the old `catalog.json`
  is deleted).
- **Lights widget** (`WidgetStore` format 3): each widget stores the
  pairing it was set up for (`p<widget id>`) and talks to that player
  through `PlayerRepository.apiFor`, also while the app operates another;
  widgets from before belong to pairing 1. Setting a widget up anew keeps
  its player; a new widget takes the operated one.
- **Pairing links**: a `prmp://pair` link names the player it would
  replace, or says that it is added and operated from then on.

## 0.8.10 Idle standby before the picture stops; web history

- **Idle standby.** A TV (with a soundbar on eARC) showed "no signal"
  after the idle time instead of going to standby. The idle
  switch-off stopped the picture first and sent `<Standby>` right after.
  The likely cause (not confirmed on the bus): TVs that take `<Standby>`
  only from the source they show no longer count an input without a
  signal as shown; a stale active source (another device's
  `<Active Source>` while idle) would have the same effect, which the new
  log line tells apart.
  `Power::idle_tick_blocking` now decides and sends the standby while the
  picture is still there, then stops the picture (unless playback started
  in the meantime). The decision is a pure function (`idle_decision`,
  unit-tested): the TV already in standby → nothing; the Pi active, or the
  active source a route to it (a soundbar or receiver it is plugged into)
  → standby; another active source → left on; no active source → standby
  if prmp switched the TV on and no other route is known, else
  `<Request Active Source>` is broadcast and the answer awaited for 1 s
  before deciding again. After `<Standby>` the TV has 4 s to say it went
  off (its `<Standby>`, its power status, or hotplug dropping our address);
  a TV that still reports "on" gets a second `<Standby>`. The decision and
  what it rests on (active source, last route, our address, TV power,
  whether prmp switched the TV on) are logged as `idle: CEC …`, so a TV
  left on can be explained from the log.
- **Web history.** The browser starts on `about:blank` and then opens the
  address, so back from the first page led to the empty start page, from
  which nothing led on (the TV shows no browser controls). `Browser::back`
  and the new `Browser::forward` take the nearest history entry in their
  direction that is a page (`history_target` skips `about:`, `chrome:`
  and empty entries); with none, back closes a window the site opened, as
  before. `POST /web/input` takes `{"forward": true}`.
- **The page's address.** `status.web` gains `address` (the page's full
  address; `page` and `url` stay without query and fragment, as in logs)
  and `back`/`forward` (whether they lead anywhere, from
  `Page.getNavigationHistory` at each look at the page). The app's
  touchpad screen shows the address under the title (tap: edit and open
  it; a button copies it), a forward button next to back, and disables
  back and forward when they lead nowhere.

## 0.8.11 Channel numbers on one line

In the app's channel list, a three-digit number wrapped onto two lines
("10" above "2"): its column was a fixed 32 dp, 24 dp of it for the text.
The column now takes the width of the list's longest number, measured in
the font and size it is shown in (so also with a large font set in
Android), and the number neither wraps nor is cut; channels without a
number leave it empty instead of showing 0. The guide drawn on the TV
(`screen_guide.rs`) never wraps and has room for four digits.

## 0.8.12 Online videos in VP9, deblocking kept for streams

YouTube videos looked clearly less sharp through prmpd than in a browser
on a laptop. Two causes, both confirmed on the player by changing the
configuration:

- **Format.** The default `[online_video] format` took H.264 (`avc1`)
  only, because the Pi 5 decodes only HEVC in hardware and H.264 is the
  cheapest of the rest. YouTube offers H.264 only up to 1080p and encodes
  it at a visibly lower quality than VP9 and AV1, which browsers get.
  The new default (`config::ONLINE_VIDEO_FORMAT`)
  `bestvideo[height<=1080][fps<=30][vcodec~='^vp0?9']+bestaudio/bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]`
  takes VP9 up to 1080p at 30 fps (software decoding keeps up and the
  picture is much better, as observed), else H.264 up to 1080p (60 fps
  videos). Not taken: VP9 at 60 fps and AV1 (more decoding work, not
  measured on the Pi), more than 1080p (software decoding).
- **Deblocking.** `software-hd` skipped H.264's deblocking filter
  (`--vd-lavc-skiploopfilter=all`) for every software-decoded HD video.
  At disc bitrates that costs little; at YouTube's few Mbit/s the block
  edges show. The profile is now split: `software-hd` keeps
  `--vd-lavc-fast` for all software-decoded HD, and `software-hd-local`
  adds the skipped deblocking only for files and discs
  (`picture::Facts::stream`, from `Target::Stream`/`Target::Online`:
  live TV, online videos, web page streams). Improved the picture a
  little, as observed. Not taken: deciding by bitrate (not known before
  mpv starts for files without probing more).

Configuration version 20 (`prmpd --migrate-config`): a `format` equal to
the old default becomes the new one, with its comment; the profiles'
comment is replaced when unchanged; a `[mpv.profiles] software-hd` equal
to the old default is removed (its two options are now the two
profiles), any other `software-hd` gets `software-hd-local = []`, so that
it alone still covers all HD, as before.

## 0.8.13 Light routines

Lights that change by themselves at set times, first of all a wake-up
light in the bedroom: from dark to bright over some minutes, as a gentle
alarm. Routines run in prmpd (the phone may be off), in the player's
local time.

*Kinds* (`prmp_lights::routine::Action`): `wake_up` (fade in over 1–120
minutes, ending at the set time at a brightness and white), `sleep` (the
lights that are on fade out from the set time, then go off), `scene`
(one room's), `atmosphere`, `off`. A routine has rooms, a time `HH:MM`
with ISO weekdays or a single date, or no time (only by hand); options
`only_if_off` (does not run if a light of its rooms is on; on by default
for a wake-up light; ignored when started by hand) and `off_after`
(minutes after the end the rooms go off, unless touched).

*Schedule* (`Routine::due`, `next`): an occurrence has `at` (the set
time), `start` and `end`; a wake-up light runs `at − minutes … at`, going
to sleep `at … at + minutes`, the switching kinds within a window of two
minutes after `at` (prmpd looks every 10 s). `last` records the
occurrence that ran (or was skipped), so each runs once; occurrences
missed while prmpd was not running are not made up. Local time goes
through `mktime`/`localtime_r` (`Zone`); a time that does not exist on
the day the clocks change is taken as `mktime` resolves it (the
wake-up light still ends at the set time). Tests use fixed and switching zones.
`skip` holds the next occurrence to leave out. `prmpd` reads whether the
kernel's clock is synchronised (`adjtimex`, `TIME_ERROR`) and reports
it as `clock.synced`, so the app can warn.

*Fades* run in the lights runtime (`Input::Fades`, `routine::Fade`) as
one more source next to the music and atmospheres, through the same
paced queue (about two fade commands per second over all lights, each
light every 2–20 s: length/120, at least lights/rate), each step a
transition to the curve's value at the next step. Brightness follows
gamma 2 (the eye sees small levels as larger steps). A wake-up light
starts very warm: colour lights go along a sunrise from orange
(`xy` 0.60/0.38) to the Planckian locus and on to the chosen white; white
lights from 500 mired to the chosen white; dimmable lights only change
brightness. A light that is off gets its start colour first *while off*
(`while_off`: ZCL ExecuteIfOff, options `0x01/0x01`; Zigbee2MQTT gets the
plain fields) and only then the level, so most bulbs do not flash in the
last colour they had; whether a bulb honours ExecuteIfOff is up to its
firmware. A light already brighter stays at its level; one switched off
during the fade stays off. Lights that follow the music or a test wait,
as for atmospheres. A fade under way is kept in `lights.json`
(`running`) and resumes after a restart at the point the clock says.

*Who wins.* A change by hand always wins: switching, dimming or
colouring a light or room, a scene, an atmosphere (from the app, the
widget or prmpctl) stops the run in its rooms; so do a remote's buttons,
except **On** during a wake-up light, which brings the lights to the end
at once. A wake-up light or going to sleep stops an atmosphere in its
rooms; one run per room (a new one stops the other).

*Started by hand.* Every routine can be started at any time (`POST
/lights/routines/{id}/start`; the widget's routine buttons; `prmpctl
lights routines start`): a fade begins now and takes its full length;
`only_if_off` does not apply. A *try* (`{"try": true}`, "Try it" in the
app) shows the routine in short form (a fade of 30 s, else 10 s) and
then puts the rooms' lights back as they were (captured before as `set`
payloads); a try is not kept in `lights.json`.

*Storage and API.* `lights.json` is format 6: `routines`, `next_routine`,
`running` (a version 5 file loads as it is, with none). `GET /lights`
lists `routines` (with `next`, `skipped`, `after` and a run under way as
`running`, with its `progress`) and `clock`; routes under
`/lights/routines` create, change, delete, start, stop and skip them
(also on the admin socket for `prmpctl lights routines`).

*App.* The Lights tab's menu leads to **Routines**: the list (switch,
next run, start, try, skip, edit), and an editor starting from a
template per kind (rooms, scene or palette, fade length, brightness and
white at the end, brightness at the start, weekdays or a date or only by
hand, options, Try it, Start now). A room's page and card show a running
routine with Stop. The widget gets routine buttons (start, stop; amber
while it runs); the widget's store keeps format 3, as older buttons are
unchanged.

Not done (yet): a global pause for all routines (switching each off does
it), sunrise or sunset times, routines for other things than lights.

## 0.8.14 Online videos: the picture before the start

A YouTube video at 25 fps played for the first time was shown at 60 Hz
(2.4 refreshes per frame, an uneven 3:2 cadence that looks choppy
although no frame is dropped): its picture was known only once mpv
played it (`streams.json`, kept for the next play of the same URL), and
the Automatic mode chose the region's default rate meanwhile. Most
online videos are played once, so the mode was nearly always that
default.

Now `Videos::plan_for` asks yt-dlp first, for an online video not in
`streams.json` (`Online::look_up`): the same question mpv's yt-dlp hook
asks (`-J --flat-playlist --format <[online_video] format> --no-playlist
…`, `online::look_up_args`), at most 30 s. `online::picture_of` reads
the chosen video format (of `requested_formats`, or the one format with
both): width, height, fps, codec (RFC 6381 names as mpv's: `vp09.…` is
`vp9`), `dynamic_range` (HDR, HLG). With that the mode is chosen as for
a file (25 fps: 50 Hz), and the profiles and HDR passthrough are planned
from the start. The answer is written to `<cache>/yt-dlp/playing.json`
(0600: it holds signed stream addresses) and given to mpv as
`--ytdl-raw-options-append=load-info-json=<file>` (after
`--ytdl-raw-options`, which it adds to): the hook's yt-dlp reads it in
place of asking the site again and chooses the same formats from it, so
the start takes about as long as before (one more Python start, well
under a second on the Pi 5). Without an answer in time (or with no
picture in it: a playlist, sound only), the hook asks itself as before.
After the start mpv's picture goes into `streams.json` as before, and a
later play of the URL uses it without asking yt-dlp.

## 0.8.15 mpv's stream warnings in the log

A YouTube video went black after some seeking, with sound and on-screen
display going on; the picture switch, a seek exactly to the position
(what switching the picture on does) and a new start at that position
did not bring it back, and the log showed nothing. With separate video
and sound streams (yt-dlp's `bestvideo+bestaudio`) the video stream can
fail on its own, an HTTP error for its address, say, while the sound
plays on; mpv reports that as a warning, and prmpd passed only errors
(`--msg-level=all=error`) and, once playing, logged them only at debug
level (a damaged stream can make the decoder complain many times a
second). mpv's properties do not show it either (tried: `time-pos`,
`avsync`, `estimated-vf-fps`, `video-params`, `eof-reached`,
`core-idle` all look as in normal playback when the video stream ends
early), so prmpd cannot notice it by itself.

Now mpv's warnings of `stream` and `ffmpeg` (the demuxers and network
protocols) are passed too, and while it plays the first 10 of its
messages a minute go to the usual log (`Said`), the rest to the debug
log, with their number logged when the next minute begins. The cause can
be found next time it happens; a fix follows from that.

## 0.8.16 Teletext

Teletext of the channel playing, on the TV and in the app (capability
`teletext`, `[live_tv] teletext`, default on; config 21 adds the key
with its comment).

*Decoding* (`crates/prmp-teletext`, no dependencies but serde): a
transport stream demultiplexer that finds the teletext PIDs in the PMT
(stream type 6 with descriptor 0x56) or takes PES with a data identifier
of 0x10–0x1F on any PID; a PES ends at its declared length or at the
next unit start. Data units 2 and 3 carry 42-byte packets (bits reversed
on the wire), Hamming 8/4 for addresses and controls, odd parity for
text. Packets X/0 to X/24 make pages per magazine (parallel and serial
transmission), X/27/0 the Fastext links. Pages are kept per subpage
(up to 99 of a page). Rendering follows level 1.5: colours, block
mosaics (contiguous and separated, held), double height, flash,
conceal, and the Latin national option subsets by the header's C12–C14
(English, German, Swedish/Finnish, Italian, French, Spanish/Portuguese,
Czech/Slovak). Mosaic cells are Unicode private-use
characters U+E200 + mask (contiguous) and U+E240 + mask (separated),
mask bit 0 top left to bit 5 bottom right; a row is sent as `text` and
one hex digit per cell for `fg`, `bg` and `flags` (1 double height, 2
lower half of one, 4 flash, 8 conceal).

*Sources* (`prmpd/src/teletext.rs`): one session at a time, for one
channel, ended 3 minutes after its pages were last asked for (and when
another channel's teletext is asked for).
- Stream: a second connection to the channel through ffmpeg (`-map 0:s?
  -c copy -f mpegts pipe:1`), demultiplexed as it comes. ffmpeg's stream
  list on stderr tells which PIDs are teletext. A FRITZ!Box URL with
  `pids=` names the PIDs it sends; when no teletext arrives within 12 s,
  the teletext PID ffmpeg reported is added to it and ffmpeg starts once
  more. Since 0.8.17 ffprobe looks at such a channel first (programs and
  streams, at most 20 s, kept per URL while prmpd runs), and `pids=` is
  narrowed to the PAT, the PMT and the teletext PIDs, so the second
  session costs a few kB/s instead of a copy of the channel; a channel
  without teletext gets no session. Internet streams (HLS, DASH) carry
  none and get none (`NotInStream`). Without any teletext the state is `no_teletext`; when ffmpeg
  ends, `ended` with its last error, and a new start after 30 s on the
  next request. How many sessions a router allows at once is up to it.
- Web (`prmp_teletext::web::Site`, chosen by the channel's name; needs
  `[downloads] enabled`, whatever the channel's URL; without downloads a
  DVB stream is used instead): Das Erste from ARD Text
  (`www.ard-text.de`), and since 0.8.17 WDR (`www1.wdr.de/wdrtext`), NDR
  (`www.ndr.de/public/teletext`, no longer linked from ndr.de but
  served), SWR BW and RP (`wraps.swr.de/videotext`), SR (SAARTEXT,
  `www.saartext.de`, text only) and ORF 1, 2, III and Sport +
  (`text.orf.at`). Each site has its own markup and its own module; all
  give the same rows. Mosaics: ARD and ORF as GIF names or attributes
  with colour and G1 code, WDR as a class per run (`gblue_7Fh`), SWR per
  cell (`g1c<colour><code>`), NDR as characters of its font (U+E000 plus
  the cells, the order ours has). Missing pages: ARD answers 302 to the
  next page (shown as `next`), NDR and ORF 404, WDR shows page 100, SR
  an empty page, SWR "0 subpages". Where a site names the pages before
  and after, stepping follows them and they are the red and green
  links. Pages are fetched when asked for and kept for a minute
  (missing ones for 10). Gone: ZDF (a redirect to heute.de), 3sat (to
  its home page), n-tv (since November 2025); KiKA and the private
  channels show pictures only.

*On the TV* (`player_teletext.rs`): an mpv OSD overlay (ASS, id 45; the
guide is 47) of 40×25 cells, 32×40 px on 1920×1080, drawn again only
when the page changes, checked every second. `page` mode on black,
`mix` over the picture (backgrounds translucent, text outlined). Keys
while it shows: digits type a page (the digits in the header), up/down
and CH+/CH− the next or previous page there is, left/right the
subpages, the colour keys the Fastext links (red and green without
links: previous and next page), OK switches page and mix, Text the
same and then closes, Back and Exit and any other key close. Text
(CEC 0x76) and the colour keys (0x71–0x74) open it while a channel
plays, if not given another action, and so does the remote action
`teletext`. The words shown while a page is looked for are German when
`[mpv] audio_languages` starts with German. Showing the TV guide closes
teletext and the other way round.

*App*: a screen per channel (from the TV tab's top bar and from Now
playing) drawing the cells itself (monospace, mosaics as rectangles),
asking for the page every 2 s while it is shown; tapping a page number
goes there; reveal; show on the TV.

## 0.8.17 YouTube's bot check, teletext from more sites

- *Online video*: YouTube had started to answer the player's address
  with "Sign in to confirm you're not a bot"; mpv then opened the page
  itself and failed with "unrecognized file format", and a list skipped
  through all its videos. Now mpv's stderr is read byte-wise (a line
  that is not UTF-8 no longer ends the reader), the hook's yt-dlp error
  is kept with the playback and shown instead of mpv's, the bot check is
  explained (`online::explain`) and stops a list instead of skipping,
  and `[online_video] cookies` (config 22, migrated with its comment)
  hands yt-dlp a cookie file (0.6.11).
- *Teletext*: web pages for WDR, NDR, SWR BW/RP, SR and ORF besides
  ARD (0.8.16), preferred for those channels whatever their source; no
  second session for internet streams; for a FRITZ!Box one that asks
  only for the teletext PIDs. Web pages give red and green as the pages
  before and after. `GET /tv/teletext` has `site`.
- *App*: the TV button of the teletext screen is a toggle (shown on the
  TV: tap to take it off) and keeps the TV on the page turned to in the
  app.

## 0.8.18 Black between online videos, autoplay for playlists

- *Black screen*: after a video of a list ended, prmpd gave the display
  up before planning the next one; an online video's lookup takes
  seconds, so the console showed on the TV. `start_following` keeps the
  display black while the next run is planned, sets the display mode on
  black and then hands it to mpv, for the next video of a list, another
  try and the next episode or disc format.
- *Autoplay*: `OnlineNow.is_playlist` marks playlists (ours, online
  playlists resolved by prmpd, `entries` with `is_playlist` from the
  app). Only those go on by themselves, while `online_autoplay` (player
  state, `PUT /player/options`, status `online_autoplay`, unset: on) is
  on. Search results, favourites and history stop after each video;
  next/previous still step through them. `prmpctl online autoplay
  [on|off]`; in the app a chip in Now playing and a switch in Settings →
  Video. No configuration change.

## 0.8.19 FRITZ!Box channels over RTSP

- *Observed*: every FRITZ!Box channel failed with "unrecognized file
  format", while `ffprobe` with the same address listed its streams. mpv
  run by hand said `rtsp: CSeq 3 expected, 0 received` and `method SETUP
  failed: 461Unkown`.
- *Cause*: mpv's `--rtsp-transport` defaults to `tcp` (RTP interleaved in
  the RTSP connection); a FRITZ!Box sends RTP over UDP only and refuses
  that SETUP with 461 (Unsupported Transport, CSeq 0). ffmpeg's own
  default (`lavf`) tries UDP first and TCP after a 461 or when no UDP
  arrives. The SAT>IP-like server of the 0.7.19 tests (0.7.19) accepted
  TCP, so this went unnoticed. Reproduced with a stand-in server that
  answers like the box: mpv's default fails the same way, `lavf` plays.
- *Changed*: every mpv run (playback and recordings without ffmpeg)
  gets `--rtsp-transport=lavf`; `[mpv] args` can still choose.
- *Messages*: mpv's end-file error for a stream it cannot open
  ("unrecognized file format", "loading failed") says nothing; the
  error now carries the last messages before it, without mpv's generic
  lines and ffmpeg's module prefix (`unrecognized file format: rtsp:
  method SETUP failed: 461Unkown`).

## 0.8.20 Panasonic TVs: remote keys and standby

- *How these TVs behave* (as libcec's handler for them shows; the
  protocol facts only, no libcec code in prmp): of the remote's keys,
  only the play keys reach a device that does not answer as a Panasonic
  device. The TV asks `<Give Device Vendor ID>` when a device claims its
  address; with no vendor ID configured the kernel answers `<Feature
  Abort>`. Keys beyond the play keys follow once the device answers
  0x008045 and sends a fixed `<Vendor Command>`, the "capabilities"
  (`10 02 ff ff 00 05 05 45 55 5c 58 32`). Standby comes as no
  `<Standby>` but as a broadcast `<Vendor Command With ID>` 0x008045
  with `20 01` (`20 00` when it comes on), and hotplug may stay up, so
  the hotplug fallback (0.8.6) does not see it either.
- *Changed* (prmp-cec): the player asks the TV for its vendor ID when it
  has an address; `<Device Vendor ID>` or a `<Vendor Command With ID>`
  from the TV sets `BusState::tv_vendor` (event `TvVendor`). For a
  Panasonic TV the logical address is claimed again with vendor ID
  0x008045 (the kernel then answers the TV's question and announces it),
  and the capabilities are sent 2 s later, 4 s after each time the TV
  comes on, and whenever the TV asks (`<Vendor Command>` or `<Vendor
  Command With ID>` with `10 01`). `20 01` counts as the TV's
  `<Standby>`, `20 00` and `06 05` as it coming on.
- *Not changed*: other TVs get no vendor ID, as before (a vendor ID of
  their own could change what they do). A Panasonic TV also needs the
  menu shown: 0.8.21.

## 0.8.21 Panasonic TVs: the menu shown

- *Behaviour*: with the vendor ID and the capabilities of 0.8.20, a
  Panasonic TV announces its power to the player, but passes its
  remote's navigation, channel and colour keys only to a device that
  says its menu is shown (`<Menu Status>` activated), and asks now and
  then (`<Menu Request>`): told "deactivated", it stops passing them.
- *libcec* reports its menu as activated by default, for every TV, and
  follows the TV's `<Menu Request>` activate and deactivate.
- *Changed* (prmp-cec): `BusState::menu_shown()`: shown while prmpd's
  guide or teletext is on the TV (as before), else as the TV last asked
  (`menu_by_tv`, forgotten when the TV comes on or selects the player),
  else for a Panasonic TV only. `<Menu Request>` activate/deactivate
  from any TV is followed now (before, only answered). For a Panasonic
  TV, `<Menu Status>` goes with the capabilities and with each
  `<Active Source>`; closing the guide leaves the menu shown.
- *Not changed*: other TVs still see a menu only with the guide (the
  original TV passes its keys without one; one shown all the time might
  change what such a TV does with them).

## 0.8.22 Faster channel switches

- *Observed*: a switch between DVB-C channels from a FRITZ!Box took
  several seconds. Reproduced with a stream whose PMT lists two
  elementary streams that never send (PES private data and private
  sections, as DVB data services and empty subtitle streams do; such
  channels show "Unsupported codec … id 0" in ffprobe): FFmpeg's stream
  analysis waits for their parameters until its limit, 5 s over RTSP
  (7 s for MPEG-TS over HTTP). mpv's first picture came after 5.7 s over
  RTSP (7.6 s over HTTP) instead of 1.4 s without those streams.
- *Changed*: live streams (`Target::Stream`) get
  `--demuxer-lavf-analyzeduration=1` unless `[mpv] args` set it: 1.6 s
  over RTSP and HTTP, with a key frame every 2 s too (H.264 720p50 and
  AC-3 found). 0.5 s was slower (2.5 s: mpv then waits for the picture's
  parameters itself). Files and online videos keep mpv's default.
- *Log*: `TV: "NAME" on screen after N.N s` for each channel started.
- *Not changed*: the rest of a switch (the last mpv ended, black, a new
  mpv, the box tuning and the next key frame). One mpv kept across
  switches (`loadfile`) would save its start (some 0.3 s) but not the
  source's share; not done. The display mode stays the same between
  channels of one frame rate (*Auto* uses 1080p and up).

## 0.8.23 One HDMI signal across videos; why the browser ended

- *Observed*: with each channel switch the TV showed its input popup
  (input, resolution, rate): it had lost and found the signal.
- *Cause* (from the kernel's behaviour; no DRM device to watch it here):
  `Display::release` dropped the black screen. Removing the framebuffer
  on screen (RMFB) makes the kernel switch the CRTC off, so mpv started
  on a dark output and enabled it again: a full modeset. When mpv ended,
  no process had the device open any more, so the kernel's last-close
  restored its console (fbdev), possibly in another mode, before prmpd
  showed black and set the mode again: two or three resyncs per switch.
- *Changed* (prmp-display, prmpd `display.rs`): the black screen is kept
  while mpv (or the browser's compositor) has the output.
  `BlackScreen::yield_output` only drops DRM master: the device stays
  open and its black framebuffer stays on screen until mpv shows its
  own, in the same mode (no modeset). mpv restores the state it found
  when it ends, which is this framebuffer, and the kernel's last-close
  does not run. `take_back` sets master again (EBUSY while mpv still
  holds it: retried as before), adopts the mode the CRTC has, resets the
  HDR properties and shows black. A device that was never master gets
  EACCES there (only a former master may set it again): then a new
  black screen, as before. `refresh`, `blank`, `wake` and `switch_mode`
  leave the output alone while it is yielded.
- *Browser*: when the compositor or browser ended before the first page,
  the log said only "the browser has ended". prmpd now quotes the last
  three lines of `web/browser.log` (e.g. libseat's "No backend was able
  to open a seat").
- *Not changed*: one mpv across channel switches (`loadfile`) was
  considered and not done: it would keep the signal only between
  channels, and much of prmpd assumes one mpv per video.

## 0.8.24 Regional channel names; CEC volume with Panasonic TVs; teletext log

- *Guide*: a cable box names regional variants "WDR HD Köln", while
  guides list "WDR" (and some "WDR Köln"). `xmltv::key` now drops the
  quality words (hd, uhd, fhd, sd, 4k) anywhere, not only at the end.
  A player channel that no guide channel matches by tvg-id or whole name
  is paired with the guide channel named as the longest start of its
  name ("wdr"; not a lone article such as "das"). This needs all of the
  guide's channels at once (`Matcher::pair_all`), done at the first
  `<programme>` (XMLTV lists the channels first) and for the app's list
  of guide channels. A guide id set in the app comes first, as before;
  it takes effect at the next guide reading, which follows two minutes
  after an edit when updates are automatic.
- *Teletext*: the web site is chosen by the channel's name, else by the
  names of the guide channel it is paired with (`site_for`), so a manual
  pairing also gives a channel its teletext site. The log says where a
  channel's teletext comes from and why ("teletext for "…": from the web
  (WDR Text, found by its guide channel "WDR")" or "from the stream
  (DVB teletext; …)"), which PIDs carry it, when packets arrive, when
  none arrive within 12 s, and when a web site fails. Checked here: a
  stream whose PMT lists a teletext PID, remuxed by ffmpeg as prmpd does,
  is decoded to its pages; a PMT entry without packets gives "no
  teletext packets".
- *CEC volume*: a Panasonic TV acknowledges `<User Control Pressed>`
  volume keys from a player and does nothing, so the fallback to the
  audio system (on no acknowledgement) never ran. `[cec] volume_target`
  gets `"auto"` (default): the TV, but the audio system (logical address
  5) first when the TV's vendor id is Panasonic's. Configuration format
  23 turns `"tv"`, the old default, into `"auto"`, which is the same for
  other TVs. The log names the target on first use.
- *Browser as a user*: the browser's log is in the user's state folder
  (`~/.local/state/prmp/web/browser.log`); INSTALL lists the groups
  (seat, video, render) and that seatd must run.

## 0.8.25 Mediathek search

- *Asked*: the ARD and ZDF Mediatheken in the Web tab, and a quicker,
  searchable way.
- *Web tab*: their sites are ordinary pages with unencrypted HLS or MP4
  (no DRM), so they open as bookmarks like any other; "hand the stream to
  mpv" catches their HLS manifests. Not tried end to end here (the test
  machine cannot reach the sites' video servers).
- *Search*: MediathekViewWeb's public API (`POST /api/query`, the JSON as
  `text/plain`) indexes the programmes of ARD and its regional channels,
  ZDF, arte, 3sat, KiKA, phoenix, ORF, SRF and more (about 700,000) with
  direct video addresses in three qualities. One index for all, rather
  than each broadcaster's own API (ARD's page gateway, ZDF's API with a
  token taken from its pages), which change and would each need code.
  `mediathek.rs` reads its query syntax (`!channel`, `#topic`, `+title`,
  `*description`, `>min`, `<min`; other words in title and topic), asks
  for newest first, takes the best quality of each, drops versions with
  audio description, sign language and the like unless asked, and one of
  duplicate addresses.
- *Playing*: results are online videos (`online::Item`, now with
  `aired`, `description` and `page`), so favourites, playlists, history
  and resume work unchanged. Their addresses are the video files or HLS
  playlists themselves: `online::is_media` lets mpv open them with
  `--ytdl=no`, and prmpd does not ask yt-dlp first (it would only find
  the same file, a Python start later). The display mode is then planned
  as for a first-played stream.
- *Pictures*: the index has none. The app asks `/online/picture?page=`;
  prmpd reads the ARD Mediathek's item API (its first image, 480 pixels
  wide) or else the page's `og:image` (ZDF's at 384x216), downloads it
  and keeps 400 pictures (40 MB at most) in memory; a page without one is
  not asked again for an hour. Only https pages with a host name (no
  address, no `.local`) are fetched, and only JPEG, PNG or WebP served.
  The app loads it with its player client (token, pinned certificate).
- *Config*: `[online_video] mediathek` (default true), format 24.

## 0.8.26 Audio description, keys the TV keeps

- *Observed*: live TV sometimes started with the audio description. DVB
  flags it ("visual impaired commentary"), FFmpeg and mpv report the flag
  (`visual-impaired` in `track-list`), but mpv's choice of audio track
  ranks only the preferred language, the default flag and the order: an
  audio description in the same language that comes first wins.
- *Choice*: prmpd corrects it once at the start, before the forced
  subtitles are chosen (they follow the sound): if mpv took an
  accessible version (`mpv::accessible_version`: either flag, the codes
  `qad`, `qks` or `mis` that German broadcasters use for audio
  description and clear speech, or a title that says so) and an ordinary
  track exists, `mpv::audio_version` picks the ordinary one in the first
  preferred language, else in the language mpv took, else flagged
  default, else the first. `[mpv] audio_description = true` (format 25)
  turns this around. Not when `[mpv] args` sets `--aid`; the user's
  later choice in the app is left alone. The app names such tracks
  ("audio description"). Each file starts its own mpv, so a channel
  switch is a new start.
- *Remote keys*: CEC delivers only keys the TV passes on (a Panasonic TV
  passes on more after its vendor command handshake, which prmp-cec
  already answers). Its guide key and volume keys stay with the TV; the
  volume goes from the TV to the soundbar as directed messages, which the
  Pi's CEC adapter does not see (the vc4 driver has no "monitor all").
  prmpd now logs, the first time each, a key the TV passes on that does
  nothing, and keys in the TV maker's own code (`<Vendor Remote Button
  Down>`, before answered with Feature Abort), so the log shows what a
  TV offers.

## 0.8.27 A remote control of the player's own

- *Asked*: a Bluetooth remote of a retired streaming box, paired with
  the Pi (BlueZ; HID over GATT needs the kernel's `uhid` module loaded
  before it connects), as a remote for prmpd: the TV keeps its own
  remote's guide and volume keys (0.8.26).
- *Reading* (`input.rs`): Linux input devices (`/dev/input/eventN`),
  chosen from sysfs before opening (name, bus): every Bluetooth device,
  or those `[input] devices` names. A thread looks for new ones every
  2 s (a Bluetooth remote disconnects when it sleeps and comes back as a
  new node); a thread per device reads `input_event`s until the node
  goes away. `EVIOCGRAB` keeps the keys from the console and the web
  browser (cage), which would act on them too. No crate: three ioctls'
  worth of `libc`. The user needs the group `input` (the package adds
  `prmp`); the sandbox gets `/dev/input` read-write (Landlock counts
  device ioctls as writing).
- *One key path*: each Linux key becomes the CEC code of the TV remote's
  key that does the same (KEY_BACK → Exit, KEY_HOMEPAGE → Root Menu,
  KEY_PLAYPAUSE → Pause-Play, the colour keys → F1–F4, …), and
  `Player::remote_key` handles both sources: the guide and teletext on
  the TV, web pages, the user's assignments, the defaults. Keys CEC lacks
  get codes above its range (`0xe0` subtitles, `0xe1`–`0xe4` app keys).
  New assignable keys (power, home, settings, info, subtitles, app1–4;
  the app shows them with the capability `remote_input`) and the action
  `tv_power`. Defaults new for both sources: the volume keys set the
  volume (as the app's buttons; before, unassigned volume keys from a TV
  did nothing), whatever the TV shows. Only for the remote: power toggles
  the TV (on: `prepare_blocking`, the TV shows the player; off: CEC
  standby to the TV, then as for the TV's own standby), the subtitle key
  cycles subtitles.
- *Unknown keys*: a remote's app keys send codes that differ by maker
  (or `KEY_UNKNOWN` with a HID usage). The log names each the first time
  (name, code, `MSC_SCAN` usage); `[input] keys` maps a Linux name or
  number to one of prmp's key names. Held keys: the kernel repeats about
  30 times a second; only arrows, volume and channel keys repeat, at most
  every 200 ms.
- *Config*: `[input]` (format 26; enabled by default, it takes only
  Bluetooth devices unless told otherwise).
- *0.8.28*: the four app keys of some TV-box remotes come as
  `KEY_CAMERA_ACCESS_DISABLE`/`_TOGGLE` (588, 589; top row) and
  `KEY_KBDILLUMUP`/`DOWN` (230, 229; bottom row), from their HID usages;
  they are app1–app4 in reading order without configuration.

## 0.8.29 The ARD programme guide on top

- *Asked*: more about each programme than a free XMLTV guide has,
  above all for the German public broadcasters.
- *Sources looked at*: the ARD's programme guide (programm.ard.de, now
  part of the ARD Mediathek) has a public JSON API behind it
  (`programm-api.ard.de/program/api/program?day=&channelIds=&mode=channel`)
  with every ARD channel and regional programme, ONE, ARD alpha,
  tagesschau24, phoenix, arte, 3sat, KiKA, ZDFinfo and ZDFneo, 8 to 9
  days ahead: long synopses (cast, writer, director), pictures, subtitle
  and audio description flags and the Mediathek page. ZDF's own guide
  (`api.zdf.de`) answers only with the token its website embeds for
  itself; not used. DVB EIT from the FRITZ!Box (the broadcasters' own
  extended event texts) would cover ZDF too, but needs a tuner session
  per multiplex; left for later.
- *Fetching* (`ard_guide.rs`): with each guide update (an XMLTV address
  is still needed), one request per day from yesterday to 8 days ahead
  for all ARD channels the player has (about 2 MB a day for all of
  them). Asked for several channels, the answer leaves out the
  programme's `video` part (dates, episode numbers); the Mediathek id
  still comes in `links.target.urlId`. A failed ARD guide keeps the XMLTV
  guide alone (`ard_error` in the last attempt).
- *Channels*: by name and guide id, normalised (umlauts, "HD", "FS",
  "Fernsehen", ".de" dropped), against a table of the guide's channel and
  region ids ("WDR HD Köln" is `wdr`/`wdrkoel`, "NDR FS HH HD"
  `ndr`/`ndrhh`). Regional windows come as programmes of the region at
  the same start; each player channel takes its region's, else the main
  channel's, else the first region's (SWR has only regions), and a longer
  programme ends where a window starts.
- *Merging*: for each stretch the ARD guide covers (gaps under 30 min
  joined), its programmes replace those of the XMLTV guide that lie
  mostly inside; outside, the XMLTV guide stays. `Programme` gains
  `image`, `subtitles`, `audio_description` and `mediathek` (id, and when
  known, the dates); a programme's first line "Fernsehfilm Deutschland
  2018" becomes category and year.
- *Watching*: `GET /tv/guide/mediathek?id=` reads the Mediathek's item
  (`api.ardmediathek.de/page-gateway/pages/ard/item/ID`) and answers an
  online video with a direct address (HLS, else the largest MP4; the
  original sound, or the audio description with `[mpv]
  audio_description`), which the app plays with `/online/play`
  (capability `guide_mediathek`: TV, online videos and downloads on).
- *Setting*: `ard` in the guide source (`tv-guide-source.json`, default
  on; app switch, `prmpctl live-tv guide set --ard on|off`).

## 0.8.30 The guide in the cable signal

- *Asked*: in-depth programme details for ZDF too, which the ARD guide
  (0.8.29) leaves out; from the DVB signal, if the FRITZ!Box passes it
  on.
- *Source*: the event information table (EIT, EN 300 468) that every
  DVB-C transport stream carries on PID 0x12: present/following (table
  0x4E) and the schedule of the stream's own services (0x50…0x5F), with
  short event (title, subtitle or short text), extended event (long text
  and items such as "Regie"), content (genre), component (subtitles,
  audio description) and parental rating descriptors. Other streams'
  tables (0x4F, 0x60…) are counted but not used: every transponder with a
  channel is tuned anyway.
- *Reading it* (`crates/prmp-dvb`, no dependencies): sections from TS
  packets (pointer field, sections across packets, continuity, CRC),
  PAT, SDT and EIT; DVB strings (Annex A: the default table, ISO 6937
  with the accent before the letter and the euro sign; ISO 8859 parts;
  UTF-8; UCS-2; 0x8A as a line break); a collector that knows when each
  service's schedule came whole (every table to `last_table_id`, every
  segment to its `segment_last_section_number`).
- *Getting it*: ffmpeg, which the teletext uses (0.8.16), remuxes the
  stream and drops the EIT, so prmpd speaks SAT>IP itself
  (`prmp_dvb::rtsp`): OPTIONS, DESCRIBE (control address from the SDP,
  joined as ffmpeg joins it), SETUP with RTP over UDP (the box refuses
  RTP over TCP), PLAY, OPTIONS as keep-alive, TEARDOWN. The address is
  the channel's with `pids=0,17,18`: PAT, SDT and EIT only. Packets from
  any other address than the box's are dropped. TCP to port 554 needs it
  in `[live_tv] tcp_ports` like the picture; Landlock does not restrict
  UDP.
- *When*: at each guide update (`dvb_guide.rs`), after the XMLTV and
  the ARD guide, one transponder after the other (the channel's address
  without `pids=`), only those with a visible channel the ARD guide did
  not cover, at most 24. A transponder is done when its channels'
  schedules are whole, or nothing new came for 15 s (after at least 10 s),
  or after 75 s. Not while a recording runs or starts within 10 minutes
  (the box's tuners are few); such transponders wait for the next update.
- *Channels*: the box's playlists name each channel's PMT PID in `pids=`,
  which the PAT ties to a service id; else the SDT's service name (case,
  spaces, "HD" aside).
- *Programmes*: a short text of up to 100 characters without a sentence
  break is the subtitle, else part of the description; the extended text
  is the description, its items follow as "Regie: …" lines; "Fernsehfilm
  Deutschland 2024" (as subtitle or first line) gives kind and year, else
  the content nibbles give a genre (German or English after the event's
  language). They replace the XMLTV programmes as the ARD guide's do
  (`tv_guide::overlay`, the rule moved there), and take what only those
  had (episode, picture, …) from the one they mostly overlap.
- *Setting and test*: `dvb` in the guide source (default on; app switch,
  `prmpctl live-tv guide set --dvb on|off`); the last attempt keeps
  `dvb_channels` and the first problem (`dvb_error`, also when other
  transponders worked). `GET /tv/guide/dvb?channel=` on the admin socket
  (`prmpctl live-tv guide dvb CHANNEL`) tunes one transponder and reports
  what came: sections per kind, services with their events and long
  texts, the channel's next programme.
- *Confirmed* after the release: a FRITZ!Box Cable passes the EIT on in
  a session asking for these three PIDs only. ZDF's transponder
  was complete in 9 s (594 kB, no damaged section, nothing of other
  transponders), about a week ahead, 138 of ZDF's 173 programmes with
  long texts. Technical notes among the texts ("HD-Produktion") stay in
  the description, on purpose.
- *Which channels use it*: with the ARD guide on, of ZDF's family only
  ZDF itself; 3sat, ZDFinfo and ZDFneo are in the ARD guide (0.8.29)
  and keep that. Without it (off, failed, or nothing for a channel) they
  take the cable signal's.

## 0.8.31 Waiting for the guide; documents brought up to date

- *Seen in review*: `prmpctl live-tv guide update` gave up after 10
  minutes with an error while the update went on in prmpd. With the cable
  signal an update may take longer: up to 24 transponders of up to 75 s,
  half an hour at worst.
- *Changed*: it waits until prmpd says the update ended, and prints a
  line each minute. Decided against a larger limit: prmpd always ends an
  update (also when it fails), and prmpctl notices when prmpd is gone.
- *Documents*: `API.md` had missed the changes since 0.8.18 (Mediathek
  search, keys of the player's own remote, ARD and cable guide); the
  list of configuration versions in DESIGN §9 ended at 20; DESIGN §11 and the
  handover did not say what had been confirmed.

## 0.8.32 Programme details on the TV, players without a library, the TV coming on with nothing on

**Programme details in the guide on the TV**

- *Asked for*: the details the guide has since 0.8.29 were only
  in the app; the guide on the TV showed two lines of them.
- *Built*: a second view in the same panel (`Screen::details`): channel,
  now or next, title, times, genre, year, episode, subtitles, audio
  description, whether the Mediathek has it, and below it the subtitle and
  the whole description with its own line breaks (director, cast). Up and
  down scroll by a line, CH+/CH− by a page, left and right go to the
  channel's programme now or next, OK switches to the channel, Back
  returns to the list. It stays open for 3 minutes instead of 30 s.
- *Keys*: Info, and the yellow key, as not every TV passes Info on. All
  four arrows were taken by the list. The colour keys open teletext only
  while the guide is closed (red, green and blue still do from the guide).
- *Lines*: ASS wraps text by itself, but then nobody knows how many lines
  there are, and nothing could scroll. prmpd breaks the lines by estimated
  character widths, on the wide side; checked in a rendering with Inter.
- *No pictures*: mpv's `overlay-add` shows raw BGRA bitmaps only. prmpd
  would have to fetch, decode and scale each picture to the output's
  size. Left out; the app shows them.

**Players without a music or video library**

- *Asked*: how to have no such tab and no complaints in the log. This has
  existed since 0.7.17: `enabled = false` in `[music]` and `[video]`.
  Checked with a real prmpd: no message about either, and the
  capabilities `library` and `video` missing, so no tabs. INSTALL.md now
  shows it as an example.
- *Changed*: with a library on and its folder missing, the log names the
  folder and this switch (an I/O error before). A missing `[video] path`
  is now an error of the scan, as for music. Before, the scan found no
  files and took every video off the list until the next scan (a disk
  not mounted at the start).

**The TV coming on with nothing on before**

- *Asked for*: a choice of what starts then; the screen stayed black.
- *Built*: `[cec] tv_on_idle` = `blank` (default, as before), `live_tv`
  (the channel watched last, or the first), `radio` (the station played
  last, or the first favourite); player option and status field of the
  same name, and a setting in the app. A setting of its own, not another
  value of `tv_on`: that one says what follows after something was on.
- *When*: "nothing" is now something that was on when the TV went off
  (`WasOn::Nothing`), so the TV's own events lead to the same comeback as
  in 0.7.25. Two differences. If the TV showed another source last
  (`BusState::other_source`), prmpd waits until it shows the player: with
  nothing on, the TV most likely was used for something else. And prmpd
  must have seen the TV go off: a power status alone, after a restart of
  prmpd, starts nothing. The TV may also have been off all along, so
  prmpd asks for its state once, 5 s after its start; and after its own
  idle standby it no longer relies on the TV announcing it.
- *Found on the way*: what was on before the TV went off was kept while
  someone started something else from the app. That wakes the TV, and its
  "on" then started the old channel if the new choice was not playing
  yet. `prepare_tv` now forgets it, and the comeback leaves alone what is
  still starting.
- *Limit*: a TV that comes back on the player's input after showing
  another source, without telling anyone, starts nothing.

## 0.8.33 Volume on the TV, TV off, the last channel

**The volume on the TV**

- *Observed*: after a volume change by CEC some TVs show their own bar,
  others show nothing.
- *Built*: `[audio] volume_on_tv` (default true; player option, status
  field, capability and app setting of the same name): each change shows
  a card for 2 s, `Card::volume` over what mpv plays, and over a web page
  the same drawn by `PAGE_JS`'s `volume` (in the top layer, so also above
  full screen, as the pointer). It is shown whoever changed the volume:
  the app, a remote, `prmpctl`.
- *The level*: the player's own volume is known. By CEC only the key is
  sent, so prmpd asks the device that took it (`<Give Audio Status>`)
  150 ms later; if that was the TV and it does not say, the soundbar, but
  only while System Audio Mode is on (else the TV plays its sound
  itself). A device that refuses, or twice does not answer, is not asked
  again until the TV was off, and the card says what was pressed
  ("Louder", "Quieter", "Mute on or off"). While a key is held, one task
  asks at a time and takes the later keys along.
- *Not possible*: to tell whether the TV shows a bar of its own; hence a
  setting. On by default, since a missing display is worse than a double
  one.
- *Limit*: music and radio have no picture (no mpv window), so nothing is
  shown there.
- *To confirm on real devices*: which TVs and soundbars say their level.

**TV off**

- *Asked for*: a button on Now playing that does what the TV remote's
  off key does.
- *Built*: `POST /tv-power/{on|off|toggle}` (capability `tv_power`) and
  `prmpctl tv-power`, over the function the player's own remote uses
  since 0.8.27; the button is there with HDMI-CEC, in every variant of
  Now playing and also while nothing plays, and grey while the TV says it
  is off. What plays stops or pauses as after the TV's own standby.
- *Changed on the way*: off is now also sent to a TV that does not answer
  the question for its state (before, nothing was sent), and it counts as
  a key press, so `tv_standby = "rewake"` cannot undo it.

**The last channel**

- *Asked for*: a button and a remote key to go back and forth between two
  channels.
- *Built*: tv.db keeps the channel watched before the current one
  (`previous` next to `last`). `POST /tv/play {"previous": true}`,
  `prmpctl live-tv previous`, the remote action `channel_previous`, and a
  button (⇄) for live TV, which names the channel to a screen reader
  (status `video.previous_channel`).
- *Which channel counts*: every one watched, except those only passed
  through: reached by channel up or down and left the same way within
  10 s. So after stepping from 1 to 5, the last channel is 1, not 4.
- *Keys*: **Back** does it during live TV. It did nothing there before,
  TVs pass it on, and it is what the key does on some TVs. The guide,
  teletext and web pages still take Back first. A "last channel" key
  works too where there is one (CEC 0x32, `KEY_LAST`). Back can be
  assigned otherwise (key `back`).
- *Names*: "previous channel" already means channel down in the app, so
  this is "last channel" there.
- *App settings version 7*: rows arranged before get both new buttons,
  next to Stop.

**WDR's regions**

- *Asked for*: the regional variants of WDR, which neither a cable list
  nor the shipped one has.
- *Built*: `de-public.m3u` has the ten besides Cologne (which is "WDR").
  The ARD guide knows each by name since 0.8.29, so its regional
  programme follows. The addresses answer (an unknown region gets a 404,
  these the refusal for viewers abroad), but were not played.

## 0.8.34 TV on, and the guide sooner

**TV on**

- *Observed*: after "TV off" the button stayed as it was for some
  seconds (the state changed only when the TV reported it), and pressed
  again it did nothing.
- *Built*: once the TV has acknowledged our `<Standby>`, its state counts
  as "going to standby" (`Cec::assume_tv`), so the button becomes "TV on"
  at once. It wakes the TV and starts what `[cec] tv_on` or `tv_on_idle`
  says, over the same function as the comeback after the TV's own remote
  (`come_back`), but without waiting for the TV's messages: here it is
  known that the TV shows the player. `prmpctl tv-power on` and the power
  key of the player's own remote do the same.
- *The TV's shutdown*: for 5 s after our standby (`GOING_OFF`) the TV
  counts as off whatever it says, and waking it waits until then: a TV
  that is shutting down is expected to ignore it.
- *Meanwhile* the status says `starting`, kind `tv`; the apps show
  "Switching on the TV…", and a second press does nothing.
- *If it does not come on*: an error (503), nothing starts, and what was
  on is kept for the next time. Before, `on` always reported success. A
  TV that takes the wake-up but never reports a power status counts as on.
- *To confirm on real devices*: whether 5 s are enough, and whether they
  are needed.

**The TV guide sooner**

- *Observed*: a channel added to the list had no guide for several
  minutes, also with an update asked for.
- *Cause*: an update stored everything at its end, after the cable
  signal, which takes up to 75 s per transponder. By itself the player
  looked for a changed list only every ten minutes. And an update under
  way used the list from its beginning, while a second one was refused.
- *Built*: the XMLTV guide and the ARD guide are stored before the cable
  signal is read, and again after it. Until then, the channels to be read
  keep what the signal gave the last time. `stage` in the guide's status
  tells the two apart. `GuideStore::put_update` keeps the channels that
  came in meanwhile.
- *New channels*: 3 s after a change of the list (`SOON`), channels that
  have no programmes and that the ARD guide knows get them from there
  (`fill_blocking`), also while an update runs. Only with automatic
  updates and the ARD guide on. The whole guide is read again later, as
  before.
- *Found on the way*: if the XMLTV address failed, the ARD guide was not
  used either. Now it goes on top of the stored guide; the attempt still
  counts as failed and is repeated. And a channel only the cable signal
  has a guide for lost it when an update could not read the signal (a
  recording needed the tuner); now it keeps what is still to come.
- *Measured* (a real run with ARD's server and a cable box that does not
  answer): a new channel had its guide 3 s after it was added, while the
  update still ran.

## 0.8.35 Channels that stop

- *Observed*: now and then live TV froze ("playback stops, and the OSD
  does not come on"), and switching channels helped. Not reproducible,
  and the log said nothing: nobody watched a channel once it had
  started, and mpv waits for ever.
- *Tried* with mpv 0.37 (X11) and a SAT>IP-like server that fails on
  purpose:

  | Failure | Picture | On-screen display |
  |---|---|---|
  | the source stops | stands, for ever | works |
  | a gap of 5 s | stands, and as long again once data come | works |
  | sound or picture data missing | stands | works |
  | the sound device stops | stands | works |
  | the display stops | stands, the sound goes on | missing; mpv hangs when told to quit |
  | the session is cut | mpv ends, black | missing |
  | the channel does not start | black | missing for 10 s, then 5 s of banner |

  So "no on-screen display" points to the last three. Which one it was is
  open.
- *Built, for all of them*: `Player::tv_keep_going` looks at each channel
  once a second. Without a picture for 15 s, or with the position
  unchanged for 8 s while not paused, the channel is opened again
  (`tv_again`: a new mpv, what switching by hand does), also when mpv
  ended by itself. At most five times (`AGAIN_S`: after 0, 2, 5, 15 and
  30 s), counted anew once it played for a minute or a channel is chosen.
  Pausing does not count as standing still, and a gap shorter than 8 s is
  left to mpv. A channel whose mpv ends before it played is reported to
  the app at once, not after the last try.
- *Log*: `TV: "NAME" stands still for 8 s: …` with what mpv says
  (`Mpv::standstill`): whether data come (`demuxer-cache-time` moves) and
  whether the sound goes on (`audio-pts` moves), and whether the TV guide
  is reading the cable signal at the time. `cache-speed` is no use: 0 for
  RTSP, which ffmpeg reads itself.
- *Banner*: shown 1.5 s after a switch if there is no picture yet, on the
  black screen, and with "No signal" after 10 s; it stays until the
  picture comes.
- *Not changed*: the guide reads the cable signal also while a channel is
  watched. That takes a tuner of the box, but nothing shows so far that
  it disturbs the channel; the log line will tell.
- *Fixed on the way*: 0.8.34 held the guide's lock while writing it to
  disk, and the banner waits for that lock.

## 0.8.36 Other times in the guide on the TV

- *Asked for*: more than now and next in the guide on the TV (0.7.18),
  later and perhaps earlier programmes, although the channels' programmes
  do not begin at the same times.
- *Considered*: a grid with time running to the right, as many boxes have.
  At a size to read from a sofa, a short programme has room for a few
  letters only, and it would replace a list that is liked. Counting on
  from "next" (the third, the fourth programme of each channel) drifts:
  after five steps one channel is at 22:00 and another at 4:00.
- *Built*: the guide shows one point in time (`Screen::when`), the same
  for all channels. Left and right move it to the start of the previous or
  next programme *of the highlighted channel*; the others show what runs
  then. Up and down never change it, so nothing drifts. "Now" and "next"
  stay as the first two steps (next: each channel's own), and going back
  or on never passes by now. Without programmes for the channel, the steps
  are half hours.
- *What a row shows*: a programme that has been running has its bar, as it
  will stand at that time; one that begins has a bright start time and its
  length. One that ends within 10 minutes gives way to the next (`SOON`):
  asked for 20:15, a film at 20:20 is what is meant.
- *Far*: green shows the next 20:15 (`EVENING`, the time German channels
  agree on), again the one after, after the last known one tonight's; fast
  forward and rewind go by a day. Local time, also when the clocks change
  (`mktime`).
- *One channel* (`View::Programmes`, blue): its programmes one below the
  other with the days, the same point in time with the axes swapped: up
  and down move the time, left and right the channel. So one can look for
  a programme on a channel, go back and see what else runs then.
- *Keys*: all of these closed the guide before (green and blue then opened
  teletext; red still does). Back leads from another time to now first. OK
  switches to the channel from any programme; the hint says so.
- *The past*: guides begin with today, so an update puts what the stored
  guide knows from before in front (`GuideStore::put_update`), 30 h back:
  yesterday evening's programmes, until this evening is over. Not after a
  change of the channel list, as a channel may be paired anew.
- *Checked*: unit tests for the steps; a run of prmpd with mpv, a made-up
  channel and a day's ARD guide, 6 to 30 ms a key on a PC. A TV's remote
  was not tried.
- *Not built*: recording from there; another time than 20:15 (a setting,
  if someone asks).

## 0.8.37 Access to HDMI-CEC at each boot

- *Observed*: prmpd run as a user of one's own, a new installation, the
  group of `/dev/cec0` set by hand; after the next reboot no CEC (`no
  access (owner 0, group root, mode 660)`). `/dev` is made anew at each
  boot. Alpine's rules for mdev (`mdev-conf` 4.11) name the Pi's video
  devices, not CEC, and mdev leaves a device without a rule to root as
  `660 root:root`. eudev has a rule for it. The service `prmpd` had set
  the group in its `start_pre`; nothing did for an own user.
- *Built*: a service of the package, `prmp-devices`, with what was in
  `start_pre`: it runs once and gives `/dev/cec*` and the video decoder's
  devices to the group `video`, where they belong to the group root. The
  service `prmpd` wants it, so it runs without being switched on; an own
  user adds it to the runlevel `boot`. The warning in prmpd's log says so.
- *No waiting*: the drivers are loaded (`hwdrivers`) and mdev has gone
  through the devices in the runlevel `sysinit`, before `boot` begins.
- *Not done*: a line in `/etc/mdev.conf` (the file belongs to another
  package, and mdev reads no others); prmpd trying CEC again while it
  runs: with the access right before it starts, there is nothing to wait
  for.
- *Checked*: Alpine edge in a chroot with OpenRC and mdev's real rules,
  with made-up device nodes; not on a Pi.

## 0.8.38 Live streams among the online videos

- *Observed*: a live stream on YouTube, found with the search, did not
  open ("unknown format"); `yt-dlp -F` lists HLS only: each picture once
  without and once with sound (270 and 96 for 1080p), and two sounds.
- *What was tried*: YouTube does not answer the build machine, so its
  playlists were imitated (AAC in `.ts` files, a window that moves on) and
  played with mpv 0.40 and FFmpeg 7.1.6, as in prmp-mpv-rpi, and with
  mpv 0.42 and FFmpeg 9; the real yt-dlp chose from the list seen. The
  configured format gives the pair 270+234, and mpv plays it. A pair with
  one playlist refused does not play at all ("no audio or video data
  played"); one format is not affected. "Unrecognized file format" comes
  when mpv's yt-dlp hook gets nothing usable and mpv opens the web page
  itself. Which of these it was on YouTube is **not known**.
- *One format* (`one_format`): for a live stream the pair is replaced by
  the HLS format with both, as tall and no faster: `--ytdl-format=96/…`,
  the configured selection after it. Just ended (`post_live`), other
  formats still point at the broadcast and do not open: HLS, with fewer
  lines if need be.
- *Formats not found*: with a cookie file yt-dlp asks as another client,
  whose formats for a live stream may all need a token and are left out:
  on "Requested format is not available" once more without cookies. If
  nothing matches `format`: what there is up to 1080p.
- *Live or not*: what yt-dlp says before the start counts, not the list
  (a favourite from when it was live). The picture of a broadcast is not
  remembered, so each start asks.
- *Pause*: as live TV (0.7.19): mpv reads on into the same amount of
  memory; paused longer than that, it starts again from live. The card on
  the TV says how far behind; the status has no `duration_ms`, so the app
  shows no position.
- *Checked*: prmpd with the imitation (sound refused, a pause longer than
  the memory, just ended); not with YouTube.

## 0.8.39 The power button after a start; migration and `enabled`

**The power button**

- *Observed*: with the TV off when prmpd starts, the button on Now playing
  did nothing.
- *Cause*: such a TV may take the hotplug line down, so there is no CEC
  address. prmpd takes it to be off (`tv_at_start`), but the status has
  `power.tv` null: a monitor without CEC looks the same (0.8.6). The app
  took null as "on", showed "TV off" and sent `off`, which for a TV that is
  off does nothing.
- *Built*: with `tv` null or unknown and nothing on, the app's button is
  "TV on" (`PlayerStatus.tvPowerOn`). `on` with nothing on starts what
  `tv_on_idle` says also if the TV is on already (black, or on another
  input); before, only if it had been off. `off` for a TV that is off sends
  the status, so that an outdated button changes.
- *Kept*: with `tv_on_idle = "blank"`, the default, the TV comes on black;
  the help says where to change it.
- *Checked*: with a simulated CEC adapter (a preloaded library in place of
  `/dev/cec0`) and mpv: a TV that drops hotplug when off, one that keeps
  the address, one that never reports its power, one that is on.

**Migration and `enabled`**

- *Reported*: after `--migrate-config`, `[lights] enabled = false` had
  become `true`. **Not reproduced**: each example file since the first,
  with every part off, and eleven ways to write it by hand, from each
  version, keep their switches, before this change as well. What does
  switch lights on is a file from before version 13 without the switch and
  with `zigbee_device` set, which was the switch then.
- *Built*: the command prints which parts are on and off, and which of
  these settings are new in the file. A test covers every switch, version
  and way of writing (`migration_keeps_every_switch`).
- *Found on the way*: files with a comment behind a section's header,
  quoted names, `lights.enabled = …` or `lights = {…}` were refused
  ("duplicate key"), as sections were looked for by the plain header line.
  Now by what the file says (`has_section`). A refusal names the setting
  it is about.

## 0.8.40 Information pages

- *Wanted*: a page with the weather, football results, fuel prices and
  motorway closures, set up in the app and shown and closed with a button,
  also over a film or channel, different things on different buttons.
- *Parts*: `crates/prmp-info` reads the providers' answers, holds the
  pages and moves through them, and draws; it knows neither network nor
  screen, so both are tested with made-up answers
  (`cargo run --release -p prmp-info --example pages -- DIR` writes the
  pictures). `prmpd/src/info.rs` has the settings (in `state.db`, not in
  `prmp.toml`: they are made in the app) and asks the providers.
  `player_info.rs` brings the page to the TV.

**Providers**

| What | From | Asked again after |
|---|---|---|
| Forecast (hours, days) | Open-Meteo, no key; if it refuses, in Germany the Deutscher Wetterdienst through Bright Sky | 15 min |
| Rain radar, warnings | Deutscher Wetterdienst through Bright Sky, no key | 5 min, 10 min |
| Football | OpenLigaDB, no key | 30 s while a match runs, else up to 30 min; the matchday itself only if its "last change" moved |
| Regionalliga Südwest, West | SWR Text, WDR Text (the web pages the teletext part reads too) | 1 min while a match runs, else up to 30 min |
| Fuel prices | Tankerkönig, the user's own key (its terms ask for one per user, and for 5 min between requests) | 5 min |
| Motorways | Autobahn GmbH, no key; three lists per motorway | 5 min |

- *Only while looked at*: a page on the TV or open in the app asks for
  what is due; otherwise nothing is fetched. Pages showing the same share
  one answer. After a failure: 30 s, then longer; what is known stays with
  its age, up to a limit per provider.
- *What they learn*: the player's address, places rounded to 0.001° (about
  100 m), leagues and motorways. The key for the fuel prices goes to
  Tankerkönig only; the API tells whether there is one, not which.
- *Two sources for the forecast*: Open-Meteo counts requests per internet
  address and answers 429 beyond 10,000 a day; an address shared by many
  (a provider's NAT, a data centre) gets there without prmpd's help.
  Bright Sky has the weather service's hourly forecast for ten days, from
  which the days, the symbols and the sun's times are worked out
  (`parse_dwd`). The hours gone by are measured, each value at the nearest
  station that has it, maybe on a mountain: values from more than 300 m
  above or below the place are replaced by the forecast's. The page names
  the source used.
- *Football is late*: volunteers type the goals. ESPN's results are faster
  but its interface is undocumented and its terms forbid such use. The
  ARD's teletext, which prmpd reads already, is a possible faster source.
- *Two leagues from teletext* (`prmp-info/src/teletext.rs`): OpenLigaDB has
  no Regionalliga Südwest (last entered for 2016/17) nor West (2024/25);
  the broadcasters' teletext has both, a page of matches and a page with the
  table. Names are matched to the table's by the beginnings of their
  words, and only where one team fits. On SWR Text the result takes the
  place of the kick-off time; the time, the score at half-time and the goals
  come from the page with the statistics, asked for after a change. Until
  then a match has its day only (`Match::untimed`). A match without a score
  after its kick-off says "– : –", not "0 : 0" (`Match::unsaid`). Seen so
  far: the winter break's pages, and results on other leagues' pages of
  the same layout; not yet a matchday of these leagues being played.
- *Which motorways*: the Autobahn API lists by motorway, not by place. The
  crate's own map says which ones come within the radius, so a motorway
  with a wrong number there would be missed. The source of the map lacks
  the number of some stretches; `make_map.py` has them in a list. Compared
  with 3300 positions of rest areas and roadworks the Autobahn API gives,
  all but six lie within 1 km of their motorway on the map (those six at
  junctions and the border).
- *When a closure applies*: some entries name only times ("04.01.27 von
  09:00 bis 15:00 Uhr"), weeks ahead; they appear from half a day before
  the next one. The entries repeat the place up to four times and carry
  the office's own numbers; the page shows the place, the direction, the
  name of the works, their length and the speed limit.
- *Which leagues OpenLigaDB has* depends on its volunteers: in 2026/27 the
  Regionalliga divisions Nord, Nordost and Bayern exist (Bayern without any
  matches). Leagues made for trying
  the database out ("test" in the name) are left out of the list.

**Drawing**

- A picture of 1920×1080 made with tiny-skia: one style for all parts,
  readable from the sofa (most text 20 px and more; notes and long tables
  are smaller), a glance per tile and more in full. Colours carry meaning
  only where a word or place says the same: the temperature curve has its
  values, green prices are also the first in the list, a running match has
  its result in red.
- One scale per graph: rain has no axis of its own beside the
  temperature's, but the highest amount written at its bar.
- The base map (land, borders, rivers, motorways, towns) and the font are
  in the binary (0.3 MB): no map server to ask, none to depend on. The
  licences are in `crates/prmp-info/data/README.md`; every page names its
  sources in the last line.
- Crests are trademarks and OpenLigaDB only links to them; a club has a
  small disc in its colours instead.

**On the TV**

- Over a video: mpv's `overlay-add` with the pixels in a file next to the
  admin socket (memory, inside the sandbox), so the picture goes on below.
  mpv draws such bitmaps above its texts: while a page is open, the page
  shows the volume and the messages about jumps and pauses itself
  (`Mpv::cover`). Pictures up to 1920×1080; mpv enlarges them for a 4K
  picture.
- Without a video: on prmpd's black screen (`prmp-display` got a picture
  to show). It keeps the TV from being switched off as idle.
- Over a web page: not possible (the browser has the display).
- A page closes when something new starts, when the TV goes off, after
  `close_after` minutes without a key, with its key, or with Back. A key
  the page has no use for closes it and does its own work; play, pause,
  jumps and volume work beside it.
- The radar moves in 15 pictures of 5 minutes each; a page that does not
  move is drawn once a minute.

**In the app**: the player draws the same picture for the app
(`GET /info/image`), so there is one design. The app lays touch areas over
the tiles (`GET /info/views`).

- *Checked*: with made-up answers of every kind; the real player with mpv
  in a virtual screen and a simulated CEC adapter whose remote presses the
  keys (`page.bgra` with the sandbox on as well). Then with each provider's
  own answers (25 December 2026): forecasts of both sources, radar,
  severe-weather warnings in the Alps, five leagues of OpenLigaDB and the
  two from teletext, fuel prices with Tankerkönig's public demonstration
  key, roadworks around two cities.
- *Not checked yet*: a real TV (HDR, 4K, the black screen), how fast a Pi
  draws (about 0.2 s on the build machine), a matchday being played,
  reports of traffic jams (there were none).

## 0.8.41 Settings with tabs; favourite teams

**Settings with tabs.** The Settings were one long list, in which some
entries stood below a heading they had nothing to do with (*Smart shuffle
and listening history* below *Information pages*), and *Online* held what
had only the download in common.

- Four tabs by what a setting is about: *App* (how the app looks and
  works), *Music & sound*, *TV & video*, *Player* (which player, its
  library, its devices). Not by where a setting is stored (this device or
  the player): that is of interest when changing it, but nobody looks for a
  setting by it. A line at the top of the tab or below a heading says it.
- Every entry has a heading. What *Online* held went to its subject:
  lyrics and MusicBrainz to the music, the TV guide to the TV, fetching
  details and exporting metadata files to the library.
- *When the TV switches off* and *comes on* were under *Behaviour* with the
  taps and swipes of the app; they are the player's and now stand with the
  TV remote's keys and the volume on the TV.
- *Unpair this device* had a section of its own and an entry in the menu of
  the player. The menu's stays: it says which player is meant.
- The tab *TV & video* is left out for a player with nothing to set there
  (`settingsTabs`). Until the player has answered, the tabs say so instead
  of being empty.

**Favourite teams.** A football item has `teams` and `highlight`.

- Kept by name, not by OpenLigaDB's number: the same club has different
  numbers in some leagues, and the teletext leagues have none. A name
  chosen from one league also marks the club in another (the cup). The
  abbreviations of teletext are matched as for its tables (`stands_for`).
- Their matches come first in every list, otherwise the order stays that of
  the kick-off. On a tile, a league in which a favourite is playing right
  now comes before the others.
- The mark is a tint and a bar at the left edge, the same in matches and
  tables: no colour alone, and no sign beside a name that may already fill
  its column.
- `GET /info/leagues/{key}/teams` gives the names to choose from (kept for
  an hour). For teletext they are those of the table, or of the matches
  while there is no table.
- The pages are stored as before; an item without the new fields has no
  favourites. The format of the configuration stays 29.
- *Checked*: with made-up matches in every view, and the teams of the
  Bundesliga, the cup and both teletext leagues from their sources. *Not
  checked yet*: a matchday being played.

## 0.8.42 Who switched it on?

- *Reported* again (see 8.13zzp): parts with `enabled = false` had `true` in
  the configuration file, now supposedly after prmpd had read an older file.
- *Not reproduced.* prmpd opens the file for writing in one place,
  `Config::migrate_file`. Checked: all 45 versions of the example file with
  every part off; 3,678 made-up files (sections shuffled, dropped or written
  in another way, `enabled` left out, a wrong or missing `version`); a
  running prmpd with files of the formats 24 to 29, which left them
  untouched; an upgrade and a reinstallation of a package with apk 3, which
  kept the edited file and put the new one beside it.
- *What reading an older file does*: a section it lacks has the default,
  and `[input]`, `[radio]`, `[downloads]` and `[info_pages]` are on by
  default. That switches on parts the file never mentioned, not ones it
  switches off.
- *What does look like it*: something outside of prmp puts an older copy
  in place, for one when the file is a link into a folder that is checked
  out or synchronised again. All switches change at once, to what they were
  days before, while the backups beside the link stay; updating the format
  again then makes it look like the migration's doing.
- prmpd now recognises this: a backup of a newer format than the file's own
  (`newer_backup`) means that the file has been further already. It says so
  when it reads the file and in `--migrate-config`, and changes nothing by
  itself: which copy is right is not for it to decide.
- prmpd also logs its file and the parts on and off at every start (before:
  the file only for a user's prmpd), keeps the switches in `state.db`
  (`config_switches`) and logs which ones differ from the last start, with
  the date of the file. That covers a copy of the same format.
- `--migrate-config` on a file it may not write left a backup and said only
  "Permission denied"; now it checks first and names the file.
- A backup no longer replaces an earlier one of the same version: an older
  copy put back and migrated again did that, and the first backup is what
  one wants back.
- CI: Robolectric's Android runtime is cached. Maven Central refused the
  download during the run for 0.8.41 (429).

## 0.8.43 Live TV before the guide; keys that do not wait

- *Observed*: a channel from a FRITZ!Box Cable stood still several times
  within some minutes. The log said each time that nothing came from the
  source and that the TV guide was reading the cable signal (the note
  0.8.35 added for this question, 0.8.35). The remote control seemed dead
  meanwhile.
- *So* reading the guide very likely disturbs the box, although it asks for
  little and in a session of its own. Not proven, nor is it known how (a
  tuner taken, the box busy tuning). A box made up for the test that stops
  other sessions while the guide is read gives the same picture and the same
  line. The box is now left alone instead of read more gently. (The cause is
  known since 0.8.50: the box gave the guide the channel's tuner.)
- *Built*: the guide does not read while a channel from a box (`rtsp://`)
  is on or about to open (`dvb_guide::Tuner`), as it did not for recordings.
  It asks five times a second while it reads and ends its session at once;
  a channel that opens waits for that, 2 s at most. Whatever is left
  (`dvb_left`, kept with the last attempt, so also over a restart) is read
  by `start_rest` once the box was free at two looks 30 s apart, without
  the rest of the guide. The same now goes for recordings: those channels
  waited for the next update before.
- *Meanwhile* such channels keep the details the guide had, for the same
  programmes (start within 5 minutes, same title); times and titles are the
  new guide's.
- `prmpctl live-tv guide dvb CHANNEL` reads also while a channel is on: that
  way one can see whether and with which transponder it stands still.
- *The remote control*, measured with a box and an mpv that fail on purpose:
  a stalled source, a slow box and a missing tuner hold up no key. An mpv
  that does not answer does: 5 s for one key, and every key waited for the
  one before (8 s seen). Now a key has 0.4 s, then the next one has its turn
  while it goes on (`Player::remote_press`). A key still waits, 5 s at most,
  while something starts: between two channels nothing is on, and OK would be
  Play instead of the guide. Volume and stop do not wait, nor do channels up
  and down: pressed during a switch, they add up to one further switch.
- *Log*: the line about a channel that stands still counts the keys that
  came meanwhile, so that a remote control out of touch can be told from a
  busy player; `mpv does not answer`; keys that took 3 s or more.
- *The remote control had lost its Bluetooth connection*, as its own light
  showed: more than an hour before, so the two had nothing to do with each
  other. The `gone` line was in the log, only further back. It depends on
  the input device going away; BlueZ (5.79 to 5.88 read) removes that as
  soon as it learns of the disconnection, unless `UserspaceHID=persist` is
  set. The log now has the connections themselves (`Bluetooth: 1 connection`, `no
  connection any more`), and says so when an input device is there without
  one, or when no remote control is there at the start. They are read from
  `/sys/class/bluetooth` (`hci0:64` is a connection) at the look for new
  input devices, every 2 s, which needs no rights and no D-Bus. prmpd cannot
  bring a remote back: the remote calls, and Linux answers.
- *Open*: mpv leaves without `TEARDOWN` when it is ended while a channel
  opens or its source has stopped (measured with 0.37; neither
  `--demuxer-termination-timeout` nor `--network-timeout` changes it). Only
  the connection closes. A box that waits for the session to time out would
  keep a tuner for a minute or so after such a switch. (A FRITZ!Box does, but
  gives it to the next channel at once: 0.8.50.)

## 0.8.44 A Bluetooth remote control that stays connected

- *Observed*, in a recording of the Bluetooth traffic: a remote control's
  connection ended with `Connection Timeout` when a hand was held around it.
  The player listened again 0.04 s later and heard nothing recognisable
  from the remote, although keys were pressed next to it. Only pairing mode
  brought it back, at once and with the old pairing. When the player ends
  the connection properly, the same remote calls again by itself. So the
  loss has to be avoided (0.8.45 has what else was tried).
- *Why it is lost so easily*: the remote asks for occasions to talk every
  10 ms, of which it may let 99 pass, and for a timeout of 4 s. It answers
  about once a second, so some four missed answers end the connection.
- *Tried by hand* (`hcitool lecup`, 20 s): the connection survives a hand
  of 10 s, and the keys pressed meanwhile arrive together. After 30 s it was
  lost.
- *Built*: `prmp-bluetooth`, a small service that waits for the kernel's
  message about a connection's parameters (`New Connection Parameter`) and
  raises the timeout to 32 s, the most Bluetooth allows. For every device
  that rests between answers and could miss fewer than ten of them: the
  device alone decides its times otherwise, and neither BlueZ's settings nor
  its D-Bus interface change them for a connection that is up. A longer
  timeout costs little: a real loss is noticed later.
- It waits 2 s after the message, since the kernel may announce a change
  before it is carried out, and raises the timeout three times at most in
  one connection, so that a device that insists gets its way.
- *Rights*: the management interface needs root (`CAP_NET_ADMIN`) when it is
  opened, not later. So the service is a small program of its own, which goes on as `nobody`; prmpd gets no more rights. It has no
  settings: a player with such a remote switches it on (`rc-update add`).
- *Tested* with Linux 6.18 in a virtual machine and an adapter made up for
  the test (`/dev/vhci`) that behaves like the recording: the kernel changes
  the timeout 2 s after the remote's request, again after a loss and a new
  connection, and leaves a remote that insists alone after three times.
  Linux changes a connection that is up this way since 6.11.
- *Open*: keys pressed during a break all count when they arrive.

## 0.8.45, 0.8.46 A proper goodbye to Bluetooth devices

- *Observed*: after a restart of Bluetooth, the remote control of 0.8.44
  came back by itself one time and stayed away another time, until it was in
  pairing mode.
- *Cause*, in two parts:
  - When BlueZ stops, the kernel sends the devices a goodbye (`Disconnect`,
    reason "power off") but does not wait until it is heard, and switches
    the adapter off (`hci_disconnect_sync` in Linux 6.18). A device that
    rests for up to a second between answers often misses it. To the device
    the connection is then lost, not ended.
  - 0.8.45 waited for the goodbye, but the remote stayed away although it
    had heard it: the connection had the timeout of 32 s that
    `prmp-bluetooth` sets. The reason "power off" instead of "ended by the
    user" did not help alone. With its own 4 s back, set just before, and
    the reason "power off", it called again within 0.04 s. Why this matters
    to it is not known, so the goodbye repeats what worked, step by step.
- *Built*: `prmp-bluetooth goodbye` gives each device with Bluetooth LE the
  timeout back that it asked for, waits 3 s as in the trial that worked,
  ends the connection with the reason "power off", and waits for the adapter
  to say that it has ended, for 5 s at most. It first tells the kernel not to
  connect the device again (`Remove Device`), since the device calls at once;
  BlueZ tells the kernel about it anew when it starts. The init script runs
  it when the player goes down or the service `bluetooth` stops, after the
  service itself has stopped. Stopped on its own, the service leaves the
  connections alone.
- The management interface can neither give a reason nor tell when a new
  timeout is in place, so the goodbye talks to the adapter itself (a raw HCI
  socket). That takes root to the end; it is a program run of some 5 s that
  only sends these two commands.
- *Order*: to stop before `bluetooth`, the service has to start after it
  (`need bluetooth`), by when a device may have connected and asked for its
  short timeout. So the program asks the kernel for the connections there
  are, and reads the times their devices asked for from BlueZ's files
  (`ConnectionParameters`), before it gives up root's rights.
- *Tried with the real remote after a lost connection, without success*:
  - *Does it call in a way the player does not recognise?* No: with the
    remote next to the player, no call of any kind was as strong as its own
    would have been.
  - *Does it call an address the player does not have?* When pairing, Linux
    tells a device its permanent address only with `Privacy = device` in
    BlueZ's `main.conf`; other systems may always do so, and a device can
    call that address alone. Paired with the setting on, the remote took the
    address and stayed silent after a loss all the same.
  - *Does it answer when the player calls?* No; such a device cannot be
    called while it does not call itself.

  So after a loss the remote waits for pairing mode, whatever the player
  does. The 32 s of 0.8.44 are what helps, and good reception.
- *Tested* with BlueZ 5.88, OpenRC and Linux 6.18 in a virtual machine, with
  a made-up remote that rests for up to 1 s and calls again only after a
  goodbye it has heard with a short timeout: with 0.8.45 it stays away after
  `rc-service bluetooth restart`, with 0.8.46 it comes back; it has heard the
  goodbye before `openrc shutdown` ends, and stays connected when the service
  alone restarts.

## 0.8.47 Keys that can do anything

- *Asked*: a friendlier and more flexible way to assign keys. Before, 24 keys
  of prmp's own names could each get one of 33 actions without a value; other
  keys first had to be mapped to such a name in the configuration, by a code
  to be found in the log. And channel numbers of several digits with a visible
  number and a wait of one's choosing.
- *One table of actions* (`actions.rs`): name, group, texts in both languages,
  the value it takes (a number with its usual one, range and unit; or a name
  and what it stands for), whether it repeats while held, whether it leaves
  open what covers the TV. The configuration, `PUT /keys`, `prmpctl keys` and
  the app all read it, so an action added there appears everywhere. A value
  follows a colon (`seek_back:30`, `channel:Arte`); only the first colon
  counts, so names may contain some. Names are looked up when the key is
  pressed (as the ID or number, then the name whatever the case), so an
  assignment follows a channel that moves in the list.
- *Every key has a name* (`keys.rs`): prmp's own for those with a meaning
  here, else Linux's (`linux_keys.txt`, from `input-event-codes.h`), else the
  code the remote sent (`usage_c0077`), for keys Linux reports as
  `KEY_UNKNOWN`. A TV's vendor codes have names of their own.
- *"Press a key"* (`POST /keys/learn`): the next press goes to who asked and
  does nothing else, whatever is open on the TV. This replaces finding codes
  in the log.
- *Presses* (`keys::Holds`): devices report down and up, the TV down, repeats
  and (most of them) up. A key waits for its release only if its `_long` form
  is assigned; all others act when pressed down, as before. A long press acts
  once the time is over, not at the release. While a key is held, what it does
  repeats at most every 0.2 s (Linux repeats some 30 times a second, a TV a
  few times), and only where that makes sense. A TV that does not report the
  release sends the key again and again as if it were pressed anew; once it
  has reported one, a key soon sent again counts as held.
- *Order*: what is open on the TV (guide, teletext, information page, web
  page) takes the keys it uses; then what is assigned in the app
  (`remote_keys` in the player's state), then in the configuration (`[input]
  keys`), then the usual meaning (`key_usual`). `usual` in the state thus also
  overrides the configuration. `key:X` stands for another key including what
  that is assigned to, but not in a circle.
- *Numbers*: digits collect until none came for `number_wait` (2 s), OK is
  pressed, or no longer number begins like that (channel 155 of 160 goes at
  once, 15 waits). Back removes the last one. A card shows the number and the
  name it stands for, also on the black screen (radio, nothing on); it stays
  until the wait is over.
- *What fails says so*: an action that cannot be done now shows why on the TV
  ("Not possible now", "Not found"), as the key gave no other sign.
- *Old settings*: configuration format 30 rewrites `[input] keys` (`"217" =
  "app1"` → `KEY_SEARCH = "key:app1"`), the state's action names are renamed
  when it is read (`seek_back_minute` → `seek_back:60`, `info_page_2` →
  `info_page:2`, `default` → `usual`).
- *Interface*: `/keys` and the capability `keys` replace `remote_keys` in the
  status and the options, and `remote_input`. `prmpctl keys`, `do` and `press`
  replace `video key`.
- *Tried*: with a made-up remote control (Linux `uinput`) in a virtual
  machine: short, long, repeated and unknown keys, learning each of them, both
  waiting times; with a list of 160 channels: typing, OK, Back, the pause, a
  number that does not exist. Not tried: which TVs report the release of a key
  over CEC, which a long press on the TV's own remote needs.

## 0.8.48 Numbers in sight, a phone that stops nothing, an app that answers

**The number typed was not to be seen.** The card of 0.8.47 went over mpv's
picture only, and there is none in many of the moments in which one types a
number.

- It follows what the TV shows now (`player_keys::Place`): mpv's picture, the
  black screen that prmpd draws, or the information page; while a channel
  opens, a small task moves it from the one to the other. It is large, in the
  top right corner, and has an overlay number of its own, so that the
  channel's banner, a volume bar or teletext no longer replace it.
- A picture switched off after the idle time comes back on for it.
- Digits are taken while a channel opens. Before, the keys waited for it.
- prmpd's own drawings were invisible on some drivers until the next mode
  change: they have to be told what changed (`dirty_framebuffer` with the
  whole picture as its rectangle; none at all is refused).
- *Tried* in a virtual machine with a virtual display and mpv's `--vo=drm`:
  over a channel, while one opens, on the black screen, after the idle time,
  after an information page.

**The TV went black by itself, "nothing playing".** The log had one line about
that time, prmpd's black screen taking the display back after a video
(`HDR_OUTPUT_METADATA reset`): what follows an end, not its cause. An end that
mpv brings about is logged as a warning, and a channel is opened again. So
somebody had said "stop", and that was not logged.

- *Found*: Media3's notification sends the player a stop when it is swiped
  away. That suits a player on the phone; here it stopped the TV for everyone.
  Likewise, closing the app from the recent apps while the TV was loading or
  buffering sent a pause.
- The session no longer offers a stop at all: no button of Android's controls
  is one, so a stop comes only from such a dismissal or a headset switched
  off. Swiping the notification away ends the session on that phone
  (`PlaybackService.leave`), without a word to the player
  (`RemotePlayer.unheard`). Media keys pause as before.
- The log says who asked for a stop, a pause or the TV's power: the device by
  its name, `prmpctl`, a key, the TV. What ends unasked is logged with mpv's
  reason, also the case that was silent before (mpv told to quit by somebody
  else).

**The app did not respond at times** (Android asks whether to wait). There was
no report to go by, so everything was looked at that can hold up the main
thread or a broadcast.

- *The widget*: a tap or an update held its broadcast until the player had
  answered, and the limit of 9 s did not interrupt a request under way. With a
  player out of reach (the phone in another network) that took up to 40 s;
  Android allows 10, and shows the dialog also for a broadcast if the app is
  visible or its media notification is there. Requests can now be cancelled at
  any moment (`Call.text`), the limit is 7 s, and the second look at the lamps
  after a tap happens outside the broadcast. Measured with a player that answers
  after 25 s: the broadcast took as long, now 7 s.
- *The start*: the token was decrypted on the main thread, by the Android
  Keystore, which takes from milliseconds to seconds. Now when it is first
  needed, on the network's thread (`Token`). Storing a pairing likewise.
- *Answers and events* are parsed off the main thread; a changed queue is
  fetched once, not twice. A queue of 8000 titles held up the main thread for
  up to 98 ms on a fast computer, now 1 to 6 ms.
- *Lights* are asked for only while their screen is in front, and a burst of
  events leads to one more request, not to one each.
- *If it happens again* (`HangLog`): a thread notes what the main thread does
  once it has not answered for 1.5 s, and keeps a report from 5 s on; Android's
  own record of having ended the app is read as well (Android 11 or newer). The
  app shows it like a crash report. The release build keeps the names of
  classes and methods (`-dontobfuscate`), so such reports can be read.

## 0.8.49 Recordings from a FRITZ!Box

- *Observed*: a recording ended at once with "exit status: 8: Error opening
  input files: Option not found".
- *Cause*: ffmpeg was started with `-rw_timeout` (give up after 15 s without
  data), which its RTSP input does not know. It says so only after it has
  opened the stream, and then exits. So no RTSP channel could be recorded
  with ffmpeg since 0.6.13; the tests used HLS. Reproduced with a stand-in
  box and ffmpeg 6.1, 8.0 and 9.1 (Alpine edge). Teletext out of an RTSP
  stream failed the same way: a box's channels had it only if their
  broadcaster has a teletext web site that prmp reads (ZDF, for one, has
  not).
- *Changed*: RTSP gets its own `-timeout` (`recordings::stream_timeout`), in
  the recorder, for teletext and for ffprobe.
- *The next error behind it*: a DVB channel announces sound tracks that send
  nothing (audio description between programmes, a PID not in the address's
  `pids=`). ffmpeg does not know their sample rate and then writes no file at
  all ("sample rate not set"). It now copies all picture and subtitle tracks,
  and the sound tracks that send something (`-map 0:a:u`); all tracks, as
  before, if there is no such sound. A track that begins to send during the
  recording is not in it.
- *Messages*: the line that names the cause (`method SETUP failed: 503 …`
  when the box has no free tuner), not ffmpeg's last one, which only repeats
  that the input could not be opened.
- *Tests*: recording, refusal and teletext against the made-up box of
  `prmp-dvb`; by hand with prmpd in its sandbox (ffmpeg 6.1), and with ffmpeg
  9.1 (without the sandbox). Not tried with a real box.

## 0.8.50 Several streams from a FRITZ!Box at once

- *Observed*: while a channel from the box was recorded, the one on TV froze
  about once a minute, and the recording got a few hundred kB per attempt.
- *Cause*, measured with a script that opens streams the way prmp does and
  counts what each gets: the addresses in the box's playlists have `avm=1`.
  A new stream with it takes the tuner of the last one that had it too, from
  the same IP address. The older session stays open and still gets its status
  reports, but no more data, also after the newer one has ended. So the
  recording took the TV's tuner; prmpd opened the channel again after 8 s and
  took the recording's; the recorder tried again after 60 s, and so on.
- *Measured* with one box:

  | First stream | Second stream | Frequency | Result |
  |---|---|---|---|
  | `avm=1` | `avm=1` | another | the first gets nothing any more |
  | `avm=1` | `avm=1` | the same | the first gets nothing any more |
  | `avm=1&fe=1` | `avm=1&fe=2` | another | the first gets nothing any more |
  | `avm=1` | `avm=1`, from another IP address | another | both run |
  | `avm=1` | without | another | both run, a tuner each |
  | without | `avm=1` | another | both run, a tuner each |
  | without | without | another | both run, a tuner each |
  | `avm=1` | without | the same | both run, on one tuner |
  | without | without | the same | both run, on one tuner |

  Four frequencies ran at once; to the fifth stream the box answered `PLAY`
  with `503 Service Unavailable`. A stream without `avm=1` whose connection
  closed without `TEARDOWN` went on for 57 s, and kept its tuner as long.
- *Built*: `dvb_guide::alongside` takes `avm=1` out of a box's address.
  Recordings, teletext from the signal (ffprobe and ffmpeg) and reading the
  guide use that address. Only the channel on TV keeps `avm=1`: the next
  channel then gets the tuner at once, also after an mpv that left without a
  goodbye (0.8.43), and it does not touch the other streams.
- Teletext takes no tuner of its own, as it is on the channel's frequency.
  The same goes for recording the channel that is on.
- Teletext ends ffmpeg with SIGINT and no longer kills it, and lets ffprobe
  finish: both say goodbye then, and the box has its tuner back at once.
  prmpd reads on until ffmpeg has ended: since version 7 it writes for up to
  half a second more, and hung on the full pipe until it was killed (found by
  the build with 8.0, the same with 9.1; 6.1 ends at once).
- *Decided against*: leaving `avm=1` out for the TV too, always or during a
  recording. Changing channels quickly, with an mpv that leaves without a
  goodbye, would use up the tuners for a minute (seen with the made-up box).
- The guide still does not read while a channel from the box is on
  (0.8.43): it would need a second tuner for minutes.
- *Log*: the line about a channel that stands still says so if a recording
  from a box is running. The reason a recording gives no longer reads "Last
  message repeated 1 times".
- *Tests*: the addresses that recorder, teletext and guide ask the made-up
  box for; by hand, prmpd with mpv and ffmpeg against a box that behaves as
  measured: watching, recording another channel, changing channels meanwhile,
  also quickly. 0.8.49 shows the fault there, 0.8.50 does not.
- *Not measured with a real box*: three streams of which the first and the
  last have `avm=1` (changing channels while a recording runs). That this
  leaves the one in the middle alone follows from the table.

## 0.8.51 Illustrated TV guide and home-screen shortcuts

- *Asked for*: a TV guide in the app like a printed one, with a column per
  channel, pictures and short texts; and an easy way to it, without a button
  in the main tab bar, which has one item per input. Three designs were tried
  as mockups; built is the most magazine-like, with something of the app's
  own look around it.
- *Where it is*: a second view of the Live TV tab (tabs **Channels | TV
  guide**; since 0.8.55 a button in the top bar, 0.8.55).
  The tab opens with the view used last (`tv_view`, app settings version 9),
  so for someone who starts from the guide, one tap leads to it. Now playing
  was considered and left alone: it is about what plays.
- *Home screen*: the launcher's widget list has one entry of the app,
  **prmp screen**, that asks for a screen and makes an icon that opens it
  (`CREATE_SHORTCUT`, `ScreenShortcut`). It is one for all screens instead of
  one for the guide, on request. The icon holds the screen's key
  (`AppScreen.key`), never a route: the keys stay, the routes may change. The
  app goes there once the player has said what it offers, says so if it does
  not have the screen, and forgets it after a tap on another tab.
- *Top bar*: editing channels and the narrow columns are in a ⋮ menu; the bar
  leaves with scrolling down in the guide.

Player:

- `GET /tv/guide/day` gives all visible channels at once, in one request
  instead of one per channel; descriptions are cut to 400 characters (24
  channels: 180 kB a day). `GET /tv/guide/search` looks through all days.
- Pictures: those of the XMLTV guide (`<icon>` of the programme, https only)
  are kept too, not only the ARD's. An overlay (ARD, cable signal) takes the
  picture and the kind from the guide below where it has none, but only from
  the same programme: until now a changed schedule could give one programme
  another's details.
- Kind of programme (`guide_kind`): film, series, documentary, news, sport,
  show, magazine, children, music. The guides say it differently (DVB
  genres, German and English categories) or hardly at all, so it is worked
  out from categories, title, subtitle, episode number, length and year.
  Checked by reading through 10,000 programmes of a real guide. Where the
  signs contradict each other there is none: no colour is better than a
  wrong one.
- Stored guides have a `format` (2); one from before is fetched again soon,
  or there would be no pictures for up to 12 hours.

The page (`GuideLayout`, `GuidePrint`, `GuidePage`):

- The TV day runs from 5:00 to 5:00, in seven parts that begin at the same
  height in all columns. In between the columns are not to scale: as in
  print, a film of two hours takes no more room than its picture and text.
- A part's height comes from the typical column, not the fullest: a channel
  with 60 clips an hour has its titles cut to one line, then the shortest
  left out, with "+ n more".
- What fits into a column is decided by value: titles, the main programme of
  the evening with its picture, a picture for the longest, second lines,
  short texts, further pictures, longer texts.
- Texts are measured in the background and drawn as they were measured. A
  column is set when it comes near and forgotten when it is far away.
- *Font*: Roboto Condensed (OFL, a variable font of 370 kB) for the page
  only. Dark mode has its own colours for the kinds.
- *Tests*: arrangement and heights, also on the days the clock changes, and
  the lines under the titles; player: kinds, search, merging. By hand: the
  whole app drawn against a real prmpd with 24 channels and a real guide,
  phone and tablet, light and dark, German and English; the shortcuts to all
  screens that player offers. Placing the icon and opening it with a real
  launcher works, too (confirmed in use).

## 0.8.52 Small pictures and a better search for the TV guide

- *Reported*: while leafing through the illustrated guide, the pictures come
  with a delay. Most of those from the XMLTV guide are full HD, 620 kB on
  average; a column shows them about 500 pixels wide. Opening the page loaded
  10 MB, each swipe 2 to 8 MB. The ARD's pictures come 640 pixels wide
  already (the player asks the ARD for that size).
- *Setting*: **Small pictures** (`small_images` in `tv-guide-source.json`,
  `prmpctl live-tv guide set --small-images on`), off by default: the player
  loads pictures nobody may look at, around 150 MB a day for 25 channels. It
  is a setting of the player, not of the app, because the copies serve all
  devices.
- *Ahead of time* (`guide_images.rs`): shrinking on request alone would not
  be faster, as the player has to load the same large picture first. So it
  fetches those of the visible channels for the next 48 hours, soonest
  first, one at a time. After each it rests twice as long as that took, to
  leave room for a stream from the internet. It starts anew when the guide
  changes and looks again every half hour. Pictures further ahead are made
  when an app asks for them.
- *Copies*: JPEG, 640 pixels at most, 50 kB on average, in
  `cache_dir/guide-images`. The file name is a hash of the picture's address.
  A copy whose picture has left the guide goes after two days; all go when
  the setting is switched off. Shrinking one takes about 30 ms on a PC.
- *Only pictures of the guide*: an app asks by that hash, never by address,
  and the player looks the address up in the guide (https only). So the
  player cannot be made to fetch something else.
- *App* (`GuidePicture`): the small picture, or the one at the original
  address if the player cannot get it. A programme's details show the small
  one until the large one is there.
- *Tests*: one download however many devices ask at once; what is no picture
  is not asked for again for six hours; order, hidden channels, tidying up;
  stopping when the guide changes, the setting is switched off or there is no
  connection.
- *Search, reported*: the search of 0.8.51 went unnoticed. Its button was only
  in the top bar, which makes way for the guide as one scrolls down, and in the
  channel view the same button searched channel names alone. Now it is also in
  the bar at the bottom, next to Now and 20:15, which always stays. In the
  channel view the programmes found come below the channels.
- *What it finds*: also words in the description (cast, topics), ignoring
  accents. Such hits come after those by title and the like, marked `in_text`,
  under a heading of their own; the app shows the passage. Otherwise a common
  word would bury the programme of that name. `prmpctl live-tv guide search
  WORDS` does the same.

## 0.8.53 The illustrated TV guide on the TV

*Asked for*: the illustrated guide of the app (0.8.51) on the TV as well,
without its menus; the arrow keys leaf through it by whole pages, OK chooses
single programmes, OK again tells about them; recordings planned from there
and from the older guide; a function for a remote's key that opens it. And a
limit for the small pictures of 0.8.52.

- *A page*: one part of the day (from 5, 9, 13, 17, 20.05, 21.55 and 0:00)
  for six channels, four on a 4:3 screen. The app scrolls through a day that
  is as high as it needs to be; with a remote, one page per press is easier
  to follow, and every page begins with a known time. The rules for what is
  printed, the lines under a title and the main programme are those of the
  app, ported (`GuideLayout.kt`, `GuidePrint.kt` → `guide_page/layout.rs`).
  What does not fit is counted in "+ n more"; going on from programme to
  programme in the details passes through these as well.
- *Look*: that of the app in dark mode, in the same font. A light page of
  this size would be too bright in a dark room. Prime time keeps its yellow.
- *Keys*: left and right other channels (around), up and down the time, on
  to the next day; fast forward and rewind a day, green 20.15, CH+/CH−
  channels. OK chooses: the arrows then move a frame and turn the page at
  its edge. Sideways the frame keeps to a time, not to a height on the
  screen: from a film at 20.15 to the film at 20.15, even if a magazine
  before it is longer. OK or yellow shows the details with two buttons.
  Back undoes one step at a time.
- *One set of keys for both guides*: blue goes round all channels → one
  channel's programmes → illustrated → all channels; red records. The list
  is drawn over a channel, so without one there is no way back to it.
- *Drawing* (`guide_page/draw.rs`, `prmp-info`'s canvas): a page without
  frame and details is the base, drawn once, its columns in parallel; a
  press of an arrow key paints the frame on a copy. On a PC, a page takes
  about 30 ms, the frame 10 ms, details 70 ms. It goes to mpv as a bitmap
  overlay or to the black screen, as the information pages do; what they
  share moved to `player_page.rs`. Only one of the two, the list guide or
  teletext is open at a time.
- *Pictures*: the page is shown at once with grey places, and pictures as
  they arrive, four at a time: the player's small ones if it has them, else
  from the guide's addresses. Scaled once to their place, the last 240 are
  kept while the guide is open, and those of its last page for the next time.
- *Recording*: earlier (0.8.36) left out, as recordings cannot be watched
  from the TV alone. Planning them there is useful on its own. A press on a
  planned one cancels it; one that runs stops at the second press within
  8 seconds, as a remote has no room for a question. Which recording belongs
  to a programme is decided as in the app: same channel, overlapping times,
  and the same title if several overlap. Marks as in the app: a dot will be
  recorded, a ring on the button is not. A recording begun from the TV that
  fails within 15 seconds says why on the TV; found in a test with a full
  disk, where the mark went out without a word.
- *Notices*: over the illustrated guide at the top, over the channels' names,
  and above the panel of the list guide. In their usual place they covered
  the very programme or button they were about.
- *Open and close*: action `guide_page` (*Illustrated TV guide on the TV*),
  `POST /tv/screen-guide` with `view`, `prmpctl live-tv screen
  --illustrated`. Without a channel it wakes the TV and draws on the black
  screen; what plays goes on. It closes after 5 minutes without a key.
- *Small pictures*: `small_images_channels` in `tv-guide-source.json`
  (default 30, 0: all; files without it get the default): pictures are made
  ready for the first so many visible channels. A cable list has a hundred
  channels and more, and most of them nobody looks at. The rest is made when
  asked for, as pictures further ahead are.
- *Tests*: parts of the day, what is on a page and that nothing leaves its
  column, leafing and choosing over the edges and at the guide's ends,
  details, buttons, updates while open, empty guides; pictures that arrive
  later give the same page. By hand: with mpv on a virtual 1920×1080 screen,
  a real guide with 24 channels; recordings planned, cancelled, begun,
  stopped and failed from both guides. Not tried here: the black screen and
  the speed on a Pi.

## 0.8.54 Lists scroll while an item is dragged to their edge

*Observed*: in the list of channels, a channel could be moved by a few places
at a time only. The list scrolled only while the finger moved, and as far as
the finger did.

- `ui/components/Reorderable.kt`, and with it every list that can be sorted
  (channels, queue, playlists, videos, stations, pages, buttons): an item
  held within 64 dp of the top or bottom edge, or beyond it, makes the list
  scroll frame by frame, with the finger still. The speed grows from the
  square of how far out it is, from about 1 to 20 rows a second at 48 dp
  beyond the edge: 100 channels take about 6 seconds.
- An item taken close to an edge scrolls the list only once it is moved on
  towards that edge. Otherwise the last one on the screen could not be moved
  up by one place in peace.
- The item stays on the screen when the finger leaves the list, and beyond
  the first or the last item it takes that place. Scrolling ends where there
  is nothing more to swap with: if the item's own place in the list left the
  screen, the list would drop it, and the drag with it.
- *Tests*: `ReorderScrollTest` (Robolectric): 100 rows from one end to the
  other and back in one drag, the speed, an item taken at the edge.

## 0.8.55 More room for the illustrated TV guide

*Observed*: on a wide screen (1280×800 dp) the page of the illustrated TV
guide had 576 of 800 dp of height. The rest went to the screen's title, the
tabs **Channels | TV guide**, the days, and the bar with what plays.

- *The guide's button*: a toggle in the top bar next to the recordings
  replaces the tabs. It is filled while the guide is shown, and the title
  says which of the two views it is. The tabs were there because the guide
  was feared to be hard to find; the icon for the home screen (0.8.51) took
  care of that.
- *What plays*, on wide windows, is in the top bar of every screen, between
  the title and the buttons (`AppBar`, `TopPlayer`). The lower end of the
  navigation rail was considered first: with all nine tabs a rail of 80 dp has
  room for a dozen letters, which would have to scroll, and in low windows
  for nothing at all. In the top bar the overview costs no height, fits its
  texts and works with a navigation bar as well: a phone in landscape, where
  height is shortest, gains most.
- *When*: from 580 dp for the screen itself, beside the navigation and the
  queue (`TOP_PLAYER_FROM`). Whether the queue is shown beside the screens is
  decided first, so that going to its own tab does not move the overview.
  Narrower windows keep the bar at the bottom. The overview gets up to
  420 dp, and beside a long title 240 dp or half of the room there is.
- The guide had, and has, a top bar that leaves while one scrolls down: the
  overview goes with it, and the page gets 752 of 800 dp. It is back after
  scrolling up a little.
- *All top bars* are now `ui/components/AppBar.kt`; the music search, which has a
  field instead of a title, shows the overview beside the field. A dialog and
  the queue beside the other screens do not show it.
- The two forms (`MiniPlayer`, `TopPlayer`) draw the same `Overview`. For live
  TV it has the channel's logo and the programme on air, which was "On the TV"
  under a film icon, and for online videos their thumbnail. The position is
  read where the progress is drawn: until now, `MainScaffold` was composed
  anew four times a second while something played.
- *Few buttons fit* a phone: where the title of the Live TV tab would not fit
  beside them, help and teletext move to the ⋮ menu. (Before, a narrow phone
  broke "Fernsehen" into two lines.)
- *Tests*: `AppBarTest` (Robolectric). By hand: the app drawn against a real
  prmpd with a real guide in seven window sizes, and every screen in one of
  them.

## 0.8.56 Every information page in the list of key functions

Reported: of four information pages, only one could be assigned to a key.

The player offered all four, but the app hid them: an action that takes a
value was one line of the list, named after what it does without one, and only
a tap on it led to the choice. For information pages the line read
"Information page 1", which looks like the only one; for web pages, "Open the
last web page", with the bookmarks behind it. Nothing said that a choice
followed.

- *Information pages* have a line each, with their names ("Information page 2:
  Weather"); a tap assigns one at once. There are at most four, so the list
  stays short. The player names them (`each` in `GET /keys`), so that the text
  of a key assigned, by number or by name, is the same as that of the line. A
  page that a key still opens but that was removed keeps a line for that key.
- *Actions with a further choice* have an arrow at the end of their line.
- *Two names*: `list` is what the list calls an action, `text` what it does
  without a value. They differ for web pages ("Open a web page") and
  information pages. `prmpctl keys actions` shows them the same way.
- Channels, stations, playlists, bookmarks, rooms and scenes stay behind their
  one line: there can be a hundred of them, and that choice has a search.

## 0.8.57 Audit before 1.0.0, first part: faults

The whole project was read once more, by area, for faults, for things done in
several ways, and for copies. A search for copied code finds little (0.8 % of
the player, 1.2 % of the app); what grew apart is one level higher, where the
same kind of thing was written again for each new source. This version corrects
the faults that were found on the way; 0.8.58 to 0.8.61 bring the parts
together (the player, the interfaces, the app, the documents).

*Stored data*

- *One way to write a file* (`files.rs`): a temporary file of its own name
  beside it, then a rename; for settings and secrets it is on the disk before
  the old contents go. There were nine versions, most of them without that:
  after a power cut, the bookmarks or the TV guide's address could be empty.
- *TLS*: a certificate without its key is an error that says what to do (put
  the key back, or remove the certificate and pair every app again). A key
  alone, as a power cut at the first start leaves it, is made again.
- *A disk that is not there*: an empty folder no longer empties the index of a
  library that has entries, and what lies in a folder that cannot be read
  stays. (0.8.32 did that for a missing folder; a mount point exists without
  its disk.)
- *A disc's key changes* when an .nfo adds an IMDb ID: the numbers and names
  given to its titles now move along, as the resume positions did.
- *Details of videos*: a passing failure (TVmaze, Wikipedia or a poster not
  reached) is an error and is tried again next time. It used to be stored as
  "has no episodes".
- *Channel ids* are never used again: a new channel cannot inherit the guide
  or the planned recording of a removed one. The guide keeps only channels
  that exist.
- *Sound settings* (`replaygain`, `layout`, `upmix`): the player copied them
  from prmp.toml at the first start, after which changing the file had no
  effect. They are now stored only once chosen in the app. At the start, the log
  names the settings of the file that do not count for that reason.

*Playing*

- Radio: a station that broke off and was opened again showed "reconnecting"
  for ever; a film that could not be started left the state of the one before.
- The player's own volume and mute did nothing on web pages since 0.8.33: the
  message card had taken the name of the volume's command.
- `Job` (`job.rs`): "fetch all" for artist pictures and for video details are
  one job now. It stops after five failures in a row without an answer from
  the network, rather than trying a whole library without a connection.
- Downloads: 30 s for an answer (120 s only for the TV guide, whose file is
  large), and a refusal (403, 410) is told from a missing connection.
- Files of recordings: no characters that a FAT, exFAT or NTFS disk refuses.

*On the TV*

- *What goes on beside an open view* is one rule for the guides, teletext and
  the information pages (`Meaning::beside`): play and pause, the skip keys,
  record, volume and power, assigned to a key or not. There were two, from 0.7.18
  and 0.8.40.
- *Record* does the same everywhere: a planned recording is cancelled at the
  first press, a running one ends at the second within 8 seconds, also in
  live TV, where the first press ended it. Two quick presses planned two.
- The guide key closes the illustrated guide, too. It opened the list, which
  starts live TV and so ended a film behind the guide.
- Teletext: Back removes a digit typed before it closes the page, half a
  number is given up after 10 s, and the key that opened it closes it.

*Lights*: removing a room keeps the routines of the others; routines that fade
across midnight or a change of the clocks; "try it" gives the lights back as
they were.

*Interfaces*

- `PUT /info` stores all of a request or nothing.
- Pairing says why no app can connect when the network interface has no
  address, and which one has: with the default `interface = "eth0"` on a
  wireless network it showed a code that no app could use.
- `prmpctl`: `--force` is named wherever another source is on the TV; an
  expired pairing code and a job that stopped are errors (exit status 1).
- Addresses in the log and in messages come without their query, user and
  password (`net::short_url`): some carry an access key.

*App*: "Today" was shown for yesterday in the guide; a recording planned from
the details in the illustrated guide got the shortened description.

*Tests* for all of this, 594 in the player. The radio by hand: a station that
breaks off every 8 seconds, and one whose server goes away for half a minute.

## 0.8.58 Audit before 1.0.0, second part: one way instead of several

The player's code had few copies, but the same kind of thing was often done in
a different way for each source: films came first (0.2), then channels,
recordings, online videos, radio and web pages. This version gives each of
these things one place. Most of it is not visible; what is, is marked with *.

*What plays*

- *Starting* (`player_start.rs`). `Starting` holds what the app shows while
  something is on its way. `take_over` ends what played before, switches
  the TV on and hands over the screen or the loudspeakers; six functions had
  their own order of these steps. `follow_on` starts the next of a list or the
  same channel again.
  * The next video of a list shows "opening", and one that cannot be
    played is skipped with a message. A channel that cannot be reached is tried
    again until something else is chosen.
- *What is on* is one question with one answer, `OnNow` (web, video, radio or
  music). Eleven places asked the four sources one after the other, not all in
  the same order.
  * *Info* on the remote shows what is on for films, radio and music too.
- *Following an mpv run* (`attend`) and "watched to the end" (`State::watched`)
  are shared by the radio and all kinds of videos.

*On the TV*

- *One view at a time* (`Layer` in `player_layer.rs`): the guide as a list,
  the illustrated guide, teletext or an information page. Each used to close
  the others by hand, and each forgot one.
  * Cards (volume, channel, recording) appear above the guide list rather
    than behind it.
  * The guide key without a channel opens the illustrated guide. It started
    live TV to show the list over it.
- *Both guides* use the same functions for what they say about a programme
  (`guide_common.rs`), the same words and the same colours for the keys.
  * The red key's word follows the state: "record", "do not record", "stop
    recording". The details of the illustrated guide follow 20:15 and
    the day keys, as the list's do.
- Keys that a view does not use are looked up in one table; keys that cannot
  do their work say so on the TV.

*Below*

- *Parts that are switched off* (`parts.rs`): one list, one message, one error
  code each. `radio_off` and `web_off` are now `no_radio` and `no_web`, like the
  others.
- *Databases* (`db.rs`): opened, set up and brought up to date in one place.
  tv.db and recordings.db now carry a version; earlier ones had none and get it
  at the first start.
- *The internet* (`net.rs`): one client with prmp's name, time limits, a
  largest size and rules for redirects. The Mediathek search and teletext from
  the web had their own.
  * Teletext pages for the football results are no longer read after a
    redirect: some stations send a missing page to their start page, whose
    numbers could be taken for results.
- Times, lengths, shortening of texts and checking of addresses: one function
  each (`clock.rs`, `util.rs`) in place of two to nine.
- Code that nothing used any more is gone.

*Decided against* for now: one way to match the names of channels between the
list, the guides and teletext (each source spells them differently, and each
of the three rules was made for faults seen in practice), and drawing the
guide list with the same means as the illustrated one (mpv's subtitles
cost the Pi less while a video plays).

*Tests*: 605 in the player. By hand, with real sound and pictures: all pairs of
music, film, channel, radio and online list; stopping between two videos; a
broken one in a list; mpv killed while a channel plays; every view with every
other.

## 0.8.59 Audit before 1.0.0, third part: one language for the interfaces

*Observed* (reading the interface, prmpctl, the configuration and the app
side by side): each part had grown its own habits over the versions.

- The same thing had several names: `/library`, `/covers`, `/lyrics` and
  `/playlists` for the music library beside `/videos` and `/tv`; favourite
  stations were `radio/stations`; `video/select`, `queue/move`,
  `radio/stop` and `tv/teletext/show` were each a command of its own kind.
  Underscores and hyphens were mixed in paths, `to`, `to_index` and
  `position` in bodies, `no`/`yes` and `off`/`on` in values.
- prmpctl had its own set of routes on the admin socket (`/admin/…`), with
  other answers than the app's.
- `server.capabilities` had some 50 names, most of them saying "newer than
  0.6.9" and not "switched on". The app asked for them in more than 50
  places, each spelled out by hand.
- Unknown fields in a request were ignored, so a misspelt option looked
  as if it had worked.
- prmpctl said some things twice (`radio stop`, `video picture`), some in
  the singular and some in the plural, and printed raw JSON as its status.
- `[cec] on_tv_standby` was the only setting whose name in the file was
  not the name in the app and the interface.

*Decided*: before 1.0.0 is the time to change this at once, for the
interface, prmpctl and the app together. App and player of different
versions did work together until now; keeping that would have meant to
carry the old names on beside the new ones. Instead each says plainly
that the other needs an update.

*Changed*:

- **Interface version 2** (`/api/v2`; `docs/API.md`). `prmpd/src/api/` has
  one file per part, and one set of routes for the network and the admin
  socket: the socket's caller is an administrator without a token. Only
  `GET`/`POST /pairing` is on the socket alone. Paths are plural nouns
  with hyphens; a part's things are under its name (`/music/albums`,
  `/music/playlists`, `/radio/favorites`); `PUT` sets, `POST` does,
  `DELETE` removes; moving is always `…/move {to}`. What changes playback
  answers the status. A field nobody knows is a 400 that names it; an
  unknown address is a 404 in JSON.
- What lies over the picture is one thing, `player/overlay` (`PUT` with
  `kind`: `guide`, `guide_page`, `teletext`, `info_page`; `DELETE`), and
  one field of the status with the place in it, where before were
  `POST …/show`, `…/hide` and `shown` in three places.
- `server.capabilities` lists 14 parts, by what is switched on: `music`,
  `videos`, `video_output`, `tv`, `teletext`, `recordings`,
  `online_video`, `mediathek`, `radio`, `web`, `info_pages`, `lights`,
  `keys`, `downloads`. In the app they are the enum `Part`; the tabs, the
  shortcuts and the settings name the part they need.
- `PUT /tv/guide` is gone: apps before 0.6.14 sent the guide themselves.
- **The other version**: `/api/v1` answers 410 `old_app` with a sentence
  the old app shows; the new app says that the player needs an update when
  it finds no `/api/v2` there, and keeps trying, so that it goes on by
  itself once the player was updated.
- **prmpctl** has a command per part, in the plural, that lists what there
  is when nothing else is said (`videos`, `live-tv`, `recordings`,
  `playlists`, `devices`, `keys`, …); the singular works as well. Settings
  that belong to the player are in one place, `prmpctl settings`, those of
  the playing video in `videos view`. `status` can be read, and has
  `--json` for scripts.
- **Configuration format 31**: `[cec] on_tv_standby` is `tv_standby`, as
  everywhere else. The migration also renames prmpctl's commands in the
  file's comments. An empty text ("") means "not set" for every setting
  that can be left out; port 0 is refused.

*Checked*: a test compares all routes with `docs/API.md`, and prmpctl's
own test runs every command's definition. The app's client ran against a
real player (`LiveServerTest`), as did prmpctl's commands.

## 0.8.60 Audit before 1.0.0, fourth part: one way to operate the app

*Observed* (reading every screen beside the others, then drawing all of
them): each screen had been written when its part came, and had its own
version of the same things.

- Every screen loaded in its own way: some turned a failed request into
  an empty list, some kept the circle for ever, few offered a second try.
- Errors were the player's English sentence in some places, a text of the
  app in others, an exception's name in a few.
- "Add" was a round button, a button in the content, a row or a menu
  entry. Removing asked in some lists, had "Undo" in others, neither in
  the rest. What a long press did differed from the ⋮ beside it.
- Seven lists that can be sorted by hand each kept their own copy of the
  order. When the player refused a move, some went on showing it; quick
  edits of an online playlist ended in a version conflict.
- The chosen one of several chips was told by its colour alone.
- On a phone with many tabs, the navigation bar cut the names of the tabs.

*Decided*: ten rules in `docs/STYLE.md`, "How the app is
operated", and one part in the code for each of them. A screen says what
it shows, not how it loads, asks, sorts or reports.

*Changed*:

- **Data**: `Loader` and `Loaded` hold what is loaded, whether it is
  loading and why it failed; `Lookup` the same for a search; `Pager` for
  long lists; `EditableList` a list others change too: a change shows at
  once, and is taken back when the player refuses it.
  `PlayerRepository.why` turns every error into a text of the app, by the
  error's code.
- **Components**: `LoadBox` and `KeptBox`, `EmptyText`, `AddMenu`,
  `MoreMenu` and `MenuItem`, `ConfirmDialog`, `NameDialog`,
  `AddressDialog`, `SwitchSetting` and `ChoiceSetting`, `ChoiceChip`,
  `LiveSlider`, `TabPages`, `rememberLeaving`, `Sending`. The lights'
  ten screens share `LightsPage`.
- **What one notices**: **+** and **⋮** are in the same places
  everywhere; a long press opens the menu of the row; "Try again" after a
  failure; removing a single entry can be undone, and what was made by
  hand is asked about; the menu moves an entry to the top or the end.
  Chosen chips have a tick. The tabs are in one order: favourites,
  playlists, search, history.
- **Recordings**: a tap plays, the menu has the rest, ending one asks with
  the same words everywhere. The player lists what runs or is planned
  first, in the order it comes.
- **Channels**: the editor has search and **+**; importing a list is a
  dialog of it.
- **Films**: the picture shows the share seen. The player keeps a video's
  length with the place in it (`video_state.resume_length_ms`, a new
  column that is added by itself).
- **Lights**: a routine asks before it is left with changes. The player
  tells all devices when one of them switches a light (`lights::changed`,
  at most twice a second), so that the others need not wait for their next
  look.
- **Navigation bar**: the names of the tabs are measured; where one does
  not fit, all are left out, and the icons carry them for TalkBack. The
  mark of the chosen tab is then no wider than a tab.
- **Texts**: one word for one thing (`docs/STYLE.md`).

*Found while drawing*: the lists of albums and artists opened at their
end when the first page came while the empty list was on the screen (the
row "loading" kept its place as the first one visible). It now has a name
of its own.

*Checked*: every screen was drawn on a phone and on a wide window with a
real player behind it, and the app's client ran against that player
(`LiveServerTest`).

*Not done*: rooms and scenes cannot be sorted by hand; that needs an order
kept by the player.

## 0.8.61 Audit before 1.0.0, fifth part: the documents, and what writing them found

*Observed*: DESIGN.md had grown to 7,000 lines. It was written version by
version, so finding out how something works now meant reading several
sections in the order they were written and working out what still held.
Comments in the code pointed into it by section and version. The
installation guide had parts in the order they had been added.

*Decided*: two documents instead of one. DESIGN.md says how prmp works now,
in the present tense, one section per part; HISTORY.md (this file) keeps the
records word for word. Nothing was thrown away. The format of the notes
about videos has a document of its own, `METADATA.md`, which the package
installs. A comment in the code explains the code as it is; versions are
named only where data of an older format are read.

Writing the new DESIGN.md meant reading each part's code against what had
been written about it. Where the two differed, one of them was wrong:

*Faults in the player*

- `tv_standby = "rewake"` never worked for a TV that prmpd itself had
  switched on: the time since when the TV is on was noted only when the TV
  said so by itself. It is now noted when prmpd sees it on, too, and
  forgotten at every standby.
- The guide in the cable signal was read from at most 24 frequencies. The
  channels on the others had no programme, and nothing said so. The limit
  is now 102, more than a cable network has, with a warning in the log.
- yt-dlp's "Sign in to confirm your age" was taken for YouTube's bot check,
  and stopped a playlist at such a video. It now only skips that video.
- The search for black bars counted its looks while the video was paused,
  and could give up before it had seen the picture.
- mpv still got options for its own position bar, which prmpd's card has
  replaced since 0.8.21.
- A page that starts by itself logged "no stream found" at every look, with
  a text that fitted other pages.
- Two devices that changed a playlist at the same moment without naming the
  version they had seen could lose one of the two changes. Reading and
  writing are now one transaction.

*Lights*

- The setting "Zigbee group" for the music had had no effect since 0.6.10:
  the music goes to each light by itself, as broadcasts were too slow. The
  setting is gone, and the sync and rate tests send the way the music does
  (they used the group, and so measured something else).
- A group that was made a room kept its lights in their old rooms too. A
  light is now in one room at most, however the room came about.
- A new group with a light that does not exist was made all the same, empty,
  and then reported as failed. Its lights are now looked at first.
- With Zigbee2MQTT, dimmer buttons named `brightness_step_up` and the like
  did nothing. They now have the same names as with prmpd's own coordinator.

*prmpctl*: `prmpctl status | head -3` ended with Rust's report of a panic. It
now ends quietly.

*Smart shuffle*: the catalogue gave a reissue the year the music first came
out, the listening history the year of the reissue, so the taste for a decade
was learnt for the wrong one. The player now says a track's `original_date`,
which the library already held, and the history counts by it.

*Removed*: comments and settings about things that no longer exist, and
sentences in the help that described an earlier version (Apple Lossless in
music files; the connection for teletext; who may open the player's own
addresses as web pages; signing in for videos with an age limit).

*Checked*: §10 of DESIGN.md maps every part to its code, its help page and
its section of the installation guide; the links between the documents and
the section numbers in comments were checked by a script, and every `prmpctl`
command that a document, a help page or a message names was looked up in
`prmpctl` itself.

## 1.0.0 The first complete release

The five parts of the audit (0.8.57 to 0.8.61) are released together under
this number. It adds no function.

*Decided* on what the audit had left open:

- The guide key opens the illustrated guide when no channel plays, instead of
  starting live TV.
- Ending a recording with the record key takes a second press, for now. If that
  is in the way after a press by mistake, it may be taken back (DESIGN §11).
- When the names of the tabs do not fit on a phone, the bar shows icons only.
  There is no "More" tab.
- Music and radio leave the screen completely black: the volume is not shown
  there.

*Added*: a note in the installation guide on TVs that cut off the picture's
edge. That is a setting of the TV, so prmp has no margin of its own.

## 1.0.1 A TV switched off stays off

*Observed* with 0.8.55: a TV switched off with its own remote during live TV
came back on after a few seconds, and the channel with it. With a made-up TV
in place of the kernel's CEC device, the player did this in two ways, 1.0.0
included:

- `tv_standby = "rewake"` was applied to live TV, radio and web pages, too,
  though the help says that they always stop. After 200 minutes with no key
  that reached the player, a TV switched off on purpose was taken for one that
  went to standby by itself: 5 s later it was woken, and the channel started.
- Anything that a TV only says when it is on counted as its coming on. It may
  say such things while it shuts down (it selects the player's input again when
  the player registers anew) or in standby (it asks which device is shown).
  Live TV then started, which switched the TV on.

*Changed*:

- Waking the TV again is for a film, a recording or music that plays. Live TV,
  radio and web pages stop, whatever the setting. A film that was paused stays
  paused; before, it was woken for, and went on.
- Before the TV's coming on starts anything, the TV is asked whether it is on.
  For 8 s after it went off, nothing is done on its word; then it is asked. A
  TV switched off and on again within that time gets its channel back after it.
- If the TV goes off while a channel is being opened, the player waits for it
  and then stops it; it went on playing before. A number just typed and a step
  to the next channel that still waits are dropped, as they could wake the TV.
- The log says what was decided, and why (INSTALL, "CEC: switching the TV on,
  the TV remote").

*Which it was*: the second way, by the log of that moment.

## 1.0.2 YouTube videos that take their time

*Observed*: the first YouTube video of an evening did not play ("no audio or
video data played"), and the next of the list did. The log gave no reason.

*Likely cause*: YouTube sends a video only once the time of the advertisement
before it has passed, and answers 403 until then. yt-dlp gives the time
(`available_at`) and waits for it when it downloads. mpv's yt-dlp hook does so
since 0.42, but prmp's mpv for the Raspberry Pi is 0.40. With a made-up yt-dlp
and a server that refuses for 5 s, mpv with the hook of 0.40 fails with the same
words, and with that of 0.42 plays.

*Why the log said nothing*: since 0.39, mpv writes its errors to stdout, no
longer to stderr. prmpd read stderr only, so none of mpv's messages reached the
log or the app with these versions, for films, channels and the radio alike.
The tests here ran with 0.37.

*Changed*:

- `prmp_wait.lua` waits after mpv's hook, which leaves yt-dlp's answer in the
  property `user-data/mpv/ytdl/json-subprocess-result`. This way it also works
  when the hook asks yt-dlp itself, and does nothing when a newer hook has
  waited. Doing it in prmpd would have held the lock that all starts share.
- An online video refused with 403, or with a server's error (5xx), is started
  once more before the list goes on.
- mpv's messages are read from both outputs. "No audio or video data played"
  now comes with the reason before it.
- Web addresses with more than 80 characters of parameters are shortened in
  mpv's messages.
- After an update, the log and `prmpctl status` say that the version before
  still runs. It had looked as if the new one gave a wrong version number.

*Not known*: whether the advertisement was the cause that evening. YouTube
cannot be reached from where this was built.

## 1.0.3 mpv 0.42, and Alpine edge only

*Why*: prmp-mpv-rpi was still at mpv 0.40, as at its beginning. mpv 0.42 waits
by itself until YouTube sends a video. It needs libplacebo 7.387, which Alpine
edge has and 3.23 has not, and nobody needed prmp for 3.23.

*Changed*:

- prmp-mpv-rpi is mpv 0.42.0, with the same FFmpeg (7.1.6 with the Raspberry
  Pi's patch). The patch for HDR passthrough is adapted: mpv now keeps a colour
  space for each frame it draws, so the patch puts the video's own there.
- Two of mpv's new ways are left out, as they cannot be tried without the
  hardware: decoding in hardware with four threads (each takes the memory of one
  more picture from what the decoder and the display share) and its new network
  code with libcurl (it would also make FFmpeg 7.1 check certificates, which has
  no list of authorities).
- mpv's hook now offers each format of an online video as a track of its own.
  prmpd switches that off (`ytdl_hook-all_formats`), or the app would list them
  all under sound.
- 1.0.2's script `prmp_wait.lua` is gone, and so is what served mpv before 0.38:
  cropping black bars with a filter, and "on" in place of "auto" for
  deinterlacing. What stays of 1.0.2 does not depend on mpv's version: the second
  try, the messages from both outputs, the short addresses, the word about a
  restart.
- A stop during that wait took 3 s, in 1.0.2 too: mpv does not quit while its
  hook waits, and prmpd gave it that time. Now it is ended after 0.2 s, as it has
  nothing open yet.
- prmpd logs mpv's version and warns if it is older than 0.42, as prmp-mpv-rpi
  is updated apart from prmp.
- Both packages are built on Alpine edge only, and prmp's build runs the tests
  with edge's mpv and ffmpeg. Until now CI had mpv 0.37 and prmp's package was
  built on 3.23, so neither the lost messages (1.0.2) nor ffmpeg's changed options
  (0.8.49) showed there. The release's file is now named
  `prmp-mpv-rpi-alpine-aarch64.apk`.

*Not tried*: HDR passthrough and decoding in hardware with this mpv, which need
the Pi and a TV.

## 1.0.4 Until an online video starts

*Why*: from the tap on a YouTube video to its picture it can take several seconds:
yt-dlp asks the site, and the site sends the video only after the time an ad
would take. The app showed a small circle in the row, the TV nothing. So people
tapped again, or on other videos. Each tap waited for its turn and then started,
one video after the other, and each asked YouTube, which can end in its limit.

*Changed*:

- The TV shows a card with the title, "Starting – one moment", and the seconds
  left as soon as they are known: first on the black screen, then in mpv.
- The app shows what is being started in its bar, with a circle, the seconds
  left and a stop button, and marks the row. Until now the bar showed nothing, or
  what had played before; and once mpv ran, the row said "Playing now · 0:00".
- A tap on the same video says that it is on its way. A tap on something else
  asks: "Keep waiting" or "Play the other one". The question closes by itself once
  the video plays or has failed. It is asked for films, recordings and online
  videos, not for channels.
- In the player, what was asked for last counts. A start that is passed by a
  newer one, or stopped, gives up while it still waits for its turn, the TV or
  yt-dlp. Before, a stop during the look-up took effect only after it.
- Next and previous during a look-up go on from the video being started, and
  only the one they end at is looked up.
- Play/pause during the start is ignored: it would have paused a video before
  its first picture.
- `prmpctl status` says that a video is being started and in how many seconds.
- Forced subtitles could be missing at the start of a film: mpv can say that it
  plays just before it says which sound it chose, and prmpd then knew no
  language to choose them by. It now waits for the sound, at most a second.

*Considered*: a card that covers the whole app, with "Cancel" alone. It would
stop every tap, but also what does no harm meanwhile, such as the volume, the
lights or looking for the next video.

*Not tried*: the card on the Pi's own black screen, before mpv takes over. It is
drawn like a typed channel number, which works there.

## 1.0.5 The cookie file for YouTube

*Why*: a cookie file from a signed-in browser gets past YouTube's question
whether the player is a bot, but it stopped working again and again, and then the
app only repeated that question. YouTube replaces the cookies while one of its
pages is open in the browser; those in a file exported before no longer count.
INSTALL did not say so. prmpd also signed in for every search and every video,
which is what gets an account blocked, although most of the time no sign-in is
needed.

*Changed*:

- INSTALL and the app's help say how to export the file so that it lasts: from
  a private window that is then closed without signing out, as yt-dlp's own
  guide advises.
- The app says when YouTube no longer accepts the file (`cookies_expired`), in
  its own language, as for the bot check without a file (`bot_check`). prmpd ran
  yt-dlp with `--no-warnings`, which left out its warning that the cookies are no
  longer valid; signed in, it now reads the warnings.
- prmpd asks as a guest first, and signed in only if yt-dlp's error says that this
  may help. After the bot check it signs in at once for three hours.
- With a cookie file, yt-dlp is asked before every start, also for a video played
  before. Until now mpv's hook asked for these, always signed in.
- When YouTube wants a sign-in that prmpd does not have, mpv is not started. It
  would have asked the same once more, and the message came later.
- prmpctl sends a request in one go. prmpd may answer and close before it has
  read a body it does not need, and prmpctl then reported "Connection reset by
  peer" or "Broken pipe" although the command had worked.

*Considered*:

- Reading the cookies from the player's own browser (the Web tab), where
  YouTube could go on replacing them: yt-dlp can read that browser's profile, but
  Google refuses the sign-in there ("This browser may not be secure"), probably
  because pages can see that prmpd controls it. Hiding that would mean getting
  around Google's check.
- A browser started by hand with a profile of its own, or a job that opens
  YouTube now and then to have the cookies replaced and exports them. It is
  worth the effort only if the file from a private window does not last.

*Not tried*: real YouTube, which cannot be reached from where this was built. A
made-up site asked the questions, with yt-dlp's own words.

## 1.0.6 How long it rains

*Why*: the weather page said when rain starts ("Rain from 16:10") or stops
("Rain until 16:45"), each up to the next change in the radar's pictures. It did
not say how long a coming rain lasts, and a break of five minutes counted as its
end.

*Changed*:

- The line names start and end: "Rain from 16:10 to 16:45", "Rain until 16:45,
  then dry", and the next rain if the radar sees one: "Rain until 16:20, again from
  17:05".
- The end is where it stays dry for at least 30 minutes. Shorter breaks are part of
  the rain.
- Rain that goes on beyond the radar's two hours ends by the hourly forecast, in the
  words "until about 19:00". Before, the line said "Rain goes on".
- What the radar shows for now is its latest picture. For up to two minutes after a
  new one the picture before still counted.
- Lines of text that are made a little smaller to fit are no longer cut at the last
  letters all the same.

*Considered*:

- A small graph of the rain's strength for the two hours: more to look at, but the
  question from the sofa is whether to go now or later, and a time answers that.
- The duration ("35 minutes of rain"): one would have to add it to the clock.
- The hourly forecast alone where there is no radar: hours are too coarse for "from"
  and "to", and the graph shows them already.

*Not tried*: on a TV. The words and times were checked with the radar pictures and
forecasts of twelve German places on a rainy day.

## 1.1.0 Photos

*Why*: a collection of photos on the player's computer was asked for as another
part: folders of pictures, albums with an order of their own, managed in the app,
and new photos coming from the phone. It is a prototype of the whole chain, as no
single link of it can be judged without the others.

*Changed*:

- A part **Photos** (`[photos]`, off by default): library, albums, slideshows on the
  TV, a tab in the app, uploads from the phone, `prmpctl photos`. How it works is in
  DESIGN 8.21, the album files in PHOTO-ALBUMS.md.
- A new crate, `prmp-photos`.
- The black screen can mix two pictures, for passing from one photo to the next.
- `prmpctl rescan` scans the photos too.
- The configuration format is 32: the section `[photos]` is new.

*Considered*:

- **An album file in the photo's folder** (with the order, captions and crops of what
  is beside it): the first idea. It would have made prmpd write into the library, tied
  each photo to one album, and shown an album as broken whenever another program
  tidied up the folder. A list of photos kept elsewhere has none of that, and an album
  is then the same kind of thing as a music playlist.
- **Rotating and cropping the files themselves**: a JPEG loses a little each time, the
  original is gone, and a photo in two albums would change in both.
- **Notes beside each photo** (XMP sidecars), which some programs share: they describe
  a photo, not an album, and each program reads other parts of them.
- **Albums in the database**: easier to change, but no other program could read them,
  and they would be lost with it. TOML can be read and mended by hand, as the notes
  about videos are.
- **libheif for HEIC**: another library with a parser in C++. The container is simple
  enough to read in Rust, and the pictures in it are HEVC, which ffmpeg decodes.
- **Photos in the information pages' way** (a layout of 1920×1080, over a video too):
  a 4K TV would show a quarter of the points it has.
- **mpv for the slideshow**: it can show pictures, but not fade between them without a
  pause, and it would end the music.
- **Syncthing for the phone**: works, and still can be used, as the library is just a
  folder. But it is one more program to set up on both sides, and it keeps folders
  alike, so what is deleted on the phone goes on the player too unless one takes care.
  An upload by the app needs nothing but the pairing.

*Measured*, on a PC: 29 made-up photos scanned in 2 ms; a HEIC of 12 megapixels in tiles
read, turned and scaled to 2160 lines in 1.5 s. In a slideshow that time does not show,
as the next photo is read while one is on the TV.

*Not tried*: a real TV; how smoothly photos pass into each other on the Pi in 4K; HEIC
files from real phones (10 bits, HDR); the upload in the background on a real phone.
Shown and operated were made-up photos in a virtual machine with a screen and a remote
control, before and after a TV channel.

## 1.1.1 Sound that comes back, larger buttons for the slideshow

*Why*: live TV started after an album was silent, and nothing in the app or on the
remote brought the sound back. And the slideshow's buttons were small and close
together, hard to hit for someone who looks at the TV.

*Changed*:

- What made the TV silent is not certain; nothing in a slideshow touches the volume.
  Two faults were found that both look like this, and both are gone:
  - **mpv without a sound device.** If mpv cannot open the device when it starts, it
    lets go of the sound track and plays on, silent until its end; louder and mute then
    do nothing. That can happen when the HDMI link is not up again at that moment, as
    after a change of the display mode, which a slideshow makes likelier. prmpd now
    notices, and chooses the track again until the device opens.
  - **The player's own volume under the TV's.** With HDMI-CEC the player has a volume
    of its own, which the phone's volume keys can be set to change. Muted there, the
    TV's volume could not make it heard, and the app did not show it. Louder and mute
    now end that first, and the app's mute button shows it.
- The log says for every video where the sound goes ("sound: alsa, …" or "sound: none").
- The buttons of the slideshow in the app: previous, pause and next are three large
  areas, 20 dp apart, over the whole width. Shuffle and close are away from them. On a
  phone on its side the photo is beside the buttons.

*Considered*:

- `ao-reload` for the lost sound: mpv has already dropped the track by then, and the
  command does nothing.
- A swipe over the photo for the next one: cannot be seen, and is not needed with
  buttons of this size.

*Not tried*: the case itself on a TV. A test starts the real mpv with a sound device
that does not exist and gives it one later.

## 1.2.0 prmp Photos for the desktop

*Why*: albums are put together more comfortably at a computer, and a camera's photos
come on a memory card that is put into one. The desktop is KDE's Plasma.

*Changed*:

- **prmp Photos**, a program for Arch Linux and CachyOS (`desktop/`): albums, folders,
  photos in no album, order, turning, cropping, captions, slideshows on the TV. It is
  paired like a phone and works over the network. DESIGN §8.22, use: DESKTOP.md.
- **Copying from a card**: from Plasma's *Disks & Devices*, Dolphin or the program. It
  leaves out what the library has, and can put the new photos into an album.
- **The player** answers which files it knows by size and beginning
  (`POST /photos/uploads/known`); before, only by the hash of the whole file, for which
  a card must be read completely. The fingerprints of uploads are remembered (a new
  column in `state.db`; those of older uploads are unknown, and such a photo is found
  in the library's index instead).
- An upload may name its folder (`folder`, with `monthly` one for each month in it),
  bring back a photo that was deleted (`again`), and be a raw file or a film that
  belongs to photos. A photo that is in the library already is not stored a second
  time, however it got there.
- Adding photos to an album can leave out those it has (`unique`). Folders say how many
  folders are in them.
- **Uploading many photos is quicker**: after each one the player read its whole index
  again and sorted it, which took longer the more photos there were (20 ms with 2,500,
  in a debug build). The new photo is now put into its place.
- A photo that arrives while the library is scanned is no longer missing from the list
  until the next scan.
- `prmpctl pair` also prints the pairing link, to be pasted where nothing can scan it.
- Releases hold the desktop program's package, and pacman's index for it.

*Measured* with a virtual Plasma-like desktop and a player on the same machine: a card
with 2,500 photos is read and compared in about 2 s; small photos are copied at 63 a
second, three at a time, against 16 one after the other with the player as it was. Of
each photo's 60 ms there, 40 were spent waiting, probably for the network's
acknowledgements. (Real photos are a hundred times larger; there the network decides.)

*Considered*:

- GTK: a first draft was in it. Plasma's own toolkit fits its desktop better, and only
  KDE's libraries reach *Disks & Devices* and Dolphin.
- Kirigami (QML) instead of widgets: good for touch; a list of thousands of tiles with
  dragging, selecting and shortcuts is what widgets do well.
- Copying onto a network share: needs one to be set up, bypasses the comparison, and
  leaves a half-written file when it breaks off.
- Deleting the photos from the card after copying: cameras do that better, by
  formatting. The program never writes to a card.
- Flatpak and AppImage: they cannot put entries into Plasma and Dolphin.

The package was built, installed from the made repository and used in a clean Arch
system: it brings no GNOME library along, and shows HEIC previews with the two optional
packages.

*Not tried*: a real card reader and Plasma's window itself (the devices were made-up
ones of KDE's Solid; what the entry starts was started by hand).

## 1.2.1 A soundbar that sleeps, and no stop after a channel has come

*Why*: more was known about live TV that stayed silent after an album (1.1.1). mpv had
reported no trouble with the sound, no change of the display mode was involved, louder
and mute did nothing, and the TV switched off and on helped: a soundbar in standby
fits all of it. And a channel, once there, sometimes stood still for a second before it
went on. It had been taken for the TV finding its soundbar.

*Changed*:

- prmpd notes whether the soundbar plays when nothing is heard any more, and asks it to
  come back when sound starts again (DESIGN §8.15). The log says what it found, also
  when the soundbar was on: if a channel is silent again, that settles the cause.
- The log says when the soundbar takes over the TV's sound and when it lets go of it.
- A channel from a tuner plays through short gaps. mpv stopped at the first gap of more
  than half a second and then collected data for a full second. Measured with a made-up
  tuner over RTSP: a gap of 0.5 s stopped the picture for 1.0 to 1.2 s before and not at
  all now, one of 0.9 s for 1.0 s before and for 0.2 to 0.4 s now. The picture comes as
  early as before.
- The log names every stop of a channel that can be seen, with its length and how long
  after the start it was.
- The usual messages of joining a broadcast ("non-existing PPS", "no frame!", streams of
  type 0x0005 and 0x000b) are no longer in the log, only in the debug log. If no picture
  comes at all, the log says that data came and could not be used.

*Considered*:

- Collecting a second before the start (`--cache-pause-initial`): no stop either, but
  every change of channel would take 0.5 to 1.5 s longer.
- Keeping the soundbar awake with silence: many take digital silence for no signal, and
  a soundbar that sleeps while photos are shown saves power.
- Always asking the soundbar to play when something starts: it would switch on for
  someone who listens through the TV's own speakers.

*Not tried*: a real soundbar. The test is a made-up TV and soundbar behind the kernel's
CEC interface: one that sleeps, one that ignores the first request, one that stays on.

## 1.3.0 A photo library on everyone's own computer

*Why*: with 1.2 all photos were on the player. The folder for uploads grew without
end, and nobody sorted it; and the photos could not be looked at or arranged away from
home, where most of them are taken. Several people live with one player, each with a
laptop, some with cameras. What was wanted: a library on each laptop, copying from a
card without thinking, slideshows on the TV whether the laptop is on or not, and
everything but the TV also on a trip.

*Changed*:

- **prmp Photos has a library of one's own**: an ordinary folder on the computer, set up
  by an assistant when the program starts for the first time. Copying from a card,
  folders, albums and slideshows work without the player. DESIGN §8.22, use:
  DESKTOP.md.
- **`prmp-photosd`**, a service that comes with it, looks after that folder and keeps
  its copy on the player: DESIGN §8.23. It is the player's own code for photos, moved
  into the crate `prmp-serve`, with the same interface.
- **The player takes copies of libraries** (`[photos] libraries`, configuration format
  33) and reads the albums in them. What is deleted stays in a trash for 30 days.
- **Folders in prmp Photos**: new, rename, move by dragging, to the trash, with undo.
- **Folders can stay on the computer only.** The assistant asks which, before the first
  photo is copied; later it is in a folder's menu.
- **A slideshow on the computer**, in full screen.
- **The way of the photos is explained**: in the assistant, in the program's menu (F1),
  in the app on a page of its own (menu of the Photos tab) and in its help. The status
  bar of prmp Photos always says how the copy is doing.
- **In the app**, albums are grouped by whose they are; those from somebody's library
  can be looked at and shown there, not changed.

*Considered*:

- Each laptop as it is, with the TV fetching from it: no slideshow while it sleeps.
- One library for all on the player, laptops with copies: nothing can be arranged on a
  trip without changes from two sides, and those have to be reconciled.
- Syncthing or rsync for the copy: a second thing to set up on every machine, which
  knows nothing of albums, of photos needed first, of a disk that is not plugged in, nor
  of who may see what.
- A share (NFS, SMB) for the laptops: the player would have to serve files as well, and
  the photos would not be there on a trip.
- Albums with photos of several people that follow into each library: they stay the
  player's own albums, as they were. Everything else would have needed rules nobody
  could keep in mind.
- Moving and trashing files in the service: then the desktop's undo, trash and
  progress would not know of it.

*Tried* with a made-up desktop and a player on one machine: setting up, copying from a
card, moving, renaming and deleting folders, all of it seen in the copy; folders left
out in the assistant, of which nothing reached the player; the player away and back; a
folder of photos that had vanished (nothing was deleted, and "bring them back" brought
back every file with its date); a folder taken out of the copy.

The package was built and installed in a clean Arch system.

*Not tried*: a real collection with tens of thousands of photos, Wi-Fi, a laptop that
sleeps in the middle of copying, a real Plasma desktop.

## 1.3.1 The sidebar stays where it is

*Why*: in prmp Photos the sidebar, scrolled to its end, was back at its beginning a
moment later. And some German texts read as if the reader were addressed formally.

*Changed*:

- **The sidebar scrolls to the place that is shown only when another place is shown.**
  It did so whenever it was filled again: for every photo that arrived and every change
  of the copy's state, which is all the time while something is copied. The other
  lists were tried the same way, before and after photos arrived, and stay. While 900
  photos were copied, the bar of the old program jumped back, that of the new one stayed.
- **German texts**: no sentence begins with "Ihr…", or with "Sie" and a plural verb,
  where things are meant. STYLE.md has the rule.

## 1.4.0 Photos from phones, and tutorials

*Why*: photos from phones went into a folder of the player and stayed there. It grew
without end, and they were in nobody's library. On a trip they could not get to the
laptop at all but by cable. And with libraries, copies and phones, someone new needs
more than a page that explains the whole: they want to do one thing, now.

*Changed* (DESIGN §8.21, §8.23):

- **The folder for uploads is an inbox.** Each device in it belongs to one library; the
  app or prmp Photos says to which, and prmp Photos asks if nobody has. The laptop
  fetches the photos into the folders of their months. The player then moves its file to
  the place the photo has in the copy, so albums and the TV never miss it.
- **Straight from the phone to the laptop**, by a QR code: over TLS, with a key for the
  occasion, through a door that is open as long as the window is. The app needs no
  player for that and need not be paired. Tried with the app itself against the laptop's
  service: menu, question, comparing, sending, done; and with a stand-in phone for what
  goes wrong on the way.
- **Photos are recognised by size and beginning** (`POST /photos/uploads/known`) on both
  ways, so one that takes both comes once. The app asked with the hash of the whole file
  before, for which it read each photo; `/photos/uploads/wanted` stays for apps before.
- **New**, in prmp Photos: what came in the last 30 days, together what came together.
- **Tutorials** in prmp Photos (seven) and in the app (six), in English and German.
- The TLS server and the pieces of the system that prmpd and prmp-photosd share moved
  into `prmp-serve`.

*Considered*:

- **Fetching the photos from the phone** instead of the phone sending them: Android lets
  no app listen for long in the background, and at home the phone is there more often
  than the laptop is on. The player is on all the time.
- **The laptop as a player for the app to pair with**: the pairing would last, and with it
  a door open at all times. A code for each time is no more work.

*Tried and dropped*: the app's connection to the laptop first used the proxy that is set
for the internet, if there is one, and hung. The last report ("done") came only when the
app's screen was looked at; it is now sent before anything else.

*Not tried*: real phones, their hotspots and hotel networks; Plasma with ufw switched on
(the profile and the command were tried without it).

## 1.5.0 One's own albums, in the app too

*Why*: the third and last step of the way of the photos agreed in 1.3.0. The albums of a
library could be changed on its computer only. On the sofa one has the phone in hand, and
the computer is asleep.

*Changed* (DESIGN §8.23):

- **The app can make, change and delete albums of one's own library.** It has to know
  whose device it is. That is the choice there was already for uploads ("Into whose
  library"); it can also be made in one of the albums ("This is my library"), and does not
  need the uploads to be on. "My albums" are then the first in the tab, and a new album is
  one's own or for everyone.
- **The laptop takes the changes over** and then has them in its own files. If an album
  was changed on both sides since they last met, there are two afterwards.
- **An album of a library has only photos of that library.** The app offers one's own
  albums only for such photos.
- **Buttons for the slideshow on the computer**: previous, pause, next, random order and
  end, when the pointer moves. Until now only keys ended it, and the line that says so is
  gone after a few seconds.
- The interface: `changeable` with each album, `library` for a new one, `changed` and
  `yours` with the libraries, `/photos/libraries/{name}/albums`. An app or a laptop of 1.4
  goes on working: the app shows the albums as before, and what the laptop does not know
  is refused instead of overwritten.

*Considered*:

- **A list of the changes made in the app** (photo 3 goes to place 1), to be repeated on the
  laptop. Two such lists can be put together even if both sides changed the album, but the
  result can be one that nobody wanted, and each change needs a rule for every other. Two
  versions of a file and a person who looks at them need none.
- **The later one wins**: no question and no second album, but an evening's work can be
  gone without a word.
- **Albums that live on the player only**, with the laptop as a mere window to them: then
  they would not be there on a trip, nor in the backup of the library.
- **Asking each device for its owner's name at the first start**: most devices in a
  household never touch an album, and the question means nothing to someone who has just
  begun.

*Not tried*: with real phones, and with a laptop that was away for days.

## 1.6.0 Photos put right for good

*Why*: a photo that was taken sideways had to be turned in each album. It should be put
right once, in its file, on the computer it belongs to. It was also hard to drag a photo
to a place that was not in sight, as nothing seemed to scroll meanwhile.

*Changed* (DESIGN §8.24):

- **prmp Photos turns and crops photos in folders**: their files, once and for all. The copy
  on the player and the albums follow. What is lost by it is in the trash, and Undo brings
  everything back. The player and the app still change no photo.
- **Two settings**, for albums and for folders, on a page of their own. The second
  explains itself before it is used for the first time.
- **Photos and sidebar scroll while something is dragged** near their edge.
- **The settings have pages**: Library, Turning and Cropping, Slideshow, Player. The one
  long page had become too tall for small screens, and squeezed the list of devices.
- A tutorial about turning and cropping.
- The interface of the laptop's service: `/library/change` and `/library/undo`.

*Found on the way*, and put right:

- HEIC photos with 10 bits a colour, which some phones take, were not shown.
- JPEG files that store their colours one after the other, which is rare, were shown
  green. It was a fault of the library that reads them (zune-jpeg before 0.5.17).
- Replacing the only photo of a folder in the copy on the player failed at first, as its
  folder went with it, and worked only when the copy was compared again.
- prmp Photos could crash if a setting of the slideshow could not be saved: the answer came
  after the window was gone.

*Considered*:

- **Turning in every album at once** instead of the file. The file would stay as it is, but
  every other program would still show the photo sideways, and so would the folders.
- **Cropping a JPEG without encoding it anew**, as `jpegtran` does: only along the edges of
  its blocks, so the frame would jump by 8 or 16 pixels, and it needs another library.
  With the file's own tables and blocks nobody sees a difference, and the old file is in
  the trash.
- **Turning the pixels** of a JPEG instead of the note, for programs that do not heed it.
  Those that matter all do, and a camera writes the same note.
- **Keeping the old files in a folder of the library**: it would be one more thing to
  explain and to empty. The desktop has a trash for this.
- **Changing files from the app too**: then photos could change in two places, and the
  rule that each library has one owner is what keeps the copy simple.
- **One switch for both**: they mean different things. An album's turn can be taken back
  at any time, that of a file is seen everywhere.

*Tried* with the program, its service and a player running: JPEG, PNG, WebP and HEIC (8 and
10 bits, with tiles) turned and cropped, taken back, and followed on the player and in albums.
*Not tried*: files from many different phones and cameras, and the pictures some phones
hide in a photo (for HDR and depth), which a crop drops on purpose.

*Not done*: small pictures that were made of such green JPEG files stay green in the
cache until the file changes or the cache is emptied (`cache_dir/photos/`).

## 1.7.0 Photos for other programs

*Why*: a photo in prmp could be looked at, but not sent to somebody, unless one had its
file at hand. With the phone in one's hand, the album on the player is often the only
place where all photos are.

*Changed* (DESIGN §8.21, §8.22):

- **The app shares photos**, one or up to 100, from albums and folders, with any app that
  takes them. It copies one to the clipboard, and saves them on the device.
- **prmp Photos copies photos** (Ctrl+C), for folders, e-mails, documents and chats.
- From an album, photos leave as they are turned and cropped there, in full size.
- When several photos are chosen in the app, **Choose all** is in the menu (⋮) now, and
  sharing has its place in the bar. The help button makes room for the number meanwhile,
  which was cut off on narrow phones.
- The interface: `GET /photos/file`.

*Found on the way*, and put right: while an album was being arranged, the status bar of
prmp Photos could say for some seconds that some files could not be copied to the player.
The album had changed while it was sent. It is sent once more at once now.

*Considered*:

- **Android's Photo Picker or a document provider**, so that other apps find prmp's photos
  by themselves: much more to build, and the photos are there only at home.
- **Links to photos** on the player instead of files: they would work at home only, and
  open the player to people who are not paired with it.
- **Removing the place** from photos that are shared: Android's own gallery apps ask or
  leave it, too. A photo without it is of less use in the family, and a messenger removes
  it in most cases. The help says that it goes along.
- **HEIC as it is** when sharing: smaller, but websites and older devices do not show it.
  Saving on the device and copying on the computer keep the file.
- **Dragging photos out of prmp Photos** into other programs: they are sent as files of
  the program's own at the moment, to its albums and folders. Copy and paste does it.

*Tried* with a player, the service and the program running: photos of a folder, of an album
with turned ones, 200 at once, and from the player; read from the clipboard as files,
JPEG and PNG, on X11 and on Wayland (there also while another window was in front). *Not
tried*: with Plasma's own Wayland, and with other apps on a real phone.

## 1.8.0 Swiss television, and online videos without stops

*Why*: some YouTube videos played well for minutes and were then very choppy for a few
seconds, while the same videos were fine in a browser. The search of the Mediatheken
found hardly anything of Swiss television. And music that had been stopped came back to
Now playing once live TV ended, as though it were still there.

*The choppy seconds: what was found.* YouTube slows a connection down that asks for more
than 10 MiB at once; browsers ask in small pieces. yt-dlp tells mpv so, and mpv (0.42)
passes it on to FFmpeg as `request_size`, which FFmpeg has since 8.1. prmp-mpv-rpi is
built with FFmpeg 7.1.6, for the patches of the Pi's decoder, and that one ignores the
option. So mpv's reserve shrinks for minutes, and where the video needs more data than
come in, it stops, collects one second, goes on and stops again. Measured with a server
that behaves as YouTube's is described (8 Mbit/s of video, 40 s):

| | Requests | Stops | Time stopped |
|---|---|---|---|
| FFmpeg 7.1.6 | 1 | 5 | 7.3 s |
| the same, collecting 5 s at a stop | 1 | 1 | 6.9 s |
| FFmpeg 7.1.6 with the patch | 6 | 0 | — |

*Changed* (DESIGN §8.5, §8.12):

- **prmp-mpv-rpi** carries `ffmpeg-http-request-size.patch`, the option as FFmpeg 8.1 has
  it, written for 7.1.6. The pieces were compared with the whole file, with servers that
  refuse pieces, cut them short or send the request elsewhere.
- **A stop collects 4 s** (`--cache-pause-wait`, online videos only), unless `[mpv] args`
  say something else.
- **The log says when a video was not smooth** (`video/smooth.rs`): how long, what was
  dropped or waited for, how much of the video was held, and how busy, hot and fast the
  processor was. Those seconds are over before anyone can look.
- **Profile `software` without `--framedrop=decoder+vo`**: mpv's manual calls it "not
  recommended", as playback can become "unwatchably choppy". FFmpeg's VP9 decoder does
  not even know it. mpv's own default drops late pictures after decoding.
- **Default format by size first**: the old one took VP9 at 30 fps at any size before
  H.264, and YouTube has VP9 at 30 fps only up to 480p for videos at 60 fps. These, and
  videos whose 1080p exists in H.264 only, came in 480p.
- **Swiss television** in the search of the Mediatheken: Play SRF, RTS, RSI and RTR, from
  SRG's own interface. MediathekViewWeb has only its programmes that play everywhere.
- **Programmes that do not play where the player is** are found out and left out of the
  results, with their number above; a switch shows them, marked. An online video that is
  refused for that reason says so, and is not tried a second time.
- **Now playing** shows nothing once music was stopped, like a stopped film, and
  neither do the bar on the other screens and the notification. The queue keeps its
  place: **Play the queue** goes on with that track. Paused music stays, as it did.
- Configuration format 34: the two new defaults above replace the old ones, where they
  had not been changed; `[online_video] mediathek_srg`.

*Considered*:

- **FFmpeg 8 in prmp-mpv-rpi**: the Raspberry Pi's patches for its decoder are made for
  7.1. The option is a small change in one file.
- **yt-dlp fetching the video itself** and handing it to mpv: it asks in pieces, but jumps
  would not work.
- **A larger reserve in mpv**: a slowed connection empties that, too, only later.
- **The index's own note on countries**: there is none for most programmes, and
  broadcasters' labels (DACH, EBU) say nothing about how a server decides. Asking it does.
- **Marking them only**, without leaving them out: searches for films gave more than half
  of their results in programmes that play only in Switzerland, when asked from elsewhere.
- **Getting around the limits by country**: not what prmp is for.
- **Forgetting the queue** when music is stopped: its place is worth keeping.

*Tried* with the real servers of MediathekViewWeb, SRG and the ZDF, from outside
Switzerland and Germany: what the ZDF keeps to Germany, or to the German-speaking
countries, was refused and marked, the rest was not. SRG's interface says in a header
(`x-location-info`) where it sees the player; its search also looks in what is said in a
programme, so it is asked for the best results beside the newest. *Not tried*: the same
from within Switzerland; YouTube's own servers and a Raspberry Pi. The measurements are
from a computer with a made-up server.

## The configuration file's format, version by version

- Player and app share one version, `version` in `player/Cargo.toml`
  (Gradle reads it); CI appends its build number to the app's version name
  and uses it as the version code. Each revision raises it a small step.
  A successful build of `main` publishes the release "prmp X.Y.Z" with
  the tag `vX.Y.Z` (a rebuild of the same version replaces both) and
  marks it as the latest, so `/releases/latest/download/<file>` always
  gets the newest app and Alpine package. Since 0.7.4 only that release
  is kept; older ones are deleted, their tags stay.
- The configuration file has a format `version` (none: 1). prmpd migrates
  older files step by step in memory when it reads them (and warns), and
  `prmpd --migrate-config` rewrites the file in the current format,
  keeping comments and the old file as `prmp.toml.v<N>`; the package runs
  it on upgrade. Version 2 added `[tv]`; version 3 moved `[cec]
  idle_standby_minutes` to `[display] idle_off_minutes`; version 4 added
  `[lights] zigbee_device`, `zigbee_channel` and `zigbee_log_frames`;
  version 5 named the sections after what they configure (0.4.0, see
  below); version 6 added `[metadata]` and `[recordings]` (0.6.0); version 7
  added `[online_video]` (0.6.11); version 8 added `[downloads]`; version
  9 added `[radio]` (0.7.1); 10–12 changed `[mpv]` (0.7.3); 13 added
  `enabled` to `[music]`, `[video]` and `[lights]` (0.7.17); 14 added
  `[mpv] file_args` (0.7.21); 15 `[mpv] hdr_mode` (0.7.23); 16 `[cec] tv_on`,
  `tv_on_wait_ms` (0.7.25); 17 `[web]` (0.8.0); 18 `[web] zoom` and
  `stream_limit`; 19 `[recordings] enabled` (0.8.6); 20 the default
  `[online_video] format` and the profile `software-hd-local` (0.8.12);
  21 `[live_tv] teletext` (0.8.16); 22 `[online_video] cookies`
  (0.8.17); 23 `[cec] volume_target` "auto" (0.8.24); 24
  `[online_video] mediathek` (0.8.25); 25 `[mpv] audio_description`
  (0.8.26); 26 `[input]` (0.8.27); 27 `[cec] tv_on_idle` (0.8.32); 28
  `[audio] volume_on_tv` (0.8.33); 29 `[info_pages]` (0.8.40);
  30 `[input] number_wait`, `long_press` and `keys` with actions (0.8.47);
  31 `[cec] on_tv_standby` became `tv_standby` (0.8.59); 32 `[photos]`
  (1.1.0); 33 `[photos] libraries` (1.3.0); 34 `[online_video]
  mediathek_srg`, its default `format` and the profile `software` (1.8.0).
- Names (0.4.0): prmp grew from a music player into a player for music,
  films and live TV that also runs Zigbee lights, so "library" alone no
  longer said which. The app's tabs are Now playing, **Music** (was
  Library), **Video** (was Videos; parts "Films & series" and "Live TV";
  0.6.0 split them into the tabs **Films** and **Live TV**),
  Lights, Queue and Settings. In the configuration `[library]` became
  `[music]`; `[output]` and `[playback]` became `[audio]` (prmpd's audio
  engine); the mpv settings left `[video]` (now only the video library)
  for a new `[mpv]` (`mpv` → `program`, `mpv_args` → `args`), as they also
  apply to live TV; `[tv]` became `[live_tv]`, since "TV" elsewhere means
  the television (CEC); the MQTT settings of `[lights]` got an `mqtt_`
  prefix. prmpctl groups its commands, and `rescan` scans both libraries.
  The interface and prmpctl followed in 0.8.59.
- The migration of the file's text moves keys with the comment lines
  right above them and merges sections that became one; `--migrate-config`
  refuses to write a file that would lose a setting.
- The app's own settings carry a version too (`settings_version`) with
  the same step-by-step migration; the databases migrate their schema when
  opened.
