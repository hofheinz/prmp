# prmp player API (version 1)

The HTTP and WebSocket API of `prmpd`, as the Android app and `prmpctl`
use it. This file describes what the code does; the routes are defined in
`player/prmpd/src/api.rs` (`router`) and `player/prmpd/src/admin.rs`.
When a route changes, change this file with it.

Contents: [Conventions](#conventions) · [Status](#the-status-object) ·
[Events](#events-websocket) · [Pairing and devices](#pairing-and-devices) ·
[Transport and settings](#transport-and-settings) · [Queue](#queue) ·
[Music library](#music-library) · [Playlists and favourites](#playlists-and-favourites) ·
[Videos](#videos) · [Live TV](#live-tv) · [Recordings](#recordings) ·
[Online videos](#online-videos) · [Internet radio](#internet-radio) ·
[Web pages](#web-pages) · [Lights](#lights) · [Admin socket](#admin-socket)

## Conventions

### Transport

- HTTPS only, TLS 1.3, HTTP/1.1 or HTTP/2 (ALPN). Default port 7443
  (`[network] listen`). The certificate is self-signed; the app pins its
  SHA-256 fingerprint, which the pairing link carries (`fp=`).
- Only clients on a subnet of `[network] interface`, loopback and
  `[network] extra_allowed` may connect; others are disconnected before
  the TLS handshake. At most 64 connections at a time; a handshake has
  10 s.
- Base path: `/api/v1`. All paths below are relative to it.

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
  (M3U playlists, posters, guides, MusicBrainz pages). "Body optional"
  means an empty body is the same as `{}` with every field at its default.
- Many bodies refuse unknown fields (400 `bad_request`): send only the
  fields listed.
- Largest body: 1 MiB; `POST /tv/channels/import` 4 MiB,
  `PUT /videos/{id}/poster` 8 MiB, `PUT /metadata/musicbrainz/...` 4 MiB,
  `PUT /tv/guide` 48 MiB.
- Times are Unix seconds, durations and positions milliseconds (`*_ms`).
- `force: true` (in the bodies of commands that start something): start
  even if the TV shows another input. Without it such a command answers
  409 `tv_in_use` and changes nothing.

### Answers

- JSON. Transport commands, and every command that starts or stops
  something, answer with the full [status](#the-status-object). Other
  changes answer `{"ok": true}` or the changed object, as listed.
- Images (covers, posters, artist pictures, station logos) are sent as
  they are, with an `ETag`; a request with a matching `If-None-Match` is
  answered 304. They carry `Cache-Control: private, max-age=86400`, all
  other answers `no-store`.
- Every answer has `X-Content-Type-Options: nosniff` and
  `Referrer-Policy: no-referrer`.

### Errors

`{"error": "<code>", "message": "<text for people>"}` with the HTTP status
below. Apps branch on `error`; `message` is English and may change.
(Malformed path or query parameters, unknown routes and wrong methods are
refused by the HTTP framework itself: 400, 404 or 405 with a plain-text
or empty body.)

| Code | Status | Meaning |
|---|---|---|
| `bad_request` | 400 | Invalid body, parameter or value; the message says which |
| `unauthorized` | 401 | Missing or unknown token |
| `forbidden` | 403 | Admin devices only |
| `no_pairing`, `wrong_code`, `pairing_locked` | 403 | `POST /pair`: no pairing open, wrong code, 5 wrong codes (pairing closed) |
| `not_found` | 404 | No such item (also: a queue item, page, bookmark or station that is not there) |
| `no_music`, `no_videos`, `no_tv`, `no_recordings`, `no_online_video`, `no_mediathek`, `no_radio`, `no_web`, `no_lights`, `no_info_pages` | 404 | That part of the player is switched off or not configured |
| `not_in_wikidata`, `no_picture` | 404 | A download found nothing |
| `empty_queue`, `tv_in_use`, `last_admin`, `busy`, `recording`, `ambiguous`, `no_source` | 409 | Conflicts: nothing to play; the TV shows another input; the last admin device; a scan or guide update already running, or a recording that needs the tuner; a recording still running; several artists of that name; no guide address |
| `version_conflict` | 412 | `If-Match` names an older playlist version |
| `rate_limited` | 429 | Too many failures from this address |
| `internal` | 500 | A fault in the player (see its log) |
| `download_failed`, `online_error`, `dvb_failed`, `zigbee_error` | 502 | The site, yt-dlp, the FRITZ!Box (SAT>IP server) or the Zigbee network failed |
| `cec_error`, `video_error`, `radio_error`, `web_error`, `online_unavailable`, `downloads_off`, `zigbee_unreachable` | 503 | CEC, mpv, the radio stream, the browser or yt-dlp failed; `[downloads] enabled = false`; the Zigbee network is not reachable |
| `online_timeout`, `zigbee_timeout` | 504 | yt-dlp or the Zigbee network did not answer in time |

### Versions and capabilities

`api_version` (in `GET /status` → `server` and in the pairing answer) is
1. A new feature adds a **capability** instead of a new API version; apps
show a feature only when `server.capabilities` lists it:

| Capability | When |
|---|---|
| `cec_power`, `cec_volume`, `events`, `layout`, `upmix`, `upmix_custom`, `speaker_test`, `software_volume`, `tv_standby`, `tv_on`, `tv_on_idle`, `tv_power` (since 0.8.33; needs `power.cec`), `volume_on_tv` (since 0.8.33) | Always |
| `queue`, `library`, `covers`, `mbid_lookup`, `lyrics`, `catalog`, `playlists`, `favorites`, `formats`, `artist_images` | `[music] enabled` |
| `video`, `title_episodes`, `metadata_files`, `title_names` | `[video] enabled` |
| `video_picture`, `subtitle_default`, `video_mode`, `video_view` | `[video]`, `[live_tv]` or `[online_video]` enabled (mpv plays) |
| `downloads` | `[downloads] enabled` |
| `lights`, `lights_test` | `[lights] enabled` and the lights started |
| `tv`, `tv_guide_source`, `tv_edit`, `tv_screen_guide`, `tv_previous` (since 0.8.33), `tv_guide_page` (since 0.8.53) | `[live_tv] enabled` |
| `teletext` | `[live_tv] enabled` and `teletext` (since 0.8.16) |
| `recordings` | `[recordings] enabled` with a path (and live TV on) |
| `online_video` | `[online_video] enabled` |
| `mediathek` | `[online_video] enabled` and `mediathek` (since 0.8.25) |
| `tv_guide_day` (since 0.8.51) | `[live_tv] enabled` |
| `guide_mediathek` | `[online_video]`, `[live_tv]` and `[downloads]` enabled (since 0.8.29) |
| `keys` | `[cec] enabled` and `remote_keys`, or `[input] enabled`: [remote control keys](#remote-control-keys) (since 0.8.47; before: `remote_keys`, `remote_input`) |
| `radio` | `[radio] enabled` |
| `web` | `[web] enabled` |
| `info_pages` | `[info_pages]` and `[downloads]` enabled (since 0.8.40) |
| `info_teams` | With `info_pages`: football items take `teams` and `highlight` (since 0.8.41) |

### Lists, versions and concurrency

- Only `GET /library/artists` and `GET /library/albums` are paged:
  `offset` (default 0) and `limit` (default 100, 1–500); the answer is
  `{"items": [...], "total": n, "offset": n}`. Other lists come whole.
- The queue has a `version` that rises with every change (in the status,
  `GET /queue` and the `queue` event). Playlists and online playlists have
  a `version` too: their edits take an optional `If-Match: "<version>"`
  (quotes and `W/` accepted) and then apply only to that version, else 412
  `version_conflict`. Without the header an edit applies to what is there.

## The status object

`GET /status` and the transport commands answer it; the `status` event is
the same object. Keys:

| Key | Content |
|---|---|
| `type` | `"status"` |
| `seq` | Rises with every status sent; keep the highest when answers and events cross |
| `state` | The music: `playing`, `paused` or `stopped` |
| `current` | `{item_id, index, track}` of the queue's current item, or null |
| `position_ms`, `duration_ms` | Of the current track |
| `queue_version`, `queue_length` | The queue |
| `shuffle`, `repeat` (`off`, `all`, `one`), `replaygain`, `layout`, `upmix`, `upmix_params` | Music settings |
| `tv_standby` (`pause`, `stop`, `rewake`), `tv_on` (`live_tv`, `resume`, `blank`), `tv_on_idle` (`blank`, `live_tv`, `radio`: when nothing was on before), `subtitles` (`off`, `forced`, `on`), `video_mode`, `black_bars` (`never`, `always`, `dvd`), `online_autoplay` (bool, default true), `volume_on_tv` (bool: the volume is shown on the TV when it changes) | Player settings (see `PUT /player/options`) |
| `power` | `{cec, tv, active_source, switched_on_by_us}`. `tv`: `on`, `standby`, `to_on`, `to_standby`, `unknown`, or null if the player does not know, as with a TV that was off when the player started and gives it no HDMI-CEC address: a power button should send `on` then, unless something is on |
| `volume` | `{kind: "cec" \| "software" \| "none", player: {level, muted}}`; with `software` also `level` and `muted` |
| `mode` | What has the TV and the sound: `music`, `radio`, `video` or `web` |
| `video` | While mpv plays (a video, channel, recording or online video): title, position, tracks, chapters, disc titles, `channel`, `previous_channel` (`{id, number, name}` of the channel watched before it, or null), `recording`, `online`, `decoder`, `output`, `view`, … ; else null. `online.live`: it is live now, as yt-dlp said before the start; `duration_ms` is then null (since 0.8.38) |
| `radio` | While a station plays: `{station, state, title, stream_name, codec, bitrate, error}`; else null |
| `web` | While a page is open: `{bookmark, name, url, title, page, address, back, forward, media, playing, paused, fullscreen, watching, handoff}`; else null. `url`: the address opened, without query and fragment; `page`: the page shown now, likewise; `address`: that page's full address; `back`, `forward`: whether those lead anywhere |
| `starting` | While something starts, also the next one of a list: `{kind, id, name, phase}`, `kind` `video`, `channel`, `recording`, `online`, `web`, `music`, `radio`, `test` (the speaker test) or `tv` (only the TV is switched on), `name` empty where there is none, with `phase` `preparing`, `tv` (switching the TV on) or `opening`; else null |
| `info` | While an [information page](#information-pages) is on the TV: `{page, item, view, step}`, each from 0 (`item` null: the whole page); else null (since 0.8.40) |
| `guide_page` | Whether the illustrated TV guide is on the TV (since 0.8.53) |
| `server` | Only in `GET /status` and the first event: `{name, version, api_version, capabilities}`; `name` is the machine's host name ("prmp" if it has none; always "prmp" before 0.8.9), which apps paired with several players show |
| `library` | Only in `GET /status`: the music scan, `{scanning, last}` |

## Events WebSocket

`GET /events` (WebSocket upgrade, with the bearer token). Server to client
only: each text message is one JSON object with a `type`. The first
message is the full status with `server`. A client that falls more than
256 events behind gets the full status instead of what it missed. The
server pings every 25 s; what the client sends is ignored (a close ends
the connection). Largest message accepted: 64 KiB.

| `type` | Fields | When |
|---|---|---|
| `status` | The [status](#the-status-object) | Whatever it shows changed |
| `queue` | `version` | The queue changed |
| `library` | `scanning`; during a scan `files_seen`, `changed`; at its end `result` (counts, or `{error}`) | Music scan |
| `videos` | none, `changed` (a video ID), or `added`, `updated`, `removed` (a scan) | Video library, details, resume positions |
| `video_lookup` | The job's state (as `GET /videos/lookup_missing`) | Fetching missing details |
| `artist_image` | `name` | An artist's picture was fetched or removed |
| `artist_images` | The job's state (as `GET /library/artists/images_missing`) | Fetching missing pictures |
| `lyrics` | `track` (absent: all) | Stored lyrics changed |
| `playlists` | `playlist` | A playlist was created, changed or deleted |
| `favorites` | — | Music favourites changed |
| `devices` | — | A device was paired, removed or changed role |
| `tv` | — | Channel list or guide changed |
| `tv_guide` | `running` | A guide update started or ended, or its source changed |
| `recordings` | — | Recordings changed |
| `teletext` | `shown`: `{channel, page, sub, mode}` or null | Teletext on the TV opened, changed page or mode, or closed |
| `online` | `what` (`favorites`, `playlists`, `history`), `playlist` | Online video lists changed |
| `radio` | `what` (`favorites`, `recent`) | Radio lists changed |
| `web` | `what: "bookmarks"` | Bookmarks changed |
| `info_pages` | — | The information pages were set up anew (fetch `GET /info`); what the TV shows of them is in the status (`info`) |
| `keys` | — | What a remote's keys do, or their waiting times, changed (fetch `GET /keys`; since 0.8.47) |
| `lights` | — | Light setup or state changed (fetch `GET /lights`) |
| `zigbee` | `event`: `changed`, `joined`, `interview`, `left`, `action`, `permit_join`, with `name`, `ieee`, `status`, `supported`, `action`, `group`, `seconds` as they apply | The Zigbee network |
| `lights_problem` | `target`, `what` | A frame not delivered (only while the lights' debug mode is on) |
| `error` | `code`, `message`; `code` is `track_error` (with `item_id`), `output_error`, `video_error`, `radio_error`, `tv_no_signal` (with `channel`: no picture after 10 s; since 0.8.35 the player then opens it again by itself) or `web_ended` | Something failed while playing |
| `notice` | `code` (`tv_standby`, `tv_input`), `action` (`stopped`, `paused`, `rewaking`, `rewake_failed`) | The TV went off or to another input, and what the player did |

## Pairing and devices

| Route | Request | Answer, notes |
|---|---|---|
| `POST /pair` (no token) | `{"code", "device_name"}`: the 10-character code (Crockford base 32: case and characters other than letters and digits ignored, O read as 0, I and L as 1) and a name (control characters dropped, at most 64 characters) | `{"token", "device", "api_version"}`. The token is shown once. Errors 403 `no_pairing`, `wrong_code`, `pairing_locked`; 429; 500 `internal` if the player cannot store the device (pairing is closed; it does not count as a wrong code). Each attempt takes at least 0.3 s. Event `devices` |
| `GET /devices` | — | `{"devices": [device]}`, device = `{id, name, role, created, last_seen}` |
| `GET /devices/me` | — | This device |
| `PUT /devices/{id}` **admin** | `{"role": "admin" \| "control"}` | `{"ok": true}`; 409 `last_admin` if it would leave no admin. Event `devices` |
| `DELETE /devices/{id}` | — | Unpair a device (admin: any; control: only itself). `{"ok": true}`. Event `devices` |

## Transport and settings

| Route | Request | Answer, notes |
|---|---|---|
| `GET /status` | — | The status with `server` and `library` |
| `POST /player/play` | Body optional: `{item_id?, force}` | Status. Without `item_id`: resumes what is paused (a page's video, a video, the radio, the music), else plays the queue from its current or first item; with `item_id`: plays the queue from that item, ending whatever else plays. 409 `empty_queue`, 404 |
| `POST /player/pause`, `/player/stop`, `/player/next`, `/player/previous` | — | Status. They act on what plays: music, a video, a channel (next/previous: the next channel), the radio (the next favourite), a list of online videos |
| `POST /player/toggle` | Body optional: `{force}` | Status. Play or pause |
| `POST /player/seek` | `{"position_ms"}` | Status |
| `PUT /player/options` | Body optional, each field optional: `shuffle` (bool), `repeat`, `replaygain` (`auto`, `album`, `track`, `off`), `layout` (`stereo`, `5.1`), `upmix` (a preset), `upmix_params` ({field: number}, makes the upmix `custom`), `tv_standby`, `tv_on`, `tv_on_idle`, `subtitles`, `video_mode` (`auto` or a name from `GET /video/modes`), `black_bars`, `online_autoplay` (bool: an online playlist goes on to its next video by itself), `volume_on_tv` (bool) | Status. Shared by all apps and kept across restarts |
| `GET /player/upmix` | — | `{presets: [{name, params}], fields: [{name, min, max, step, unit}], current, params, custom}` |
| `POST /player/speaker-test` | `{"channel": "fl" \| "fr" \| "c" \| "lfe" \| "sl" \| "sr" \| "all", force}` | Status. Pink noise on one speaker or each in turn; pauses playback; 400 while a video plays |
| `POST /volume/{cmd}` | `cmd`: `up`, `down`, `mute` (toggle), `unmute`, or a level `0`–`100` (not by CEC). Query `target`: `tv` (CEC) or `player` (the player's own level); none: the configured control | `{"ok": true}`; 400 if that control is not there; 503 `cec_error` |
| `POST /tv-power/{cmd}` | `cmd`: `on` (the TV shows the player), `off` (standby) or `toggle`, by HDMI-CEC (since 0.8.33) | Status. `off` does what the TV's own remote does: what plays stops or pauses (`tv_standby`; never woken again), and `power.tv` is `to_standby` at once. `on` answers once the TV is on, up to 30 s later, with `starting` of kind `tv` meanwhile; then starts what `tv_on` or `tv_on_idle` says, as when the TV is switched on with its own remote (since 0.8.34); with nothing on, `tv_on_idle` also if the TV was on already (since 0.8.39). While something is `starting`, `on` does nothing. 400 without HDMI-CEC; 503 `video_error` if the TV did not take the standby or did not come on |

## Remote control keys

Need the capability `keys` (since 0.8.47; before, `remote_keys` in
`PUT /player/options` and in the status). What the keys of the TV's remote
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
| `PUT /keys` | Each optional: `assign` ({key: action, or null}), `number_wait`, `long_press` (seconds) | The overview with `changed`, the names of the keys assigned as the player writes them. `usual`: the key's own function, also if the configuration says otherwise; null: what the configuration says. 400 `bad_request` for a key, action, value or time that cannot be, and then nothing changes. Event `keys` |
| `POST /keys/learn` | Body optional: `{wait}`, seconds (1–60, default 30) | Waits for the next key on a remote; it does nothing else that time, and a long press is told from a short one. `{key, of, long, key_text, of_text, remote, action, text}`: `of` is the key without `_long`, `remote` the name of the player's own remote (null: the TV's), `action` and `text` what it is assigned to (null: nothing). `{"key": null}`: none came |
| `POST /keys/press` | `{"key"}` | `{"ok": true}`. As if the key were pressed on a remote of the player's own |
| `POST /keys/do` | `{"action"}` | Status. Carries out an action; errors as for the route that does the same |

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

## Queue

Needs the music library (`[music] enabled`).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /queue` | — | `{version, current_item, items: [{id, track}], play_order}` (`track` null if no longer in the library; `play_order`: item IDs, only with shuffle) |
| `POST /queue` | `{tracks?: [track id], album?: album id, mode?: "end" \| "next" \| "replace", play?, force?}` (at most 50000 tracks) | `{version, first_item}`. Events `queue`, `status` |
| `POST /queue/move` | `{"item_id", "to_index"}` | `{"ok": true}` |
| `DELETE /queue/{item}` | — | `{"ok": true}`; 404 |
| `DELETE /queue` | — | `{"ok": true}`: the queue is emptied and playback stops |

## Music library

| Route | Request | Answer, notes |
|---|---|---|
| `GET /library/stats` | — | `{tracks, albums, artists, scan}` |
| `POST /library/rescan` | — | `{"ok": true}`; 409 `busy`; 404 `no_music`. Events `library` |
| `GET /library/artists` | `offset`, `limit` | Page of album artists `{name, sort_name, mbid, album_count, has_image, has_fanart, image_version, covers}` |
| `GET /library/albums` | `offset`, `limit`, `artist`, `release_group`, `sort` (`artist`, `title`, `year`, `added`) | Page of albums |
| `GET /library/albums/{id}` | — | `{album, tracks}` |
| `GET /library/tracks/{id}` | — | `{track, tags: [[name, value]]}` |
| `GET /library/search` | `q` (at most 200 bytes), `limit` (default 50, 1–200) | `{albums, tracks}` |
| `GET /library/mbid/{mbid}` | A MusicBrainz ID | `{albums, tracks, artist}` that carry it (release, release group, recording, artist) |
| `GET /library/catalog` | `version` (optional) | The compact catalogue for smart shuffle: `{version, artists, genres, albums, tracks}`, or `{version, unchanged: true}` if `version` is current |
| `GET /covers/{album_id}` | `size` (128, 256, 512, 1024; none: original) | Image; 404; 400 for another size |
| `GET /library/tracks/{id}/lyrics` | — | `{found, cached, text, synced, instrumental, source, fetched?}`: from the library (`.lrc`, tags), else stored by an app; `found: false, cached: false`: nobody looked yet |
| `PUT /library/tracks/{id}/lyrics` | `{text, synced, instrumental, source, fetched}` (`text` null: none found; at most 256 KiB; `source` 1–32 printable ASCII) | `{"ok": true}`. Event `lyrics` |
| `DELETE /library/tracks/{id}/lyrics` | — | `{deleted}`. Event `lyrics` |
| `DELETE /lyrics` | — | `{deleted: n}`: all stored lyrics. Event `lyrics` |
| `GET /lyrics/missing` | — | `{tracks}` without stored lyrics |
| `GET /metadata/musicbrainz/{kind}/{id}` | — | A MusicBrainz page an app stored (JSON as sent); 404 if none |
| `PUT /metadata/musicbrainz/{kind}/{id}` | The page (JSON) | `{"ok": true}` |

Pictures of artists (fetched by the player from Wikimedia Commons when
asked; need `[downloads] enabled` for fetching):

| Route | Request | Answer, notes |
|---|---|---|
| `GET /library/artist` | `name` | `{artist, source: "folder" \| "download" \| null, download}` (`download`: state, source, author, licence, page) |
| `GET /library/artists/image` | `name`, `size`, `fanart` (bool: the wide backdrop) | Image; 404 |
| `DELETE /library/artists/image` | `name` | `{removed}`: the downloaded picture goes (it is not fetched again unless asked). Event `artist_image` |
| `POST /library/artists/image/lookup` | `{name, mbid?, file?}` (a MusicBrainz artist; a picture from the candidates, `File:…`) | `{download}`; 404 `no_picture` (remembered), 409 `ambiguous` (give `mbid`), 502 `download_failed`, 503 `downloads_off`. Event `artist_image` |
| `GET /library/artists/image/candidates` | `name`, `mbid` | `{candidates}` |
| `GET /library/artists/image/preview` | `file` | A small image of a candidate |
| `GET`, `POST`, `DELETE /library/artists/images_missing` | — | The background job that fetches pictures for all artists without one: state `{running, done, total, found, not_found, failed, finished, cancelled, error?, failures?}` (`failures`: the first 50, `{name, error}`); it stops by itself, with `error`, after five without an answer from the network one after the other (0.8.57). POST starts it, DELETE stops it. Events `artist_images` |

## Playlists and favourites

Music playlists, shared by all apps. A playlist summary is `{id, name,
created, modified, version, length, duration_ms}`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /playlists` | — | `{playlists: [summary]}` |
| `POST /playlists` | `{name, tracks?, album?, from_queue?}` | Summary. Event `playlists` |
| `POST /playlists/import` | Query `name`; body: an M3U8 file (UTF-8) | `{playlist, missing}`. Event `playlists` |
| `GET /playlists/{id}` | — | `{playlist, entries: [{index, title, artist, duration_ms, path, track}]}` (`track` null: not in the library) |
| `PUT /playlists/{id}` | `{name}`; `If-Match` | Summary |
| `DELETE /playlists/{id}` | — | `{"ok": true}` |
| `POST /playlists/{id}/entries` | `{position?, tracks?, album?, from_queue?}`; `If-Match` | Summary |
| `PUT /playlists/{id}/entries` | `{tracks?, album?, from_queue?}` (replaces all); `If-Match` | Summary |
| `DELETE /playlists/{id}/entries/{index}` | `If-Match` | Summary |
| `POST /playlists/{id}/move` | `{from, to}` (`to` counted without the entry); `If-Match` | Summary |
| `POST /playlists/{id}/queue` | Body optional: `{mode, play, force}` | `{version, first_item, item_ids, missing}`: `item_ids[i]` is the queue item of entry `i` (null: missing) |
| `GET /playlists/{id}/m3u8` | — | The playlist as an M3U8 file (attachment) |
| `GET /favorites` | — | `{tracks, albums, artists}`, each favourite `{kind, key, title, subtitle, added}` with `track`, `album` or `album_count` |
| `PUT /favorites/{kind}/{id}` | `kind`: `track`, `album`, `artist` (plural accepted); `id`: a track ID, album ID or artist name | `{key}`. Event `favorites` |
| `DELETE /favorites/{kind}/{id}` | `id`: a key as listed, or a library ID | `{"ok": true}`; 404. Event `favorites` |

Playlist edits send the event `playlists` with the playlist's ID. Keys:
see `DESIGN.md` §4.1.

## Videos

Need `[video]`, `[live_tv]` or `[online_video]` enabled (mpv), else 404
`no_videos`; the library has videos only with `[video] enabled`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /videos` | `sort`: `title` (default), `added`, `year` | `{videos, scanning}` |
| `POST /videos/rescan` | — | `{"ok": true}`; 409 `busy`. Event `videos` at the end |
| `GET /videos/{id}` | — | `{video, details}` |
| `POST /videos/{id}/play` | Body optional: `{resume (default true), title?, force}` | Status |
| `DELETE /videos/{id}/state` | `title` (optional) | Forget where it was left and that it was watched. `{"ok": true}` |
| `GET /videos/{id}/titles` | — | The disc's titles with roles, episodes and state |
| `PUT /videos/{id}/main_title` | `{title}` (null: guess again); film discs | The titles |
| `PUT /videos/{id}/episodes` | `{first}` (the first episode on the disc; null: count again); series discs | The titles |
| `PUT /videos/{id}/titles/{title}/episode` | `{episode, season?, count?}` (`episode` 0: not an episode, null: counted) | The titles |
| `PUT /videos/{id}/titles/{title}/name` | `{name}` (null or "": the guide's) | The titles |
| `PUT /videos/{id}/details` | Details (JSON object) | `{"ok": true}` |
| `DELETE /videos/{id}/details` | — | `{"ok": true}` |
| `GET /videos/{id}/poster` | `size` (as for covers) | Image; 404; 400 for another size |
| `PUT /videos/{id}/poster` | The image (JPEG or PNG, at most 8 MiB) | `{"ok": true}` |
| `POST /videos/export_metadata` | Body optional: `{id?}` | Writes `.prmp.toml` files into the metadata folder's `export/`: `{folder, library, written, unchanged, removed, files, failed}` |
| `POST /videos/{id}/lookup` | Body optional: `{imdb?, lang}` | Fetch details (Wikidata, Wikipedia, TVmaze) and a poster: `{details, poster}`; 404 `not_in_wikidata`, 502 `download_failed`, 503 `downloads_off` |
| `GET /videos/lookup/search` | `q`, `lang` | `{hits: [{qid, imdb, label, description?, year?}]}` |
| `GET`, `POST`, `DELETE /videos/lookup_missing` | POST body optional: `{lang}` | The job fetching all missing details: `{running, done, total, found, not_found, failed, finished, cancelled, error?, failures?}` (`not_found` apart from `failed` since 0.8.57; `failures`: `{id, title, error}`), as for the artists' pictures. Events `video_lookup` |
| `POST /video/select` | Any of: `audio`, `sub` (a track ID, `"no"` or `"auto"`), `chapter`, `title`, `picture` (false: sound only), `deinterlace`, `aspect`, `zoom`, `quality` (a value or `"cycle"`), `audio_delay_ms`, `info` (mpv's statistics on the TV) | `{"ok": true}`; 400 if no video plays |
| `GET /video/modes` | — | `{setting, connector, modes: [{name, width, height, refresh, preferred}]}`; 404 `no_videos` with videos switched off |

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
| `POST /tv/play` | Body optional, one of `{channel}` (ID), `{number}`, `{step: 1 \| -1}`, `{previous: true}` (the channel watched before the one playing, since 0.8.33; while none plays, as none), none (the last one); `force` | Status; 400 for `previous` if there is none yet |
| `POST /tv/screen-guide` | Body optional: `{key, view}`. `key`: `open`, `close`, `toggle` (default), `up`, `down`, `page_up`, `page_down`, `left`, `right` (a programme earlier or later), `ok`, `back`, `info` (the details of the programme chosen, where `up`, `down` and the page keys scroll, and `left`, `right` and `ok` choose and press a button; again or `back`: the list); since 0.8.36 `evening` (20:15, then the evening after), `day_back`, `day_forward`, `channel` (the next view: all channels, the chosen channel's programmes, the illustrated guide); since 0.8.53 `record` (record the programme chosen, or no longer; a recording that runs stops at the second press within 8 seconds, as with the action `record`). `view` (since 0.8.53, for `open` and `toggle`): `list` (default; needs a channel playing and starts the last one) or `illustrated` (also without one; there `left` and `right` turn to other channels, `up` and `down` to another part of the day, until `ok` begins to choose). The other keys go to the guide that is open | `{open, view}`; `view` null while none is open |
| `GET /tv/guide` | `channel`, `from`, `to` (default: 3 hours ago to 8 days ahead) | `{channel, fetched, source, programmes: [{start, stop, title, subtitle?, desc?, category?, episode?, year?, kind?, image?, small_image?, subtitles?, audio_description?, mediathek?}]}`; `kind` since 0.8.51: `film`, `series`, `documentary`, `news`, `sport`, `show`, `magazine`, `children` or `music`, absent where the player is not sure; the last four since 0.8.29: `image` a picture's https address (since 0.8.51 also from the XMLTV guide), `subtitles` and `audio_description` true or absent, `mediathek` `{id, from?, to?}` its video in the ARD Mediathek (`id` for `GET /tv/guide/mediathek`) and from when until when it is there (Unix seconds). `small_image` (since 0.8.52, only with `small_images` on, see `/tv/guide/source`): the ID of a small copy of `image`, for `GET /tv/guide/images/{id}` |
| `GET /tv/guide/day` | `from`, `to` (Unix seconds; default: the next 24 hours; at most 36 hours) | The guide of all visible channels (capability `tv_guide_day`, since 0.8.51): `{fetched, from, to, until, channels: [{channel, programmes}]}`, in the order of the channel list, without channels that have no programmes then. Programmes as in `GET /tv/guide`, with `desc` cut to 400 characters; those running at `from` are included. `until`: the guide knows nothing from here on (0: no guide) |
| `GET /tv/guide/search` | `q`; `limit` (1–500, default 100) | Programmes of the visible channels, on now or to come, with every word of `q` in title or subtitle (or the episode, the category or the year) or, since 0.8.52, in the description; case and accents make no difference; capability `tv_guide_day`. `{fetched, programmes: [programme + channel + in_text?]}`, by time; those with `in_text` true (only the description has all words) come after the others, by time too. Of more than `limit`, those with a word in the title stay first, those with `in_text` last |
| `GET /tv/guide/images/{id}` | `id`: a programme's `small_image` | JPEG, at most 640 pixels wide and high (since 0.8.52). At once if it is ready, else after the player fetched the picture. 404 `not_found`: not in the guide, no picture at its address, or `small_images` off; 502 `download_failed`. Show the picture at `image` then |
| `PUT /tv/guide` | `{source?, channels: {channel id: [programme]}}` (≤ 48 MiB): a guide prepared by an app | `{channels, programmes}`. Event `tv` |
| `DELETE /tv/guide` **admin** | — | `{"ok": true}`. Event `tv` |
| `GET /tv/guide/channels` **admin** | — | The guide's channels `{channels: [{id, names, paired}], fetched, source}`; `paired`: the IDs of the player's channels it is used for |
| `GET /tv/guide/mediathek` | `id` (a programme's `mediathek.id`) | The programme's video as an online video item, for `POST /online/play`. 404 `not_found` (no longer there), 404 `no_online_video`, 502 `download_failed`, 503 `downloads_off` |
| `GET /tv/guide/source` | — | `{url, auto, every_hours, ard, dvb, dvb_waiting, small_images, small_images_channels, images_left, downloads, running, stage, fetched, source, last, next}`. `stage` (since 0.8.34) while `running`: `download`, then `signal` (reading the cable signal, for minutes; the rest of the guide is stored by then, event `tv`); else null. `ard`: details from the ARD programme guide (0.8.29); `dvb`: from the cable signal (0.8.30); `dvb_waiting`: so many channels are still to be read from it, once the box is free (0.8.43; `stage` is `signal` again then). `small_images` (0.8.52, off by default): the player fetches the pictures of the visible channels for the next two days ahead of time and keeps small copies; `small_images_channels` (0.8.53, default 30): only of the first so many channels in the list, 0: of all. The other channels' pictures are fetched when an app asks for them; `images_left`: so many are still to be fetched (event `tv_guide` from time to time meanwhile). `last` (the last attempt, or null): `{at, url, ok, error?, channels, programmes, guide_channels, failures, ard_channels, ard_error?, dvb_channels, dvb_error?, dvb_left?}` (`dvb_left`: the IDs of the channels still to be read); `ok` false with `ard_channels` above 0: the address failed, and the ARD guide went on top of the stored guide |
| `PUT /tv/guide/source` **admin** | Any of `url` (null or "": none), `auto`, `every_hours`, `ard`, `dvb`, `small_images`, `small_images_channels` | As GET. Event `tv_guide`, and `tv` when `small_images` changed |
| `POST /tv/guide/update` **admin** | — | As GET; the update runs in the background. 409 `no_source`, 409 `busy`, 503 `downloads_off`. Events `tv_guide`, `tv` |

### Teletext

Need the capability `teletext`. `channel` (a query parameter) is a
channel ID; without it, the channel playing (400 if none plays). Asking
starts receiving that channel's teletext (one channel at a time; it
stops 3 minutes after the last request). 400 when the channel has no
source for it: no ffmpeg on the player, downloads off for a channel
whose stream cannot carry teletext, or (0.8.17) an internet stream (HLS
or DASH) of a channel without a teletext web site.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /tv/teletext` | `channel` | `{channel, name, source, state, message, initial_page, pages, shown}`: `source` `stream` (from the broadcast, through ffmpeg) or `web` (from the broadcaster's web site, named in `site`: `ARD Text`, `WDR Text`, `NDR Text`, `SWR Text`, `SAARTEXT`, `ORF TEXT`; since 0.8.17 `site` is there, null for `stream`); `state` `starting`, `receiving`, `no_teletext` or `ended` (`message`: why); `pages`: the page numbers received so far (a web source: those fetched so far); `shown`: as the `teletext` event |
| `GET /tv/teletext/page/{n}` | `channel`, `sub` | `{number, found, sub, subpages, rows, links, version, next, channel, source, state, message}`. `n` 100–899. `rows`: 25 rows of `{text, fg, bg, flags}`, 40 characters each, and per cell one hex digit of foreground and background colour (0 black, 1 red, 2 green, 3 yellow, 4 blue, 5 magenta, 6 cyan, 7 white) and flags (1 double height, 2 lower half of a double-height row, 4 flash, 8 conceal); block mosaics are U+E200 + mask (contiguous) and U+E240 + mask (separated), mask bit 0 top left to bit 5 bottom right. `found: false`: not (yet) there, with the header row only; `next`: the next page a web source has. `sub`: the subpage shown (0: none); `links`: red, green, yellow, blue, index (page numbers or null; from a web site, red and green are the pages before and after where the site names them); `version` rises when the page changes |
| `GET /tv/teletext/step` | `from`, `dir` (`up`, `down`), `channel` | `{page}`: the next page there is in that direction, or null |
| `POST /tv/teletext/show` | Body optional: `{page?, sub?, mode?}`; `mode` `page` (on black) or `mix` (over the picture) | `{shown}`. Shows the page on the TV (without a page or mode: those shown now, else the start page in `page` mode); starts the last channel if none plays; closes the TV guide. Event `teletext` |
| `POST /tv/teletext/hide` | — | `{"shown": null}`. Event `teletext` |

## Information pages

Need the capability `info_pages` (else 404 `no_info_pages`; since 0.8.40).
Up to four pages with up to four items each, shown over what plays or on
the black screen. The player fetches what they show, only while a page is
on the TV or one of `views` and `image` is asked for.

An item has a `kind`; numbers outside the range given are moved into it:

| `kind` | Fields |
|---|---|
| `weather` | `place`, `days` (2–14, default 7), `hours` of the first graph (12–72, default 48), `radar`, `warnings` (bool, default true) |
| `football` | `leagues`: 1–8 of `{key, name}` (`key` as in `GET /info/leagues`), `table` (bool, default true); since 0.8.41 `teams` (up to 20 names as in `GET /info/leagues/{key}/teams`: favourites, whose matches come first) and `highlight` (mark them in the table; bool, default true) |
| `fuel` | `place`, `km` (1–25), `fuel` (`e5`, `e10`, `diesel`; default `e5`): the kind shown first |
| `traffic` | `place`, `km` (5–100), `works` (roadworks), `reports` (jams and other reports; bool, default true) |

`place` is `{name, lat, lon}`, kept to three decimals (about 100 m).

| Route | Request | Answer, notes |
|---|---|---|
| `GET /info` | — | `{pages: [{name, items}], close_after, fuel_key, shown, max_pages, max_items}`. `close_after`: minutes after the last key until a page closes, 0: never; `fuel_key`: whether there is a key for the fuel prices; `shown`: as `info` in the status |
| `PUT /info` **admin** | Any of `pages`, `close_after`, `fuel_key` (Tankerkönig's API key, 36 characters; "": none) | As GET. The key is never given back. Event `info_pages` |
| `POST /info/show` | Body optional: `{page, item?, view?, step?, force}` | Status. Shows the page on the TV, or the item in full (a page's only item is always in full). Closes the TV guide and teletext. 400 while a web page is on the TV, 409 `tv_in_use` as for playback |
| `POST /info/hide` | — | Status |
| `POST /info/key` | `{"key"}`: `up`, `down`, `left`, `right`, `ok`, `back`, `next`, `previous` (page) | Status. Does nothing while no page is on the TV |
| `GET /info/views` | `page`, `item`, `view`, `lang` (`de`, `en`; default the TV's language), `wait` (ms to wait for data, default 8000, at most 15000) | `{tiles, item, view, views, steps}`. `tiles`: where the page's items are in its picture, `[x, y, width, height]` from 0 to 1; for the item in full, the names of its `views` and how many `steps` each has (parts of a list, sizes of a map) |
| `GET /info/image` | As above, with `step` and `width` (320–3840, default 1920) | The page as the TV shows it, as a PNG picture, 16:9 |
| `GET /info/places` | `q` (a name or postal code), `lang` | `{places: [{name, region, lat, lon}]}`; 502 `download_failed` |
| `GET /info/leagues` | — | `{leagues: [{key, name, season}]}` of OpenLigaDB, and those read from teletext (`text-rl-suedwest`, `text-rl-west`); 502 `download_failed` |
| `GET /info/leagues/{key}/teams` | — | `{teams: [name]}` of the league's season, by name (capability `info_teams`, since 0.8.41); 404 `not_found`, 502 `download_failed` |

## Recordings

Need `[recordings] enabled` with a path (else 404 `no_recordings`). Changes send
`recordings`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /recordings` | — | `{recordings, space: {used, free, max, keep_free}, playing}`; a recording is `{id, channel_id, channel, title, desc?, start, stop, state, file?, bytes, began?, ended?, error?, resume_ms?}`, `state` one of `scheduled`, `recording`, `done`, `failed` |
| `POST /recordings` | `{channel, start, stop, title?, desc?}` (a start in the past: now) | The recording |
| `POST /recordings/{id}/stop` | — | End a running recording (kept) or cancel a planned one. `{"ok": true}` |
| `DELETE /recordings/{id}` | — | Delete it and its file; 409 `recording` while it runs. `{"ok": true}` |
| `POST /recordings/{id}/play` | Body optional: `{resume (default true), force}` | Status |

## Online videos

Need `[online_video] enabled` (else 404 `no_online_video`). An item is
`{url, title, id?, channel?, duration_ms?, thumbnail?, kind: "video" |
"playlist", live?, resume_ms?, aired?, description?, page?}`; the last three
only for Mediathek programmes: when it was broadcast (Unix seconds), what
it is about, and its page. yt-dlp failures: 503 `online_unavailable`, 504
`online_timeout`, 502 `online_error`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /online/search` | `q`, `limit` (1–50), `kind` (`video`, `playlist`; YouTube only), `source` (`youtube`, the default, or `mediathek`: the broadcasters' Mediatheken, since 0.8.25) | `{query, kind, source, results}`; 404 `no_mediathek` with that search switched off, 502 `online_error` |
| `GET /online/picture` | `page` (a Mediathek programme's `page`) | Its picture; 404 if there is none or it did not load |
| `GET /online/resolve` | `url` | `{item, entries, start}` |
| `POST /online/play` | One of `item`, `url`, `playlist` (ID), `entries` (with `index`, `name`, `is_playlist`: an online playlist's videos, which follow each other with autoplay; otherwise each video stops at its end); `resume`, `force` | Status |
| `GET /online/favorites` | — | `{favorites: [{fav_id, added, …item}]}` |
| `POST /online/favorites` | An item | The favourite. Event `online` |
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
| `GET /radio/stations` | — | `{stations}`: the favourites in order |
| `POST /radio/stations` | A station, and `index` (optional) | The favourite (its logo is fetched in the background). Event `radio` |
| `PUT /radio/stations/{id}` | `{name?, url?}` | The station |
| `DELETE /radio/stations/{id}` | — | `{"ok": true}` |
| `POST /radio/stations/{id}/move` | `{to}` | `{stations}` |
| `GET /radio/stations/{id}/logo` | — | Image; 404 |
| `GET /radio/recent` | — | `{recent}`: the last stations played |
| `DELETE /radio/recent` | `url` (optional: one station) | `{removed}` |
| `POST /radio/play` | Body optional, one of `station` (favourite ID), `item` (a station), `url` (and `name`), `uuid`, `step` (1, −1), `number` (from 1), none (the last one); `force` | Status; 503 `radio_error` |
| `POST /radio/stop` | — | Status |

## Web pages

Need `[web] enabled` (else 404 `no_web`). A bookmark is `{id, name, url,
fullscreen, play: "browser" | "mpv", start: "confirm" | "auto"}`;
`fullscreen` is `auto`, `off`, `video`, `key:K` or `click:SELECTOR`.
Browser failures: 503 `web_error`.

| Route | Request | Answer, notes |
|---|---|---|
| `GET /web/bookmarks` | — | `{bookmarks}` |
| `POST /web/bookmarks` | `{url, name?, fullscreen?, play?, start?}` (at most 200 bookmarks) | The bookmark. Event `web` |
| `PUT /web/bookmarks/{id}` | The same fields, each optional | The bookmark |
| `DELETE /web/bookmarks/{id}` | — | `{"ok": true}` |
| `POST /web/bookmarks/{id}/move` | `{to}` | `{"ok": true}` |
| `POST /web/play` | Body optional: `{bookmark}` or `{url}` (http or https), neither: the page open or last opened; `force` | Status |
| `POST /web/watch` | — | Status: the player takes the page over (full screen, or its stream to mpv); 404 without a page |
| `POST /web/fullscreen` | `{on}` | `{done}` |
| `POST /web/input` | One input (see below) | `{field, zoom?}`: the kind of text field the focus is in afterwards (`text`, `password`, null), the zoom in percent after a `zoom` |

### Web pad WebSocket

`GET /web/pad` (WebSocket upgrade, with the bearer token): the touchpad as
a stream. Each text message from the app is one input; the player applies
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
| `PUT /lights` | `{enabled, room, effect, intensity, lights, group, lead_ms}` (following the music) | The setup |
| `POST /lights/identify` | `{lights: [name]}` (1–32) | `{"ok": true}`: each blinks once, in order |
| `POST /lights/control` | `{target, …state}` (Zigbee2MQTT `set` fields: `state`, `brightness`, `color`, …) | `{"ok": true}` |
| `POST /lights/permit-join` **admin** | `{seconds}` (0 closes) | The setup |
| `PUT /lights/devices/{ieee}` **admin** | `{name?, room?}` (`room`: a group ID or null) | The setup, with `bind_error` |
| `DELETE /lights/devices/{ieee}` **admin** | Query `force` | The setup |
| `POST /lights/devices/{ieee}/bind` **admin** | — | `{"ok": true}`: bind a remote to prmp again (after it was asleep) |
| `POST /lights/groups` **admin** | `{name?, members?, room?}` | The setup with `id` |
| `PUT /lights/groups/{id}` **admin** | `{name?, members?, room?}` | The setup |
| `DELETE /lights/groups/{id}` **admin** | — | The setup |
| `POST /lights/groups/{id}/scenes` | `{name?}`: the lights' state now | The setup with `scene` |
| `PUT /lights/groups/{id}/scenes/{sid}` | `{name?, capture?}` (`capture`: store the state now) | The setup |
| `DELETE /lights/groups/{id}/scenes/{sid}` | — | The setup |
| `POST /lights/groups/{id}/scenes/{sid}/recall` | — | `{"ok": true}` |
| `POST /lights/groups/{id}/next-scene` | Body optional: `{step: 1 \| -1}` | The setup with `scene` |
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
| `POST /lights/routines/{id}/start` | Body optional: `{try}` | The setup: started now by hand; `try`: in short form, the lights put back after it |
| `POST /lights/routines/{id}/stop` | — | The setup (the lights stay; a try's are put back) |
| `POST /lights/routines/{id}/skip` | `{skip}` | The setup; 400 if no run is planned |
| `POST /lights/test` | `{kind: "sync" \| "rate" \| "stop", force}` | Diagnostics |
| `GET /lights/diagnostics` | — | Diagnostics (`debug`, `settings`, `status`, `music`, `test`, `zigbee`, …) |
| `POST /lights/diagnostics/reset` | — | Diagnostics |
| `POST /lights/debug` | `{on}` | Diagnostics; while on, `lights_problem` events are sent |

A routine (DESIGN §8.13zq): `{name, enabled?, rooms: [group ID], action,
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

## Admin socket

`prmpctl` talks to the Unix socket `[network] admin_socket` (default
`/run/prmp/admin.sock`, mode 0600): plain HTTP/1.1, no TLS and no token —
whoever can open the socket (root, the daemon's user) is trusted.

Its own routes answer JSON, but errors as **plain text** with the HTTP
status:

| Route | Request | Answer |
|---|---|---|
| `GET /admin/status` | — | The status (without `server`) with `music_scan`, `video_scan`, `fingerprint`, `addresses`, `port`, `pairing_active` |
| `POST /admin/pair` | Query `role` (`admin`, `control`; default: admin for the first device, else control) | Opens a pairing window (replacing one open): `{code, role, uri, addresses, port, fingerprint, fingerprint_short, expires_minutes}`; `uri` is `prmp://pair?h=HOST&p=PORT&fp=SHA256&c=CODE` (the QR code) |
| `GET /admin/devices` | — | `{devices}` |
| `PUT /admin/devices/{id}` | Query `role` | `{"ok": true}`; may also demote the last admin device |
| `DELETE /admin/devices/{id}` | — | `{"ok": true}` |
| `POST /admin/rescan` | Query `what`: `music`, `video` or `all` (default) | `{started, busy}` (lists of `music`, `video`); 409 if every one asked for is busy, 404 if none is configured |

Under `/admin/api/` the socket serves these groups of the routes above,
with the same JSON answers and errors, as an admin device would (no
device: `GET /devices/me` and the routes that need a device are not
there):

- playlists and favourites (`/playlists…`, `/favorites…`);
- transport: `/player/{play,pause,toggle,stop,next,previous,seek}`,
  `PUT /player/options`, `/volume/{cmd}`, `/tv-power/{cmd}`;
- remote control keys (`/keys…`);
- live TV: `/tv/channels…` (including import and editing),
  `/tv/guide/channels`, `GET /tv/guide`, `/tv/guide/day`, `/tv/guide/search`, `/tv/guide/images/{id}`, `GET`/`PUT /tv/guide/source`,
  `POST /tv/guide/update`, `/tv/play`, `/tv/screen-guide`, and only here
  `GET /tv/guide/dvb` (below);
- recordings: `/recordings…`;
- videos: `GET /videos`, `/videos/{id}/play`, `/videos/export_metadata`,
  `/video/select`, `/video/modes`, `/videos/lookup…`, `/videos/{id}/lookup`;
- online videos (`/online…`), internet radio (`/radio…`), web pages
  (`/web…`);
- lights: `/lights/test`, `/lights/diagnostics…`, `/lights/debug`,
  `/lights/atmospheres`, `/lights/groups/{id}/atmosphere`,
  `/lights/palettes/restore`, `/lights/routines…`;
- pictures of artists: `/library/artist`, `/library/artists/image…`,
  `/library/artists/images_missing`.

`GET /tv/guide/dvb?channel=ID` (0.8.30) reads the guide in the cable signal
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
