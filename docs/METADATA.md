# Metadata files

A file `NAME.prmp.toml` next to a video `NAME.iso` or `NAME.mkv` tells prmp
what the video is: its title, IMDb ID, season and disc, which title of the disc
is which episode, and details that were looked up online. It says nothing about
its use: places and watched marks stay in the player.

It takes the place of a Kodi `.nfo` file: with both, only the metadata file is
read. A fresh installation takes over what it holds, so nothing has to be looked
up or numbered again.

prmp never writes into the video library. `prmpctl videos export-metadata`, or
**Settings → Player → Export metadata files** in the app, writes one file per
video into the metadata folder, under `export/`, in the same folders as the
videos. Copy them next to the videos, or let `prmpctl videos export-metadata
--to-library` do it, with the rights of whoever runs it; it also lists the
`.nfo` files that are not needed any more.

## Example

A DVD of a series:

```toml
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
```

A film needs no more than:

```toml
format = 1
title = "Some Film"
year = 1981
imdb = "tt0082096"
```

## Fields

Everything but `format` may be left out. Fields prmp does not know are ignored.

| Field | Meaning |
|---|---|
| `format` | The format's version, 1. A file of a newer format is read as far as it is known. |
| `kind` | `film` or `series`. A file with a `season` is a series disc anyway. |
| `title` | The film's title, or the name of the series |
| `original_title`, `year`, `plot` | As they say |
| `imdb` | `tt` and digits; what details are looked up by |
| `tvmaze` | The number of the series at TVmaze, for the names of its episodes |
| `season`, `disc` | Which disc of which season it is |
| `last_season` | On a disc with episodes of several seasons: the last of them; `season` is the first |

**`[details]`**: what was looked up online, as the player stores it: `label`,
`description`, `summary`, `genres`, `directors`, `cast`, `countries` (lists of
texts), `duration_min`, `release_date`, `language`, `wikidata`,
`wikipedia_url`. The poster is a picture file of its own and not included.

**`[[titles]]`**, one for each title of a disc that has something to say:

| Field | Meaning |
|---|---|
| `id` | The title: on a DVD its number counted from 0, on a Blu-ray the number of its playlist |
| `length_ms` | Its length, to find it again if the numbers differ (another pressing) |
| `role` | `main` (the title of a film's disc that plays), `episode`, `play_all` (all episodes in one title) or `extra` |
| `episode` | The episode's number |
| `season` | Its season, if not the disc's |
| `episode_count` | How many episodes the title holds, if more than one |
| `title_name` | The name given to the title in the app |
| `name`, `airdate`, `summary` | The episode's, from TVmaze |

## How it is read

- `NAME.prmp.toml` (capitals or not) next to the video is read when a scan finds
  it new or changed. It goes before a `.nfo` and before what the file's name
  says (`S2D3`).
- A title is the one with the same `id` if the `length_ms` agrees within a
  second, else the only one of that length, else none. Without a length, the
  `id` decides.
- Episode numbers and the main title are taken over only for a disc where nothing
  was set in the app, details only where none were looked up. So what was set in
  the app stays.
- A file that is not TOML or has no `format` is reported on the video's page in
  the app; the `.nfo` is not read instead.
