# Online videos

The Online videos tab. The player plays videos from YouTube and many other sites on the TV, with the help of the programs mpv and yt-dlp. They play like your own films: the [Now playing](now-playing) screen controls them, with the same picture and sound settings.

**Note:** for online videos the player itself connects to the internet, for searches, video pages and the videos themselves. This is why the feature is off until it is switched on in the player's configuration (**[online_video] enabled = true**, with yt-dlp installed on the player).

## Searching
Type in the search field and press the search key on the keyboard. The results show the picture, title, channel and length. Tap a video to play it. The menu next to a video, or a long press, adds it to the favourites or to a playlist.

## Mediatheken
Below the search field, **Mediatheken** searches the programmes of the public broadcasters: ARD with its regional channels, ZDF, arte, 3sat, KiKA, phoenix, ORF, SRF and more. The player asks the index of MediathekViewWeb (mediathekviewweb.de), which lists what the broadcasters offer, newest first. The programmes then play straight from the broadcasters, without yt-dlp, often in 1080p. The results show the channel, the programme (such as Tatort), the day it was broadcast and the length. **About this programme** in a programme's menu shows its description.

Words are looked for in titles and topics. Some signs narrow the search:
- **!ard**, **!zdf**, **!arte**: one channel only.
- **#tatort**: the topic (the programme's series).
- **+word**: the title; ***word**: the description.
- **>60**: longer than 60 minutes; **<30**: shorter than 30.

For example, **#tatort !ard >80** lists the latest Tatort episodes of the ARD. Versions with audio description or sign language are left out unless you search for them (**audiodeskription**, **gebärdensprache**). Some programmes may be watched only in Germany (or Austria, Switzerland). The search can be switched off on the player (**[online_video] mediathek = false**).

## YouTube playlists
Below the search field, switch from **Videos** to **Playlists** to search the playlists that channels publish on YouTube. To find a channel's playlists, put the channel's name in the search. Tap a playlist to play all its videos.

**Save as playlist** in a playlist's menu keeps it as one of your playlists. The player fetches the videos and saves them under the original's name (at most 500 videos). A playlist saved this way shows “from youtube.com”, and its menu at the top has **Update from online playlist**. This fetches the playlist again and replaces the entries with its videos as they are now. Your changes to the order are then lost; the name stays.

## Playing an address
The link button at the top (**Play address**) plays an address (https://…), for example one copied from a browser. The player looks it up first and shows whether it is a single video or a playlist. A playlist can be played as a whole or saved as one of your playlists, as with **Save as playlist** above.

You can also share a video from the YouTube app or a browser to this app. The Online videos tab then opens with the address.

## Live streams
A stream that is live is marked **Live** in place of its length. It starts at the current moment. The buttons for 10 seconds back and forward work within what the player has kept since you started watching.

After a pause, the stream continues where you stopped it, some way behind live. After a long pause, when the player could not keep all of it, it starts again from live. When a broadcast has just ended, YouTube takes some hours to prepare the recording; until then the player shows it as YouTube still offers it.

## Favourites, playlists and history
- **Favourites** keeps videos (and online playlists) you want to find again.
- **Playlists** are your own lists of videos, stored on the player. Tap one to open it. There you can play all, play from a video, drag the handles to change the order, or rename and delete the playlist with the menu at the top.
- **History** shows what was played last, most recent first. Long videos continue where you left them; the menu offers to play them from the start.
- On these three tabs, the magnifier at the top filters the list by title and channel (playlists by name). A video tapped in a filtered list plays with the videos shown after it.

While a list plays, the skip buttons in [Now playing](now-playing) go to the next or previous video. Only a **playlist** (your own, or one from YouTube or another site) goes on to its next video by itself; search results, favourites and history stop after each video. To stop that for playlists too, turn off **Autoplay** in Now playing or in Settings → TV & video.

## When videos no longer play
Sites like YouTube change often, and yt-dlp has to keep up. If searching or playing suddenly fails, **update yt-dlp on the player**: on Alpine with **apk upgrade yt-dlp**, or with the latest release from the yt-dlp project. Videos that need signing in, are age-restricted or are region-locked do not play.

Sometimes YouTube asks the player to **"sign in to confirm you're not a bot"**, usually because of many requests from one internet connection. Then no YouTube video plays, and the app says so; the player does not skip through the list. This usually passes after some hours. The player's owner can also give yt-dlp a cookie file from a browser signed in to YouTube (**cookies** in the **[online_video]** section of the player's configuration; best from an extra Google account, as YouTube may block accounts it takes for downloaders). See also [Troubleshooting](troubleshooting).
