# Internet radio

The Radio tab. The player plays internet radio stations through its own sound output, like music: the volume, [surround sound](surround) and [lights that follow the music](lights-music) work as they do for your tracks. A station replaces whatever plays: music pauses (and continues where it was when you play it again), a film or TV channel ends.

**Note:** for the radio the player itself connects to the internet: to the station while it plays, and to the directory radio-browser.info when you search. Searching (and the logos of favourite stations) needs downloads switched on in the player's configuration (**[downloads] enabled = true**); the radio itself is on unless **[radio] enabled = false**, and needs mpv on the player.

## Favourites
Your stations, stored on the player, so every paired device sees the same list in the same order. Tap a station to play it. Drag the handle to change the order; the menu renames a station, moves it to the top or removes it. The **+** button at the top adds a station by its stream address (http or https; also playlists such as .m3u or .pls), or plays it once without keeping it.

When a station becomes a favourite, the player fetches its logo once and keeps it.

The magnifier at the top filters the favourites (and the recent stations) by name, country, language or genre; while filtered, the order cannot be changed by dragging.

## Search
Type part of a station's name and press the search key. The chips narrow the search down to your country or to a genre (a chip alone also searches, without a name). Results show the name, country, format and bit rate, and the station's genres; the most listened to come first. Tap a station to play it, tap the star to keep it as a favourite.

## Recent
The last 20 stations played, newest first. The menu removes one; **Clear the list** removes all.

## While a station plays
[Now playing](now-playing) shows the station, its logo and what it plays now (if the station says so), with:
- **Play/Pause**: pausing stops the stream (radio cannot be paused); play tunes in again.
- **Next** and **Previous**: the next or previous favourite.
- **The star**: keep the station as a favourite, or not.
- **Stop** ends the radio.

The TV remote works too (HDMI-CEC): **CH+** and **CH−** or the arrows **up** and **down** switch to the next or previous favourite, the **number keys** choose a favourite by its place in the list (1 is the first).

If the connection drops, the player tunes in again by itself a few times, with growing pauses; if the station stays silent, the screen says so. Radio cannot be fast-forwarded or rewound.

On the player, **prmpctl radio** searches, plays and manages the favourites (see **prmpctl radio --help**).

See also: [Troubleshooting](troubleshooting).
