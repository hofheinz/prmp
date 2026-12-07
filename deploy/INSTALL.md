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
[“Latest build” release](https://github.com/hofheinz/prmp/releases/tag/latest).
It is signed with a throwaway key, so install it with `--allow-untrusted`:

```sh
wget https://github.com/hofheinz/prmp/releases/download/latest/prmp-alpine-aarch64.apk
doas apk add --allow-untrusted ./prmp-alpine-aarch64.apk
```

An upgrade brings an older `/etc/prmp/prmp.toml` up to the current format
(`prmpd --migrate-config`; the old file stays as `prmp.toml.v<N>`), then
restart prmpd.

## After installing

1. Set `library.path` in `/etc/prmp/prmp.toml`. The `prmp` user needs read
   access to the music folder.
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
4. Playlists: `prmpctl import list.m3u8 [--name NAME]` imports an M3U/M3U8
   file (paths relative to the library, absolute paths under it, or ending
   in `Artist_Album/file.opus`); `prmpctl playlists` lists them and
   `prmpctl export ID [FILE]` writes one as M3U8. The app can do the same.

5. Videos (optional): install mpv (`doas apk add mpv`), set `video.path` to
   the folder with the disc images (`.iso`) and video files, and restart.
   A Kodi-style `ABC.nfo` next to `ABC.iso` gives title, year, plot and the
   IMDb ID; `ABC-poster.jpg` or `ABC.jpg` is used as the poster. For a disc
   of a TV series use `<show>` instead of `<movie>` and add `<season>` and
   `<disc>` (or name the image like `Show-S2D3.iso`); its episodes can
   then be chosen one by one. The app's
   Videos tab plays them and can look up more details (on the phone, by
   the IMDb ID; the player stores the result). Encrypted Blu-rays need
   libaacs and a `KEYDB.cfg` in `/etc/xdg/aacs/`; decrypted images (such as
   most backups) play as they are.
6. Audible audiobooks (optional): put your own activation bytes (8 hex
   digits) into a file only `prmp` can read and point
   `audible.activation_bytes_file` at it.

7. Lights (optional, experimental): Zigbee bulbs through a ConBee III stick
   and Zigbee2MQTT.
   - `doas apk add mosquitto zigbee2mqtt` (community repository). In
     `/etc/mosquitto/mosquitto.conf` keep the broker on the Pi only:
     `listener 1883 127.0.0.1` and `allow_anonymous true`.
   - In `/etc/zigbee2mqtt/configuration.yaml` (see the Zigbee2MQTT docs
     for the ConBee III): `mqtt: {server: mqtt://127.0.0.1}` and
     `serial: {port: /dev/ttyUSB0, adapter: deconz}`; the `zigbee2mqtt`
     user needs the `dialout` group. Leave its frontend off or on
     `127.0.0.1`.
   - `doas rc-update add mosquitto && doas rc-update add zigbee2mqtt`, start
     both.
   - Set `lights.mqtt_host = "127.0.0.1"` in `prmp.toml` and restart
     prmpd. The app then shows a Lights tab.
   - Add bulbs and remotes with Lights → Add device (an administrator
     device is needed); the guide explains how to reset each kind. IKEA
     Tradfri bulbs must leave the IKEA gateway: switch each off and on six
     times, it blinks and joins. Then create rooms, put the lights and
     remotes into them and save scenes. Rooms, groups and remotes are kept
     in Zigbee2MQTT and in `state_dir/lights.json`.
   - For lights that follow the music (Lights → menu → Music), choose a
     room and the effect and adjust "Send early by" until the pulses match
     what you hear.

8. Live TV (optional): channels your provider sends over the home network
   (IPTV), played by mpv (install it as for videos). Set
   `tv.enabled = true` and restart prmpd. Import the provider's channel
   list (an M3U playlist): in the app (Videos → Live TV → pencil: enter
   the playlist's address, which the phone downloads, or pick a file), or
   with `doas prmpctl tv import channels.m3u`; `prmpctl tv channels` lists
   them. Multicast channels (`udp://@…`, `rtp://@…`) need a router that
   forwards multicast (IGMP) to the Pi's network; channels over
   http/https/rtsp need their port in `tv.tcp_ports`. Switch channels in the
   app or with CH+/CH−, the arrows and the number keys of the TV remote.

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

## Troubleshooting

Extra options go into `PRMPD_OPTS` in `/etc/conf.d/prmpd`: `--no-cec`,
`--no-display` and `--null-output` switch off the corresponding parts, which
helps to isolate problems.

## Without a package

`make build` builds `player/target/release/prmpd` and `prmpctl` (needs
`cargo cmake make gcc musl-dev alsa-lib-dev pkgconf linux-headers`). The
files in `deploy/alpine/` show what the package installs and the user and
groups it creates.
