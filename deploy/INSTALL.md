# Installing prmp on Alpine Linux (Raspberry Pi 5)

prmp is installed as an Alpine package. The package creates the `prmp` system
user (groups `audio`, `video`, `render`), installs `prmpd` and `prmpctl` to
`/usr/bin`, the OpenRC service `prmpd` with `/etc/conf.d/prmpd`, and the
configuration `/etc/prmp/prmp.toml`. apk keeps your edited configuration on
upgrades: a new default is written next to it as `prmp.toml.apk-new`.

## Option A: build the package on the Pi

One-time setup (log out and in again afterwards, for the group):

```sh
doas apk add alpine-sdk git
doas addgroup $USER abuild
abuild-keygen -a -i -n
```

`abuild-keygen -i` installs your public key to `/etc/apk/keys`, so apk trusts
the packages you build. Then:

```sh
git clone https://github.com/hofheinz/prmp.git
cd prmp
make apk        # builds and tests; first build takes a while
make install    # = doas apk add --repository $PWD/dist/packages/local prmp
```

To upgrade later: `git pull && make apk && make install`, then
`doas rc-service prmpd restart`. `make apk` packages the working tree as it
is, including uncommitted changes to tracked files. If you rebuild the same
version, bump the release number (`make apk PKGREL=1`) so that apk sees an
upgrade.

## Option B: download the package

