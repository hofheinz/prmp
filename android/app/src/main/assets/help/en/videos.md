# Films and series

The Films tab lists films and series. The player plays DVD and Blu-ray disc images (ISO) and video files from its video folder on the TV.

Films with an .nfo file (for example from a media manager) show title, year and plot. Kodi's movie.nfo or tvshow.nfo also work for a folder with a single video. A metadata file of prmp's own (NAME.prmp.toml, see [Series on disc](videos-series)) takes the place of an .nfo file.

- Films and series show as tiles with large posters, or as a list with one per row, so that more fit on the screen. The tiles/list button at the top switches between them. The choice is kept, and it can also be set in [Settings](settings) → App.
- The magnifier at the top opens a search field. The list then shows only the films and series whose title, original title, year or file name contains every word you type, in any order. Capitals and accents do not matter. The magnifier again, or the cross in an empty field, shows all again.
- The sort button at the top orders the list by title, by year or by when something was added. **Rescan** in the menu (⋮) next to it looks through the video folder again.
- Tap a film to see its details. **Play** starts it on the TV. If you stopped it before, you can resume where you left off. A long press on a film (in the list ⋮, too) opens a menu that plays it from here. For a series on several discs it goes on with the disc that comes next.
- The bar below a poster shows how much you have seen of a film you started. Where the player does not know how long the film is, **started** stands below the title instead.
- While the film plays, its details show a button to pause it and go on, with the current position, instead of **Resume at**, and **Now playing** opens the playback controls. The disc titles and episodes say which one is playing. Starting a film, an episode or a title leaves you on this screen. The button controls what plays; it never starts it again from where you left it before.
- While a film plays, this device is the remote control: pause, skip 10 seconds, chapters, audio track and subtitles. Which subtitles a film starts with is set in [Settings](settings) → TV & video. The picture can be switched off while the sound plays on (see [Now playing](now-playing)). Several chapter skips in quick succession make one jump. A film or programme with an audio description starts with the ordinary sound (see [Live TV](tv)).
- After a film the TV shows black. After 10 minutes without playback the player switches the TV off if it shows the player, and stops the picture. The time is set with **[display] idle_off_minutes** in the player's configuration.
- **Look up details** fetches cast, genres and a poster from Wikidata and Wikipedia, using the IMDb ID in the .nfo file. Without an IMDb ID, **Find details** searches by title and you pick the right film. If it was the wrong one, the menu (⋮) offers **Choose a different film**, or **Remove looked-up details** to go without. The player makes the requests, only when you ask, and stores the result for all devices. If its downloads are switched off, it cannot.
- **Disc titles** lists all titles of a disc with their lengths. Tap one to play it. **Make it the main title** in its menu (⋮) makes it the one that **Play** starts. This helps when the player picks the wrong one, for example on Blu-rays with many decoy titles of the same length.
- A film played to the end gets a tick: it is **watched**. **Mark as not watched** in its menu resets this, and **Forget the position** makes a film you stopped start from the beginning again.
- Discs of a TV series are grouped, and their episodes can be chosen one by one: see [Series on disc](videos-series).
- A film on several discs (a **<disc>** number in its .nfo, no season), or in several copies (on DVD and on Blu-ray, or twice), is one entry too. Files with the same IMDb ID belong together (without an ID: the same title and year). Tap the entry to choose the disc or copy to play. Each file keeps its own position and watched mark; details and poster belong to the film and are shared. The entry shows a tick once all its files are watched.

Disc images without copy protection always play. Encrypted discs need extra libraries on the player (see the installation guide). While a film plays, [Music lights](lights-music) pause.

Live TV has its own tab: see [Live TV](tv).
