# Music

The Music tab shows the music library: everything the player found in its music folder. Every paired device sees the same library.

- **Albums**, **Artists**, [Playlists](playlists), **Favourites** and [Queue](queue) are tabs. If they do not all fit, swipe the tabs sideways. The sort button changes the order of the albums.
- Albums show as tiles with large covers, or as a list with one album per row, so that more fit on the screen. The tiles/list button at the top switches between them. The choice is kept, and it can also be set in [Settings](settings) → Appearance. It applies to the Albums and Artists tabs and to an artist's albums.
- **Search** (the magnifier) looks through artists, albums and track titles. On the Playlists and Favourites tabs it filters the list instead: playlists by name, favourites by title, artist and album.
- **Favourites** are stored on the player and shared by all devices.
- Tap a track to play it. What exactly happens is set in [Settings](settings) → Behaviour. Long-press a track or album for more: play next, add to the queue, add to a playlist, info.

## New music
Copy files to the player's music folder. The player notices new and changed files by itself. **Rescan** in [Settings](settings) → Music library forces a full scan.

Supported formats are FLAC, MP3, Ogg Vorbis, Opus and AAC/ALAC (M4A). Audiobooks (M4B, Audible AAX) play with their chapters, and albums in one file play with a CUE sheet. Covers come from cover.jpg or folder.jpg in the album folder, or from the files themselves.

## Pictures of artists
Artists show with a round picture. It comes from **artist.jpg** (or folder.jpg) in the artist's folder, that is, the folder that holds the artist's album folders (such as Artist/Album/). An artist.jpg next to one of the albums works too. A **fanart.jpg** in the artist's folder appears as a wide picture at the top of the artist's page. Without a picture you see the cover of the artist's newest album, and the artist's page shows four covers.

The player can also download a picture, but only when you ask: on the artist's page, ⋮ → **Look up picture**. The picture comes from Wikimedia Commons (free licences). The player finds it through the artist's MusicBrainz ID, taken from the tags or, if only one artist has that name, from the name. Author and licence show under the picture, with a link to its page.
- If several artists have the name, or the picture is the wrong one, **Choose picture…** lists the pictures found.
- **Remove downloaded picture** brings back the folder's picture (or the covers).
- [Settings](settings) → Online → **Fetch all missing details now** also fetches pictures of all artists that have none.

Pictures are kept on the player, in its metadata folder, for all devices. Nothing is written to the music folder. Downloads need **[downloads] enabled = true** in the player's configuration.

See also: [Track info](track-info), [Queue](queue), [Playlists](playlists).