Every successful build of `main` publishes the aarch64 package on the
[latest release](https://github.com/hofheinz/prmp/releases/latest) (tagged `vX.Y.Z`; only the newest release is kept).
It is signed with a throwaway key, so install it with `--allow-untrusted`:

```sh
wget https://github.com/hofheinz/prmp/releases/latest/download/prmp-alpine-aarch64.apk
doas apk add --allow-untrusted ./prmp-alpine-aarch64.apk
```

An upgrade brings an older `/etc/prmp/prmp.toml` up to the current format
(`prmpd --migrate-config`; the old file stays as `prmp.toml.v<N>`), then
restart prmpd.

## After installing

1. Choose the parts you want in `/etc/prmp/prmp.toml`: each has a switch
   `enabled` in its section, `[music]`, `[radio]`, `[video]`, `[live_tv]`,
   `[online_video]` and `[lights]`, and the app shows a tab only for the
   parts that are on. Music and radio are on, the others off by default. For
   the music library set `music.path`; the `prmp` user needs read access to
   the music folder. A player only for radio and TV sets
   `music.enabled = false` and needs no path at all.
2. Start the service:

   ```sh
   doas rc-update add prmpd
   doas rc-service prmpd start
   tail -f /var/log/prmp/prmpd.log
   ```

3. Pair a client: `doas prmpctl pair` shows a QR code and a code. Clients
   connect on port 7443 (TLS, self-signed certificate pinned by the QR code).
   The first device becomes administrator, later ones control; choose with
   `prmpctl pair --role admin|control`. `prmpctl devices`,
   `prmpctl role <id> admin|control` and `prmpctl revoke <id>` manage
   paired devices;
   `prmpctl status` and `prmpctl rescan` do what they say.
4. Playlists: `prmpctl playlist import list.m3u8 [--name NAME]` imports an M3U/M3U8
   file (paths relative to the library, absolute paths under it, or ending
   in `Artist_Album/file.opus`); `prmpctl playlist` lists them and
   `prmpctl playlist export ID [FILE]` writes one as M3U8. The app can do the same.

5. Videos (optional): install mpv (`doas apk add mpv`), set
   `video.enabled = true` and `video.path` to the folder with the disc
   images (`.iso`) and video files, and restart.
   The package brings a font (`font-dejavu`): without one mpv shows no text
   on the TV (position, messages, statistics, text subtitles), and prmpd
   warns in its log.
   A Kodi-style `ABC.nfo` next to `ABC.iso` gives title, year, plot and the
   IMDb ID; `ABC-poster.jpg` or `ABC.jpg` is used as the poster. For a disc
   of a TV series use `<show>` instead of `<movie>` and add `<season>` and
   `<disc>` (or name the image like `Show-S2D3.iso`). Any root element
   and Kodi's `movie.nfo`/`tvshow.nfo` (for the only video in a folder)
   work too; its episodes can
   then be chosen one by one. The app's
   Films tab plays them and can look up more details: the player
   downloads them by the IMDb ID (Wikidata, Wikipedia, TVmaze) when you
   ask in the app, never on its own, and not at all with `[downloads]
   enabled = false`. Encrypted Blu-rays need
   libaacs and a `KEYDB.cfg` in `/etc/xdg/aacs/`; decrypted images (such as
   most backups) play as they are.
6. Audible audiobooks (optional): put your own activation bytes (8 hex
   digits) into a file only `prmp` can read and point
   `audible.activation_bytes_file` at it.

7. Lights (optional, experimental): Zigbee bulbs through a ConBee II or
   ConBee III USB stick, driven by prmpd itself (nothing else to install).
   - Plug the stick into a USB 2 port, ideally on a short extension cable
     away from the Pi (USB 3 ports disturb 2.4 GHz radio).
   - Set `lights.enabled = true` and `lights.zigbee_device = "auto"` in
     `prmp.toml` (or a path such as
     `/dev/serial/by-id/usb-dresden_elektronik_ConBee_III_...`) and restart
     prmpd. The `prmp` user is in the `dialout` group (the package sets
     this up). The app then shows a Lights tab.
   - On first start prmpd forms a new Zigbee network on channel
     `lights.zigbee_channel` (15 by default; 15, 20 and 25 interfere least
     with Wi-Fi) with a random network key, and keeps it, the joined
     devices and their names in `state_dir/zigbee.json`. Keep that file:
     without it, all devices have to be paired again.
   - After the stick was unplugged, prmpd reconnects within about ten
     seconds once it is back; if it comes back under another device name
     (another stick, another port), restart prmpd.
   - If something does not work, set `lights.zigbee_log_frames = true`,
     restart prmpd and send the `zigbee:` lines of the log.
   - An existing Zigbee2MQTT can be used instead: leave `zigbee_device`
     empty and set `lights.mqtt_host = "127.0.0.1"` (Mosquitto and
     Zigbee2MQTT then run separately; the `zigbee2mqtt` user needs the
     `dialout` group). Only one of the two can be set. A configuration
     migrated from an earlier version keeps its `mqtt_host`: to switch,
     set `zigbee_device = "auto"` and `mqtt_host = ""`, stop Zigbee2MQTT,
     and pair the devices again.
   - Add bulbs and remotes with Lights → Add device (an administrator
     device is needed); the guide explains how to reset each kind. IKEA
     Tradfri bulbs must leave the IKEA gateway: switch each off and on six
     times, it blinks and joins. Then create rooms, put the lights and
     remotes into them and save scenes. Rooms, groups and remotes are kept
     in the Zigbee devices themselves and in `state_dir/lights.json`.
   - For lights that follow the music (Lights → menu → Music), choose a
     room and the effect and adjust "Send early by" until the pulses match
     what you hear. The easiest way: Music → Test and diagnostics → sync
     test (a click and a flash every second; move the slider until they
     coincide), or `prmpctl lights test sync` on the player.

8. Live TV (optional), played by mpv (install it as for videos). Set
   `live_tv.enabled = true` and restart prmpd. The player keeps one
   channel list, numbered in its order, which can mix channels of every
   kind: import M3U playlists into it (in the app: Live TV → pencil, enter
   the playlist's address, which the phone downloads, or pick a file;
   choose "Add to the list" or "Replace the list"), add single channels by
   their stream address, and edit, move, hide or remove them there. On
   the player: `doas prmpctl live-tv import [--add] FILE`,
   `prmpctl live-tv list`, `live-tv add NAME URL [--at N]`,
   `live-tv edit CHANNEL --name … --url … --guide-id …`,
   `live-tv move CHANNEL PLACE`, `live-tv hide|show|remove CHANNEL`.
   Channels over http/https/rtsp need their port in `live_tv.tcp_ports`;
   multicast channels (`udp://@…`, `rtp://@…`) need a router that forwards
   multicast (IGMP) to the Pi's network. Switch channels in the app or
   with CH+/CH−, the arrows and the number keys of the TV remote.

   **Cable TV through a FRITZ!Box Cable** (6591, 6660 or 6690, e.g. on
   Vodafone's cable network): the box tunes the unencrypted DVB-C
   channels and streams them over RTSP (the picture arrives as RTP over
   UDP; no firewall on the Pi must block it). Its cable TV (DVB-C)
   function must be on and have searched for channels (in the box's
   settings; AVM's help for your model says where). Add port 554 to
   `live_tv.tcp_ports` and import the box's own playlists with "Add to
   the list":

   - `http://192.168.178.1/dvb/m3u/tvhd.m3u`: the HD channels,
   - `http://192.168.178.1/dvb/m3u/tvsd.m3u`: the SD channels,
   - `http://192.168.178.1/dvb/m3u/radio.m3u`: radio (play it as TV).

   The box writes them for the channels it found in your area, so the
   frequencies differ from place to place. On Vodafone's network the HD
   list holds the public channels unencrypted (Das Erste HD, ZDF HD, 3sat
   HD, arte HD, PHOENIX HD, KiKA HD, zdf_neo HD, ZDFinfo HD, tagesschau24
   HD, ARD-alpha HD, ONE HD, the regional programmes such as WDR HD Köln,
   BR Süd HD, NDR FS NDS HD, hr-fernsehen HD, SWR BW HD, MDR Sachsen HD,
   rbb Berlin HD, SR Fernsehen HD, Radio Bremen TV HD); the private
   channels are encrypted in HD, some come unencrypted in SD (RTL, SAT.1,
   ProSieben, VOX, kabel eins, RTLZWEI, …). An entry looks like this:

   ```
   #EXTINF:0,Das Erste HD
   #EXTVLCOPT:network-caching=1000
   rtsp://192.168.178.1:554/?avm=1&freq=330&bw=8&msys=dvbc&mtype=256qam&sr=6900&specinv=1&pids=0,16,17,18,20,5100,5101,5102,5103,5106
   ```

   The box has a few tuners (one per frequency in use), so only so many
   channels on different frequencies play or record at the same time. If
   the provider moves channels, import the lists again (channels at an
   address no longer sent stop working: remove them, or replace the list).

   **The German public broadcasters' own streams** (https, port 443;
   most only for viewers in Germany): the package brings them as a
   playlist, `/usr/share/doc/prmp/channels/de-public.m3u` (in the app:
   `https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u`):
   Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo,
   tagesschau24, ARD alpha and the regional programmes (BR Süd and Nord,
   hr, MDR Sachsen, Sachsen-Anhalt and Thüringen, NDR Hamburg,
   Mecklenburg-Vorpommern, Niedersachsen and Schleswig-Holstein, Radio
   Bremen, rbb Berlin and Brandenburg, SR, SWR Baden-Württemberg and
   Rheinland-Pfalz, WDR). `doas prmpctl live-tv import --add
   /usr/share/doc/prmp/channels/de-public.m3u` adds them; remove the ones
   you do not watch. The addresses come from the broadcasters (as listed
   by [iptv-org](https://github.com/iptv-org/iptv)) and change now and
   then; give a channel its new one with `prmpctl live-tv edit NAME --url
   URL` or in the app.

   **Programme guide**: set the address of an XMLTV guide in the app
   (Settings → Online → TV guide, on an admin device) and tap "Update
   now", or switch on "Update automatically"; or on the player: `doas
   prmpctl live-tv guide set URL --auto on` and `doas prmpctl live-tv
   guide update`. The player fetches the guide (usually https, so
   `downloads.enabled` must be true and the port in
   `downloads.tcp_ports`) only then, never by itself otherwise, and keeps
   the coming week for its channels. It pairs the guide's channels with
   the list each time: by the channel's guide ID (`tvg-id` in a playlist),
   else by name, ignoring case, spaces and an "HD" ("Das Erste HD" is "Das
   Erste"), so new channels get their programmes at the next update; with
   automatic updates on, the player reads the guide again a few minutes
   after channels were added or renamed. A channel whose name differs
   from the guide's (the FRITZ!Box's "BR Süd HD" for "BR Fernsehen Süd")
   is paired by hand: edit it in the app and choose its guide channel
   (the list of them is known after the first update), or `prmpctl
   live-tv guide channels WORDS` and `prmpctl live-tv edit CHANNEL
   --guide-id ID`. Free XMLTV guides for German channels are published
   e.g. by [epgshare01](https://epgshare01.online)
   (`https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz`, about
   four days ahead); such free sources come and go, so check that the
   one you choose is still updated. A guide you make yourself (e.g. with
   the grabbers of [iptv-org/epg](https://github.com/iptv-org/epg) or
   WebGrab+Plus, on any computer that serves the file over http) works
   the same way.

9. Recordings (optional): set `recordings.path` to a folder on a disk
   with room (a USB 3 SSD is ideal) that the `prmp` user can write, and
   restart. The app then offers Record in the programme guide and a list
   of recordings under Live TV. Programmes are stored as sent (MPEG-TS, no
   transcoding): multicast channels are received by prmpd itself, others
   (http, HLS) are copied by ffmpeg if it is installed (`apk add ffmpeg`;
   it keeps all audio tracks), otherwise by mpv (only the audio track it
   would play). Each recording writes 1–2.5 MB/s (about
   4–9 GB per hour in HD), which neither the Pi 5's CPU nor a USB 3 SSD
   notices; 300 GB hold roughly 35–75 hours. `recordings.max_gb` caps the
   space all recordings take, `keep_free_gb` keeps space free on the disk
   (a recording stops when either is reached), `max_parallel` limits
   simultaneous recordings, `start_early_minutes`/`end_late_minutes` pad
   each programme. Next to every `.ts` file a `.ts.json` note keeps the
   channel, title and times, so a reinstalled player finds its recordings
   again. On the player, `doas prmpctl recordings add 3 tatort` plans the
   next programme on channel 3 (number, name or part of it) whose title
   has these words; `--at "tomorrow 20:15"` picks the programme on then, and
   `--for 90m` or `--until 22:00` records a stretch of time without the
   guide. `prmpctl recordings` lists them, `recordings cancel|delete|play
   ID` do what they say, `prmpctl live-tv programmes 3` shows the guide.

   prmpctl also controls playback: `play`, `pause`, `toggle`, `stop`,
   `next`, `previous`, `seek 1:20:00` or `seek +5m`, `volume up|down|mute`,
   `video list|play`, `live-tv play CHANNEL` (`--force` takes the TV over
   from another source). `prmpctl help COMMAND` explains each.

10. Metadata folder: details and posters of films and series and the TV
   guide (which the player downloads when asked in the app), and lyrics and
   MusicBrainz pages that the apps fetch online are kept by the player as plain files
   in `metadata.path` (default `/var/lib/prmp/metadata`; see its
   `README.txt`). The music and video libraries are never written to.
   Point `metadata.path` at a folder your backups include to keep the
   fetched data across reinstalls; apps then only read it from the
   player, and Settings → Online → "Fetch all metadata now" (or `doas
   prmpctl video lookup-missing --lang de` for the films and series)
   fills it in one go.

11. Online videos (optional): YouTube and the other sites
   [yt-dlp](https://github.com/yt-dlp/yt-dlp) supports, searched in the
   app's Online videos tab and played on the TV by mpv. **This makes the player
   connect to the internet** (everything else keeps it offline), so it is
   off by default. Install mpv (as for videos) and yt-dlp, then set
   `online_video.enabled = true` and restart prmpd:

   ```sh
   doas apk add mpv yt-dlp
   ```

   Sites change often and an older yt-dlp then stops working for them
   (searches or videos fail with an `ERROR:` from yt-dlp): keep it
   updated with `doas apk upgrade yt-dlp`, and if Alpine's package lags
   behind, install yt-dlp's own release (a single file, e.g. in
   `/usr/local/bin/yt-dlp`) and point `online_video.yt_dlp` at it. Newer
   yt-dlp versions need a JavaScript runtime for YouTube (`doas apk add
   deno`, or Node.js; see yt-dlp's documentation). `online_video.format`
   chooses the stream: the default takes H.264 up to 1080p, which the
   Pi 5 decodes in software (it has hardware decoding only for HEVC);
   use `height<=720` instead if 1080p stutters. With the sandbox on,
   prmpd lets mpv and yt-dlp connect only to `online_video.tcp_ports`
   (443 and 80). Favourites, playlists and the history are kept on the
   player (`state_dir/online.db`), shared by all phones. On the player:
   `prmpctl online search WORDS`, `prmpctl online play URL`,
   `prmpctl online play --playlist ID`, `prmpctl online favorites`,
   `prmpctl online playlists [ID]` and `prmpctl online history`.

12. Internet radio: stations from the
   [radio-browser.info](https://www.radio-browser.info) directory, or any
   stream address, played through the player's own sound output like
   music (volume, surround upmix and the lights work as for music). It
   needs mpv (`doas apk add mpv`; no picture is involved) and is on by
   default (`radio.enabled`); without mpv the Radio item stays hidden.
   The player connects to a station only while it plays; searching the
   directory and fetching the logos of favourite stations needs
   `downloads.enabled = true`. With the sandbox on, streams can be
   received only on the ports in `radio.tcp_ports` (80, 443 and the
   usual Icecast/Shoutcast ports 8000, 8080, 8443, 8888, 9000): add a
   station's port there if it does not play and the log shows mpv's
   connection being denied ("Permission denied"). Favourites and the recent stations are kept on
   the player (`state_dir/radio.db`), shared by all phones. On the
   player: `prmpctl radio search WORDS`, `prmpctl radio play NUMBER|ID|URL`,
   `prmpctl radio stop`, `prmpctl radio favourites [add|remove]` and
   `prmpctl radio recent`.
13. Pictures of artists: put `artist.jpg` (or `folder.jpg`) into an
   artist's folder (`Artist/Album/…`), or `artist.jpg` next to an album;
   `fanart.jpg` in the artist's folder becomes a wide backdrop. Without
   one, the app shows the artist's album covers. The player can also
   download a picture (Wikimedia Commons, found by the MusicBrainz ID)
   when you ask in the app, never on its own and not at all with
   `downloads.enabled = false`, into the metadata folder (`artists/`),
   with its author and licence. On the player: `prmpctl artist picture
   NAME`, `prmpctl artist candidates NAME`, `prmpctl artist
   pictures-missing`.

The service sets `/dev/cec*` to group `video` if the device manager left it
root-only. Sound (`/dev/snd/*`, group `audio`) and DRM (`/dev/dri/card*`,
group `video`) normally need nothing.

Mount the music SSD read-only, e.g. in `/etc/fstab`:

```
UUID=…  /srv/music  ext4  ro,nosuid,nodev,noexec  0 2
```

The API can also be tried with curl. Get a token with
`POST /api/v1/pair` and `{"code":"…","device_name":"curl"}`, then e.g.
`curl -k -H "Authorization: Bearer $TOKEN" https://pi:7443/api/v1/status`.

## Running prmpd as your own user

Besides the system service (user `prmp`, `/etc/prmp/prmp.toml`), prmpd can
be started by hand under any user:

```sh
mkdir -p ~/.config/prmp
cp /etc/prmp/prmp.toml ~/.config/prmp/prmp.toml   # and edit it
prmpd                       # or: prmpd --config FILE, or PRMP_CONFIG=FILE
prmpctl pair                # finds this user's prmpd
```

A user who is not root reads `$XDG_CONFIG_HOME/prmp/prmp.toml`
(`~/.config/prmp/prmp.toml`) when it exists (or when there is no
`/etc/prmp/prmp.toml`). Then the state, cache and admin socket default to
`$XDG_STATE_HOME/prmp` (`~/.local/state/prmp`), `$XDG_CACHE_HOME/prmp`
(`~/.cache/prmp`) and `$XDG_RUNTIME_DIR/prmp/admin.sock`, unless the file
sets them. prmpctl uses that socket when it exists (else
`/run/prmp/admin.sock`; `--socket` or `PRMP_ADMIN_SOCKET` choose).
The user needs the groups `audio`, `video`, `render` where it exists
(it owns `/dev/dri/renderD*` on some systems; elsewhere that is `video`)
and `dialout` for a Zigbee stick; log in again
after adding them (`id` lists them). The port (7443) must be free: do not
run both at once. The service gives `/dev/cec0` to the group `video` when
it starts; without the service, a device manager may leave it to root
alone, and the TV is not switched on. Then let it belong to `video`
for good, with udev in `/etc/udev/rules.d/60-cec.rules`:

```
SUBSYSTEM=="cec", GROUP="video", MODE="0660"
```

or with mdev, a line `cec[0-9]* root:video 0660` in `/etc/mdev.conf`
(once by hand: `chgrp video /dev/cec0 && chmod g+rw /dev/cec0` as root).
At start prmpd logs a warning for every device it cannot open, with the
group to join.

| | System service | Own user |
|---|---|---|
| Starts | at boot, restarted by OpenRC | when you start it (or your own autostart) |
| Rights | dedicated user with only what it needs; other users' files out of reach | everything your user may read and write |
| Devices | groups and `/dev/cec*` set up by the package; console cleared | add yourself to the groups; console left as is |
| Config, state | `/etc/prmp`, `/var/lib/prmp`, logs in `/var/log/prmp` | in your home directory; log on the terminal |
| Good for | everyday use | trying things out, development, a second configuration |

Pairings, library database and metadata are separate per state folder;
copy `state.dir` (and `metadata.path`) to move from one to the other.

## Video performance on the Raspberry Pi 5

The Pi 5 decodes only HEVC (H.265) in hardware; H.264, VC-1 and MPEG-2
are always decoded by the CPU, which manages them up to 1080p. 4K
(UHD Blu-ray, HEVC) plays smoothly only with the hardware decoder, and
Alpine's ffmpeg cannot use it yet: it needs the Raspberry Pi's FFmpeg
patches (V4L2 requests). Without them mpv decodes 4K in software, and the
picture stutters whatever the settings.

**prmp-mpv-rpi** is mpv built with the FFmpeg that Raspberry Pi OS uses,
for aarch64. It is installed next to Alpine's mpv
(`/usr/lib/prmp-mpv/mpv`, also as `prmp-mpv`) and replaces nothing. It
uses Alpine's libraries, so take the build for your Alpine: each release
has `prmp-mpv-rpi-alpine3.23-aarch64.apk` and
`prmp-mpv-rpi-alpine-edge-aarch64.apk` (built for edge as it stood then;
if an edge upgrade later breaks it, `apk` says which library is missing:
take the newer release's file or build it yourself):

```sh
doas apk add --allow-untrusted ./prmp-mpv-rpi-alpine-edge-aarch64.apk
doas rc-service prmpd restart
```

or build it on the Pi with `make apk-mpv-rpi` (about half an hour).
prmpd uses it while `[mpv] program = "auto"` (the default since 0.7.1;
older files are converted when their `program` was `/usr/bin/mpv`); the
log says which mpv it starts. Keep `--hwdec=auto-safe` in `mpv.args`.

Check that it works:

- `v4l2-ctl --list-devices` (package `v4l-utils`) lists `rpi-hevc-dec`.
  If not, add `dtoverlay=vc4-kms-v3d` to `config.txt` (the decoder needs
  no further overlay; `bcm2835_codec` is the Pi 4's codec and plays no
  part on the Pi 5).
- The app's video info (Now playing) shows the decoder; or run
  `prmp-mpv --no-config -v --vo=gpu --gpu-context=drm --hwdec=auto-safe FILE`
  as the `prmp` user (stop the service first) and look for
  "Using hardware decoding (drm)".
- The service gives the `video` group the decoder and its DMA heaps
  (`/dev/video*`, `/dev/media*`, `/dev/dma_heap/*`) when it starts. If
  mpv logs "Unable to open any dma_heap device", check their group.

### Output mode and profiles (0.7.2, revised in 0.7.3)

The HDMI output mode is a setting in the app (Settings, Films & TV) or
`prmpctl video mode`. With **auto** (the default) prmpd switches the TV to
a mode with the film's frame rate before mpv starts: a 24p Blu-ray in
1080p at 23.98 Hz, a 4K film in 2160p at 23.98/24 Hz, a PAL DVD or
European TV channel at 50 Hz, an NTSC DVD at 59.94 Hz. It uses only the
TV's progressive modes of its own shape, from 1080p up (mpv scales SD and
720p, which looks better than most TVs' scaling and saves mode changes).
The mode is changed while the screen is still black, and prmpd waits for
HDMI to settle before it starts mpv. prmpd reads the format from the
Blu-ray's playlist, the DVD's IFO, or for a file by letting mpv open it
briefly (no decoding); live TV channels and online videos are known from
their last play. A fixed mode (`prmpctl video mode` lists the TV's
modes) is used for every video. A `--drm-mode` in `mpv.args` overrides
the setting.

prmpd also picks option **profiles** by the kind of video, shown in the
log ("video: … display 1920x1080@23.98; profiles software") and in the
app's Now playing:

- `hevc` (decoded in hardware): `--deband=no --scale=bilinear
  --cscale=bilinear --dscale=bilinear`;
- `software` (every other codec: H.264, MPEG-2, VC-1):
  `--vd-lavc-threads=4 --framedrop=decoder+vo`;
- `software-hd` (software decoding above 720 lines):
  `--vd-lavc-skiploopfilter=all --vd-lavc-fast`, which trade some
  picture quality for speed;
- `hdr` (an HDR film, with mpv tone-mapping to SDR):
  `--tone-mapping=clip --hdr-compute-peak=no`. Not used when `mpv.args`
  ask for an HDR output (`--target-trc=pq`).

`[mpv.profiles]` replaces a profile's options (`software = []` switches it
off); see `prmp.toml.example`. `[mpv] args` apply to every video and win
over the profiles, so options like `--deinterlace=auto` belong there.
HDR, and the codec of streams, is known only once mpv decodes: such a
profile is then set while the video plays (options that only act when the
decoder starts, `vd-lavc-*`, take effect from the next video).

**Black bars** around the picture (a 2.35:1 film on a 16:9 DVD, a 4:3
programme in a 16:9 frame) are found and cut away while the video plays,
after about 10 s, for DVDs by default (app: Settings, Films & TV, "Black
bars": keep them, remove on DVDs, remove whenever possible). It works only
for video decoded in software, not for HEVC in hardware. Now playing has
the same as a button (Zoom), with aspect ratio, deinterlacing, picture
quality, audio delay and mpv's statistics; the TV remote's arrow, OK and
volume keys can be given these actions too (Settings, Films & TV, "TV
remote keys").

If **jumping** in some recordings shows blocky artefacts for a moment,
try `--hr-seek=yes` in `mpv.args`: mpv then also decodes the 10-second
jumps (arrow keys, the app's ±10 s) from the previous key frame up to the
exact position, as it already does for a jump to a position on the
app's bar; a jump takes a little longer. Broadcasts that refresh the
picture gradually instead of with key frames may still show a few frames
of it.

On a jump, pause, continue or chapter change mpv shows its own display
(position bar and time) for 2.5 s. `--osd-level=0` in `mpv.args`
switches it off; other `--osd-*` options there change it.

More that can help, especially for 4K HDR:

- `dtoverlay=vc4-kms-v3d,cma-512` in `config.txt`: 4K frames need more
  contiguous memory than `cma-256`.
- `--hwdec=drm-copy` in `mpv.args` if the picture is wrong with `drm`.
- Keep the CPU at full speed while playing: `echo performance |
  doas tee /sys/devices/system/cpu/cpufreq/policy0/scaling_governor`.
- Experimental, for the lightest load: the frames go straight to a
  display plane, without the GPU:
  `--vo=gpu --gpu-context=drm --hwdec=drm --gpu-hwdec-interop=drmprime-overlay
  --drm-drmprime-video-plane=primary --drm-draw-plane=overlay`
  (subtitles and the OSD may then be missing).

These options were chosen from the hardware's documentation and others'
reports; they have not been measured on prmp's own Pi.

### HDR films on an HDR TV (0.7.23)

By default mpv converts HDR films (UHD Blu-ray) to SDR (the `hdr`
profile). With prmp-mpv-rpi 0.40.0-r1 or later the TV can show them as
HDR instead:

```toml
[mpv]
hdr_mode = "passthrough"
```

For an HDR film prmpd then lets the decoded frames go straight to a
display plane, unconverted and without the GPU, and mpv tells the TV the
picture is HDR (HDR10 metadata, BT.2020; a patch of prmp's to mpv,
`--drm-video-colorspace`). The GPU only draws the on-screen display, on
a plane above. For these films prmpd sets `--vo=gpu` itself (0.7.24),
whatever `args` say. prmpd does this only if the TV announces HDR10 in its EDID
and the mpv in use has the option; otherwise the film is converted as
before, and the log says why. Other videos are not affected. The log
shows `profiles hevc+hdr-passthrough`.

`--vo=gpu-next` with `--target-colorspace-hint=yes`, mpv's own way, does
not work on the Pi 5: 10-bit video then shows as a pink picture.

### Switching the TV off and on (0.7.25)

Switching the TV off stops live TV and radio (nothing is received in the
meantime); a film, a recording or music pauses (`[cec] on_tv_standby`).
Switching it on again starts live TV on the last channel, whatever was on
(a film keeps its position). With `tv_on = "resume"` live TV or radio
start again afresh and a film or music waits, paused; with
`tv_on = "blank"` (0.7.26) nothing starts and a paused film stops, keeping
its place. The app's setting
(Settings, Behaviour) overrides the file. The TV switching to another
input or one of its own apps counts the same (0.7.27; `pause_on_source_change
= true`, the default): live TV stops, a film pauses, and when the TV shows
the Pi again, `tv_on` decides what starts. (A TV that switches to its apps
without telling the other devices is not noticed.)

If the TV comes on showing another device (it says so on the CEC bus),
nothing starts until it selects the Pi. Some TVs do not say which input
they show; then prmpd starts at once and the TV switches to the Pi. If
another device (a game console, a receiver) should win, let prmpd wait
for it:

```toml
[cec]
tv_on_wait_ms = 3000
```

### Web pages on the TV (0.8.0)

Sites that stream live themselves (e.g. football by subscription) can be
shown full screen on the TV: prmpd runs Chromium in the kiosk compositor
cage and controls it; the app's Web tab keeps the pages and shows the page
on the phone for signing in. Streams with copy protection (DRM) do not
play.

```sh
apk add chromium cage wlr-randr seatd
rc-update add seatd && rc-service seatd start
addgroup prmp seat      # the package does this if the group exists
```

Then switch it on and restart prmpd:

```toml
[web]
enabled = true
# mode = "1920x1080@50"   # the display mode for pages (4K is too slow on a Pi)
```

Try it first by hand, as the prmp user or yourself, on the console (with
prmpd stopped): `cage -- chromium --kiosk https://example.org` should show
the page full screen. Pages keep their sign-ins in
`/var/lib/prmp/web/profile`; the browser's messages go to
`/var/lib/prmp/web/browser.log`.

- **No picture, `browser.log` says the seat could not be opened**: seatd
  is not running, or the prmp user is not in the `seat` group (log in
  again / restart prmpd after `addgroup`).
- **Chromium ends at once with a sandbox error**: prmpd's own sandbox
  forbids new privileges, so Chromium's setuid sandbox cannot start; its
  namespace sandbox needs unprivileged user namespaces. If the kernel has
  them off, add `args = ["--no-sandbox"]` (prmpd's sandbox still confines
  the browser).
- **Choppy**: lower `mode` (e.g. `"1280x720@50"`); `mode = ""` keeps the
  TV's own mode.
- **Text too small (or too large)**: `zoom` sets the pages' default size,
  `"auto"` (125 % in 1080p, 250 % in 4K) or a percentage such as `150`;
  the touchpad's **−**/**+** change it for each site (`prmpctl web zoom
  in|out|reset`), and the browser remembers it.
- **A site on another port**: add it to `tcp_ports` (default 80 and 443).
- **Full screen does not work on a site**: set the page's full screen in
  the app to *Video*, a *Key* (often `f`) or a *Button* with the CSS
  selector of the site's full-screen button.
- **Handing the stream to mpv** (per page in the app) needs mpv
  (`[video]` enabled); use it only where the provider allows it. Of the
  stream's qualities, mpv plays the best within `stream_limit`: `"auto"`
  (any size for HEVC, decoded in hardware; up to 1920x1080 for H.264 and
  the rest, decoded in software), `"none"`, or a size such as
  `"1920x1080"` or `"1280x720@50"`. With the video mode *Automatic*, the
  display mode follows it.

A page opens for browsing: sign in and choose the video with the phone
as a touchpad for a pointer on the TV (*Touchpad*), then *Watch on the
TV* (or ▶ on the TV remote).
Previews that play by themselves are left alone. For a page without
previews, *Start by itself* takes over as soon as a video plays.

Shell: `prmpctl web list`, `prmpctl web open 1`, `prmpctl web add NAME URL`
(`--auto` to start by itself), `prmpctl web watch`.

### Videos from a USB hard disk

A hard disk that is heard on each new read (common for external disks)
reads less often with a large cache read in bursts. Put such options in
`[mpv] file_args` (0.7.21), not in `args`: they then apply only to videos
from files (films, disc images, recordings), and live TV keeps the buffer
prmpd sizes for pausing it.

```toml
[mpv]
file_args = ["--cache=yes", "--demuxer-max-bytes=1GiB", "--demuxer-hysteresis-secs=30", "--demuxer-max-back-bytes=128MiB"]
```

With 1 GiB a Blu-ray is read about every 3 minutes (on a Pi with 4 GB,
rather 512–768 MiB). Raising the disk's read-ahead
(`blockdev --setra 8192 /dev/sda`, again after each boot) makes each
read larger.

## Troubleshooting

- *"Landlock not available: running without sandbox"*: prmpd works
  normally, only without its self-sandbox. Landlock is a kernel feature
  that any process may use without privileges; no package or group is
  missing. Since 0.6.16 the log line says which case it is:
  "built without Landlock" (the kernel lacks `CONFIG_SECURITY_LANDLOCK`;
  only another kernel helps; `grep LANDLOCK /boot/config-*` shows it) or
  "Landlock but it is off" (built in, but not in the kernel's list of
  security modules): then add it to that list on the kernel command line.
  `cat /sys/kernel/security/lsm` shows the current list, e.g.
  `capability,yama`; on the Pi append `lsm=capability,yama,landlock` (the
  current list plus `landlock`) to the single line in `cmdline.txt` on the
  boot partition, and reboot. The log then says `Landlock sandbox fully
  enforced`.
- *A Zigbee bulb does not join* (an IKEA bulb keeps pulsing after the
  six switches): update to 0.6.5 or later (it asks the ConBee III's own
  stack to open, which its firmware needs; the log says `the stick
  accepted the permit join request`). 0.6.3 and later also which re-forms a network set
  up by an earlier version once at start (`forming the network afresh`
  in the log; paired devices stay). Check the log for `zigbee: network up`,
  the line `zigbee: stick address 0x0000, coordinator 1, …, network key
  ours` and, while searching, `zigbee: devices may join for … s`. A
  warning `permit join broadcast: … status 0xa7` alone is harmless: the
  stick itself stays open. Keep the
  stick on a USB 2 port on an extension cable, away from USB 3 ports and
  the USB 3 SSD (USB 3 noise drowns 2.4 GHz radio). If it still fails,
  set `lights.zigbee_log_frames = true`, restart, try once and send the
  `zigbee:` lines.
- *The TV does not switch on* and the log says `CEC physical address
  invalid, logical address None`: the TV drops HDMI hotplug in standby, so
  the Pi has no CEC address. Since 0.6.6 prmpd then wakes it as
  "unregistered" (`waking the TV (no CEC address yet …)`) and takes the
  address once the TV is on. Before, it played without switching it on.
- *Another TV or soundbar, or a TV without one* (0.7.19): turn on CEC in
  the TV's settings (Anynet+ on Samsung, Bravia Sync on Sony, SimpLink on
  LG, EasyLink on Philips, Viera Link on Panasonic; often off by
  default). Without it the log warns `CEC: cannot wake the TV (…: CEC
  off on the TV?)` and prmpd plays without switching the TV on; the
  volume buttons need it too (`neither the TV nor a soundbar takes
  volume commands over CEC`). The volume goes to the TV first and to a
  soundbar (audio system) if the TV does not take it (`CEC volume: no
  answer from the TV; sending to the soundbar`).
  A TV without a 5.1 soundbar takes stereo only: prmpd then plays music
  in stereo (`the output device takes 2 channels: stereo instead of
  …`), and a TV that does
  not announce its formats gets only AC-3 passed through. On the Pi's
  second HDMI port set `display.connector = "HDMI-A-2"`; with the audio
  and CEC devices at their defaults, prmpd takes `vc4hdmi1` and that
  port's CEC device itself. Behind a receiver (Pi → receiver → TV) the
  TV switching to the receiver counts as showing the player.
- *Running as a user, videos load for ever and the TV stays off*: look
  for warnings about `/dev/dri/…`, `/dev/snd/…` or `/dev/cec0` at the
  start of the log and for `mpv:` lines; see "Own user" above. Make sure
  the service is stopped (`rc-service prmpd stop`): its prmpd and mpv
  keep the display and HDMI sound busy. Running
  `mpv --no-config --vo=gpu --gpu-context=drm --hwdec=auto-safe FILE`
  as the same user, outside any desktop session, shows mpv's own errors. Since 0.6.4 prmpd
  gives up after a minute without picture and the app shows the error.
- *"mpv could not play it"*: since 0.7.7 the log has mpv's own error
  messages (`mpv: …` lines) and the message ends with them. When mpv
  quits at once without playing, prmpd tries once more by itself
  (`… trying once more`); switching from one video to the next waits until
  the display is free (`the display was free again after …`).
- *ConBee III: devices still do not join* and the log warns that the
  firmware is older than 0x26550900: update the stick. Its firmware
  0x26540900 fixed failed joins. On a computer with internet access, get
  `deCONZ_ConBeeIII_0x26550900.bin.GCF` from
  https://deconz.dresden-elektronik.de/deconz-firmware/ and GCFFlasher
  (https://github.com/dresden-elektronik/gcfflasher; builds on Alpine
  with `make`, or use its Windows/macOS/Linux builds on that computer).
  Stop prmpd, then flash: `GCFFlasher -d /dev/ttyUSB0 -f
  deCONZ_ConBeeIII_0x26550900.bin.GCF` (`GCFFlasher -h` for the exact
  options of your version; `-l` lists sticks). The network stays in the
  stick and in prmp's store.
- *Zigbee devices still do not join*: put the stick on a USB extension
  cable (about 1 m) away from the Pi; the Pi 5 and USB 3 devices emit
  2.4 GHz noise right next to its ports. Try another channel: set
  `lights.zigbee_channel = 25` (or 20, 11) and restart; while no device
  is paired, prmpd moves the network there (`moving the network from
  channel …`).
- *The lights do not keep up with the music* (the Beat effect pulses only
  now and then): Lights → menu → Music → Test and diagnostics, or
  `prmpctl lights diag --watch` while music plays. "Dropped (too late)"
  means the lead is larger than the time the player has; lower it, or
  find it with the sync test. Few "strong" onsets and a tempo certainty
  below 30 % mean the music gives the effect little to go on. The rate
  test (`prmpctl lights test rate`) shows up to which rate the bulb
  acknowledges and keeps every change. Failures such as "not
  acknowledged" or "no radio answer" under Zigbee point to reception:
  see the extension cable above. Switch on "Report Zigbee problems" to
  see each one in the app as it happens.
- *A Blu-ray of a series offers no episodes, or the wrong ones*: on the
  Pi, `prmpd --disc-titles /path/to/Disc.iso` lists the playlists prmpd
  reads from the image, their lengths, and what it takes them for
  (episode, play all, extra, left out). In the app a title's menu sets
  its episode number, or marks it as no episode.
- *A film's .nfo is not used*: the app shows under the film which `.nfo`
  was read or why not (unreadable for the `prmp` user, neither XML nor an
  IMDb link, no IMDb ID); the log has the same as a warning. A rescan
  (the refresh button in Films, or `prmpctl rescan video`) reads all `.nfo` files
  again. UTF-8, UTF-16 and Latin-1 files are understood.
- *Replacing .nfo files with prmp's own metadata files*: `doas prmpctl
  video export-metadata` writes `NAME.prmp.toml` for every video into
  the metadata folder's `export/` (same folders as the library) and
  prints the `cp -r` command that copies them next to the videos;
  `--to-library` copies them itself (it needs write access to the video
  folder; prmpd never writes there) and lists the `.nfo` files that are
  no longer read. Then `prmpctl rescan video`.

- *A film plays without sound* (often DTS): surround formats in
  `mpv.audio_passthrough` go to the TV or soundbar undecoded, and a
  device without that decoder stays silent. Since 0.7.1 prmpd passes
  through only what the HDMI device announces and lets mpv decode the
  rest; the log says so ("HDMI device "…" decodes AC-3, E-AC-3: mpv
  decodes dts itself"). A soundbar behind the TV (ARC) can still lack a
  format the TV announces: then remove it from `mpv.audio_passthrough`
  (e.g. `"ac3,eac3"`), or set `""` to have mpv decode everything.
- *Choppy video sound after seeking, pausing or switching the audio
  track* (regular noise–silence bursts): a vc4-hdmi kernel problem
  (raspberrypi/linux#7118). prmpd reopens mpv's audio output after such
  changes (since 0.7.1 also when a paused video continues); a kernel with
  the fix (raspberrypi/linux#7751) avoids it. If it persists, try
  `mpv.audio_passthrough = ""` and look for `mpv:` warnings in the log.
- *A 4K or HEVC film stutters*: prmpd logs for each video how it is
  decoded (`video: hevc 3840x2160 yuv420p10 23.976 fps, software
  decoding`) and warns (`software decoding of 3840x2160 hevc: playback may
  stutter`); the app's Now playing shows the same with the dropped frames.
  See "Video performance on the Raspberry Pi 5" above.
- *The picture takes a few seconds to appear, or stays dark*: with the
  output mode "auto" the TV changes its mode for each film, which most TVs
  take a second or two for. If a mode the TV announces does not work, set
  a fixed mode (`prmpctl video mode` lists them; `prmpctl video mode auto`
  goes back). A `--drm-mode` in `mpv.args` (or `video=` in `cmdline.txt`,
  which only sets the mode at boot) is no longer needed for that.
- *Console visible between videos*: the init script clears tty1 at start
  (`PRMPD_CLEAR_CONSOLE` in `/etc/conf.d/prmpd`); adding
  `consoleblank=0 vt.global_cursor_default=0` to `cmdline.txt` hides the
  cursor at boot as well.

Extra options go into `PRMPD_OPTS` in `/etc/conf.d/prmpd`: `--no-cec`,
`--no-display` and `--null-output` switch off the corresponding parts, which
helps to isolate problems.

## Without a package

`make build` builds `player/target/release/prmpd` and `prmpctl` (needs
`cargo cmake make gcc musl-dev alsa-lib-dev pkgconf linux-headers`). The
files in `deploy/alpine/` show what the package installs and the user and
groups it creates.
