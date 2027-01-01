# prmp player API (version 2)

The HTTP and WebSocket interface of `prmpd`, as the Android app and `prmpctl`
use it. This file describes what the code does; the routes are defined in
`player/prmpd/src/api/`, one file per part of the player. When a route
changes, change this file with it: a test compares the two.

Contents: [Conventions](#conventions) · [Status](#the-status-object) ·
[Events](#events-websocket) · [Pairing and devices](#pairing-and-devices) ·
[Playing and settings](#playing-and-settings) · [Queue](#queue) ·
[Remote control keys](#remote-control-keys) · [Music library](#music-library) ·
[Playlists and favourites](#playlists-and-favourites) ·
[Videos](#videos) · [Live TV](#live-tv) · [Recordings](#recordings) ·
[Information pages](#information-pages) · [Photos](#photos) ·
[Online videos](#online-videos) · [Internet radio](#internet-radio) ·
[Web pages](#web-pages) · [Lights](#lights)

## Conventions

### Transport

- **On the network:** HTTPS only, TLS 1.3, HTTP/1.1 or HTTP/2 (ALPN).
  Default port 7443 (`[network] listen`). The certificate is self-signed;
  the app pins its SHA-256 fingerprint, which the pairing link carries
  (`fp=`). Only clients on a subnet of `[network] interface`, loopback and
  `[network] extra_allowed` may connect; others are disconnected before
  the TLS handshake. At most 128 connections at a time, 24 of them from one
  address; a handshake has 10 s.
- **On the player itself:** the admin socket, a Unix socket (`[network]
  admin_socket`, default `/run/prmp/admin.sock`, mode 0600) with plain
  HTTP/1.1, no TLS and no token. Whoever can open it (root, the daemon's
  user) is trusted and may do what admin devices may. `prmpctl` uses it.
  It has the same routes, except that `POST /pair` is only on the network
  and `/pairing` only here.
- Base path: `/api/v2`. All paths below are relative to it.

### Authentication and roles

- Every route except `POST /pair` needs `Authorization: Bearer <token>`
  (the token from pairing). A missing or unknown token: 401
  `unauthorized`.
- An address with 20 failures (wrong tokens, wrong pairing codes) within a
  minute is blocked for 300 s: 429 `rate_limited`.
- A device has the role `admin` or `control`. Control devices may do
  everything except the routes marked **admin** below, which answer 403
  `forbidden` to them. A pairing opened while no device is paired makes an
  admin, later ones a control device, unless `prmpctl pair --role` says
  otherwise.

### Requests

- Bodies are JSON (the `Content-Type` is not checked), except file uploads
  (M3U playlists, posters, MusicBrainz pages). An empty body is the same as
  `{}`, with every field at its default.
- A field or query parameter that does not exist is refused (400
  `bad_request`), except in things sent back "as listed" (online videos,
  radio stations, details of a video): what was read can be sent back.
- Largest body: 1 MiB; `POST /tv/channels/import` 4 MiB,
  `PUT /videos/{id}/poster` 8 MiB, `PUT /music/musicbrainz/…` 4 MiB.
  A larger one: 413 `too_large`.
- Times are Unix seconds, durations and positions milliseconds (`*_ms`).
- A list with an order of its own is changed with `POST …/{id}/move`
  `{to}`: the place (from 0) counted without the thing that moves. In a
  playlist, whose entries have no IDs, it is `{from, to}`.
- `force: true` (in the bodies of commands that start something): start
  even if the TV shows another input. Without it such a command answers
  409 `tv_in_use` and changes nothing.

### Answers

- JSON. Every command that changes what plays, or how, answers with the full
  [status](#the-status-object). Other changes answer `{"ok": true}` or the
  changed object, as listed; removals of what may not be there answer
  `{"removed": …}` (a number, or whether there was one).
- Images (covers, posters, artist pictures, station logos) are sent as
  they are, with an `ETag`; a request with a matching `If-None-Match` is
  answered 304. They carry `Cache-Control: private, max-age=86400`, all
  other answers `no-store`. Covers, posters and artist pictures take the
  query `size` (128, 256, 512, 1024; none: as they are); 400 for another.
- Every answer has `X-Content-Type-Options: nosniff` and
  `Referrer-Policy: no-referrer`.

### Errors

`{"error": "<code>", "message": "<text for people>"}` with the HTTP status
below. Apps branch on `error`; `message` is English and may change.

| Code | Status | Meaning |
|---|---|---|
| `bad_request` | 400 | Invalid body, parameter or value; the message says which |
| `unauthorized` | 401 | Missing or unknown token |
| `forbidden` | 403 | Admin devices only |
| `no_pairing`, `wrong_code`, `pairing_locked` | 403 | `POST /pair`: no pairing open, wrong code, 5 wrong codes (pairing closed) |
| `not_found` | 404 | No such item (also: a queue item, page, bookmark or station that is not there) |
| `no_music`, `no_videos`, `no_tv`, `no_recordings`, `no_online_video`, `no_mediathek`, `no_radio`, `no_web`, `no_info_pages`, `no_lights` | 404 | That part of the player is switched off |
| `no_route` | 404 | There is no such route (or not with this method): the client is of another version than the player, which the message names |
| `not_in_wikidata`, `no_picture` | 404 | A download found nothing |
| `empty_queue`, `tv_in_use`, `last_admin`, `busy`, `recording`, `ambiguous`, `no_source`, `no_address` | 409 | Conflicts: nothing to play; the TV shows another input; the last admin device; a scan or guide update already running, or a recording that needs the tuner; a recording still running; several artists of that name; no guide address; the player has no address in the network that a device could pair with |
| `old_app` | 410 | Everything under `/api/v1`, the interface until 0.8.58: the app is too old |
| `library_album`, `not_in_library` | 409 | The album belongs to somebody else's photo library; a photo is not of the library the album belongs to |
| `version_conflict` | 412 | `If-Match` names an older version of a playlist or photo album |
| `album_changed` | 423 | The file of an album was changed on the player, and its computer has not seen that yet |
| `too_large` | 413 | The body is larger than allowed |
| `rate_limited` | 429 | Too many failures from this address |
| `internal` | 500 | A fault in the player (see its log) |
| `download_failed`, `online_error`, `dvb_failed`, `zigbee_error` | 502 | The site, yt-dlp, the FRITZ!Box (SAT>IP server) or the Zigbee network failed |
| `bot_check`, `cookies_expired` | 502 | YouTube wants a sign-in before it plays any video: the player has no cookie file (`[online_video] cookies`), or the sign-in in it does not count (any more) |
| `not_here` | 502 | An online video that its site does not send to where the player is |
| `cec_error`, `video_error`, `radio_error`, `web_error`, `online_unavailable`, `downloads_off`, `zigbee_unreachable` | 503 | CEC, mpv, the radio stream, the browser or yt-dlp failed; `[downloads] enabled = false`; the Zigbee network is not reachable |
| `online_timeout`, `zigbee_timeout` | 504 | yt-dlp or the Zigbee network did not answer in time |

### Versions and capabilities

`api_version` (in the status → `server` and in the pairing answer) is 2, as
in the base path. It rises when a client of the version before could no
longer work with the player. A client that finds nothing at `/api/v2` talks
to an older player (which answers 404 with an empty body there): the player
needs the update. One that is told `old_app` needs it itself.

`server.capabilities` lists the parts of the player that are switched on;
apps show only those:

| Capability | When |
|---|---|
| `music` | `[music] enabled` |
| `videos` | `[video] enabled`: the video library |
| `video_output` | `[video]`, `[live_tv]` or `[online_video]` enabled: mpv plays, and the settings of the picture apply |
| `tv` | `[live_tv] enabled` |
| `teletext` | `[live_tv] enabled` and `teletext` |
| `recordings` | `[recordings] enabled` with a path (and live TV on) |
| `online_video` | `[online_video] enabled` |
| `mediathek` | `[online_video] enabled` and `mediathek` |
| `radio` | `[radio] enabled` |
| `web` | `[web] enabled` |
| `info_pages` | `[info_pages]` and `[downloads]` enabled |
| `photos` | `[photos] enabled` |
| `photo_uploads` | `[photos] enabled` and `uploads`, a folder prmpd can write to |
| `photo_libraries` | `[photos] enabled` and `libraries`, a folder prmpd can write to |
| `lights` | `[lights] enabled` and the lights started |
| `keys` | `[cec] enabled` and `remote_keys`, or `[input] enabled` |
| `downloads` | `[downloads] enabled` |

What the TV and the speakers can do is in the status itself (`power.cec`,
`volume.kind`).

### Lists, versions and concurrency

- Only `GET /music/artists` and `GET /music/albums` are paged:
  `offset` (default 0) and `limit` (default 100, 1–500); the answer is
  `{"items": [...], "total": n, "offset": n}`. Other lists come whole.
- The queue has a `version` that rises with every change (in the status,
  `GET /queue` and the `queue` event). Playlists and online playlists have
  a `version` too: their edits take an optional `If-Match: "<version>"`
  (quotes and `W/` accepted) and then apply only to that version, else 412
  `version_conflict`. Without the header an edit applies to what is there.

## The status object

`GET /status` and the commands answer it; the `status` event is the same
object. Keys:

| Key | Content |
|---|---|
| `type` | `"status"` |
| `seq` | Rises with every status sent; keep the highest when answers and events cross |
| `mode` | What has the TV and the sound: `music`, `radio`, `video` or `web` |
| `state` | The music: `playing`, `paused` or `stopped` |
| `current` | `{item_id, index, track}` of the queue's current item, or null |
| `position_ms`, `duration_ms` | Of the current track |
| `queue_version`, `queue_length` | The queue |
| `shuffle`, `repeat`, `replaygain`, `layout`, `upmix`, `upmix_params`, `tv_standby`, `tv_on`, `tv_on_idle`, `volume_on_tv`, `subtitles`, `video_mode`, `black_bars`, `online_autoplay` | The settings of [`PUT /player/options`](#playing-and-settings), under the same names |
| `power` | `{cec, tv, active_source, switched_on_by_us}`. `tv`: `on`, `standby`, `to_on`, `to_standby`, `unknown`, or null if the player does not know, as with a TV that was off when the player started and gives it no HDMI-CEC address: a power button should send `on` then, unless something is on |
| `volume` | `{kind: "cec" \| "software" \| "none", player: {level, muted}}`; with `software` also `level` and `muted` |
| `video` | While mpv plays (a video, channel, recording or online video): title, position, tracks, chapters, disc titles, `channel`, `previous_channel` (`{id, number, name}` of the channel watched before it, or null), `recording`, `online`, `picture`, `decoder`, `output`, `view`, … ; else null. `online.live`: it is live now, as yt-dlp said before the start; `duration_ms` is then null. `state`: `loading` until it plays for the first time, then `playing`, `buffering` or `paused`. `wait_ms`: while it loads, how much longer the site makes the player wait before it sends the video (YouTube: as long as an ad would take), else null. `view`: `{deinterlace, aspect, zoom, quality, audio_delay_ms, crop, statistics}`, as in `PUT /player/video` |
| `radio` | While a station plays: `{station, state, title, stream_name, codec, bitrate, error}`; else null |
| `web` | While a page is open: `{bookmark, name, url, title, page, address, back, forward, media, playing, paused, fullscreen, watching, handoff}`; else null. `url`: the address opened, without query and fragment; `page`: the page shown now, likewise; `address`: that page's full address; `back`, `forward`: whether those lead anywhere |
| `starting` | While something starts, also the next one of a list: `{kind, id, name, phase}`, `kind` `video`, `channel`, `recording`, `online`, `web`, `music`, `radio`, `test` (the speaker test) or `tv` (only the TV is switched on), `name` empty where there is none, with `phase` `preparing`, `tv` (switching the TV on) or `opening`; else null. After it, `video.state` is `loading` until the video plays |
| `overlay` | What lies over the picture (or on the black screen) as `{kind, …}`, else null. `kind` `guide` (the TV guide as a list) and `guide_page` (the illustrated one) have nothing more; `teletext` has `{channel, page, sub, mode}`, `info_page` `{page, item, view, step}`, each from 0 (`item` null: the whole page); `photos` a [slideshow](#photos): `{title, album, folder, index, count, paused, shuffle, photo}` (`album` or `folder` or neither, `index` from 0, `photo` as in an album). Shown and closed with [`/player/overlay`](#playing-and-settings) |
| `server` | Only in `GET /status` and the first event: `{name, version, api_version, capabilities}`; `name` is the machine's host name ("prmp" if it has none), which apps paired with several players show |
| `music_scan`, `video_scan` | Only in `GET /status`: the libraries' scans, `{scanning}`; the music's also `last`, the counts of the last scan |

## Events WebSocket

`GET /events` (WebSocket upgrade, with the bearer token). Server to client
only: each text message is one JSON object with a `type`. The first
message is the full status with `server`. A client that falls more than
256 events behind gets the full status instead of what it missed. The
server pings every 25 s; what the client sends is ignored (a close ends
the connection). The connection ends when the device is removed or its role
changes. Largest message accepted: 64 KiB.

| `type` | Fields | When |
|---|---|---|
| `status` | The [status](#the-status-object) | Whatever it shows changed |
| `queue` | `version` | The queue changed |
| `music_scan` | `scanning`; during a scan `files_seen`, `changed`; at its end `last` (counts, or `{error}`) | A scan of the music library |
| `videos` | none, `changed` (a video ID), or `added`, `updated`, `removed` (a scan) | Video library, details, resume positions |
| `video_lookup` | The job's state (as `GET /videos/lookup-missing`) | Fetching missing details |
| `artist_image` | `name` | An artist's picture was fetched or removed |
| `artist_images` | The job's state (as `GET /music/artists/images-missing`) | Fetching missing pictures |
| `lyrics` | `track` (absent: all) | Stored lyrics changed |
| `playlists` | `playlist` | A playlist was created, changed or deleted |
| `favorites` | — | Music favourites changed |
| `devices` | — | A device was paired, removed or changed role |
| `tv` | — | Channel list or guide changed |
| `tv_guide` | `running` | A guide update started or ended, or its source changed |
| `recordings` | — | Recordings changed |
| `online` | `what` (`favorites`, `playlists`, `history`), `playlist` | Online video lists changed |
| `radio` | `what` (`favorites`, `recent`) | Radio lists changed |
| `web` | `what: "bookmarks"` | Bookmarks changed |
| `info_pages` | — | The information pages were set up anew (fetch `GET /info`) |
| `photos` | `what`: `library` (photos came, changed or went), `albums` (with `album`, absent: several), `settings`, `senders` (whose uploads belong to which library), or `scan` with `scanning`, `seen`, `read` | Photos, albums, the slideshow's settings, a scan of the photo library |
| `keys` | — | What a remote's keys do, or their waiting times, changed (fetch `GET /keys`) |
| `lights` | — | Light setup or state changed (fetch `GET /lights`) |
| `zigbee` | `event`: `changed`, `joined`, `interview`, `left`, `action`, `permit_join`, with `name`, `ieee`, `status`, `supported`, `action`, `group`, `seconds` as they apply | The Zigbee network |
| `lights_problem` | `target`, `what` | A frame not delivered (only while the lights' debug mode is on) |
| `error` | `code`, `message`; `code` is `track_error` (with `item_id`), `output_error`, `video_error`, `not_here`, `bot_check` and `cookies_expired` (see [Errors](#errors)), `radio_error`, `photo_error` (none of a slideshow's photos can be read), `tv_no_signal` (with `channel`: no picture after 10 s; the player then opens it again by itself) or `web_ended` | Something failed while playing |
| `notice` | `code` (`tv_standby`, `tv_input`), `action` (`stopped`, `paused`, `rewaking`, `rewake_failed`) | The TV went off or to another input, and what the player did |

## Pairing and devices

| Route | Request | Answer, notes |
|---|---|---|
| `GET /pairing` (admin socket only) | — | `{active, addresses, port, fingerprint}`: whether a code is open, and where apps reach the player |
| `POST /pairing` (admin socket only) | `{role?}` (`admin`, `control`; default: admin for the first device, else control) | Opens a pairing (replacing one open): `{code, role, uri, addresses, port, fingerprint, fingerprint_short, expires_minutes}`; `uri` is `prmp://pair?h=HOST&p=PORT&fp=SHA256&c=CODE` (the QR code). 409 `no_address` |
| `POST /pair` (network only, no token) | `{code, device_name}`: the 10-character code (Crockford base 32: case and characters other than letters and digits ignored, O read as 0, I and L as 1) and a name (control characters dropped, at most 64 characters) | `{token, device, api_version}`. The token is shown once. Errors 403 `no_pairing`, `wrong_code`, `pairing_locked`; 429; 500 `internal` if the player cannot store the device (pairing is closed; it does not count as a wrong code). Each attempt takes at least 0.3 s. Event `devices` |
| `GET /devices` | — | `{devices: [device]}`, device = `{id, name, role, created, last_seen}` |
| `GET /devices/me` | — | This device; on the admin socket `{name, role}` |
| `PUT /devices/{id}` **admin** | `{role: "admin" \| "control"}` | `{"ok": true}`; 409 `last_admin` if it would leave no admin (not on the admin socket). Event `devices` |
| `DELETE /devices/{id}` | — | Unpair a device (admin: any; control: only itself). `{"ok": true}`. Event `devices` |

## Playing and settings

Starting something can take a while (the TV comes on, a site is asked). **What
was asked for last counts**: a newer start, or a stop, ends one that is still
under way, whose request is then answered with the status like any other. Asking
again for the online video that is being started changes nothing.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /status` | — | The status with `server` and the scans |
| `GET /events` | WebSocket upgrade | The [events](#events-websocket) |
| `POST /player/play` | `{item_id?, force}` | Status. Without `item_id`: resumes what is paused (a page's video, a video, the radio, the music), else plays the queue from its current or first item; with `item_id`: plays the queue from that item, ending whatever else plays. 409 `empty_queue`, 404 |
| `POST /player/toggle` | `{force}` | Status. Play or pause |
| `POST /player/pause`, `POST /player/stop`, `POST /player/next`, `POST /player/previous` | — | Status. They act on what plays: music, a video, a channel (next/previous: the next channel), the radio (the next favourite), a list of online videos. While a video is being started, `stop` cancels it, and next/previous of a list go on to another video without starting this one |
| `POST /player/seek` | `{position_ms}` | Status |
| `PUT /player/options` | Any of: `shuffle` (bool), `repeat` (`off`, `all`, `one`), `replaygain` (`auto`, `album`, `track`, `off`), `layout` (`stereo`, `5.1`), `upmix` (a preset), `upmix_params` ({field: number}, makes the upmix `custom`), `tv_standby` (`pause`, `stop`, `rewake`), `tv_on` (`live_tv`, `resume`, `blank`), `tv_on_idle` (`blank`, `live_tv`, `radio`: when nothing was on before), `volume_on_tv` (bool: the volume is shown on the TV when it changes), `subtitles` (`off`, `forced`, `on`), `video_mode` (`auto` or a name from `GET /player/video-modes`), `black_bars` (`never`, `always`, `dvd`), `online_autoplay` (bool: an online playlist goes on to its next video by itself) | Status. Shared by all apps and kept across restarts |
| `GET /player/upmix` | — | `{presets: [{name, params}], fields: [{name, min, max, step, unit}], current, params, custom}` |
| `POST /player/speaker-test` | `{channel: "fl" \| "fr" \| "c" \| "lfe" \| "sl" \| "sr" \| "all", force}` | Status. Pink noise on one speaker or each in turn; pauses playback; 400 while a video plays |
| `PUT /player/video` | Any of: `audio`, `sub` (a track ID, `off` or `auto`), `chapter`, `title` (of a disc), `picture` (false: sound only), `deinterlace` (`off`, `auto`, `on`), `aspect`, `zoom`, `quality` (a value or `cycle`), `audio_delay_ms`, `statistics` (mpv's, on the TV) | Status. The video on the TV, until it ends; 400 if none plays |
| `GET /player/video-modes` | — | The display modes the TV offers: `{setting, connector, modes: [{name, width, height, refresh, preferred}]}`; 404 `no_videos` without the capability `video_output` |
| `PUT /player/overlay` | `{kind, …, force}`: `guide` or `guide_page` with `channel`, `at` (Unix seconds); `teletext` with `page`, `sub`, `mode` (`page`: on black, `mix`: over the picture); `info_page` with `page` (from 0), `item`, `view`, `step`; `photos` with `album` or `folder`, `index` or `file`, `step`, `paused`, `shuffle`; all but `kind` optional | Status. Shows the TV guide, teletext, an [information page](#information-pages) or [photos](#photos) on the TV, in place of another one open (`overlay` in the status). `guide` and `teletext` need a channel playing and start the last one. Without `page` and `mode`, teletext shows those shown now, else the start page. An information page's only item is always in full. `photos` stops a video or web page; music and radio go on. The others: 400 while a web page is on the TV. 404 with the code of a part that is switched off |
| `DELETE /player/overlay` | — | Status. Closes it |
| `POST /volume/{cmd}` | `cmd`: `up`, `down`, `mute` (toggle), `unmute`, or a level `0`–`100` (not by CEC). Query `target`: `tv` (CEC) or `player` (the player's own level); none: the configured control | Status; 400 if that control is not there; 503 `cec_error` |
| `POST /tv-power/{cmd}` | `cmd`: `on` (the TV shows the player), `off` (standby) or `toggle`, by HDMI-CEC | Status. `off` does what the TV's own remote does: what plays stops or pauses (`tv_standby`; never woken again), and `power.tv` is `to_standby` at once. `on` answers once the TV is on, up to 30 s later, with `starting` of kind `tv` meanwhile; then starts what `tv_on` or `tv_on_idle` says, as when the TV is switched on with its own remote; with nothing on, `tv_on_idle` also if the TV was on already. While something is `starting`, `on` does nothing. 400 without HDMI-CEC; 503 `video_error` if the TV did not take the standby or did not come on |

What is open on the TV is moved through with keys: `POST /keys/press`.

## Queue

Needs the music library (else 404 `no_music`).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /queue` | — | `{version, current_item, items: [{id, track}], play_order}` (`track` null if no longer in the library; `play_order`: item IDs, only with shuffle) |
| `POST /queue` | `{tracks?: [track id], album?: album id, mode?: "end" \| "next" \| "replace", play?, force?}` (at most 50000 tracks) | `{version, first_item}`. Events `queue`, `status` |
| `POST /queue/{item}/move` | `{to}` | `{"ok": true}` |
| `DELETE /queue/{item}` | — | `{"ok": true}`; 404 |
| `DELETE /queue` | — | `{"ok": true}`: the queue is emptied and playback stops |

## Remote control keys

Need the capability `keys`. What the keys of the TV's remote
(over HDMI-CEC) and of a remote of the player's own do. Any paired device may
change it. All answers with texts take the query `lang` (`en`, `de`; default:
the language of the TV's texts).

A **key** has a name: one of `keys` (`red`, `up`, `number_5`, `app1` …),
Linux's (`KEY_PROG1`) or `usage_` with the code the remote sends. `_long`
behind it: held down. An **action** is one of `actions`, with a value after a
colon if it takes one: `seek_back:30`, `channel:Arte`. Actions with a value
that is not `needed` work without. A name that stands for a thing (`kind`
`name`) is looked up when the key is pressed: as its number in the list, or
its name, whatever the case.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /keys` | — | The overview (below) |
| `PUT /keys` | Any of `assign` ({key: action, or null}), `number_wait`, `long_press` (seconds) | The overview with `changed`, the names of the keys assigned as the player writes them. `usual`: the key's own function, also if the configuration says otherwise; null: what the configuration says. 400 `bad_request` for a key, action, value or time that cannot be, and then nothing changes. Event `keys` |
| `POST /keys/learn` | `{wait?}`, seconds (1–60, default 30) | Waits for the next key on a remote; it does nothing else that time, and a long press is told from a short one. `{key, of, long, key_text, of_text, remote, action, text}`: `of` is the key without `_long`, `remote` the name of the player's own remote (null: the TV's), `action` and `text` what it is assigned to (null: nothing). `{"key": null}`: none came |
| `POST /keys/press` | `{key}` | `{"ok": true}`. As if the key were pressed on a remote of the player's own: moves through what is open on the TV, too |
| `POST /keys/do` | `{action}` | Status. Carries out an action; errors as for the route that does the same |

The overview: `assigned` (`[{key, of, long, key_text, of_text, action, text,
by}]`, `by` `app` or `config`), `keys` (`[{name, text}]`), `groups` (`[{name,
text}]`), `actions`, `choices` (by what a name stands for, such as `channel`:
`[{value, text}]`), `number_wait` (seconds the digits of a channel number wait
for more) and `long_press` (seconds until a key counts as held down), each with
its `_range` (`[least, most]`), `tv` (the TV's keys are taken) and `remotes`
(names of the player's own remotes connected now).

An action is `{name, group, text, list, with, value, each, repeats, available}`:
`text` says what it does without a value, `list` what a list of actions calls it
(another text where a value can still be chosen: "Open the last web page", "Open
a web page"); `with` is its text with a value, which stands in place of `{}`
(empty: it takes none); `value` is null or `{kind: "number", needed, usual, min,
max, unit}` or `{kind: "name", of, needed}`, `of` being the key into `choices`;
`repeats`: it repeats while the key is held; `each`: null, or, for the
information pages, what a list shows in place of the action, once for each page:
`[{name, text}]`, `name` being the action with its value; `available`: the
player has what it needs (else it can still be assigned).

## Music library

Needs `[music] enabled` (else 404 `no_music`).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /music/stats` | — | `{tracks, albums, artists, scan}` |
| `POST /music/rescan` | — | `{"ok": true}`; 409 `busy`; 404 `no_music`. Events `music_scan` |
| `GET /music/artists` | `offset`, `limit` | Page of album artists `{name, sort_name, mbid, album_count, has_image, has_fanart, image_version, covers}` |
| `GET /music/albums` | `offset`, `limit`, `artist`, `release_group`, `sort` (`artist`, `title`, `year`, `added`) | Page of albums |
| `GET /music/albums/{id}` | — | `{album, tracks}` |
| `GET /music/tracks/{id}` | — | `{track, tags: [[name, value]]}` |
| `GET /music/search` | `q` (at most 200 bytes), `limit` (default 50, 1–200) | `{artists, albums, tracks}` with every word of `q`, at most `limit` of each: the album artists of that name (as in `GET /music/artists`), the matching tracks, and the albums these are on |
| `GET /music/mbid/{mbid}` | A MusicBrainz ID | `{albums, tracks, artist}` that carry it (release, release group, recording, artist) |
| `GET /music/catalog` | `version` (optional) | The compact catalogue for smart shuffle: `{version, artists, genres, albums, tracks}`, or `{version, unchanged: true}` if `version` is current |
| `GET /music/albums/{id}/cover` | `size` | Image; 404 |
| `GET /music/tracks/{id}/lyrics` | — | `{found, cached, text, synced, instrumental, source, fetched?}`: from the library (`.lrc`, tags), else stored by an app; `found: false, cached: false`: nobody looked yet |
| `PUT /music/tracks/{id}/lyrics` | `{text, synced, instrumental, source, fetched}` (`text` null: none found; at most 256 KiB; `source` 1–32 printable ASCII) | `{"ok": true}`. Event `lyrics` |
| `DELETE /music/tracks/{id}/lyrics` | — | `{removed}`. Event `lyrics` |
| `DELETE /music/lyrics` | — | `{removed: n}`: all stored lyrics. Event `lyrics` |
| `GET /music/lyrics/missing` | — | `{tracks}` without stored lyrics |
| `GET /music/musicbrainz/{kind}/{id}` | — | A MusicBrainz page an app stored (JSON as sent); 404 if none |
| `PUT /music/musicbrainz/{kind}/{id}` | The page (JSON) | `{"ok": true}` |

Pictures of artists (fetched by the player from Wikimedia Commons when
asked; need `[downloads] enabled` for fetching). Artists are named in the
query, as their names may hold slashes:

| Route | Request | Answer, notes |
|---|---|---|
| `GET /music/artist` | `name` | `{artist, source: "folder" \| "download" \| null, download}` (`download`: `{name, state, mbid?, reason?, file?, page?, license?, license_url?, author?, fetched}`, `state` `image`, `none` or `removed`) |
| `GET /music/artist/image` | `name`, `size`, `v` (not read: for the client's cache), `fanart` (bool: the wide backdrop) | Image; 404 |
| `DELETE /music/artist/image` | `name` | `{removed}`: the downloaded picture goes (it is not fetched again unless asked). Event `artist_image` |
| `POST /music/artist/image/lookup` | `{name, mbid?, file?}` (a MusicBrainz artist; a picture from the candidates, `File:…`) | `{download}`; 404 `no_picture` (remembered), 409 `ambiguous` (give `mbid`), 502 `download_failed`, 503 `downloads_off`. Event `artist_image` |
| `GET /music/artist/image/candidates` | `name`, `mbid` | `{candidates}` |
| `GET /music/artist/image/preview` | `file` | A small image of a candidate |
| `GET /music/artists/images-missing`, `POST /music/artists/images-missing`, `DELETE /music/artists/images-missing` | — | The background job that fetches pictures for all artists without one: state `{running, done, total, found, not_found, failed, finished, cancelled, error?, failures?}` (`failures`: the first 50, `{name, error}`); it stops by itself, with `error`, after five without an answer from the network one after the other. POST starts it, DELETE stops it. Events `artist_images` |

## Playlists and favourites

Music playlists, shared by all apps. A playlist summary is `{id, name,
created, modified, version, length, duration_ms}`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /music/playlists` | — | `{playlists: [summary]}` |
| `POST /music/playlists` | `{name, tracks?, album?, from_queue?}` | Summary. Event `playlists` |
| `POST /music/playlists/import` | Query `name`; body: an M3U8 file (UTF-8) | `{playlist, missing}`. Event `playlists` |
| `GET /music/playlists/{id}` | — | `{playlist, entries: [{index, title, artist, duration_ms, path, track}]}` (`track` null: not in the library) |
| `PUT /music/playlists/{id}` | `{name}`; `If-Match` | Summary |
| `DELETE /music/playlists/{id}` | — | `{"ok": true}` |
| `POST /music/playlists/{id}/entries` | `{index?, tracks?, album?, from_queue?}`; `If-Match` | Summary |
| `PUT /music/playlists/{id}/entries` | `{tracks?, album?, from_queue?}` (replaces all); `If-Match` | Summary |
| `DELETE /music/playlists/{id}/entries/{index}` | `If-Match` | Summary |
| `POST /music/playlists/{id}/move` | `{from, to}`; `If-Match` | Summary |
| `POST /music/playlists/{id}/queue` | `{mode, play, force}`, as `POST /queue` | `{version, first_item, item_ids, missing}`: `item_ids[i]` is the queue item of entry `i` (null: missing) |
| `GET /music/playlists/{id}/m3u8` | — | The playlist as an M3U8 file (attachment) |
| `GET /music/favorites` | — | `{tracks, albums, artists}`, each favourite `{kind, key, title, subtitle, added}` with `track`, `album` or `artist` (as in the lists of the library; null: no longer in it) |
| `PUT /music/favorites/{kind}/{id}` | `kind`: `track`, `album`, `artist` (plural accepted); `id`: a track ID, album ID or artist name | `{key}`. Event `favorites` |
| `DELETE /music/favorites/{kind}/{id}` | `id`: a key as listed, or a library ID | `{"ok": true}`; 404. Event `favorites` |

Playlist edits send the event `playlists` with the playlist's ID. Keys:
see `DESIGN.md` §4.1.

## Videos

The video library; needs `[video] enabled` (else 404 `no_videos`). The video
playing is changed with [`PUT /player/video`](#playing-and-settings).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /videos` | `sort`: `title` (default), `added`, `year` | `{videos, scanning}`; a video that was started has `resume_ms` (where it was left), on a disc with `resume_title` (the title), and `resume_length_ms` (how long the title or file is, where the player saw it) |
| `POST /videos/rescan` | — | `{"ok": true}`; 409 `busy`. Event `videos` at the end |
| `GET /videos/{id}` | — | `{video, details}` |
| `POST /videos/{id}/play` | `{resume (default true), title?, force}` | Status |
| `DELETE /videos/{id}/state` | `title` (optional) | Forget where it was left and that it was watched. `{"ok": true}` |
| `GET /videos/{id}/titles` | — | The disc's titles with roles, episodes and state |
| `PUT /videos/{id}/main-title` | `{title}` (null: guess again); film discs | The titles |
| `PUT /videos/{id}/episodes` | `{first}` (the first episode on the disc; null: count again); series discs | The titles |
| `PUT /videos/{id}/titles/{title}/episode` | `{episode, season?, count?}` (`episode` 0: not an episode, null: counted) | The titles |
| `PUT /videos/{id}/titles/{title}/name` | `{name}` (null or "": the guide's) | The titles |
| `PUT /videos/{id}/details` | Details (as listed) | `{"ok": true}` |
| `DELETE /videos/{id}/details` | — | `{"ok": true}` |
| `GET /videos/{id}/poster` | `size` | Image; 404 |
| `PUT /videos/{id}/poster` | The image (JPEG or PNG, at most 8 MiB) | `{"ok": true}` |
| `POST /videos/export-metadata` | `{id?}` | Writes `.prmp.toml` files into the metadata folder's `export/`: `{folder, library, written, unchanged, removed, files, failed}` |
| `POST /videos/{id}/lookup` | `{imdb?, lang}` | Fetch details (Wikidata, Wikipedia, TVmaze) and a poster: `{details, poster}`; 404 `not_in_wikidata`, 502 `download_failed`, 503 `downloads_off` |
| `GET /videos/lookup/search` | `q`, `lang` | `{hits: [{qid, imdb, label, description?, year?}]}` |
| `GET /videos/lookup-missing`, `POST /videos/lookup-missing`, `DELETE /videos/lookup-missing` | POST: `{lang}` | The job fetching all missing details: `{running, done, total, found, not_found, failed, finished, cancelled, error?, failures?}` (`failures`: `{id, title, error}`), as for the artists' pictures. Events `video_lookup` |

Every change to a video sends `videos` with `changed`.

## Live TV

Need `[live_tv] enabled` (else 404 `no_tv`).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /tv/channels` | — | `{channels, current, last, guide: {fetched, source}}`; a channel is `{id, number, name, url, logo?, group?, epg_id?, hidden}` with `upcoming` (up to 3 programmes) |
| `POST /tv/channels` **admin** | `{name, url, logo?, group?, epg_id?, index?}` | `{channel}`. Event `tv` |
| `POST /tv/channels/import` **admin** | Query `mode`: `replace` (default) or `add`; body: an M3U playlist (≤ 4 MiB), or query `url` (http or https), which the player downloads (503 `downloads_off`, 502 `download_failed`) | `{channels, kept, added, removed, skipped}`. Event `tv` |
| `PUT /tv/channels/{id}` **admin** | Any of `name`, `url`, `logo`, `group`, `epg_id`, `hidden` | `{"ok": true}`. Event `tv` |
| `DELETE /tv/channels/{id}` **admin** | — | `{"ok": true}`. Event `tv` |
| `POST /tv/channels/{id}/move` **admin** | `{to}` | `{"ok": true}`. Event `tv` |
| `POST /tv/play` | One of `{channel}` (ID), `{number}`, `{step: 1 \| -1}`, `{previous: true}` (the channel watched before the one playing; while none plays, as none), none (the last one); `force` | Status; 400 for `previous` if there is none yet |
| `GET /tv/guide` | `channel`, `from`, `to` (default: 3 hours ago to 8 days ahead) | `{channel, fetched, source, programmes: [{start, stop, title, subtitle?, desc?, category?, episode?, year?, kind?, image?, small_image?, subtitles?, audio_description?, mediathek?}]}`; `kind`: `film`, `series`, `documentary`, `news`, `sport`, `show`, `magazine`, `children` or `music`, absent where the player is not sure; `image` a picture's https address, `subtitles` and `audio_description` true or absent, `mediathek` `{id, from?, to?}` its video in the ARD Mediathek (`id` for `GET /tv/guide/mediathek`) and from when until when it is there (Unix seconds). `small_image` (only with `small_images` on, see `/tv/guide/source`): the ID of a small copy of `image`, for `GET /tv/guide/images/{id}` |
| `GET /tv/guide/day` | `from`, `to` (Unix seconds; default: the next 24 hours; at most 36 hours) | The guide of all visible channels: `{fetched, from, to, until, channels: [{channel, programmes}]}`, in the order of the channel list, without channels that have no programmes then. Programmes as in `GET /tv/guide`, with `desc` cut to 400 characters; those running at `from` are included. `until`: the guide knows nothing from here on (0: no guide) |
| `GET /tv/guide/search` | `q`; `limit` (1–500, default 100) | Programmes of the visible channels, on now or to come, with every word of `q` in title or subtitle (or the episode, the category or the year) or in the description; case and accents make no difference. `{fetched, programmes: [programme + channel + in_text?]}`, by time; those with `in_text` true (only the description has all words) come after the others, by time too. Of more than `limit`, those with a word in the title stay first, those with `in_text` last |
| `GET /tv/guide/images/{id}` | `id`: a programme's `small_image` | JPEG, at most 640 pixels wide and high. At once if it is ready, else after the player fetched the picture. 404 `not_found`: not in the guide, no picture at its address, or `small_images` off; 502 `download_failed`. Show the picture at `image` then |
| `DELETE /tv/guide` **admin** | — | `{"ok": true}`. Event `tv` |
| `GET /tv/guide/channels` **admin** | — | The guide's channels `{channels: [{id, names, paired}], fetched, source}`; `paired`: the IDs of the player's channels it is used for |
| `GET /tv/guide/mediathek` | `id` (a programme's `mediathek.id`) | The programme's video as an online video item, for `POST /online/play`. 404 `not_found` (no longer there), 404 `no_online_video`, 502 `download_failed` or `not_here` (not available where the player is), 503 `downloads_off` |
| `GET /tv/guide/source` | — | `{url, auto, every_hours, ard, dvb, dvb_waiting, small_images, small_images_channels, images_left, downloads, running, stage, fetched, source, last, next}`. `stage` while `running`: `download`, then `signal` (reading the cable signal, for minutes; the rest of the guide is stored by then, event `tv`); else null. `ard`: details from the ARD programme guide; `dvb`: from the cable signal; `dvb_waiting`: so many channels are still to be read from it, once the box is free (`stage` is `signal` again then). `small_images` (off by default): the player fetches the pictures of the visible channels for the next two days ahead of time and keeps small copies; `small_images_channels` (default 30): only of the first so many channels in the list, 0: of all. The other channels' pictures are fetched when an app asks for them; `images_left`: so many are still to be fetched (event `tv_guide` from time to time meanwhile). `last` (the last attempt, or null): `{at, url, ok, error?, channels, programmes, guide_channels, failures, ard_channels, ard_error?, dvb_channels, dvb_error?, dvb_left?}` (`dvb_left`: the IDs of the channels still to be read); `ok` false with `ard_channels` above 0: the address failed, and the ARD guide went on top of the stored guide |
| `PUT /tv/guide/source` **admin** | Any of `url` (null or "": none), `auto`, `every_hours`, `ard`, `dvb`, `small_images`, `small_images_channels` | As GET. Event `tv_guide`, and `tv` when `small_images` changed |
| `POST /tv/guide/update` **admin** | — | As GET; the update runs in the background. 409 `no_source`, 409 `busy`, 503 `downloads_off`. Events `tv_guide`, `tv` |
| `GET /tv/guide/dvb` **admin** | `channel` (an ID) | A test: what the cable signal carries of the guide (below) |

`GET /tv/guide/dvb` reads the guide in the cable signal
of that channel's transponder, to see what the FRITZ!Box passes on. It
takes up to about 75 s and stores nothing. It also does so while live TV is
on, which may stand still meanwhile. The answer: `{channel, url,
seconds, complete, datagrams, bytes, packets, sections, crc_errors,
present_following, schedule, other, transport_stream, service, services,
sample}`. The three counts after `crc_errors` are sections (now/next, the
schedule, other transponders'); `service` is the channel's service ID;
`services` lists `{service, name, schedule_flag, events, long_texts, first,
last, channel}` for each service; `sample` is the channel's programme now
or next, as in `GET /tv/guide`. 409 `busy` when a recording runs or is due
within ten minutes, 404 `not_found`, 502 `dvb_failed`.

### Teletext

What apps show themselves; on the TV it is shown with
[`PUT /player/overlay`](#playing-and-settings). Needs the capability
`teletext`. `channel` (a query parameter) is a
channel ID; without it, the channel playing (400 if none plays). Asking
starts receiving that channel's teletext, one channel at a time: until
another's is asked for, or, once the channel plays no more, until 3
minutes after the last request. 400 when the channel has no
source for it: no ffmpeg on the player, downloads off for a channel
whose stream cannot carry teletext, or an internet stream (HLS
or DASH) of a channel without a teletext web site.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /tv/teletext` | `channel` | `{channel, name, source, state, message, initial_page, pages, site}`: `source` `stream` (from the broadcast, through ffmpeg) or `web` (from the broadcaster's web site, named in `site`: `ARD Text`, `WDR Text`, `NDR Text`, `SWR Text`, `SAARTEXT`, `ORF TEXT`; null for `stream`); `state` `starting`, `receiving`, `no_teletext` or `ended` (`message`: why); `pages`: the page numbers received so far (a web source: those fetched so far) |
| `GET /tv/teletext/page/{n}` | `channel`, `sub` | `{number, found, sub, subpages, rows, links, version, next, channel, source, state, message}`. `n` 100–899. `rows`: 25 rows of `{text, fg, bg, flags}`, 40 characters each, and per cell one hex digit of foreground and background colour (0 black, 1 red, 2 green, 3 yellow, 4 blue, 5 magenta, 6 cyan, 7 white) and flags (1 double height, 2 lower half of a double-height row, 4 flash, 8 conceal); block mosaics are U+E200 + mask (contiguous) and U+E240 + mask (separated), mask bit 0 top left to bit 5 bottom right. `found: false`: not (yet) there, with the header row only; `next`: the next page a web source has. `sub`: the subpage shown (0: none); `links`: red, green, yellow, blue, index (page numbers or null; from a web site, red and green are the pages before and after where the site names them); `version` rises when the page changes |
| `GET /tv/teletext/step` | `from`, `dir` (`up`, `down`), `channel` | `{page}`: the next page there is in that direction, or null |

## Recordings

Need `[recordings] enabled` with a path (else 404 `no_recordings`). Changes send
`recordings`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /recordings` | — | `{recordings, space: {used, free, max, keep_free}, playing}`; a recording is `{id, channel_id, channel, title, desc?, start, stop, state, file?, bytes, began?, ended?, error?, resume_ms?}`, `state` one of `scheduled`, `recording`, `done`, `failed`; first the running and planned ones by `start`, then the others, the latest first |
| `POST /recordings` | `{channel, start, stop, title?, desc?}` (a start in the past: now) | The recording |
| `POST /recordings/{id}/stop` | — | End a running recording (kept) or cancel a planned one. `{"ok": true}` |
| `DELETE /recordings/{id}` | — | Delete it and its file; 409 `recording` while it runs. `{"ok": true}` |
| `POST /recordings/{id}/play` | `{resume (default true), force}` | Status |

## Information pages

Need the capability `info_pages` (else 404 `no_info_pages`).
Up to four pages with up to four items each, shown over what plays or on
the black screen ([`PUT /player/overlay`](#playing-and-settings)). The player fetches what they show, only while a page is
on the TV or one of `views` and `image` is asked for.

An item has a `kind`; numbers outside the range given are moved into it:

| `kind` | Fields |
|---|---|
| `weather` | `place`, `days` (2–14, default 7), `hours` of the first graph (12–72, default 48), `radar`, `warnings` (bool, default true) |
| `football` | `leagues`: 1–8 of `{key, name}` (`key` as in `GET /info/leagues`), `table` (bool, default true), `teams` (up to 20 names as in `GET /info/leagues/{key}/teams`: favourites, whose matches come first) and `highlight` (mark them in the table; bool, default true) |
| `fuel` | `place`, `km` (1–25), `fuel` (`e5`, `e10`, `diesel`; default `e5`): the kind shown first |
| `traffic` | `place`, `km` (5–100), `works` (roadworks), `reports` (jams and other reports; bool, default true) |

`place` is `{name, lat, lon}`, kept to three decimals (about 100 m).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /info` | — | `{pages: [{name, items}], close_after, has_fuel_key, max_pages, max_items}`. `close_after`: minutes after the last key until a page closes, 0: never; `has_fuel_key`: whether there is a key for the fuel prices |
| `PUT /info` **admin** | Any of `pages`, `close_after`, `fuel_key` (Tankerkönig's API key, 36 characters; "": none) | As GET. The key is never given back. Event `info_pages` |
| `GET /info/views` | `page`, `item`, `view`, `lang` (`de`, `en`; default the TV's language), `wait` (ms to wait for data, default 8000, at most 15000) | `{tiles, item, view, views, steps}`. `tiles`: where the page's items are in its picture, `[x, y, width, height]` from 0 to 1; for the item in full, the names of its `views` and how many `steps` each has (parts of a list, sizes of a map) |
| `GET /info/image` | As above, with `step` and `width` (320–3840, default 1920) | The page as the TV shows it, as a PNG picture, 16:9 |
| `GET /info/places` | `q` (a name or postal code), `lang` | `{places: [{name, region, lat, lon}]}`; 502 `download_failed` |
| `GET /info/leagues` | — | `{leagues: [{key, name, season}]}` of OpenLigaDB, and those read from teletext (`text-rl-suedwest`, `text-rl-west`); 502 `download_failed` |
| `GET /info/leagues/{key}/teams` | — | `{teams: [name]}` of the league's season, by name; 404 `not_found`, 502 `download_failed` |

## Photos

Need the capability `photos` (else 404 `no_photos`). The photo library is
only read, but for its folders for uploads and for
[copies of libraries](#copies-of-libraries); albums are lists of its photos,
kept in files of their own ([PHOTO-ALBUMS.md](PHOTO-ALBUMS.md)). The same
routes, up to the uploads, are those of the service on people's own computers
([On a computer](#on-a-computer)).

A **photo** is `{file, width, height, taken, version}`: its path within the
library, its size upright, when it was taken (`2026-07-12T12:39:10`, by the
camera's clock), and a text that changes with the file. In an **album** it
has also `index` (from 0), `rotate` (0, 90, 180, 270: clockwise), `crop`
(`[left, top, right, bottom]` of the turned photo, from 0 to 1, or null),
`caption` and `state`: `ok`, `changed` (it has another size than when it was
turned or cropped here: `rotate` and `crop` are set aside, and given as 0 and
null), or `missing` (not in the library; `width`, `height`, `taken` and
`version` are null).

A summary of an album is `{id, library, changeable, title, version, modified,
photos, missing, changed, folder, new, cover}`: `library` is the name of the
copied library it belongs to, or null for one of the player's own. One with a
`library` is changed by its owner's devices only: the computer the copy comes
from, and each device whose [uploads belong to it](#copies-of-libraries);
`changeable` says whether the device that asks may (else 409 `library_album`).
Such an album has only photos of that library, and those that wait for it in the
folder for uploads (else 409 `not_in_library`). `photos`
counts all of them, `missing` and `changed` those in that state; `folder` is
the folder it was made from (or null), `new` how many photos of that folder
it does not know; `cover` is the first photo of it that is there, or null.
Changing an album takes `If-Match` with its `version`, as
[playlists](#lists-versions-and-concurrency) do.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /photos` | — | `{settings, photos, loose, new, uploads, unreadable: [{file, why}], unreadable_albums: [{id, why}], scan: {scanning, last}}`; `photos`: how many there are, `loose`: how many of them, without those of copied libraries, are in no album; `new`: how many of them came lately (`/photos/new`); `uploads`: the folder for uploads, null without one. `settings`: `seconds` a photo is shown (3–600, default 8), `fade` into the next (default true), `captions` (default true), `shuffle` (default false), `order` of the photos of a folder (`taken`, `name`, `modified`; default `taken`) |
| `PUT /photos` | Any of the settings | As GET. Event `photos` |
| `POST /photos/rescan` | — | `{"ok": true}`; 409 `busy`. Looks for changes now (the player also sees them by itself) |
| `GET /photos/folder` | `folder` (default: the library itself), `below` (optional, `true`: also the photos of the folders in it, as in a slideshow) | `{folder, folders: [{folder, name, photos, folders, cover}], photos: [photo]}`: the folders and photos right in it; the `photos` of a folder in it are counted with those of its own folders, of which `folders` are right in it |
| `GET /photos/loose` | `limit` (default 500) | `{photos}`: those in no album, latest first |
| `GET /photos/new` | — | `{photos: [photo], days}`: those taken in during the last `days`, wherever they are now, each with `came` (Unix seconds): what came together latest first, and in it the photos taken last |
| `GET /photos/image` | `file`, `size` (240, 480, 1080, 2160 or 3840: the longer edge), `rotate`, `crop` (four numbers with commas), `version` (a client's own mark for its cache) | A JPEG picture; 404 `not_found`, 422 `unreadable` |
| `GET /photos/file` | `file`, `rotate`, `crop` (as above), `common` (optional, `true`: a HEIC or AVIF photo as JPEG, which every program reads) | The photo as a file, in full size, for other programs; `Content-Type` says its kind. Neither turned nor cropped, it is the library's own file. Otherwise a new one of the same kind, or JPEG for HEIC and AVIF, with the date and the place of the photo's file. 404 `not_found`, 422 `unreadable` |
| `GET /photos/albums` | — | `{albums: [summary]}`: the player's own by title, then those of each copied library |
| `POST /photos/albums` | `{title, files?, folder?, library?}`: with these photos, or all of a folder and the folders in it; in this copied library, or for everyone | Summary. Event `photos` |
| `GET /photos/albums/{id}` | — | `{album: summary, photos: [photo], new: [photo]}` |
| `PUT /photos/albums/{id}` | Any of `title`, `skip_new: true` (the photos new in its folder are not wanted); `If-Match` | Summary |
| `DELETE /photos/albums/{id}` | `If-Match` | `{"ok": true}`. The photos stay |
| `POST /photos/albums/{id}/photos` | Any of `files`, `folder`, `new: true` (those new in its folder); `unique: true` (without those the album has already) and `index` (default: at the end); `If-Match` | Summary |
| `PUT /photos/albums/{id}/photos` | `{order: [index]}`: the photos by their places until now, in their new order; what is left out leaves the album; `If-Match` | Summary |
| `PUT /photos/albums/{id}/photos/{index}` | Any of `rotate`, `crop` (`[0, 0, 1, 1]`: all of it), `caption`; `If-Match` | Summary |
| `POST /photos/uploads/wanted` | `{photos: [{sha256, bytes}]}`, at most 1000 | For apps before 1.4; `known` says more. `{wanted: [sha256]}`: those the player never got. 404 `no_photo_uploads` without the capability `photo_uploads` |
| `POST /photos/uploads/known` | `{fingerprints: [text]}`, at most 1000. A fingerprint is the size of the file in bytes, a hyphen, and the first 32 digits of the SHA-256 of its first 64 KiB | `{known: [{fingerprint, file}]}`: those in the library, however they came there, with their place; `file` null: it was uploaded once and is not there any more. The others are left out |
| `PUT /photos/uploads/{sha256}` | `name` (the file's name), `taken` (optional, `2026-07-12T12:39:10`: for a photo that does not say so itself), `folder` (optional: a folder within that for uploads), `monthly` (optional, `true`: in `folder`, into one for each month), `again` (optional, `true`: also if it was uploaded once and is not there any more); body: the file, a photo of at most 300 MB, or a film or raw file, which the library keeps and does not show, of at most 100 GB | `{file, stored}`; `stored` false: it came before, or is in the library already, at `file`. 400 if the body has another SHA-256, 413 `too_large`, 422 `unreadable` for what is no photo, 507 `disk_full`. It is put into the folder for uploads: into `folder`, with `monthly` into one for the month there (`Uploads/anna/2026-07`), and without `folder` into one with the device's name and one for the month |

### Copies of libraries

Need the capability `photo_libraries` (else 404 `no_photo_libraries`). People
have their photo libraries on their computers; the player keeps a copy of
each, a folder of its own library (`Libraries/anna/…`). A computer decides what
is to change in its copy, the player does it (DESIGN §8.23). A `{name}` is that
of a folder; `file` and the like are paths within that library. A copy holds
photos, films, raw files and the owner's albums (`Albums/*.toml`), nothing else
and nothing hidden.

Only who has the copy's `id`, a secret text of at least 16 characters, may
change it (else 409 `library_taken`); any paired device may read it.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /photos/libraries` | — | `{libraries: [{name, device, complete, folder, photos, albums, changed, yours}], free}`: `device` is the one that keeps it up to date, `complete` when it was last the same as its library (Unix seconds; 0: not yet), `folder` its path in the player's library, `changed` how many of its albums were changed here and not yet seen by that computer, `yours`: the device that asks may change its albums; `free` the bytes free on the disk |
| `PUT /photos/libraries/{name}` | `{id, take_over?}` | `{name, device, complete, folder}`. Begins a copy or goes on with one. The copy this `id` has under another name gets this one. `take_over`: also one with another `id`: the same person has a new computer |
| `DELETE /photos/libraries/{name}` | `id` | `{"ok": true}`. Ends the copy; its files go to the trash |
| `GET /photos/libraries/{name}/files` | — | `{files: [[path, bytes, modified]]}`, `modified` in Unix seconds |
| `PUT /photos/libraries/{name}/files` | `{id, moves?: [{from, to, fingerprint}], remove?: [file], forget?: [folder], complete?}` | `{refused: [{file, why}]}`: with those something was not possible. A file is moved if it has this fingerprint and nothing is at its new place. `remove`: into the trash, where it stays for 30 days. `forget`: folders deleted for good, also from the trash. `complete`: the copy is the same as the library now |
| `GET /photos/libraries/{name}/file` | `file` | The file as it is |
| `PUT /photos/libraries/{name}/file` | `id`, `file`, `sha256`, `modified` (Unix seconds); body: the file | `{"ok": true}`. What was at its place goes to the trash. 400 if the body has another SHA-256, 413 `too_large`, 422 `unreadable` for what belongs to no library, 507 `disk_full`, 423 `album_changed` for an album that was changed here and that the computer has not seen |

**Albums that were changed here.** The player keeps what the owner's computer
had last of such an album until that has seen the change. Until then a request to
replace or remove the file is refused.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /photos/libraries/{name}/albums` | — | `{albums: [{album, before, now, modified, device}]}`: `album` is the name of the file without `.toml`, `before` its text as the computer had it last (null: it is new), `now` its text now (null: it was deleted), `modified` when it was changed (Unix seconds) and `device` who changed it last |
| `PUT /photos/libraries/{name}/albums` | `{id, album, now}` | `{"ok": true}`. The computer has seen this text (null: that the album was deleted), whatever it made of it. If the album was changed again meanwhile, that is still to be seen |

**What phones upload** waits in the folder for uploads until its owner's
computer has it. Each device has a folder there, and is a *sender*, that
belongs to one library or to none.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /photos/uploads/senders` | — | `{senders: [{name, photos, library, you}]}`: `name` of the folder, `photos` in it now, the `library` they belong to or null; `you`: it is the one of the device that asks, which is listed in any case |
| `PUT /photos/uploads/senders/{name}` | `{library}`: the name of a copied library, or null | `{"ok": true}`. Any device may say so. Event `photos` with `what` `senders` |
| `GET /photos/libraries/{name}/inbox` | — | `{files: [[path, bytes, modified, fingerprint]]}` of its senders, by their paths in the folder for uploads |
| `GET /photos/libraries/{name}/inbox/file` | `file` | The file as it is |
| `PUT /photos/libraries/{name}/inbox` | `{id, arrived?: [{file, to, fingerprint, modified}], remove?: [file]}` | `{refused: [{file, why}]}`. `arrived`: they are in the library, at `to`, and take that place in its copy; with `to` null (they are not to be on the player) they are deleted. `remove`: the owner has deleted them; into the trash |

### On the TV

A slideshow is started with [`PUT /player/overlay`](#playing-and-settings),
`kind` `photos`: with `album` (its ID) or `folder` (`""`: all photos), at
`index` or at the photo `file`; `shuffle` for this time only. Without `album`
and `folder` it changes the one shown: to `index`, by `step` (1, −1),
`paused`, `shuffle`; if none is shown, it shows what was shown last.

### On a computer

`prmp-photosd` looks after the photo library on somebody's own computer (DESIGN
§8.23) and speaks this interface too, for prmp Photos: `/photos…` as above, but
for copies of libraries, and the routes below. It listens on `127.0.0.1` only,
without TLS. Port and token are in `$XDG_RUNTIME_DIR/prmp-photos/service.json`
(`{port, token, version, pid}`), which only the user can read; both stay the same
when the service begins anew.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /status` | — | `{type: "status", server: {name, version, api_version, capabilities}, library}`. `capabilities`: `library`, and with a library whose folder is there `photos` and `photo_uploads`. Without one, `/photos…` answers 404 `no_library` |
| `GET /library` | — | `{path, there, suggested, name, here_only: [folder], copying, player: {host, port, fingerprint}, copy}`: `path` the library's folder, null before it is set up; `there`: that folder exists now; `suggested`: the user's folder for pictures; `name`: what the library is called on the player; `here_only`: folders that are not copied; `copying`: it is to be copied; `player`: null without one |
| `PUT /library` | Any of `path`, `name`, `here_only`, `copying` | As GET. A `path` that is not there is made; one that cannot be a library (`/`, the home folder itself) gets 400. With another `path` the service begins anew: connections end. `here_only` is then that for screenshots, if none is given |
| `PUT /library/player` | `{host, port, fingerprint, token}`: the player, paired by the program | `{"ok": true}` |
| `DELETE /library/player` | — | `{"ok": true}`. The copy on the player stays as it is |
| `POST /library/copy` | `{do}`: `now` (compare now), or the answer to a question: `remove` (what is gone here goes from the copy too), `restore` (it comes back from the copy), `take_over` (the copy with this name is this user's, from another computer) | `{"ok": true}` |
| `POST /library/show` | `{album}` or `{folder}` of this library | `{source, photos, there, ready}`: `source` is what to send to the player with `PUT /player/overlay` (null: the player was not reached yet), `there` how many of the `photos` are on the player; `ready`: the show can begin. Until then these photos are copied before all others |
| `POST /library/change` | `{files, rotate?, crop?}`: at most 1000 photos, all turned by `rotate` (90, 180 or 270: clockwise) and then cut to `crop` (as in an album) | `{undo, changed, kept, failed: [{file, error, why}]}`. Changes the photos' files (DESIGN §8.24). `undo`: a number for taking it back, null if nothing was changed; `changed`: how many photos were; `kept`: files as they were are in the trash. `error` of a photo that stays as it is: `protected` (its file or folder), `moving` (an animated picture), `changed` (by another program just then) or `failed`; `why` says it in words. The albums go with the photos. 404 `no_library` |
| `POST /library/undo` | `{undo}` | The same. Brings back the photos and albums as they were before that change, in any order. 409 `cannot_undo`: that is more than 50 changes ago, or the service has begun anew |
| `PUT /library/receive` | — | `{link, phones: [{name, photos, left, state}]}`. Opens the door for phones (below), or keeps it open: it closes a minute after the last of these requests. `link` is what the app reads from a QR code. A phone's `state`: `comparing`, `sending`, `done`, or `gone` (it stopped in the middle). 404 `no_library`, 409 `no_network` |
| `DELETE /library/receive` | — | `{"ok": true}`. Closes it; the next one has another key |

`copy` is `{state, files, bytes, file, sent, last, folder, question, error,
problems: [{file, why}], both: [{title, other}]}`. `state`: `off` (no library, no player, or not to be
copied), `away` (the player does not answer), `comparing`, `copying`, `fetching`
(files come back), `receiving` (what phones left on the player comes into the
library), `waiting` (for the answer to `question`), `failed` (`error`: `{code,
message}`; tried again after ten minutes), `done`. `files` and `bytes` are still to
go, `file` is on its way with `sent` bytes gone, `last` when the copy was last
complete (Unix seconds; 0: never), `folder` its path in the player's library. `question` is `{kind: "gone", files, of}` (so many files of the library
are gone at once) or `{kind: "taken", name}` (another computer's copy has this name).
`both` lists the albums that were changed here and on the player since the service
began: `title` is the album here, `other` the one with the player's version.

Its events, on `GET /events`: `status` first and whenever a client was too slow,
`photos` as from the player, `library` (its settings changed: ask again),
`copy` with the fields of `copy`, and `receive` with `phones`.

**The door for phones** takes photos from the app without the player, in the
same network. Its link is
`prmp://photos?h=192.0.2.7,198.51.100.7&p=7444&fp=<SHA-256 of its certificate>&k=<key>&n=anna`:
the computer's addresses, the port (7444 if it is free), and the library's name. It
speaks this interface over TLS, with the key as the token, and has these routes only;
the others get 404 `no_route`, an old or wrong key 401:

| Route | Request | Answer, notes |
|---|---|---|
| `GET /status` | — | As above |
| `PUT /phone` | `{name, photos, left}`: what the phone is called, how many photos it sends (null: it is comparing, or the user is choosing) and how many of them are still to come | `{"ok": true}`. Every few seconds; after 20 s without it the phone counts as gone |
| `POST /photos/uploads/known` | As above | As above |
| `PUT /photos/uploads/{sha256}` | As above | As above. The photo goes into the library, into the folder for its month |

## Online videos

Need `[online_video] enabled` (else 404 `no_online_video`). An item is
`{url, title, id?, channel?, duration_ms?, thumbnail?, kind: "video" |
"playlist", live?, resume_ms?, aired?, description?, page?, blocked?}`; the
last four only for Mediathek programmes: when it was broadcast (Unix
seconds), what it is about, its page, and `true` if the broadcaster does not
send it to where the player is (only in search results). yt-dlp failures: 503
`online_unavailable`, 504 `online_timeout`, 502 `online_error`, `not_here`,
`bot_check` or `cookies_expired`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /online/search` | `q`, `limit` (1–50), `kind` (`video`, `playlist`; YouTube only), `source` (`youtube`, the default, or `mediathek`: the broadcasters' Mediatheken, newest first, with up to `limit` programmes from Swiss television besides) | `{query, kind, source, results}`; 404 `no_mediathek` with that search switched off, 502 `online_error` |
| `GET /online/picture` | `page` (a Mediathek programme's `page`) | Its picture; 404 if there is none or it did not load |
| `GET /online/resolve` | `url` | `{item, entries, start}` |
| `POST /online/play` | One of `item`, `url`, `playlist` (ID), `entries` (with `index`, `name`, `is_playlist`: an online playlist's videos, which follow each other with autoplay; otherwise each video stops at its end); `resume`, `force` | Status |
| `GET /online/favorites` | — | `{favorites: [{fav_id, added, …item}]}` |
| `POST /online/favorites` | An item as listed | The favourite. Event `online` |
| `DELETE /online/favorites/{id}` | — | `{"ok": true}` |
| `GET /online/playlists` | — | `{playlists}`: `{id, name, length, duration_ms, thumbnail?, created, modified, version, source?}` |
| `POST /online/playlists` | `{name?, entries?, source?}` (`source`: an online playlist's address, copied) | The playlist. Event `online` |
| `GET /online/playlists/{id}` | — | `{playlist, entries}` |
| `PUT /online/playlists/{id}` | `{name}` | The playlist |
| `DELETE /online/playlists/{id}` | — | `{"ok": true}` |
| `POST /online/playlists/{id}/entries` | `{entries, index?}`; `If-Match` | The playlist |
| `DELETE /online/playlists/{id}/entries/{index}` | `If-Match` | The playlist |
| `POST /online/playlists/{id}/move` | `{from, to}`; `If-Match` | The playlist |
| `POST /online/playlists/{id}/update` | — | Fetched again from its `source`. The playlist |
| `GET /online/history` | — | `{history: [{played, …item}]}` |
| `DELETE /online/history` | `url` (optional: one video) | `{removed}` |

## Internet radio

Need `[radio] enabled` (else 404 `no_radio`). A station is `{name, url,
uuid?, homepage?, favicon?, country?, countrycode?, language?, tags?,
codec?, bitrate?, hls?, fav_id?, has_logo?, played?}`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /radio/search` | `q`, `country`, `language`, `tag`, `limit`, or `uuid` | `{query, stations}` from radio-browser.info; 502 `download_failed`, 503 `downloads_off` |
| `GET /radio/favorites` | — | `{favorites}`: the stations kept, in order |
| `POST /radio/favorites` | A station as listed (`name` and `url` will do), and `index` (optional) | The favourite (its logo is fetched in the background). Event `radio` |
| `PUT /radio/favorites/{id}` | `{name?, url?}` | The station |
| `DELETE /radio/favorites/{id}` | — | `{"ok": true}` |
| `POST /radio/favorites/{id}/move` | `{to}` | `{favorites}` |
| `GET /radio/favorites/{id}/logo` | — | Image; 404 |
| `GET /radio/recent` | — | `{recent}`: the last stations played |
| `DELETE /radio/recent` | `url` (optional: one station) | `{removed}` |
| `POST /radio/play` | One of `favorite` (its ID), `item` (a station), `url` (and `name`), `uuid`, `step` (1, −1), `number` (from 1), none (the last one); `force` | Status; 503 `radio_error` |

## Web pages

Need `[web] enabled` (else 404 `no_web`). A bookmark is `{id, name, url,
fullscreen, play: "browser" | "mpv", start: "confirm" | "auto"}`;
`fullscreen` is `auto`, `off`, `video`, `key:K` or `click:SELECTOR`.
Browser failures: 503 `web_error`. Addresses of the player itself, in a
bookmark, in `POST /web/play` or in `navigate`, are for administrators
only (403).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /web/bookmarks` | — | `{bookmarks}` |
| `POST /web/bookmarks` | `{url, name?, fullscreen?, play?, start?}` (at most 200 bookmarks) | The bookmark. Event `web` |
| `PUT /web/bookmarks/{id}` | The same fields, each optional | The bookmark |
| `DELETE /web/bookmarks/{id}` | — | `{"ok": true}` |
| `POST /web/bookmarks/{id}/move` | `{to}` | `{"ok": true}` |
| `POST /web/play` | One of `{bookmark}` or `{url}` (http or https), or neither: the page open, else the bookmark opened last; `force` | Status |
| `POST /web/watch` | — | Status: the player takes the page over (full screen, or its stream to mpv); 404 without a page |
| `POST /web/fullscreen` | `{on}` | `{done}`: whether the page did it |
| `GET /web/pad` | WebSocket upgrade | The [web pad](#web-pad-websocket) |
| `POST /web/input` | One input (see below) | `{field, zoom?}`: the kind of text field the focus is in afterwards (`text`, `password`, null), the zoom in percent after a `zoom` |

### Web pad WebSocket

`GET /web/pad` is the touchpad as a stream. Each text message from the app is one input; the player applies
them in order, without being waited for, and merges moves (and scrolls)
that piled up. Largest message: 16 KiB.

An input has exactly one of:

| Field | Value |
|---|---|
| `move` | `[dx, dy]`: move the pointer, in page widths (each clamped to ±2) |
| `click` | `true`: a left click where the pointer is |
| `button` | `true` press, `false` release the left button (a drag) |
| `text` | Type this text (at most 2000 characters) |
| `key` | `Enter`, `Backspace`, `Tab`, `Escape`, `Space`, `ArrowUp`, `ArrowDown`, `ArrowLeft`, `ArrowRight`, `PageUp`, `PageDown`, `Home`, `End`, or one character |
| `scroll` | `[dx, dy]` pixels where the pointer is, right and down positive (clamped to ±5000) |
| `navigate` | An http(s) address |
| `back`, `forward`, `reload` | `true`. Back never leads to the browser's empty start page; with no earlier page, it closes a window the site opened |
| `zoom` | `in`, `out`, `reset` (to `[web] zoom`) or `get` |

The player answers, as text messages: `{"field": …}` after a click, a
release, a key or text (150 ms later, once the page has moved its focus),
`{"zoom": percent}` after a zoom, and `{"error": "<message>"}` for an
input that is invalid or refused (not for moves and scrolls). Errors in
`POST /web/input` are 400 `bad_request` (also for browser failures) or 404
`not_found` (no page open).

## Lights

Need `[lights] enabled` (else 404 `no_lights`). "The setup" below is the
answer of `GET /lights`; the event `lights` says that the setup or the
lights' state changed. Zigbee failures: 503 `zigbee_unreachable` (the stick or
the MQTT broker), 504 `zigbee_timeout`, 502 `zigbee_error`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /lights` | — | `{enabled, room, settings, status, permit_join, devices, groups, palettes, routines, clock}` |
| `PUT /lights` | `{enabled, room, effect, intensity, lights, lead_ms}` (following the music) | The setup |
| `POST /lights/identify` | `{lights: [name]}` (1–32) | `{"ok": true}`: each blinks once, in order |
| `POST /lights/control` | `{target, …state}` (Zigbee2MQTT `set` fields: `state`, `brightness`, `color`, …) | `{"ok": true}` |
| `POST /lights/permit-join` **admin** | `{seconds}` (0 closes) | The setup |
| `PUT /lights/devices/{ieee}` **admin** | `{name?, room?}` (`room`: a group ID or null) | The setup, with `bind_error` |
| `DELETE /lights/devices/{ieee}` **admin** | Query `force` | The setup |
| `POST /lights/devices/{ieee}/bind` **admin** | — | `{"ok": true}`: bind a remote to prmp again (after it was asleep) |
| `POST /lights/groups` **admin** | `{name?, members?, room?}` | The setup with `group` (its ID) |
| `PUT /lights/groups/{id}` **admin** | `{name?, members?, room?}` | The setup |
| `DELETE /lights/groups/{id}` **admin** | — | The setup |
| `POST /lights/groups/{id}/scenes` | `{name?}`: the lights' state now | The setup with `scene` |
| `PUT /lights/groups/{id}/scenes/{scene}` | `{name?, capture?}` (`capture`: store the state now) | The setup |
| `DELETE /lights/groups/{id}/scenes/{scene}` | — | The setup |
| `POST /lights/groups/{id}/scenes/{scene}/recall` | — | `{"ok": true}` |
| `POST /lights/groups/{id}/next-scene` | `{step: 1 \| -1}` | The setup with `scene` |
| `PUT /lights/groups/{id}/shortcuts` | `{palettes: [id]}` | The setup |
| `GET /lights/atmospheres` | — | `{palettes, rooms, …}` |
| `POST /lights/groups/{id}/atmosphere` | `{palette, speed?, brightness?, depth?}` | The setup |
| `DELETE /lights/groups/{id}/atmosphere` | — | The setup |
| `POST /lights/palettes` | `{name?, colors?, speed?, brightness?, depth?}` | The setup with `palette` |
| `PUT /lights/palettes/{id}` | The same | The setup |
| `DELETE /lights/palettes/{id}` | — | The setup |
| `POST /lights/palettes/{id}/restore`, `POST /lights/palettes/restore` | — | Reset one built-in palette, or bring all back. The setup |
| `GET /lights/routines` | — | `{routines, clock, rooms}` (`rooms`: IDs, names and scenes, for prmpctl) |
| `POST /lights/routines` | A routine (below) | The setup with `routine` (its ID) |
| `PUT /lights/routines/{id}` | A routine | The setup; a skipped run stays skipped while the schedule is the same |
| `DELETE /lights/routines/{id}` | — | The setup |
| `POST /lights/routines/{id}/start` | `{try}` | The setup: started now by hand; `try`: in short form, the lights put back after it |
| `POST /lights/routines/{id}/stop` | — | The setup (the lights stay; a try's are put back) |
| `POST /lights/routines/{id}/skip` | `{skip}` | The setup; 400 if no run is planned |
| `POST /lights/test` | `{kind: "sync" \| "rate" \| "stop", force}` | Diagnostics |
| `GET /lights/diagnostics` | — | Diagnostics (`debug`, `settings`, `status`, `music`, `test`, `zigbee`, …) |
| `POST /lights/diagnostics/reset` | — | Diagnostics |
| `POST /lights/debug` | `{on}` | Diagnostics; while on, `lights_problem` events are sent |

A routine: `{name, enabled?, rooms: [group ID], action,
time?, days?, date?, only_if_off?, off_after?}`. `action` is
`{kind: "wake_up", minutes, brightness, color_temp, start_brightness?}`
(minutes 1–120, brightness 1–254, `color_temp` 153–500 mired,
`start_brightness` 1 by default), `{kind: "sleep", minutes}`,
`{kind: "scene", scene}` (one room), `{kind: "atmosphere", palette}` or
`{kind: "off"}`. `time` is `"HH:MM"` (local time) with `days` (ISO
weekdays, 1 = Monday) or `date` (`"YYYY-MM-DD"`, once); without `time`
the routine runs only when started. `off_after`: minutes (1–1440) after
the end after which the rooms go off, unless their lights were changed.
In `GET /lights` each routine adds `id`, `last`, `skip`, `next: {at,
start}` (Unix seconds; `start` is when a fade begins), `skipped` and
`after` (the run after the skipped one), and while it runs `running:
{start_ms, end_ms, off_ms, try, progress}`. `clock: {synced, now}`:
whether the player's clock is synchronised (null: unknown).
