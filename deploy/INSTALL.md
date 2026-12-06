# Installing prmpd on Alpine Linux (Raspberry Pi 5)

## Build (natively on the Pi)

```sh
doas apk add cargo rust cmake make gcc g++ musl-dev alsa-lib-dev pkgconf linux-headers git
git clone https://github.com/hofheinz/prmp.git
cd prmp/player
cargo build --release
doas install -m 0755 target/release/prmpd target/release/prmpctl /usr/local/bin/
```

The first build takes a while (bundled libopus and SQLite). Alpine's `rust`
package must be 1.85 or newer.

## User, configuration, service

```sh
doas addgroup -S prmp
doas adduser -S -D -H -h /var/lib/prmp -s /sbin/nologin -G prmp prmp
doas addgroup prmp audio
doas addgroup prmp video
doas addgroup prmp render 2>/dev/null || true
doas install -d -m 0755 /etc/prmp
doas install -m 0644 deploy/prmp.toml.example /etc/prmp/prmp.toml   # then edit library.path
doas install -m 0755 deploy/openrc/prmpd /etc/init.d/prmpd
doas rc-update add prmpd default
doas rc-service prmpd start
tail -f /var/log/prmp/prmpd.log
```

Check that the `prmp` user can read the library, open `/dev/cec0`,
`/dev/dri/card*` and `/dev/snd/*` (`ls -l /dev/cec0 /dev/dri /dev/snd`). If a
device belongs to another group, add `prmp` to it.

Mount the music SSD read-only, e.g. in `/etc/fstab`:

```
UUID=…  /srv/music  ext4  ro,nosuid,nodev,noexec  0 2
```

## Pairing a client

```sh
doas prmpctl pair
```

shows a QR code and a code. Clients connect on port 7443 (TLS, self-signed
certificate pinned by the QR code). `prmpctl devices` and
`prmpctl revoke <id>` manage paired devices; `prmpctl status` and
`prmpctl rescan` do what they say.

Until the app exists, the API can be tried with curl using the token printed
by a pairing request (`POST /api/v1/pair` with `{"code":"…","device_name":"curl"}`),
e.g. `curl -k -H "Authorization: Bearer $TOKEN" https://pi:7443/api/v1/status`.

## Testing without hardware features

`prmpd --config … --no-cec --no-display --null-output` runs with the
corresponding parts switched off, which helps to isolate problems.
