# Installing prmp on Alpine Linux (Raspberry Pi 5)

prmp is made for **Alpine edge**, whose packages it is built against and
tested with; for videos, live TV and radio it needs mpv 0.42 or later.

prmp is installed as an Alpine package. The package creates the system
user `prmp` and adds it to the groups `audio`, `video`, `render`,
`dialout`, `input` and `seat` (those that exist). It installs `prmpd` and
`prmpctl` to `/usr/bin`, the OpenRC services `prmpd`, `prmp-devices` and
`prmp-bluetooth`, the settings of `prmpd`'s service in `/etc/conf.d/prmpd`,
and the configuration `/etc/prmp/prmp.toml`.

The commands below use `doas`; as root, leave it out. `prmpctl` needs it for
the system service, whose socket only root and `prmp` can open, but not for a
prmpd that runs as your own user.

**Contents**

- Installing: [build](#option-a-build-the-package-on-the-pi) or
  [download](#option-b-download-the-package) the package,
  [after installing](#after-installing), [upgrading](#upgrading),
  [removing](#removing-prmp),
  [your own user](#running-prmpd-as-your-own-user) instead of the service
- The parts: [music](#music), [radio](#internet-radio),
  [films and series](#films-and-series), [live TV](#live-tv),
  [online videos](#online-videos), [web pages](#web-pages-on-the-tv),
  [information pages](#information-pages), [lights](#lights),
  [the metadata folder](#the-metadata-folder)
- The TV and remote controls:
  [switching the TV off and on](#switching-the-tv-off-and-on),
  [a remote control of the player's own](#a-remote-control-of-the-players-own),
  [what the keys do](#what-the-keys-do),
  [other TVs, monitors and sound systems](#other-tvs-monitors-and-sound-systems),
  [video performance](#video-performance-on-the-raspberry-pi-5)
- [Troubleshooting](#troubleshooting)

## Option A: build the package on the Pi

One-time setup (log out and in again afterwards, for the group):

```sh
doas apk add alpine-sdk git
doas addgroup $USER abuild
abuild-keygen -a -i -n
```

`abuild-keygen -i` installs your public key to `/etc/apk/keys`, so that
apk trusts the packages you build. Then:

```sh
git clone https://github.com/hofheinz/prmp.git
cd prmp
make apk        # builds and tests; the first build takes a while
make install    # = doas apk add --repository $PWD/dist/packages/local prmp
```

To upgrade later, run `git pull && make apk && make install` and see
[Upgrading](#upgrading). `make apk` packages the working tree as
it is, including uncommitted changes to tracked files. If you rebuild the
same version, raise the release number (`make apk PKGREL=1`) so that apk
sees an upgrade.

## Option B: download the package

Every successful build of `main` publishes the aarch64 package on the
[latest release](https://github.com/hofheinz/prmp/releases/latest),
tagged `vX.Y.Z`. Only the newest release is kept. The package is signed
with a throwaway key, so install it with `--allow-untrusted`:

```sh
url=https://github.com/hofheinz/prmp/releases/latest/download
wget -O prmp-alpine-aarch64.apk $url/prmp-alpine-aarch64.apk
wget -O SHA256SUMS $url/SHA256SUMS
grep prmp-alpine-aarch64.apk SHA256SUMS | sha256sum -c
doas apk add --allow-untrusted ./prmp-alpine-aarch64.apk
```

`sha256sum` checks that the download is complete and the one the release
lists (`OK`).

To upgrade, download and install the new package the same way; see
[Upgrading](#upgrading).

## After installing

1. Choose the parts you want in `/etc/prmp/prmp.toml`. Each part has a
   switch `enabled` in its section: `[music]`, `[radio]`, `[video]`,
   `[live_tv]`, `[online_video]`, `[photos]`, `[web]` and `[lights]`. Music
   and radio are on by default, the others off. The app shows a tab only for the
   parts that are on.

   For the music library, set `[music] path`. The `prmp` user needs read
   access to the music folder.

   A player without a music or video library sets `enabled = false` in
   that section, for example for radio and TV only:

   ```toml
   [music]
   enabled = false

   [video]
   enabled = false
   ```

   No path is needed then, the app shows no Music or Films tab, and
   prmpd does not look for the folders. After a change, restart prmpd.
2. On Wi-Fi, set `[network] interface = "wlan0"`: only devices in that
   interface's network may connect. The default is the wired `eth0`; `"*"`
   takes every interface. A cable is better for the player itself, as films
   and cable channels need a steady connection.
3. Start the service:

   ```sh
   doas rc-update add prmpd
   doas rc-service prmpd start
   tail -f /var/log/prmp/prmpd.log
   ```

   The package brings a logrotate rule for this log (weekly, four old
   logs kept); it takes effect once logrotate is installed
   (`doas apk add logrotate`, run daily by crond).

4. Pair the app: `doas prmpctl pair` shows a QR code, a code to type in,
   and a link for the desktop program. The app connects on port 7443 (TLS, with a self-signed certificate
   that the QR code pins). The first device becomes an administrator,
   later ones get the role *control*; `prmpctl pair --role admin|control`
   chooses. `prmpctl devices` lists the paired devices,
   `prmpctl devices role ID admin|control` changes a role, and
   `prmpctl devices remove ID` removes a device (it must pair again).
   Installing the app is described in
   [android/README.md](../android/README.md).

The service sets `/dev/cec*` to the group `video` if the device manager
left it to root alone. Sound (`/dev/snd/*`, group `audio`) and DRM
(`/dev/dri/card*`, group `video`) normally need nothing.

Mount the disk with the library read-only, e.g. in `/etc/fstab`:

```
UUID=…  /srv/music  ext4  ro,nosuid,nodev,noexec  0 2
```

prmpctl also controls playback: `play`, `pause`, `toggle`, `stop`,
`next`, `previous`, `seek 1:20:00` or `seek +5m`, `volume up|down|mute`,
and `tv-power on|off|toggle` for the TV itself. Each part of the player has
a command of its own (`videos`, `live-tv`, `recordings`, `online`, `radio`,
`photos`, `web`, `info`, `playlists`, `lights`, `keys`); by itself, it lists what
there is. `play` in each starts something, e.g.
`prmpctl live-tv play CHANNEL` (`--force` takes the TV over from another
source); `prmpctl stop` ends whatever plays. `prmpctl settings` lists the
settings the apps share and changes them, `prmpctl status` shows what
plays, and `prmpctl rescan` rescans the libraries. `prmpctl help COMMAND`
explains each command. For scripts, `--json` (with `status`) prints
everything the player says about itself.

To try the API with curl, get a token with `POST /api/v2/pair` and
`{"code":"…","device_name":"curl"}`, then e.g.
`curl -k -H "Authorization: Bearer $TOKEN" https://pi:7443/api/v2/status`.
[docs/API.md](../docs/API.md) describes the API.

prmpd keeps its own data (paired devices, settings, the TLS key and
more) in the state folder, `[state] dir`, by default `/var/lib/prmp`.

A few settings can be changed in the app as well as in the configuration
file (the file's head lists them). What is chosen in the app goes before the
file. When prmpd starts, its log names the settings of the file that do not
count for that reason ("chosen in the app, so prmp.toml does not count for: …").

## Upgrading

Install the new package as above, then restart prmpd:

```sh
doas rc-service prmpd restart
```

With a Bluetooth remote control, restart its service as well:

```sh
doas rc-service prmp-bluetooth restart
```

Until it is restarted, the version before goes on running. prmpd's log says so
within a minute (`prmpd was updated, but … runs until it is restarted`), and so
does `prmpctl status`.

Install the app of the same version too: each asks for the other's update if
they do not fit together.

prmp-mpv-rpi, if you use it, is a package of its own: install the new one as
well (see [video performance](#video-performance-on-the-raspberry-pi-5)). prmpd
warns at its start if mpv is too old for it (`mpv is older than …`).

The packages are built with the libraries of Alpine edge at that time. If `apk`
says that one is missing, bring the system up to date first
(`doas apk update`, `doas apk upgrade`).

apk keeps your edited configuration and writes the new default next to it as
`prmp.toml.apk-new`. The package also brings an older `/etc/prmp/prmp.toml` up
to the current format (`prmpd --migrate-config`) and keeps the old file as
`prmp.toml.v<N>` (or `.v<N>.1` and so on, if there is one already). What the
file switches on or off with `enabled` stays that way; the command prints which
parts are on and which are off. Nothing else in prmp writes this file.

A configuration file elsewhere you update yourself, or not at all: prmpd reads
an older one as it is.

```sh
prmpd --config FILE --migrate-config
```

If the file is a link into a folder that something else manages (a git
repository, a synchronised folder, a backup), the update is a change there too:
commit it or let it be synchronised, or the next checkout brings the old
settings back. prmpd notices an older copy by the backups beside the file and
says so in the log. At every start, the log names the file prmpd read, the
parts that are on and off, and those switched since the last start.

## Removing prmp

```sh
doas rc-service prmpd stop
doas apk del prmp
```

This leaves what is yours: the configuration in `/etc/prmp`, prmpd's own data
in `/var/lib/prmp` (paired devices, settings, playlists, the Zigbee network,
fetched details), its cache in `/var/cache/prmp` and the logs in
`/var/log/prmp`. Delete these folders if you do not want to install prmp again.
The libraries and recordings are never touched.

## Running prmpd as your own user

Besides the system service (user `prmp`, `/etc/prmp/prmp.toml`), prmpd
can be started by hand under any user:

```sh
mkdir -p ~/.config/prmp
cp /etc/prmp/prmp.toml ~/.config/prmp/prmp.toml   # and edit it
prmpd                       # or: prmpd --config FILE, or PRMP_CONFIG=FILE
prmpctl pair                # finds this user's prmpd
```

A user other than root reads `$XDG_CONFIG_HOME/prmp/prmp.toml`
(`~/.config/prmp/prmp.toml`) if it exists, or if there is no
`/etc/prmp/prmp.toml`. The state folder, the cache and the admin socket
then default to `$XDG_STATE_HOME/prmp` (`~/.local/state/prmp`),
`$XDG_CACHE_HOME/prmp` (`~/.cache/prmp`) and
`$XDG_RUNTIME_DIR/prmp/admin.sock`, unless the file sets them. prmpctl
uses that socket if it exists, else `/run/prmp/admin.sock`; `--socket` or
`PRMP_ADMIN_SOCKET` choose another.

The user needs the groups `audio`, `video`, `render` (where it exists:
it owns `/dev/dri/renderD*` on some systems, elsewhere `video` does),
`dialout` for a Zigbee stick and `input` for a remote control of the
player's own. Log in again after adding them (`id` lists
them). Port 7443 must be free, so do not run both at once.

Some devices may belong to root alone: `/dev` is made anew at each boot,
and mdev, for one, has no rule for HDMI-CEC. The TV is then not switched
on. The package's service `prmp-devices` gives `/dev/cec*` and the
hardware video decoder to the group `video` at each boot; for prmpd as
your own user, switch it on once:

```sh
doas rc-update add prmp-devices boot
doas rc-service prmp-devices start     # for now; then restart prmpd
```

At start, prmpd logs a warning for every device it cannot open, with what
to do.

| | System service | Own user |
|---|---|---|
| Starts | at boot, restarted by OpenRC | when you start it (or your own autostart) |
| Rights | dedicated user with only what it needs; other users' files out of reach | everything your user may read and write |
| Devices | groups and `/dev/cec*` set up by the package; console cleared | add yourself to the groups, switch on `prmp-devices`; console left as is |
| Config, state | `/etc/prmp`, `/var/lib/prmp`, logs in `/var/log/prmp` | in your home directory; log on the terminal |
| Good for | everyday use | trying things out, development, a second configuration |

Pairings, the library database and the metadata are separate for each
state folder. To move from one to the other, copy the state folder
(`[state] dir`) and, if it is elsewhere, the metadata folder
(`[metadata] path`).

## Music

### Playlists

`prmpctl playlists import list.m3u8 [--name NAME]` imports an M3U or M3U8
file. Its paths may be relative to the library, absolute paths under it,
or paths ending in `Artist_Album/file.opus`. `prmpctl playlists` lists the
playlists, and `prmpctl playlists export ID [FILE]` writes one as M3U8.
The app can do the same.

### Pictures of artists

Put `artist.jpg` (or `folder.jpg`) into an artist's folder
(`Artist/Album/…`), or `artist.jpg` next to an album. A `fanart.jpg` in
the artist's folder becomes a wide backdrop. Without a picture, the app
shows the artist's album covers.

The player can also download a picture from Wikimedia Commons, found by
the MusicBrainz ID. It keeps the picture with its author and licence in
the metadata folder (`artists/`). It does this only when you ask in the
app, never on its own, and not at all with `[downloads] enabled = false`.
On the player: `prmpctl artists picture NAME`,
`prmpctl artists candidates NAME` and `prmpctl artists pictures-missing`.

### Audible audiobooks

To play `.aax` files, put your own activation bytes (8 hex digits) into a
file that only `prmp` can read, and point
`[audible] activation_bytes_file` at it.

## Internet radio

Internet radio is on by default (`[radio] enabled`). It plays stations
from the [radio-browser.info](https://www.radio-browser.info) directory,
or any stream address, through the player's own sound output. Volume,
surround upmix and the lights work as for music. It needs mpv
(`doas apk add mpv`; no picture is involved). Without mpv, the Radio tab
stays hidden.

The player connects to a station only while it plays. Searching the
directory and fetching the logos of favourite stations need
`[downloads] enabled = true`. With the sandbox on, streams can be
received only on the ports in `[radio] tcp_ports`: 80, 443 and the usual
Icecast and Shoutcast ports 8000, 8080, 8443, 8888 and 9000. If a station
does not play and the log shows that mpv's connection was denied
("Permission denied"), add the station's port there.

Favourites and recent stations are kept on the player (`radio.db` in the
state folder) and shared by all paired devices. On the player:
`prmpctl radio search WORDS`, `prmpctl radio play NUMBER|ID|URL`,
`prmpctl radio favourites [add|remove]` and `prmpctl radio recent`.

## Films and series

Videos are played by mpv. Install it (`doas apk add mpv`), set
`[video] enabled = true` and `[video] path` to the folder with the disc
images (`.iso`) and video files, and restart prmpd. The app's Films tab
then plays them.

The package brings a font (`font-dejavu`). Without one, mpv shows no text
on the TV (position, messages, statistics, text subtitles), and prmpd
warns in its log.

A Kodi-style `ABC.nfo` next to `ABC.iso` gives the title, year, plot and
IMDb ID, and `ABC-poster.jpg` or `ABC.jpg` is used as the poster. Any
root element works, and so do Kodi's `movie.nfo` and `tvshow.nfo` for
the only video in a folder. For a disc of a TV series, use `<show>`
instead of `<movie>` and add `<season>` and `<disc>`, or name the image
like `Show-S2D3.iso`. Its episodes can then be chosen one by one.

prmp has a metadata file of its own, `ABC.prmp.toml`, which also holds the
numbers of a disc's episodes and the details looked up; see
[METADATA.md](../docs/METADATA.md).
`doas prmpctl videos export-metadata --to-library` writes one for every video
next to it and lists the `.nfo` files that are no longer read.

The app can look up more details. The player downloads them by the IMDb
ID (from Wikidata, Wikipedia and TVmaze) when you ask in the app, never
on its own, and not at all with `[downloads] enabled = false`.

Encrypted Blu-rays need libaacs and a `KEYDB.cfg` in `/etc/xdg/aacs/`.
Decrypted images, such as most backups, play as they are.

4K films need hardware decoding: see
[Video performance on the Raspberry Pi 5](#video-performance-on-the-raspberry-pi-5).

## Live TV

Live TV is played by mpv (install it as for films). Set
`[live_tv] enabled = true` and restart prmpd.

The player keeps one channel list, numbered in its order, which can mix
channels of every kind. In the app (Live TV tab → ⋮ → **Edit channels**) you can:

- import M3U playlists into it: enter the playlist's address (the player
  downloads it, which needs `[downloads] enabled = true`) or pick a file,
  then choose **Add to the list** or **Replace the list**;
- add single channels by their stream address;
- edit, move, hide or remove channels.

On the player: `doas prmpctl live-tv import [--add] FILE`,
`prmpctl live-tv list`, `live-tv add NAME URL [--at N]`,
`live-tv edit CHANNEL --name … --url … --guide-id …`,
`live-tv edit CHANNEL --hidden on|off`, `live-tv move CHANNEL PLACE` and
`live-tv remove CHANNEL`.

Channels over http, https or rtsp need their port in
`[live_tv] tcp_ports`. Multicast channels (`udp://@…`, `rtp://@…`) need a
router that forwards multicast (IGMP) to the player's network. Switch
channels in the app, or with CH+/CH−, the arrow keys and the number keys
of the TV remote.

### Cable TV through a FRITZ!Box Cable

A FRITZ!Box Cable (6591, 6660 or 6690, e.g. on Vodafone's cable network)
tunes the unencrypted DVB-C channels and streams them over RTSP. The
picture arrives as RTP over UDP, so no firewall on the Pi may block it
(the box refuses RTP over TCP; prmpd tells mpv to let ffmpeg choose,
`--rtsp-transport=lavf`, as mpv's own default is TCP).
The box's cable TV (DVB-C) function must be on and must have searched
for channels; AVM's help for your model says where to find this in the
box's settings. Add port 554 to `[live_tv] tcp_ports` and import the
box's own playlists with **Add to the list**:

- `http://192.168.178.1/dvb/m3u/tvhd.m3u`: the HD channels
- `http://192.168.178.1/dvb/m3u/tvsd.m3u`: the SD channels
- `http://192.168.178.1/dvb/m3u/radio.m3u`: radio (played as TV)

The box writes these lists for the channels it found in your area, so
the frequencies differ from place to place. On Vodafone's network the HD
list holds the public channels unencrypted: Das Erste HD, ZDF HD, 3sat
HD, arte HD, PHOENIX HD, KiKA HD, zdf_neo HD, ZDFinfo HD, tagesschau24
HD, ARD-alpha HD, ONE HD, and the regional programmes such as WDR HD
Köln, BR Süd HD, NDR FS NDS HD, hr-fernsehen HD, SWR BW HD, MDR Sachsen
HD, rbb Berlin HD, SR Fernsehen HD and Radio Bremen TV HD. The private
channels are encrypted in HD; some come unencrypted in SD (RTL, SAT.1,
ProSieben, VOX, kabel eins, RTLZWEI, …). An entry looks like this:

```
#EXTINF:0,Das Erste HD
#EXTVLCOPT:network-caching=1000
rtsp://192.168.178.1:554/?avm=1&freq=330&bw=8&msys=dvbc&mtype=256qam&sr=6900&specinv=1&pids=0,16,17,18,20,5100,5101,5102,5103,5106
```

The box has a few tuners (often four), one per frequency in use. So only
a few channels on different frequencies can play or record at the same
time; channels on the same frequency share a tuner. If none is free, the
box answers `503 Service Unavailable`, which the log and the recording
then show.

Leave `avm=1` in the addresses: with it, the box hands the tuner on when
you change channels. As this would stop another stream to the player,
prmpd leaves it out by itself for recordings, for teletext and for the
guide in the cable signal.

If the provider moves channels, import the lists again. A channel at an
address that is no longer sent stops working: remove it, or replace the
list.

Switching channels takes a second or two: the box tunes to the new
frequency (faster for a channel on the same one) and the picture waits
for the stream's next key frame. prmpd lets mpv analyse a stream for
1 s only (`--demuxer-lavf-analyzeduration=1`; a value of your own in
`[mpv] args` wins), as these channels list parts that never send and
FFmpeg otherwise waits 5 s for them. The log says how long each switch
took ("TV: "Das Erste HD" on screen after 2.1 s").

### The German public broadcasters' streams

The German public broadcasters' own streams use https (port 443, which
must be in `[live_tv] tcp_ports`). Most are only for viewers in Germany.
The package brings them as a playlist,
`/usr/share/doc/prmp/channels/de-public.m3u`. In the app, use its
address
`https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u`.
It holds Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo,
tagesschau24, ARD alpha and the regional programmes: BR Süd and Nord;
hr; MDR Sachsen, Sachsen-Anhalt and Thüringen; NDR Hamburg,
Mecklenburg-Vorpommern, Niedersachsen and Schleswig-Holstein; Radio
Bremen; rbb Berlin and Brandenburg; SR; SWR Baden-Württemberg and
Rheinland-Pfalz; WDR, and its regions Aachen, Bielefeld, Bonn, Dortmund,
Duisburg, Düsseldorf, Essen, Münsterland, Siegen and Wuppertal (the same
as WDR except while the *Lokalzeit* is on).

`doas prmpctl live-tv import --add /usr/share/doc/prmp/channels/de-public.m3u`
adds them; remove the ones you do not watch. The addresses come from the
broadcasters (as listed by [iptv-org](https://github.com/iptv-org/iptv)
and, for WDR's regions, [Kodinerds](https://github.com/jnk22/kodinerds-iptv))
and change now and then. Give a channel its new address with
`prmpctl live-tv edit NAME --url URL`, or in the app.

### TV guide

In the app, set the address of an XMLTV guide in
**Settings → TV & video → TV guide** (on an administrator device). Then tap
**Update the guide now**, or switch on **Update automatically**. On the
player: `doas prmpctl live-tv guide set URL --auto on` and
`doas prmpctl live-tv guide update`. The player fetches the guide only
when asked, or on the schedule of the automatic updates. The address is
usually https, so `[downloads] enabled` must be true and its port must be
in `[downloads] tcp_ports`. The player keeps the coming week for its
channels.

At each update the player pairs the guide's channels with its channel
list: by the channel's guide ID (`tvg-id` in a playlist), else by name,
ignoring case, spaces and an "HD" ("Das Erste HD" is "Das Erste"). New
channels therefore get their programmes at the next update. With
automatic updates on, the player reads the guide again a few minutes
after channels were added or renamed.

A channel whose name differs from the guide's (the FRITZ!Box's
"BR Süd HD" for "BR Fernsehen Süd") is paired by hand. Edit it in the app
and choose its guide channel (the list of them is known after the first
update), or use `prmpctl live-tv guide channels WORDS` and
`prmpctl live-tv edit CHANNEL --guide-id ID`.

Free XMLTV guides for German channels are published, for example, by
[epgshare01](https://epgshare01.online)
(`https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz`, about four
days ahead). Such free sources come and go, so check that the one you
choose is still updated. For the ARD channels (Das Erste and the
regional channels with their regional programmes, ONE, ARD alpha,
tagesschau24, phoenix) and arte, 3sat, KiKA, ZDFinfo and ZDFneo, the
player also fetches the ARD's own programme guide (from
`programm-api.ard.de`, about a week ahead) and uses it in their place:
long descriptions, pictures, subtitles and audio description, and the
programme's video in the ARD Mediathek once it has been on. It knows the
channels by their names ("WDR HD Köln", "BR Süd HD", "NDR FS HH HD");
`prmpctl live-tv guide set --ard off` switches it off.

For channels from a FRITZ!Box Cable (or another SAT>IP server) the
player also reads the guide the broadcasters send in the cable signal
(the DVB event information table): for ZDF, for example, and every other
channel the ARD guide does not cover. At each guide update it asks the
box for that part of the signal only, one frequency after the other, for
up to a minute and a quarter each. It does so only while the box is not
needed: not while a channel from it is on, nor while a recording runs or is
due within ten minutes; what is left is read a minute or so after live TV
is off. This needs a free tuner on the box and, like the picture, RTP over
UDP from the box (port 554 in `[live_tv] tcp_ports`).
`prmpctl live-tv guide dvb CHANNEL` shows what a channel's signal
carries; `prmpctl live-tv guide set --dvb off` switches it off.

The app loads the guide's pictures from the internet, most of them in full
HD. With **Small pictures** in **Settings → TV & video → TV guide**
(`prmpctl live-tv guide set --small-images on`) the player fetches those
for the next two days ahead of time and gives the app small copies, which
are there at once. For 25 channels it loads around 150 MB a day for this
and keeps about 50 MB in its cache folder. It does this for the first 30
channels of the list; `--small-images-channels N` sets another number (0:
all). The pictures of the others are fetched when someone scrolls to them.

A guide you make yourself works the same way,
for example with the grabbers of [iptv-org/epg](https://github.com/iptv-org/epg)
or WebGrab+Plus, on any computer that serves the file over http.

### Teletext

prmpd shows the teletext of the channel playing on the TV (the remote's
Text and colour keys) and in the app. It is on with live TV;
`[live_tv] teletext = false` switches it off.

- Channels whose broadcast carries teletext (cable, satellite, DVB-T
  through a router or a tuner) need ffmpeg (`doas apk add ffmpeg`):
  prmpd opens a second connection to the channel for it when you first look
  at teletext, and keeps it while the channel plays. A router with a limited
  number of tuners or sessions may refuse that second connection; then
  teletext stays empty (the app says so), and the picture goes on.
- Channels whose broadcaster has teletext on the web take it from there
  (needs `[downloads] enabled`), whatever their source: Das Erste (ARD
  Text), WDR, NDR, SWR (BW and RP), SR and ORF 1, 2, III and Sport +.
  This costs a few kB per page instead of a second connection. The
  channel's name decides ("WDR HD Köln", "ORF2E", "SWR RP HD"), or the
  guide channel it is paired with.
- Internet streams (HLS) carry no teletext; channels without a web
  site get none from them.
- For a FRITZ!Box (URLs with `pids=`), ffprobe (part of ffmpeg) looks
  at the channel once for a few seconds; the second connection then
  asks for the teletext alone, a few kB/s.

### Recordings

Set `[recordings] enabled = true` and `[recordings] path` to a folder
that the `prmp` user can write, on a disk with room (a USB 3 SSD is
ideal), and restart prmpd. The app then
offers **Record** in the TV guide and a list of recordings in the Live TV
tab.

Programmes are stored as sent (MPEG-TS, no transcoding). prmpd receives
multicast channels itself. Others (http, HLS) are copied by ffmpeg if it
is installed (`doas apk add ffmpeg`; it keeps all audio tracks),
otherwise by mpv (only the audio track it would play). Each recording
writes 1–2.5 MB/s (about 4–9 GB per hour in HD), which neither the
Pi 5's CPU nor a USB 3 SSD notices. 300 GB hold roughly 35–75 hours.

These settings in `[recordings]` limit and pad the recordings:

- `max_gb` caps the space all recordings take (default 300), and
  `keep_free_gb` keeps space free on the disk (default 20). A recording
  stops when either limit is reached.
- `max_parallel` limits simultaneous recordings (default 2).
- `start_early_minutes` and `end_late_minutes` pad each programme
  (default 2 and 5).

Next to every `.ts` file, a `.ts.json` note keeps the channel, title and
times, so a reinstalled player finds its recordings again.

On the player, `doas prmpctl recordings add 3 tatort` plans the next
programme on channel 3 (number, name or part of the name) whose title has
these words. `--at "tomorrow 20:15"` picks the programme on at that time,
and `--for 90m` or `--until 22:00` records a stretch of time without the
guide. `prmpctl recordings` lists the recordings, and
`prmpctl recordings cancel|remove|play ID` cancels, deletes or plays one.
`prmpctl live-tv programmes 3` shows the guide for channel 3.

## Online videos

YouTube and the other sites that [yt-dlp](https://github.com/yt-dlp/yt-dlp)
supports can be searched in the app's Online videos tab and played on the
TV by mpv. **This makes the player connect to the internet**, so it is off
by default. Install mpv and yt-dlp, set `[online_video] enabled = true`
and restart prmpd:

```sh
doas apk add mpv yt-dlp
```

The tab also searches the public broadcasters' Mediatheken (ARD with its
regional channels, ZDF, arte, 3sat, KiKA, phoenix, ORF, SRF and more):
prmpd asks the public index of MediathekViewWeb (`mediathekviewweb.de`)
and plays the programmes in mpv straight from the broadcasters (no
yt-dlp needed for them). Their pictures come from the programmes' pages,
fetched by prmpd for the app. That index has little of Swiss television, so
prmpd also asks SRG's own interface (`il.srgssr.ch`) for the programmes of Play
SRF, Play RTS, Play RSI and RTR, which yt-dlp plays.
`[online_video] mediathek_srg` names the ones to search (`["srf"]` for the
German ones only, `[]` for none). `[online_video] mediathek = false` switches
the whole search off. The Mediatheken also open as pages in the Web tab (see
below), but this search is quicker.

Many programmes are sent only to the broadcaster's own country. prmpd tries
each one found for a moment; the app leaves out those that do not play where the
player is, or shows them marked.

Sites change often, and an older yt-dlp then stops working for them:
searches or videos fail with an `ERROR:` from yt-dlp. Keep yt-dlp updated
with `doas apk upgrade yt-dlp`. If Alpine's package lags behind, install
yt-dlp's own release (a single file, e.g. `/usr/local/bin/yt-dlp`) and
point `[online_video] yt_dlp` at it. Newer yt-dlp versions need a
JavaScript runtime for YouTube (`doas apk add deno`, or Node.js; see
yt-dlp's documentation).

YouTube sends some videos only after a few seconds, the time of the
advertisement before them in a browser. The screen stays black that long, and
the log says `Waiting … seconds for the stream to become available`.
`HTTP error 403` in the log means that the site refused a video. prmpd then
tries once more; if it fails for every video, update yt-dlp.

`[online_video] format` chooses the stream. The Pi 5 decodes only HEVC
in hardware, and YouTube offers none, so online videos are decoded in
software. The default takes the best size up to 1080p: in VP9 at up to
30 frames per second, which looks clearly better than YouTube's H.264, and
in H.264 otherwise (60 fps videos: VP9 at 60 fps and AV1 are more work). If a
video has nothing that matches `format`, prmpd takes what there is up to 1080p. To
check what a video offers, run `yt-dlp -F URL`.

For a live stream, prmpd plays the format with picture and sound in one
that has the same height as the one chosen with `format`, rather than two
streams. prmpd's log says which, e.g. `online: 1920x1080 30.000 fps h264,
live, format 96`.

When YouTube answers "Sign in to confirm you're not a bot" (it does so
for an internet connection it sees many requests from; `yt-dlp -F URL`
on the player shows it), no YouTube video plays until it lets go, often
after some hours. The app then says so, and a list is not skipped
through. To get past it, give yt-dlp the cookies of a browser signed in
to YouTube. Use an account of its own: YouTube may block accounts it
takes for downloaders.

YouTube replaces these cookies again and again while one of its pages is
open in that browser, and a file exported before then no longer counts.
So export them from a session that is not used again:

1. Open a private window on your computer and sign in to YouTube.
2. In the same tab, open `https://www.youtube.com/robots.txt`. No other
   private tab should be open.
3. Export the cookies for youtube.com in Netscape format. A "cookies.txt"
   browser extension does this; it must be allowed in private windows.
4. Close the window without signing out.

Copy the file to the player, readable only by the user prmpd runs as
(`prmp` for the service), set

```toml
[online_video]
cookies = "/etc/prmp/youtube-cookies.txt"
```

and restart prmpd. Later, copy a newer file over the old one, as `scp`
does: prmpd reads it for each request and needs no restart. The browser of
the Web tab does not help here: Google refuses a sign-in in a browser that
another program controls.

prmpd uses the cookies only where the site wants a sign-in, so that the
account makes few requests. It asks without them first. Once YouTube has
asked for a sign-in, prmpd uses them at once for three hours, as otherwise
every video would begin with a refusal. Signed in, YouTube may offer yt-dlp
no format it can use for a video (a live stream, say); prmpd then asks once
more without them. yt-dlp gets a copy each time, as it writes back the
cookies it is given; the file itself is only read.

When the sign-in in the file no longer counts, the app says that the cookie
file has probably expired, and prmpd's log `the sign-in in the cookie file
has expired`. Export it again then.

If a video is choppy for some seconds now and then, prmpd's log says what it
saw then:

- `video: not smooth for about 15 s from 0:07:10: waited for data 3 times,
  6.2 s in all`: the site, or the internet connection, sent the video more
  slowly than it plays. YouTube slows down players that ask for a whole video at
  once; prmp-mpv-rpi asks for it in pieces since 1.8.0, and Alpine's mpv does so
  by itself.
- `… 180 pictures dropped (0 of them by the decoder); 31 s of it held in
  advance at the least; processor: 1500 of 2400 MHz, 84 °C, busiest: mpv 320 %`:
  the processor did not keep up. See whether another program is busy, or whether
  the Pi is hot or its power supply too weak. Otherwise use `height<=720`
  instead of `height<=1080` (three times) in `format`.

Options of your own for the profiles `software` and `software-hd`, or
`--framedrop=decoder+vo` in `[mpv] args`, can be the cause, too: see
[Display mode and profiles](#display-mode-and-profiles).

With the sandbox on, mpv and
yt-dlp can connect only to the ports in `[online_video] tcp_ports` (443
and 80).

Favourites, playlists and the history are kept on the player
(`online.db` in the state folder) and shared by all paired devices. On
the player: `prmpctl online search WORDS`, `prmpctl online play URL`,
`prmpctl online play --playlist ID`, `prmpctl online favourites`,
`prmpctl online playlists [ID]` and `prmpctl online history`.

Only a playlist (one of the player's or one from YouTube or another site)
goes on to its next video by itself; search results, favourites and the
history stop after each video. `prmpctl settings online_autoplay off` stops
that for playlists too (the app has the same switch in Now playing and in
Settings → TV & video).

## Photos

Photos from a folder on the player's computer: looked at in the app, put
together in albums, and shown on the TV as slideshows. They come from the
libraries people keep on their own computers with
[prmp Photos](../docs/DESKTOP.md), from phones, or are put there by hand.

```toml
[photos]
enabled = true
path = "/srv/photos"
```

- The folder may have any folders in it. JPEG, PNG and WebP work as they
  are; HEIC (as iPhones and some Android phones write it) and AVIF need
  ffmpeg: `doas apk add ffmpeg`.
- The `prmp` user (or yours, if prmpd runs as your own user) needs to read
  the folder. prmpd scans it at the start and whenever something changes in
  it. A folder that is another disk or comes over the network may not say
  when it changes; then **Look for new photos** (in the menu of the app's
  Photos tab) or `prmpctl rescan photos` helps.
- prmpd changes no photo and no folder that it did not make itself; it writes only
  into the two folders below. Albums are small text files in a
  folder of their own, `albums` in the metadata folder, or `[photos] albums`;
  [PHOTO-ALBUMS.md](../docs/PHOTO-ALBUMS.md) describes them, for other
  programs that want to read or write albums.

**The folders prmpd writes to** are within `path`: one for what phones send
(`[photos] uploads`, default `Uploads`) and one for the copies of people's
libraries (`[photos] libraries`, default `Libraries`). prmpd makes them itself if
it may write to `path`. If you made the library's folder by hand, make these two
as well, and let the `prmp` user write to them:

```sh
doas mkdir /srv/photos/Uploads /srv/photos/Libraries
doas chown prmp /srv/photos/Uploads /srv/photos/Libraries
```

Without a folder it can write to, the log says so, and app and prmp Photos do not
offer what needs it. `uploads = ""` and `libraries = ""` switch the two off.

**From people's computers**: with the desktop program prmp Photos, everyone keeps
their photos on their own computer, and the player has a copy of each library in
`Libraries/<name>`, kept up to date by itself. There must be room for all of them.
What is deleted in a library stays in `Libraries/.trash` for 30 days. Setting it up:
[DESKTOP.md](../docs/DESKTOP.md).

**From a phone**: uploading is switched on for each phone in the menu ⋮ of the
Photos tab. The photos are in `Uploads`, by device and month. If their owner has a
library, choose it there under **Into whose library**: the owner's computer then
fetches them, and `Uploads` does not grow. `prmpctl photos` lists what
waits there and for whom, `prmpctl photos sender "Anna's phone" anna` sets it. On a trip, a phone can send its photos straight to the
computer: [DESKTOP.md](../docs/DESKTOP.md#photos-from-a-phone).

A slideshow uses the remote control: left and right for the photo before and
after, OK to stop and go on, up and down for the date and the place in the
album, Back to close. A key can be given an album (**Settings → TV & video →
Remote control keys**). On the player:

```sh
doas prmpctl photos                          # the albums and folders
doas prmpctl photos create "Summer" --folder "2026/Summer"
doas prmpctl photos show "Summer"            # an album on the TV
doas prmpctl photos show --folder "2026"     # a folder, with those in it
doas prmpctl photos settings --seconds 12 --shuffle on
doas prmpctl photos hide
```

Slideshows need prmpd's own black screen (`[display] black_screen = true`,
the default).

## Web pages on the TV

Sites that stream live themselves (e.g. football by subscription) can be
shown full screen on the TV. prmpd runs Chromium in the kiosk compositor
cage and controls it. The app's Web tab keeps the list of pages, and the
phone or tablet becomes a touchpad and keyboard for signing in and
choosing the video. Streams with copy protection (DRM) do not play.

```sh
doas apk add chromium cage wlr-randr seatd
doas rc-update add seatd && doas rc-service seatd start
doas addgroup prmp seat      # the package does this if the group exists
```

Then switch it on and restart prmpd:

```toml
[web]
enabled = true
# mode = "1920x1080@50"   # the display mode for pages (4K is too slow on a Pi)
```

Try it by hand first, as the `prmp` user or yourself, on the console with
prmpd stopped: `cage -- chromium --kiosk https://example.org` should show
the page full screen. Pages keep their sign-ins in `web/profile` in the
state folder (`[state] dir`: by default `/var/lib/prmp/web/profile`, or
for prmpd run as your own user `~/.local/state/prmp/web/profile`). The
browser's messages go to `web/browser.log` there.

For prmpd run as your own user, the user needs the groups `seat` (seatd
gives it the screen and input devices; no login session or elogind is
needed), `video` and, where it exists, `render`. seatd must be running.
Log in again after adding groups (`id` lists them); a prmpd started
before that runs without them.

- **The browser ends at once**: prmpd's log quotes the last lines of
  `browser.log` ("the browser could not be started: it ended at once:
  …").
- **No picture, and `browser.log` says the seat could not be opened**
  (libseat: "No backend was able to open a seat"): seatd is not running,
  or the `prmp` user is not in the `seat` group. The package adds it
  when it is installed or upgraded, if the group exists then; with
  seatd installed later, run `doas addgroup prmp seat` (or upgrade
  prmp). Then restart prmpd (for your own user, log in again).
- **Chromium ends at once with a sandbox error**: prmpd's own sandbox
  forbids new privileges, so Chromium's setuid sandbox cannot start; its
  namespace sandbox needs unprivileged user namespaces (Alpine's kernels
  have them). If the kernel has them off, add `args = ["--no-sandbox"]`.
  The browser then still runs in a Landlock sandbox of its own (with
  `[security] sandbox = true`): it reaches only its folders (`web` in the
  state and cache folders), `/tmp`, the devices for picture, sound and
  input, and the system's files read-only, and connects only to
  `[web] tcp_ports`; prmpd's key, database and library stay out of reach.
  But its pages are no longer kept apart from each other: a page that
  breaks into the browser could read the cookies and logins of the other
  sites. So prefer turning user namespaces on.
- **Choppy pages**: lower `[web] mode` (e.g. `"1280x720@50"`).
  `mode = ""` keeps the TV's preferred mode.
- **Text too small (or too large)**: `[web] zoom` sets the pages' default
  size: `"auto"` (125 % in 1080p, 250 % in 4K) or a percentage from 25 to
  500, such as `150`. The touchpad's **−** and **+** change the size for
  each site (`prmpctl web zoom in|out|reset`), and the browser remembers
  it.
- **A site on another port**: add the port to `[web] tcp_ports` (default
  80 and 443).
- **Full screen does not work on a site**: set the page's **Full screen**
  in the app to *Video*, *Key* (often `f`) or *Button* with the CSS
  selector of the site's full-screen button.
- **Play outside the browser** (set for each page in the app) hands the
  page's stream to mpv, which plays it more smoothly. It needs mpv and
  `[video] enabled = true`. Use it only where the provider allows it. Of the stream's qualities, mpv plays the best
  within `[web] stream_limit`: `"auto"` (any size for HEVC, decoded in
  hardware; up to 1920x1080 for H.264 and the rest, decoded in software),
  `"none"` (no limit), or a size such as `"1920x1080"` or
  `"1280x720@50"`. With the display mode *Auto*
  (**Settings → TV & video → Display mode**), the TV switches to the stream's
  size and frame rate.

A page opens for browsing. Sign in and choose the video with the phone or
tablet as a touchpad for a pointer on the TV (**Touchpad**), then tap
**Watch on the TV** (or press ▶ on the TV remote). Previews that play by
themselves are left alone. For a page without previews,
**Start by itself** takes over as soon as a video plays.

On the player: `prmpctl web list`, `prmpctl web open 1`,
`prmpctl web add NAME URL` (`--auto` to start by itself) and
`prmpctl web watch`.

## Information pages

The weather, football results, fuel prices and motorway closures as pages
on the TV, shown over what plays or on the black screen. They are put
together in the app (Settings → TV & video → **Information pages**), which
can also give each page a key of the remote. Nothing is fetched until a page
is set up and shown. `[info_pages] enabled = false` switches the feature off;
it needs `[downloads]`, whose ports it uses (443).

Fuel prices need a free API key from
[Tankerkönig](https://creativecommons.tankerkoenig.de/), entered in the
app. prmpd keeps it in `state.db` and sends it to Tankerkönig only.

On the player:

```sh
doas prmpctl info list              # the pages and what is on them
doas prmpctl info show 2            # the second page on the TV
doas prmpctl info hide
doas prmpctl info picture page.png  # the first page as a picture file
doas prmpctl info export > pages.json
doas prmpctl info import pages.json
```

A page whose provider does not answer says so; the log names the provider
(`information page, weather: …`). With
`export RUST_LOG="info,prmpd::info=debug"` in `/etc/conf.d/prmpd` (and a
restart) it also has the address and the error. Data stay for a while after
a failure, with their age.

Without a playing video a page needs prmpd's own black screen
(`[display] black_screen = true`, the default).

## Lights

prmpd drives Zigbee lights itself (experimental), through a ConBee II or
ConBee III USB stick. Nothing else needs to be installed.

1. Plug the stick into a USB 2 port, ideally on a short extension cable
   away from the Pi. USB 3 ports disturb 2.4 GHz radio.
2. Set `[lights] enabled = true` and `[lights] zigbee_device = "auto"`
   (or a path such as
   `/dev/serial/by-id/usb-dresden_elektronik_ConBee_III_...`) and restart
   prmpd. The package puts the `prmp` user in the `dialout` group, which
   the stick needs. The app then shows a Lights tab.
3. Add bulbs and remotes with **+** (**Add device**) on the Lights tab;
   this needs an administrator device. The guide there explains how to
   reset each kind. IKEA Tradfri bulbs must leave the IKEA gateway: switch
   each one off and on six times, and it blinks and joins.
4. Create rooms, put the lights and remotes into them, and save scenes.

On first start, prmpd forms a new Zigbee network with a random network
key on channel `[lights] zigbee_channel` (15 by default; 15, 20 and 25
interfere least with Wi-Fi). It keeps the network, the joined devices,
their names and groups in `zigbee.json` in the state folder. Keep that file:
without it, all devices have to be paired again. Which groups are rooms, the
remotes of each room, scenes, palettes and routines are in `lights.json`
beside it.

If the stick is unplugged, prmpd reconnects within about ten seconds once
it is back. If it comes back under another device name (another stick,
another port), restart prmpd. If something does not work, see
[Troubleshooting](#lights-1).

### Music lights

For lights that follow the music, open **Music lights** in the Lights
tab's menu (or in **Settings → Music & sound**). Choose a room and the effect,
and adjust **Send early by** until the pulses match what you hear. The
sync test makes this easier: **Music lights → Test and diagnostics →
Timing (sync test)** plays a click and a flash every second; move the
slider until they coincide. On the player: `prmpctl lights test sync`.

### Zigbee2MQTT instead

An existing Zigbee2MQTT can be used instead of prmpd's own coordinator:
leave `[lights] zigbee_device` empty and set
`[lights] mqtt_host = "127.0.0.1"`. Mosquitto and Zigbee2MQTT then run
separately, and the `zigbee2mqtt` user needs the `dialout` group. Only
one of `zigbee_device` and `mqtt_host` can be set. A configuration
migrated from an earlier version keeps its `mqtt_host`. To switch to
prmpd's own coordinator, set `zigbee_device = "auto"` and
`mqtt_host = ""`, stop Zigbee2MQTT, and pair the devices again.

## The metadata folder

The player keeps data fetched online as plain files in the metadata
folder, `[metadata] path` (by default `metadata` in the state folder,
`/var/lib/prmp/metadata`; see the `README.txt` there):

- details and posters of films and series, pictures of artists and the
  TV guide, which the player downloads when asked in the app;
- the photo albums (`albums`), which are made by hand: keep a copy of them;
- lyrics and MusicBrainz pages that the apps fetch online.

The libraries are never written to, apart from the two folders for photos from
phones and computers. To keep the fetched data across reinstalls, point `[metadata] path` at a folder that your
backups include. The apps then read the data from the player instead of
fetching it again. **Settings → Player → Fetch all missing details now**
in the app (or `doas prmpctl videos lookup-missing --lang de` for films
and series) fills the folder in one go.

## Switching the TV off and on

Switching the TV off stops live TV, radio and web pages (nothing is received
in the meantime). A film, a recording or music pauses (`[cec] tv_standby`).

By default (`[cec] tv_on = "live_tv"`), switching the TV on again starts
live TV on the last channel, whatever was on before; a film keeps its
position. With `[cec] tv_on = "resume"`, live TV or radio start again afresh,
and a film or music waits, paused. With `tv_on = "blank"`, nothing starts,
and a paused film stops, keeping its place. The app's settings override the file:
**Settings → TV & video → When the TV switches off during a film or
music** and **When the TV comes back on**.

If nothing was on before, nothing starts by default, and the screen stays
black. `[cec] tv_on_idle = "live_tv"` starts live TV then, on the channel
watched last or else the first one of the list; `"radio"` starts the
station played last or else the first favourite. In the app: **When the
TV comes on and nothing was on before**. This applies when prmpd has seen
the TV go off (or it was off when prmpd started). If the TV showed another
device before, prmpd waits until the TV shows the player. **TV on** in the
app and `prmpctl tv-power on` start it at once, whenever nothing is on.

The TV switching to another input or to one of its own apps counts the
same (`[cec] pause_on_source_change = true`, the default): live TV stops,
a film pauses, and when the TV shows the player again, `tv_on` decides
what starts. A TV that switches to its apps without telling the other
devices is not noticed.

If the TV comes on showing another device (it says so on the CEC bus),
nothing starts until it selects the player. Some TVs do not say which
input they show. Then prmpd starts at once, and the TV switches to the
player. If another device (a game console, a receiver) should win, let
prmpd wait for it:

```toml
[cec]
tv_on_wait_ms = 3000
```

## A remote control of the player's own

A Bluetooth remote, such as one left over from a streaming box, can work
the player directly. Linux presents it as an input device, and
prmpd takes its keys: arrows, OK, back (during live TV: the channel
watched before), play and pause, the number,
channel and colour keys do what the TV remote's keys do (the guide and
teletext on the TV, web pages), and unlike those, power switches the TV
on and off over CEC, the volume keys set the soundbar's volume, and the
subtitle key switches subtitles. A voice (microphone) key does not work.
Each key can be given another function (see [What the keys do](#what-the-keys-do)).

Pair it once:

```sh
doas apk add bluez
doas rc-update add bluetooth
doas rc-service bluetooth start
doas rc-update add prmp-bluetooth      # keeps it connected through short breaks
doas rc-service prmp-bluetooth start
doas rfkill unblock bluetooth
echo uhid | doas tee -a /etc/modules   # Bluetooth remotes need the uhid module,
doas modprobe uhid                     # loaded before they connect
bluetoothctl
```

In `bluetoothctl`: `power on`, `agent on`, `default-agent`, `scan on`;
then put the remote into pairing mode (its manual says how, often by
holding two keys until a light blinks; switch off the box it belonged to
first, or it takes it back). When it shows up (`[NEW] Device …`):
`pair ADDRESS`, `trust ADDRESS`, `connect ADDRESS`, `quit`.

The user prmpd runs as needs the group `input` (the package adds `prmp`
to it; for your own user: `doas addgroup $USER input`, then log in
again). prmpd's log then says `remote control "NAME" connected`. The
remote sleeps after a while and connects again at the next key press;
prmpd finds it again by itself.

If the keys do nothing, prmpd's log tells where to look:
`remote control "NAME" gone` and `Bluetooth: no connection any more` mean
that the remote has lost touch, and only it can come back: press a key close
to the player, or put it into pairing mode again (it stays paired).
`Bluetooth: 1 connection` without `remote control "NAME" connected` after it
points at the player instead: the `uhid` module or the group `input` above.
Every Bluetooth device counts as a connection, so also a phone or a
loudspeaker.

Some remotes ask for a connection that counts as lost after a few seconds
without an answer, and do not come back by themselves after such a loss,
only in pairing mode. A hand around the remote or a weak signal is then
enough to lose it. The service `prmp-bluetooth` raises that time to
32 s, the most Bluetooth allows, for every device that rests between its
answers to save power. Keys pressed during a break arrive together after
it. The service also says goodbye to the remote before Bluetooth stops, at
a restart or when the player shuts down, which takes some 5 s:
Linux switches Bluetooth off so quickly that a resting remote misses the
goodbye, takes the connection for lost and stays away. To add the service
to a player whose remote is paired already:

```sh
doas rc-update add prmp-bluetooth
doas rc-service prmp-bluetooth start
```

Some seconds later the system log says that it takes care of the remote:
`doas grep prmp-bluetooth /var/log/messages`. It needs Linux 6.11 or newer.
To restart Bluetooth, use `doas rc-service bluetooth restart`, which
restarts this service too; after `stop` and `start`, start it again as well.

By default prmpd takes every Bluetooth input device; `[input] devices`
names the ones to take instead (parts of their names; a USB remote must
be named), and `[input] enabled = false` leaves them all alone. A key
that does nothing by itself (such as a remote's app keys) is named in the
log the first time it is pressed: `remote control "NAME": the key KEY_…
does nothing unless assigned`.

## What the keys do

Every key that reaches prmpd can be given a function, those of the TV's
remote (over HDMI-CEC) and those of a remote of the player's own alike.
The easiest way is the app: Settings → TV & video → **Remote
control keys**, then **Press a key**. The same on the player:

```sh
doas prmpctl keys learn                       # press a key: what is it called?
doas prmpctl keys learn channel:Arte          # … and give it a function at once
doas prmpctl keys set red info_page           # the red key: the first information page
doas prmpctl keys set app2 guide_page         # an app key: the illustrated TV guide
doas prmpctl keys set red_long lights_off     # held down: all lights off
doas prmpctl keys set app1 "station:My station"
doas prmpctl keys                             # what is assigned
doas prmpctl keys reset red                   # as usual again
```

`prmpctl keys names` lists the keys that have a name, `prmpctl keys actions`
what they can do, and `prmpctl keys actions channel` the channels to choose
from. Some functions take a value after a colon: a number (`seek_back:30`,
`volume:40`, `teletext:100`) or a name, written as in the app or as its
number in the list (`channel:Arte`, `channel:155`, `scene:Evening`). `none`
switches a key off, `key:NAME` lets it act as another key, and `usual` gives
it its own function back.

Keys without a name of prmp's own go by Linux's (`KEY_PROG1`), or by the code
the remote sends if Linux has none either (`usage_c0077`). The four app keys
of some TV-box remotes are app1 to app4, in reading order. `_long` behind a
name means the key held down for 0.6 s. The TV's remote can do that only if
the TV reports when a key is let go; prmpd's log at the level `debug` shows
each key as it arrives.

The digits of a channel number wait 2 s for more, and the TV shows the number
meanwhile. Both times can be changed in the app, or with
`prmpctl keys times --number-wait 1.5 --long-press 0.8`.

The configuration file can hold all this as well, for instance to set up
several players alike. What is assigned in the app or with `prmpctl` goes
before it:

```toml
[input]
keys = { red = "info_page", app1 = "channel:Arte", app1_long = "radio" }
number_wait = 2.0
long_press = 0.6
```

`prmpctl do ACTION` carries out a function at once, without any key, for
example from a script or a cron job (`prmpctl do lights_off`).

## Other TVs, monitors and sound systems

prmp is developed with a TV and a 5.1 soundbar on the TV's eARC port.
Other TVs, monitors and sound systems work too; this section
collects what differs between them.

### CEC: switching the TV on, the TV remote

- Turn on CEC in the TV's settings. Its name differs by brand: Anynet+
  (Samsung), SimpLink (LG), Bravia Sync (Sony), EasyLink (Philips),
  Viera Link (Panasonic), Aquos Link (Sharp), Regza Link (Toshiba); else
  look for "HDMI control" or "CEC". It is often off by default. Some TVs
  have a separate setting for being switched on by a device ("auto power
  on").
- A TV without CEC, or with CEC off: prmpd plays without switching the
  TV on, and the log says `CEC: cannot wake the TV`. A display that never
  takes part in CEC, such as a computer monitor, is noticed after the
  first try, and prmpd does not wait for it again.
- The TV remote: which keys a TV passes on differs by brand and model.
  Some pass only the arrow keys, OK and back, or only while their own
  menus are closed. The app is the remote that always works, and a
  Bluetooth remote of the player's own has all its keys
  ([A remote control of the player's own](#a-remote-control-of-the-players-own)).
- Panasonic TVs (VIERA Link) pass on only the play keys of their remote
  unless the device answers as a Panasonic device and says that a menu
  of its own is shown, and they announce standby in a message of their
  own. prmpd does all this when the TV says it is a Panasonic
  (`CEC: a Panasonic TV (VIERA Link): answering as a Panasonic device …`
  in the log). With VIERA Link off, or Power off Link
  off, the TV does not say when it goes to standby.
- Some TVs go to standby without saying so on the CEC bus and only switch
  off the Pi's HDMI input (hotplug). prmpd then pauses as for the TV's
  own standby once the input has been gone for 8 seconds
  (`CEC: no hotplug for 8 s: the TV is off`).
- A TV's own timer (standby after some hours without a key press) can
  end a long film. With `[cec] tv_standby = "rewake"`, prmpd switches
  the TV on again; set `rewake_min_on_minutes` a little below the TV's
  timer ([Switching the TV off and on](#switching-the-tv-off-and-on)).
- The TV comes back on after it was switched off: the log says whether prmpd
  did it, and why. `TV went off (…): by itself, after hours without a key:
  waking it again` is `tv_standby = "rewake"` at work. `TV on (…): …` means
  that the TV said it is on, and confirmed it when asked. Without either, and
  without `waking the TV` or `switching the TV on, as asked`, it was another
  device or the TV itself.

### Picture

- 4K at 50 or 60 Hz and HDR need the TV's enhanced mode on the Pi's HDMI
  input: *Input Signal Plus* (Samsung), *HDMI Ultra HD Deep Colour* (LG),
  *HDMI signal format: Enhanced* (Sony); other brands have a similar
  setting. Without it, the TV offers no 4K modes above 30 Hz and no HDR.
- The display mode *Auto* chooses among the modes the TV announces, in
  the shape of its screen (16:9, 16:10, 21:9). It works with TVs that
  have no 1080p (720p panels) and with 60 Hz-only TVs. If a TV or
  monitor scales a mode badly, set a fixed one
  (`prmpctl settings video_mode` lists them).
- A narrow border of the picture is missing: the TV enlarges the picture and
  cuts off its edges (overscan). Switch this off for the Pi's input. The
  setting is usually among those for the picture format or the HDMI input;
  its name differs, such as *Just Scan*, *Screen Fit*, *Full Pixel*,
  *Unscaled* or a "pure" or "direct" HDMI mode.
- Web pages: `[web] mode = "1920x1080@50"` suits European TVs. A TV
  without that mode gets the nearest one (the same size at another rate,
  else the largest smaller mode), and the log says which
  (`web: the TV has no mode …`). In 60 Hz regions, set
  `mode = "1920x1080@60"`.
- HDR (`[mpv] hdr_mode = "passthrough"`): HDR10 films need a TV that
  announces HDR10, HLG videos (broadcast HDR) one that announces HLG.
  Otherwise prmpd converts them to SDR.
- Two displays connected (a monitor and a TV, or both HDMI ports): set
  `[display] connector` to the TV's port. If the name does not exist,
  the log lists the names there are. On the second port
  (`connector = "HDMI-A-2"`), with the audio and CEC devices at their
  defaults, prmpd takes the sound and CEC of that port itself.
- Without CEC, prmpd checks every 30 seconds whether a display has been
  connected or switched on, and then shows its black screen (with CEC,
  the TV says so at once).
- A TV behind an HDMI switch or a long cable may announce no modes or
  wrong ones (its EDID). Connect it directly once and save its EDID:
  `ls /sys/class/drm` shows the output's name, e.g. `card1-HDMI-A-1`;
  `cat /sys/class/drm/card1-HDMI-A-1/edid > /lib/firmware/edid/tv.bin`
  (as root, after `mkdir -p /lib/firmware/edid`). Then add
  `drm.edid_firmware=HDMI-A-1:edid/tv.bin` to the line in `cmdline.txt`
  and reboot. `edid-decode` (package `v4l-utils`) shows what an EDID
  contains.

### Sound

- Through the TV (ARC): the TV passes on stereo and the compressed
  formats AC-3 and E-AC-3, but often announces more than the soundbar
  behind it takes. If a film stays silent, set
  `[mpv] audio_passthrough = "ac3,eac3"`. Music in 5.1 needs eARC.
- eARC, or a receiver between the Pi and the TV: multichannel PCM and
  the formats the device announces. prmpd passes through only those
  (the HDMI device's ELD) and lets mpv decode the rest. `truehd` and
  `dts-hd` in `audio_passthrough` are not tested on the Pi 5; with
  `dts` alone, a receiver gets only the DTS core of DTS-HD tracks.
- Volume (`[audio] volume = "auto"`): the app's buttons send CEC volume
  keys to the TV (`[cec] volume_target = "tv"`) or to the soundbar or
  receiver (`"audio_system"`), and to the other one if the first does
  not answer. `"auto"` (the default) is `"tv"`, except with a Panasonic
  TV: such TVs acknowledge volume keys from a player without acting on
  them, so they go to the soundbar first. The log says where they go
  ("CEC volume: to …"). If neither answers, the player's own volume stands in
  until one does. For active speakers or a monitor, set
  `volume = "software"`.
- A soundbar that goes to standby while nothing is heard: prmpd asks it to come
  back when sound starts again. The log says so ("CEC: sound after a silence:
  …"). One that takes neither request stays silent until its own remote or the
  TV switches it on; if it can, switch off its automatic standby.
- The volume on the TV: when it changes, a card shows it over the video
  or web page. By CEC the player asks the TV or soundbar for its
  level; many do not answer, and the card then says only "Louder",
  "Quieter" or "Mute on or off" (the log says "CEC volume: … says its
  level" for one that does). For a TV that shows its volume by itself,
  switch the card off in the app (**Settings → TV & video → Show the volume on
  the TV**) or with `[audio] volume_on_tv = false`. Music and radio have
  no picture to show it on.
- A USB sound card or DAC: set `[audio] device`, e.g.
  `"plughw:CARD=Device,DEV=0"` (`aplay -L` lists them). The player plays
  at 48 kHz; `plughw:` converts for devices that need another rate.

## Video performance on the Raspberry Pi 5

The Pi 5 decodes only HEVC (H.265) in hardware. H.264, VC-1 and MPEG-2
are always decoded by the CPU, which manages them up to 1080p. 4K (UHD
Blu-ray, HEVC) plays smoothly only with the hardware decoder, and
Alpine's ffmpeg cannot use it yet: that needs the Raspberry Pi's FFmpeg
patches (V4L2 requests). Without them, mpv decodes 4K in software, and
the picture stutters whatever the settings.

**prmp-mpv-rpi** is mpv built with the FFmpeg that Raspberry Pi OS uses,
for aarch64. It is installed next to Alpine's mpv
(`/usr/lib/prmp-mpv/mpv`, also as `prmp-mpv`) and replaces nothing. It
uses Alpine's libraries, those of edge as it stood when the release was
made. If `apk` cannot find a library, upgrade Alpine first; if a later upgrade
of edge breaks the package, take the newer release's file or build it yourself.

```sh
doas apk add --allow-untrusted ./prmp-mpv-rpi-alpine-aarch64.apk
doas rc-service prmpd restart
```

To build it on the Pi, run `make apk-mpv-rpi` (about half an hour).
prmpd uses it while `[mpv] program = "auto"` (the default). The log
says which mpv it starts, and warns if that is older than 0.42: this
package is updated apart from prmp's. Keep `--hwdec=auto-safe` in `[mpv] args`.

Check that it works:

- `v4l2-ctl --list-devices` (package `v4l-utils`) lists `rpi-hevc-dec`.
  If not, add `dtoverlay=vc4-kms-v3d` to `config.txt`. The decoder needs
  no further overlay; `bcm2835_codec` is the Pi 4's codec and plays no
  part on the Pi 5.
- The app's video info (in Now playing) shows the decoder. Or stop the
  service, run
  `prmp-mpv --no-config -v --vo=gpu --gpu-context=drm --hwdec=auto-safe FILE`
  as the `prmp` user, and look for "Using hardware decoding (drm)".
- The service `prmp-devices`, which the service `prmpd` starts, gives the
  `video` group the decoder and its DMA heaps (`/dev/video*`,
  `/dev/media*`, `/dev/dma_heap/*`). If mpv logs "Unable to open any
  dma_heap device", check their group.

### Display mode and profiles

The HDMI display mode for videos is a setting in the app
(**Settings → TV & video → Display mode**) or
`prmpctl settings video_mode`. With *Auto* (the default), prmpd switches the
TV to a mode with the film's frame rate before mpv starts: a 24p Blu-ray plays in 1080p at 23.98 Hz,
a 4K film in 2160p at 23.98 or 24 Hz, a PAL DVD or European TV channel
at 50 Hz, and an NTSC DVD at 59.94 Hz. It uses only the TV's progressive
modes of its own shape, from 1080p up. mpv scales SD and 720p, which
looks better than most TVs' scaling and saves mode changes. The mode is
changed while the screen is still black, and prmpd waits for HDMI to
settle before it starts mpv.

prmpd reads the format from the Blu-ray's playlist or the DVD's IFO. For
a file, it lets mpv open it briefly and decode its first picture. For an
online video, yt-dlp says it. A live TV channel is known from its last play.
A fixed mode (`prmpctl settings video_mode` lists the TV's modes) is used for
every video. A `--drm-mode` in `[mpv] args` overrides the setting.

prmpd also picks option **profiles** by the kind of video. The log shows
them ("video: … display 1920x1080@23.98; profiles software"), and so
does the app's Now playing:

- `hevc` (decoded in hardware): `--deband=no --scale=bilinear
  --cscale=bilinear --dscale=bilinear`;
- `software` (every other codec: H.264, VP9, MPEG-2, VC-1):
  `--vd-lavc-threads=4`;
- `software-hd` (software decoding above 720 lines): `--vd-lavc-fast`;
- `software-hd-local` (in addition for such files and discs, not for
  streams): `--vd-lavc-skiploopfilter=all`, which skips H.264's
  deblocking filter. That costs little picture at the high bitrates of
  discs; streams (live TV, online videos) keep the filter, their low
  bitrates look blocky without it;
- `hdr` (an HDR film, with mpv tone-mapping to SDR):
  `--tone-mapping=clip --hdr-compute-peak=no`. Not used when
  `[mpv] args` ask for an HDR output (`--target-trc=pq`).

`[mpv.profiles]` replaces a profile's options (`software = []` switches
it off); see `prmp.toml.example`. A profile set there stays as it is when a new
version has better defaults, so leave out what you did not change on purpose.
Do not use `--framedrop=decoder+vo`: the decoder then leaves out pictures when
it is late, and mpv's manual warns that this can make playback unwatchably
choppy. `[mpv] args` apply to every video and
win over the profiles, so options like `--deinterlace=auto` belong
there. HDR, and the codec of streams, is known only once mpv decodes.
Such a profile is then set while the video plays; options that only act
when the decoder starts (`vd-lavc-*`) take effect from the next video.

**Black bars** around the picture (a 2.35:1 film on a 16:9 DVD, a 4:3
programme in a 16:9 frame) are found and cut away while the video plays,
after about 10 s. By default this happens for DVDs;
**Settings → TV & video → Black bars** chooses *Keep them*,
*Remove on DVDs* or *Remove whenever possible*. It works only for video
decoded in software, not for HEVC decoded in hardware. Now playing has
the same as a button (**Zoom**), along with aspect ratio, deinterlacing,
picture quality, audio delay and mpv's statistics. Keys of
the remote can be given these functions too
([What the keys do](#what-the-keys-do)).

If **jumping** in some recordings shows blocky artefacts for a moment,
try `--hr-seek=yes` in `[mpv] args`. mpv then also decodes the 10-second
jumps (arrow keys, the app's ±10 s) from the previous key frame up to the
exact position, as it already does for a jump to a position on the app's
bar. A jump then takes a little longer. Broadcasts that refresh the
picture gradually instead of with key frames may still show a few such
frames.

On a jump, on continuing and on a chapter change, a card on the TV shows the
position and the time for 2.5 s, on a pause for 4 s.

More that can help, especially for 4K HDR:

- `dtoverlay=vc4-kms-v3d,cma-512` in `config.txt`: 4K frames need more
  contiguous memory than `cma-256`.
- `--hwdec=drm-copy` in `[mpv] args` if the picture is wrong with `drm`.
- Keep the CPU at full speed while playing: `echo performance |
  doas tee /sys/devices/system/cpu/cpufreq/policy0/scaling_governor`.
- Experimental, for the lightest load: the frames go straight to a
  display plane, without the GPU:
  `--vo=gpu --gpu-context=drm --hwdec=drm --gpu-hwdec-interop=drmprime-overlay
  --drm-drmprime-video-plane=primary --drm-draw-plane=overlay`
  (subtitles and what prmpd shows over the picture may then be missing).

These options were chosen from the hardware's documentation and others'
reports. They have not been measured with prmp.

### HDR films on an HDR TV

By default mpv converts HDR films (UHD Blu-ray) to SDR (the `hdr`
profile). With prmp-mpv-rpi, the TV can show them as HDR instead:

```toml
[mpv]
hdr_mode = "passthrough"
```

For an HDR film, prmpd then lets the decoded frames go straight to a
display plane, unconverted and without the GPU. mpv tells the TV that
the picture is HDR (HDR10 metadata, BT.2020), with
`--drm-video-colorspace`, a patch of prmp's to mpv. The GPU only draws
subtitles and what prmpd shows, on a plane above. For these films prmpd sets
`--vo=gpu` itself, whatever `[mpv] args` say.

prmpd does this only if the TV announces that kind of HDR in its EDID
(HDR10 for films, HLG for HLG videos such as broadcast HDR) and the mpv in
use has the option. Otherwise the video is converted as before, and the
log says why. Other videos are not affected. The log shows
`profiles hevc+hdr-passthrough`.

`--vo=gpu-next` with `--target-colorspace-hint=yes`, mpv's own way, does
not work on the Pi 5: 10-bit video then shows as a pink picture.

### Videos from a USB hard disk

Some hard disks, often external ones, can be heard each time they start
a new read. A large cache, filled in bursts, makes them read less often.
Put such options in `[mpv] file_args`, not in `args`. They then apply
only to videos from files (films, disc images, recordings), and live TV
keeps the buffer that prmpd sizes for pausing it.

```toml
[mpv]
file_args = ["--cache=yes", "--demuxer-max-bytes=1GiB", "--demuxer-hysteresis-secs=30", "--demuxer-max-back-bytes=128MiB"]
```

With 1 GiB, a Blu-ray is read about every 3 minutes. On a Pi with 4 GB,
use 512–768 MiB instead. Raising the disk's read-ahead
(`blockdev --setra 8192 /dev/sda`, again after each boot) makes each
read larger.

## Troubleshooting

prmpd's log says what it does and why: `/var/log/prmp/prmpd.log` for the
service.

### The player

- *"Landlock not available: running without sandbox"*: prmpd works
  normally, only without its self-sandbox. Landlock is a kernel feature
  that any process may use without privileges; no package or group is
  missing. The log line says which case it is:
  - "built without Landlock": the kernel lacks
    `CONFIG_SECURITY_LANDLOCK` (`grep LANDLOCK /boot/config-*` shows it).
    Only another kernel helps.
  - "Landlock but it is off": Landlock is built in, but not in the
    kernel's list of security modules. Add it to that list on the kernel
    command line. `cat /sys/kernel/security/lsm` shows the current list,
    e.g. `capability,yama`. On the Pi, append
    `lsm=capability,yama,landlock` (the current list plus `landlock`) to
    the single line in `cmdline.txt` on the boot partition, and reboot.
    The log then says `Landlock sandbox fully enforced`.
- *Playback stopped and nobody knows why*: the log names who asked
  (`stopped by the device "Kitchen tablet": the channel "1  Arte"`, `stopped
  by the Stop key: …`, `TV went off …`). What ended without being asked to is
  logged as `"…" is over (…)`, with mpv's reason.
- *Running as a user, videos load for ever and the TV stays off*: look
  for warnings about `/dev/dri/…`, `/dev/snd/…` or `/dev/cec0` at the
  start of the log, and for `mpv:` lines; see
  [Running prmpd as your own user](#running-prmpd-as-your-own-user). Make
  sure the service is stopped (`doas rc-service prmpd stop`): its prmpd
  and mpv keep the display and HDMI sound busy. Running
  `mpv --no-config --vo=gpu --gpu-context=drm --hwdec=auto-safe FILE` as
  the same user, outside any desktop session, shows mpv's own errors.
  prmpd gives up after a minute without a picture, and the app shows the
  error.
- *Console visible between videos*: the init script clears tty1 at start
  (`PRMPD_CLEAR_CONSOLE` in `/etc/conf.d/prmpd`). Adding
  `consoleblank=0 vt.global_cursor_default=0` to `cmdline.txt` hides the
  cursor at boot as well.

### The TV

- *The TV does not switch on* and the log says
  `CEC physical address invalid, logical address None`: the TV drops HDMI
  hotplug in standby, so the Pi has no CEC address. prmpd then wakes it as
  "unregistered" (`waking the TV (no CEC address yet …)`) and takes the
  address once the TV is on.
- *Another TV or soundbar, or a TV without one*: see
  [Other TVs, monitors and sound systems](#other-tvs-monitors-and-sound-systems).
  Without CEC the log warns `CEC: cannot wake the TV (…: CEC off on the
  TV?)` and prmpd plays without switching the TV on. A TV without a 5.1
  soundbar takes stereo only: prmpd then plays music in stereo
  (`the output device takes 2 channels: stereo instead of …`), and a TV
  that does not announce its formats gets only AC-3 passed through. Behind
  a receiver (Pi → receiver → TV), the TV switching to the receiver counts
  as showing the player.

### Films, live TV, recordings

- *"mpv could not play it"*: the log has mpv's own error messages
  (`mpv: …` lines), and the message ends with them. When mpv quits at
  once without playing, prmpd tries once more by itself
  (`… trying once more`). Switching from one video to the next waits
  until the display is free (`the display was free again after …`).
- *A channel freezes*: prmpd opens a channel again that does not start or
  stands still for 8 s, up to five times, and logs why it stood still:
  `TV: "…" stands still for 8 s: nothing comes from the source` (the
  network, the tuner), `… the sound goes on, the picture does not` or
  `… data come, sound and picture stand` (an output of the player).
  `mpv did not quit; killing it` or `mpv does not answer` near it means
  that mpv itself hung. The line also counts the keys that came from a
  remote control in that time: if you pressed some and it names none, they
  did not reach prmpd. A key that took prmpd 3 s or more is logged too
  (`remote control: the key … took … s`).
- *The picture takes a few seconds to appear, or stays dark*: with the
  display mode *Auto*, the TV changes its mode for each film, which takes
  most TVs a second or two. If a mode the TV announces does not work, set
  a fixed mode (`prmpctl settings video_mode` lists them;
  `prmpctl settings video_mode auto` goes back). A `--drm-mode` in `[mpv] args`
  (or `video=` in `cmdline.txt`, which only sets the mode at boot) is not
  needed for that.
- *A 4K or HEVC film stutters*: prmpd logs for each video how it is
  decoded (`video: hevc 3840x2160 yuv420p10 23.976 fps, software
  decoding`) and warns (`software decoding of 3840x2160 hevc: playback
  may stutter`). The app's Now playing shows the same, with the dropped
  frames. See
  [Video performance on the Raspberry Pi 5](#video-performance-on-the-raspberry-pi-5).
- *A video is choppy for some seconds, then fine again*: the log says what
  prmpd saw then (`video: not smooth for about …`), for any kind of video.
  What the lines mean is under [Online videos](#online-videos).
- *A film plays without sound* (often DTS): surround formats in
  `[mpv] audio_passthrough` go to the TV or soundbar undecoded, and a
  device without that decoder stays silent. prmpd passes through only
  what the HDMI device announces and lets mpv decode the rest; the log
  says so ("HDMI device "…" decodes AC-3, E-AC-3: mpv decodes dts
  itself"). A soundbar behind the TV (ARC) can still lack a format the TV
  announces. Then remove it from `[mpv] audio_passthrough` (e.g.
  `"ac3,eac3"`), or set `""` to have mpv decode everything.
- *Choppy video sound after seeking, pausing or switching the audio
  track* (regular noise–silence bursts): this is a vc4-hdmi kernel
  problem (raspberrypi/linux#7118). prmpd reopens mpv's audio output after
  such changes, also when a paused video continues. A kernel with the fix
  (raspberrypi/linux#7751) avoids it. If it persists, try
  `[mpv] audio_passthrough = ""` and look for `mpv:` warnings in the log.
- *A Blu-ray of a series offers no episodes, or the wrong ones*: on the
  Pi, `prmpd --disc-titles /path/to/Disc.iso` lists the playlists prmpd
  reads from the image, their lengths, and what it takes them for
  (episode, play all, extra, left out). In the app, a title's menu sets
  its episode number, or marks it as no episode.
- *A film's .nfo is not used*: the app shows under the film which `.nfo`
  was read, or why not (unreadable for the `prmp` user, neither XML nor
  an IMDb link, no IMDb ID). The log has the same as a warning. A rescan
  (the refresh button in the Films tab, or `prmpctl rescan videos`) reads
  all `.nfo` files again. UTF-8, UTF-16 and Latin-1 files are understood.

### Lights

- *A Zigbee bulb does not join* (an IKEA bulb keeps pulsing after the six
  switches):
  - Put the stick on a USB 2 port with an extension cable of about 1 m,
    away from the Pi, its USB 3 ports and a USB 3 disk: they emit 2.4 GHz
    noise.
  - The log should say `zigbee: network up`,
    `the stick accepted the permit join request` and, while searching,
    `zigbee: devices may join for … s`. A warning
    `permit join broadcast: … status 0xa7` alone is harmless: the stick
    itself stays open.
  - Try another channel: set `[lights] zigbee_channel = 25` (or 20, 11) and
    restart. While no device is paired, prmpd moves the network there
    (`moving the network from channel …`).
  - If the log warns that a ConBee III's firmware is older than 0x26550900,
    update it. On a computer with internet access, get
    `deCONZ_ConBeeIII_0x26550900.bin.GCF` from
    https://deconz.dresden-elektronik.de/deconz-firmware/ and GCFFlasher
    (https://github.com/dresden-elektronik/gcfflasher; it builds on Alpine
    with `make`, or use its Windows, macOS or Linux builds on that
    computer). Stop prmpd, then flash:
    `GCFFlasher -d /dev/ttyUSB0 -f deCONZ_ConBeeIII_0x26550900.bin.GCF`
    (`GCFFlasher -h` shows the exact options of your version; `-l` lists
    sticks). The network stays in the stick and in prmp's store.
  - If it still fails, set `[lights] zigbee_log_frames = true`, restart, try
    once and look at the `zigbee:` lines, which then hold every message.
- *The lights do not keep up with the music* (the *Beat* effect pulses
  only now and then): open **Music lights → Test and diagnostics** from
  the Lights tab's menu, or run `prmpctl lights diagnostics --watch` while
  music plays. "dropped (too late)" means the lead is larger than the time the
  player has: lower it, or find it with the sync test. Few "strong"
  onsets and a tempo certainty below 30 % mean the music gives the effect
  little to go on. The rate test (`prmpctl lights test rate`) shows up to
  which rate every change gets through and the light follows it. Failures such
  as "not acknowledged" or "no radio answer" under Zigbee point to
  reception: see the extension cable above. Switch on
  **Report Zigbee problems** to see each one in the app as it happens.
- *Routines (such as a wake-up light) run at the wrong time, or the app
  warns that the player's clock is not set*: routines run in the Pi's
  local time, and the Pi has no battery-backed clock. Set the time zone
  (`setup-timezone` on Alpine) and keep the clock synchronised over the
  network: `setup-ntp` on Alpine sets that up (choose `chrony`).
  `prmpctl lights routines` lists the routines with their next run;
  `prmpctl lights routines try NAME` shows one in short form.

### Finding the part at fault

Extra options go into `PRMPD_OPTS` in `/etc/conf.d/prmpd`: `--no-cec`,
`--no-display` and `--null-output` switch off the corresponding parts,
which helps to isolate problems.

## Without a package

`make build` builds `player/target/release/prmpd` and `prmpctl` (it needs
`cargo cmake make gcc musl-dev alsa-lib-dev pkgconf linux-headers`). The
files in `deploy/alpine/` show what the package installs and the user and
groups it creates.
