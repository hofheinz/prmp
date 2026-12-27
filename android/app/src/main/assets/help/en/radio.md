# Internet radio

The Radio tab. The player plays internet radio stations through its own sound output, like music. The volume, [surround sound](surround) and [Music lights](lights-music) work as they do for your tracks. A station replaces whatever plays: music pauses (and continues where it was when you play it again), and a film or TV channel ends.

**Note:** for the radio the player itself connects to the internet: to the station while it plays, and to the directory radio-browser.info when you search. Searching, and the logos of favourite stations, need downloads switched on in the player's configuration (**[downloads] enabled = true**). The radio itself is on unless **[radio] enabled = false**. It needs mpv on the player.

## Favourites
Your stations are stored on the player, so every paired device sees the same list in the same order.
- Tap a station to play it.
- Drag the handle to change the order. The menu renames a station, moves it to the top or the end, or removes it. **Undo** puts a removed one back in its place.
- The **+** button at the top adds a station by its stream address (http or https; also playlists such as .m3u or .pls), or plays it once without keeping it.
- When a station becomes a favourite, the player fetches its logo once and keeps it.
- The magnifier at the top filters the favourites (and the history) by name, country, language or genre. While the list is filtered, the order cannot be changed by dragging.

## Search
Type part of a station's name and press the search key. The chips narrow the search down to your country or to a genre; a chip alone also searches, without a name. Results show the name, country, format, bit rate and the station's genres. The most listened to come first. Tap a station to play it. Tap the heart to keep it as a favourite.

## History
The last 20 stations played, newest first. The heart keeps one as a favourite, the menu removes one from the history. **Clear history** removes all.

## While a station plays
[Now playing](now-playing) shows the station, its logo and what it plays now (if the station says so). It has these buttons:
- **Play/pause**: pausing stops the stream, because radio cannot be paused. Play tunes in again.
- **Previous favourite** and **Next favourite** switch to the previous or next favourite.
- The heart keeps the station as a favourite, or removes it.
- **Stop** ends the radio.
- **TV off** switches the TV off, which ends the radio too.

The TV remote works too (HDMI-CEC):
- **CH+** and **CH−**, or the arrows **up** and **down**, switch to the next or previous favourite.
- The **number keys** choose a favourite by its place in the list (1 is the first), also with two digits. They are described under [Remote control keys](remote-keys).

If the connection drops, the player tunes in again by itself a few times, with growing pauses. If the station stays silent, the screen says so. Radio cannot be fast-forwarded or rewound.

On the player, **prmpctl radio** searches, plays and manages the favourites (see **prmpctl radio --help**).

See also: [Troubleshooting](troubleshooting).
