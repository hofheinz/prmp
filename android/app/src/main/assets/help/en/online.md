# Online videos

The Online videos tab. The player plays videos from YouTube and many other sites on the TV. They play like your own films: the [Now playing](now-playing) screen controls them, with the same picture and sound settings.

**Note:** for online videos the player itself connects to the internet, for searches, video pages and the videos themselves. This is why the feature is off until it is switched on in the player's configuration (**[online_video] enabled = true**; the installation guide says what else it needs).

## Searching
On the **Search** tab, type in the search field and press the search key on the keyboard. The results show the picture, title, channel and length. Tap a video to play it. The menu (⋮) next to a video, or a long press, adds it to a playlist or to the favourites.

## Mediatheken
Below the search field, **Mediatheken** searches the programmes of the public broadcasters: ARD with its regional channels, ZDF, arte, 3sat, KiKA, phoenix, ORF, Swiss television (Play SRF, RTS, RSI, RTR) and more. The player asks the index of MediathekViewWeb (mediathekviewweb.de), which lists what the broadcasters offer, and Swiss television itself. The newest programmes come first. The programmes then play straight from the broadcasters, often in 1080p. The results show the channel, the programme (such as Tatort), the day it was broadcast and the length. **About this programme** in a programme's menu shows its description.

Words are looked for in titles and topics. Some signs narrow the search:
- **!ard**, **!zdf**, **!arte**, **!srf**: one channel only.
- **#tatort**: the topic (the programme's series).
- **+word**: the title; ***word**: the description.
- **>60**: longer than 60 minutes; **<30**: shorter than 30.

For example, **#tatort !ard >80** lists the latest Tatort episodes of the ARD. Versions with audio description or sign language are left out unless you search for them (**audiodeskription**, **gebärdensprache**). The search can be switched off on the player (**[online_video] mediathek = false**).

Broadcasters send many programmes only to their own country. What counts is where the player is, not this device. The player finds out for each result and leaves out what it cannot play there. The number of these programmes is above the results. Switch off **Only what is available** to see them as well, marked **Not available where the player is**. The app remembers your choice.

## YouTube playlists
Below the search field, switch from **Videos** to **Playlists** to search the playlists that channels publish on YouTube. To find a channel's playlists, put the channel's name in the search. Tap a playlist to play all its videos.

**Save as playlist** in a playlist's menu keeps it as one of your playlists. The player fetches the videos and saves them under the original's name (at most 500 videos). A playlist saved this way shows “from youtube.com”, and its menu has **Update from online playlist**. This fetches the playlist again and replaces the entries with its videos as they are now. Your changes to the order are then lost; the name stays.

## Playing an address
The link button at the top (**Play address**) plays an address (https://…), for example one copied from a browser. After **Look up**, the app shows whether it is a single video or a playlist. A playlist can be played as a whole or saved as one of your playlists, as with **Save as playlist** above.

You can also share a video from the YouTube app or a browser to this app. The Online videos tab then opens with the address.

## Until a video starts
It can take several seconds until a video starts. The player first asks the site for it, and some sites send it only after the time an ad would take. Meanwhile, its row, the bar with what plays and the TV show that it is being started. If the site makes the player wait, they also count down the seconds.

Tapping the same video again changes nothing. If you tap another one, the app asks whether to play that instead. The stop button in the bar cancels the start.

## Live streams
A stream that is live is marked **Live** in place of its length. It starts at the current moment. The buttons for 10 seconds back and forward work within what the player has kept since you started watching.

After a pause, the stream continues where you stopped it, some way behind live. After a long pause, when the player could not keep all of it, it starts again from live. When a broadcast has just ended, YouTube takes some hours to prepare the recording; until then the player shows it as YouTube still offers it.

## Favourites, playlists and history
- **Favourites** keeps videos (and online playlists) you want to find again. **Add to favourites** in the menu keeps one.
- **Playlists** are your own lists of videos, stored on the player. **+** at the top creates one, and **Add to playlist…** in a video's menu fills it. Tap a playlist to open it. Its menu, in the list or at the top of the open playlist, renames or deletes it.
- In an open playlist, the play button at the top plays all of it. A tap on a video plays the playlist from there on. Drag the handles to change the order, or use **Move to the top** and **Move to the end** in a video's menu. **Remove from playlist** takes a video out, and **Undo** puts it back in its place.
- **History** shows what was played last, most recent first. Long videos continue where you left them; **From the start** in their menu plays them from the beginning. **Remove from history** takes one video out, and **Clear history** empties the list.
- On these three tabs, the magnifier at the top filters the list by title and channel (playlists by name). A video tapped in a filtered list plays with the videos shown after it.

While a list plays, the skip buttons in [Now playing](now-playing) go to the next or previous video. Only a **playlist** (your own, or one from YouTube or another site) goes on to its next video by itself; search results, favourites and history stop after each video. To stop that for playlists too, turn off **Autoplay** in Now playing or in Settings → TV & video.

## When videos no longer play
Sites like YouTube change often, and the player has to keep up. If searching or playing suddenly fails, see “Online videos no longer play” under [Troubleshooting](troubleshooting). Videos that need signing in or are age-restricted play only with the cookies of a signed-in browser (**[online_video] cookies** in the player's configuration). Videos that a site does not send to the country where the player is do not play.
