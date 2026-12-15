# Series on disc

A DVD or Blu-ray of a TV series usually holds several episodes, each as its own title, often with a title that plays them all and a few extras. prmp finds the episodes and lets you choose them one by one.

## What the player needs
An .nfo file next to the image, with **show** instead of **movie** and the season and disc:

**<show> <title>…</title> <season>2</season> <disc>3</disc> <uniqueid type="imdb">tt0112178</uniqueid> </show>**

Without season and disc in the .nfo file, a name such as **Series-S2D3.iso** works too (the series is then called after what comes before S2D3, or after the folder). Instead of an .nfo file, a metadata file of prmp's own can sit next to the image (see Metadata files below). All discs of a series appear as one entry in [Films and series](videos); open it to see the seasons and discs.

## Episodes
- The disc's page lists its episodes. Tap one to play it; it continues where you stopped it. Its menu plays it from the start or marks it as not watched.
- **Play** (or **Continue**) starts the first episode not yet watched; the following episodes of the disc play one after the other.
- **Other titles** holds the title with all episodes in one and the extras. If one of them is an episode after all, choose **Episode…** next to it.

How the player tells episodes from extras: a title that plays what several other titles play is the one with all episodes in one (the player reads this from the disc's structure). Episodes are about as long as the season's episodes usually are, which the player takes from all discs of the season in the library and, once the episodes were looked up, from the running time in the episode guide; shorter titles are extras, double episodes count. So one disc with unusual extras does not lead it astray. If the discs of a season hold more episodes than the episode guide lists, the disc's page says so. No online database lists the episodes per disc in a way the player could use.

## Numbering
Episode numbers are counted over the discs of a season: disc 3 starts after the episodes of discs 1 and 2, as the player finds them on those discs. Below **Episodes** it says what it counted, for example "Disc 1: 1–4, Disc 2: 5–8". If you numbered an earlier disc yourself, the count goes on from that disc's last episode. If an earlier disc is not in the library (or cannot be read), it is assumed to hold as many episodes as the other discs on average; the numbers are then marked as estimated (a question mark), and tapping the note lets you correct them. Numbers you set always win.

If they are wrong (for example because a disc holds a double episode as two titles), choose **Number the episodes…** and enter the number of the first episode on the disc. The later discs of the season count on from it.

A single title can be numbered too: its menu → **Episode number…**. Pick its episode from the list of the season's episodes (with the titles from the episode guide, once looked up; the list says which title of the disc holds an episode now) or type the number. With a recent player you can choose another season as well, for example for a special on the disc: such an episode is shown with its season and does not count for this season's numbering. The other episodes on the disc are numbered from the chosen one (the ones before it up to it, the ones after it on from it); **No episode** moves a title that is not one to the other titles; **Count automatically** forgets the setting. If one title holds two episodes (a double-length pilot that the episode guide lists as Part 1 and Part 2), choose the first of them and set **Episodes in this title** to 2: the title is shown as episodes 1–2 with the common name ("Pilot"), and the next title is episode 3. **Rename…** in a title's menu gives it a name of your own instead of the guide's, for any case that does not fit; an empty name brings back the guide's. The numbers are kept by the player, per disc; numbering the whole disc anew replaces them.

## Discs of several seasons
A disc that holds the last episodes of one season and the first of the next is named with both seasons: **Series-S5+6D1.iso** is the first disc with episodes of seasons 5 and 6, **Series-S5+6D2.iso** the second (if the episodes of the two seasons are spread over several discs). Their discs are counted on their own, from 1. In the series, such a disc stands between the seasons: **S5D3**, then **S5+6D1**, **S5+6D2**, then **S6D1**. An .nfo file says the same with one tag per season, **<season>5</season> <season>6</season>** (a single **<season>5</season>** goes with the name's +6); a metadata file with `season = 5` and `last_season = 6`.

Such a disc is counted on after the last disc of season 5 alone (and after the earlier discs of seasons 5 and 6), and the discs of season 6 alone count on after the last disc of seasons 5 and 6: if it ends with episode 2 of season 6, **S6D1** starts with episode 3. Once the episodes were looked up, the count goes over the end of season 5 into season 6, with each episode shown with its season; without the guide the numbers stay in season 5 until you set one. As on a disc without a season, setting a title's episode starts a run: the titles after it count on from it, those before it count back. A number without a season is one of the first season (5).

## Discs without a season
Some discs have a disc number but no season: the season is not known, or the disc holds pilots (for a disc with episodes of two seasons, see above). Such a disc is numbered by its titles: set a title's season and episode (its menu → **Episode number…**), and the episode titles after it count on from it, the ones before it count back, up to the next title you set. Once the episodes were looked up, the count goes over a season's end into the next season (after the last episode of season 1 comes season 2, episode 1); without the guide the numbers go on within the season. A title given a number without a season numbers itself and the titles after it without seasons.

If the series has no discs with a season at all (a box whose discs are numbered 1, 2, 3…), the discs without a season are counted on from the first episode of the series like the discs of a season: disc 2 starts after the episodes of disc 1, and so on, with seasons once the episodes were looked up. If the series also has discs with a season, a disc without one is not counted: its titles stay unnumbered until you set one (the page says so).

## Episode titles and summaries
**Look up details and episodes** fetches the series from Wikidata and Wikipedia and the titles and summaries of the episodes from TVmaze, using the IMDb ID in the .nfo file. The player makes the requests, only when you ask, and stores the results for all discs of the series. TVmaze texts are in English.

TVmaze numbers the seasons of some series by year instead of 1, 2, 3 (Columbo: 1968, 1971, … 2003), and its seasons do not match the discs'. If none of the discs' seasons appears in the guide, the player lays the guide's episodes in broadcast order over the discs' seasons: each season's episodes follow those of the seasons before it, as the discs number them. With the two pilots on a disc of season 0, season 1's first episode is the series' third. The disc's page says so, with how many episodes the discs hold and the guide lists; if they differ, or the numbers are estimated, names may be off, and setting the right episode numbers on a title fixes the rest. On discs of several seasons (S6+7D1, …) the episodes count on in the first season (S6 E14, E15, …) until you set where the next season begins (a title's menu → Episode number…); the names are right either way. This works up to the first season of which no disc is in the library. If the guide has other seasons than the discs only in part, the page says which season it lacks. After updating the player, look the details up once more: before, the player kept only the guide's episodes of the discs' seasons.

## Metadata files
Once the episodes are right, the player can write down everything it knows about each video, in one file per video: **Settings → Online → Export metadata files** (or `prmpctl video export-metadata` on the player). A file holds the title, year, IMDb ID, series, season and disc, the episode of every title on the disc (and which titles are no episodes), the title chosen as the main title of a film disc, the details looked up online and the names and summaries of the episodes. It holds nothing about watching (positions, watched marks).

The files are written into the player's metadata folder, under **export**, in the same folders as the videos: **Series-S2D3.iso** gives **export/…/Series-S2D3.prmp.toml**. The player never writes into the video library itself. Copy them next to the videos, for example on the player:

`cp -r /var/lib/prmp/metadata/export/. /path/to/videos/`

(the export shows the actual folders; `prmpctl video export-metadata --to-library` does the copying). Next to a video, the file takes the place of its .nfo file: the player reads it first, so you can delete the .nfo files afterwards. On a fresh install the player takes the episode numbers, the main title and the details from these files, so nothing has to be looked up or numbered again. What you set in the app later wins over the file; export again to bring the files up to date.

The files are plain text (TOML) and can be edited by hand: `format = 1`, then `kind` ("film" or "series"), `title`, `year`, `imdb`, `season`, `last_season` (on a disc of several seasons), `disc`, `plot`, a `[details]` section and one `[[titles]]` section per title with `id` (DVD title counted from 0, Blu-ray playlist number), `length_ms`, `role` ("episode", "extra", "play_all", "main"), `episode`, `season` (only for another season), `episode_count` (for a title with several episodes), `name` and `title_name` (a name you gave it). A file without an IMDb ID is fine too.

Blu-rays: the player reads the titles from the disc's playlists (named by number, such as **Playlist 00800**) and plays each episode on its own. Only if it cannot read them does it let the disc open once, which can take a few seconds. On the player, `prmpd --disc-titles IMAGE` lists what it reads from an image.
