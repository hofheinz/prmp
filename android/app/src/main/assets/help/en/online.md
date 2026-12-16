# Online videos

The Online videos tab. The player can play videos from YouTube and many other sites on the TV, with the help of the programs mpv and yt-dlp. They play like your own films: the [Now playing](now-playing) screen controls them, with the same picture and sound settings.

**Note:** for online videos the player itself connects to the internet (searches, video pages and the videos themselves). This is why the feature is off until it is switched on in the player's configuration (**[online_video] enabled = true**, with yt-dlp installed on the player).

## Searching
Type in the search field and press the search key on the keyboard. The results show the picture, title, channel and length. Tap a video to play it; the videos below it follow one after another. The menu next to a video (or a long press) adds it to the favourites or to a playlist.

## YouTube playlists
Below the search field, switch from **Videos** to **Playlists** to search the playlists that channels publish on YouTube (put the channel's name in the search to find its playlists). Tap a playlist to play all its videos. Its menu offers **Save as playlist**: the player fetches the videos and keeps them as one of your playlists (named like the original; at most 500 videos). A playlist saved this way shows "from youtube.com" and has **Update from online playlist** in its menu at the top: the player fetches it again, and its videos as they are now replace the entries (your changes to the order are lost then; the name stays).

## Playing an address
The link button at the top plays an address (https://…), for example one copied from a browser. The player looks it up first and shows whether it is a single video or a playlist: a playlist can be played as a whole or saved as one of your playlists (as with **Save as playlist** above).

You can also **share** a video from the YouTube app or a browser to this app: the Online videos tab opens with the address.

## Favourites, playlists and history
- **Favourites** keeps videos (and online playlists) you want to find again.
- **Playlists** are your own lists of videos, stored on the player. Tap one to open it: play all, play from a video, drag the handles to change the order, or rename and delete it with the menu at the top.
- **History** shows what was played last (most recent first). Long videos continue where you left them; the menu offers to play them from the start.
- On these three tabs the magnifier at the top filters the list (by title and channel; playlists by name). A video tapped in a filtered list plays with the videos shown after it.

While a list plays, the skip buttons on [Now playing](now-playing) go to the next or previous video, and the next one starts on its own at the end.

## When videos no longer play
Sites like YouTube change often, and yt-dlp has to keep up: if searching or playing suddenly fails, **update yt-dlp on the player** (on Alpine: **apk upgrade yt-dlp**, or the latest release from the yt-dlp project). Videos that need signing in, are age-restricted or region-locked do not play. See also [Troubleshooting](troubleshooting).
