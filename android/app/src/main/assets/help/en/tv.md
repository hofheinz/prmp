# Live TV

The Live TV tab. The player shows live TV channels on the TV, all in one channel list:
- the channels your provider sends over your home network (IPTV),
- the cable channels of a FRITZ!Box Cable,
- the broadcasters' own internet streams.

The channels play like films, with the same picture and sound settings.

The **calendar** button at the top switches between the channel list and the TV guide, an illustrated page like in a printed TV magazine (see below). The button is highlighted while the TV guide is shown. The tab opens with the view you used last. If the top has no room for all the buttons, help and teletext are in the **⋮** menu.

## Setting it up
Live TV is switched on in the player's configuration (**[live_tv] enabled = true**). Then an administrator device fills the channel list:
- Open the **⋮** menu at the top and tap **Edit channels**.
- Tap **+** and **Import channel list**. While there are no channels, the Live TV tab has a button for it, too.
- Enter the address of a playlist (M3U) and tap **Download**, or choose a playlist file with **From file…**.

If there are channels already, you also choose what happens with the playlist. **Add to the list** adds its channels that are not in the list yet at the end; the others stay as they are. This way one list can hold channels from several sources. **Replace the list** makes the playlist the list; channels that were in it before keep their settings.

The player downloads the list, as it does the TV guide. If downloads are switched off on the player ([downloads] enabled = false), this device downloads it instead, from https addresses only.

Some playlists:
- A **FRITZ!Box Cable** sends the cable channels it receives (those not encrypted): **http://192.168.178.1/dvb/m3u/tvhd.m3u** (HD channels), **tvsd.m3u** (SD) and **radio.m3u**. The player needs port 554 in **[live_tv] tcp_ports**.
- The **German public broadcasters' own streams** (Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo, tagesschau24, ARD alpha and the regional channels; mostly only in Germany): **https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u**. They need port 443.

On the player, **prmpctl live-tv import FILE** does the same (with **--add** to add).

## The channel list
In the **⋮** menu → **Edit channels**:
- The switch next to a channel shows or hides it. Hidden channels are left out of the list and of channel up/down, and the other channels are numbered without them.
- Drag a channel by its handle to move it. To move it further than the screen shows, hold it at the top or bottom edge: the list then scrolls, faster the further out you hold it. **Move to the top** and **Move to the end** in its **⋮** menu do it in one step.
- **+** and **Add a channel** add one by its stream address (rtsp://, https://, udp://…).
- Tap a channel, or **Edit** in its menu, to change its name, address, group, logo or **TV guide ID (optional)**. **Remove** in its menu takes it out of the list, after asking.
- The magnifying glass finds channels by name, group, number or the device or site they come from.

The channels are numbered in the order of the list. On the player, **prmpctl live-tv** offers the same: **add**, **edit** (hiding a channel, too), **move** and **remove**.

## Watching
Tap a channel to show it on the TV. The [Now playing](now-playing) screen then shows the channel, and the skip buttons switch to the next or previous channel. Search and the group buttons at the top help with long lists.

With the TV remote (HDMI-CEC), or a remote connected to the player:
- **CH+** and **CH−**, or the **up** and **down** arrows while live TV plays, switch channels. **CH+** and **CH−** also start live TV with the channel watched last. While the [radio](radio) plays, they change the station instead.
- The **number keys** choose a channel by its number, also one with several digits. The TV shows the number and the channel's name in the top right corner while you type; the player goes there two seconds after the last digit, or at once with **OK**.
- **Back** goes back to the channel you watched before; pressed again, it switches back and forth between the two. A "last channel" key does the same, where the remote has one. Channels you only pass through with **CH+**, **CH−** or the arrows within a few seconds do not count. [Now playing](now-playing) has a button for it as well.
- **Play**, **pause** and **stop** work as for videos. For pausing live TV, see below.
- **OK** shows the TV guide on the TV (see below). **Info** shows the channel and its programme again.
- **Text** and the **colour keys** show the channel's [teletext](teletext) on the TV.

Not every TV passes the channel and number keys on to the player; the arrows usually work. Some keys always stay with the TV, whatever the player does: its own guide key and the volume keys on many TVs (Panasonic, for example), which then set the soundbar's volume through the TV. The player's log names each key the TV passes on but which does nothing yet ("CEC: the TV passed on …"); such keys can be given a function, like all others (see [Remote control keys](remote-keys)). A Bluetooth remote connected to the player itself has none of these limits: all its keys reach the player, including power and volume.

Where a channel also sends an audio description (for the blind), the player starts with the ordinary sound; the audio description can be chosen in [Now playing](now-playing) under the sound. To always start with the audio description, set **[mpv] audio_description = true** in the player's configuration.

## The illustrated TV guide
The **calendar** button at the top of the Live TV tab shows a whole day on one page: a column for each channel, with times, titles, pictures and short texts.
- Swipe left and right for the other channels, up and down through the day. The day begins at 5 in the morning and is divided into parts, which begin at the same height for all channels. The evening from 20:15 is highlighted in yellow.
- The page opens at the evening, or late in the evening at what is on now. **Now** and **20:15** at the bottom go there.
- As you scroll down, the bar at the top makes room for the page. Scroll up a little, and it is back.
- Choose the day at the top. If your channel list has groups, the button before the days chooses which channels to show.
- A red line marks what is on now, a red dot a planned recording. What is over is pale.
- The colour of a title shows the kind of programme, for example red for films, blue for series and green for sport. The player works it out from what the TV guide says. Where it is not sure, the title stays black.
- If a part of the day has no room for all of a channel's programmes, it says how many are missing.

Tap a programme for everything about it. There you can watch it while it is on, [record it](recordings) or, once it is over, watch it in the Mediathek if it is there. Tap a channel's name to see all its programmes in a list.

The magnifying glass at the bottom next to **Now** (and at the top) searches the TV guide of all channels shown in the list, from now on for as long as the guide goes. Programmes with all the words in their title or subtitle come first, then those with the words in their description, such as the names of the cast. Case and accents make no difference. In the channel list, the magnifying glass finds channels and, below them, programmes as well.

**Narrow columns** in the **⋮** menu shows more channels side by side, in slightly smaller type.

Whether there are pictures and texts depends on the TV guide's source (see below). The app loads the pictures from the internet, from the addresses the guide names. Many of them are large, so they can take a moment to appear. If you switch on **Small pictures** in Settings → TV & video → TV guide, the player fetches the pictures for the next two days ahead of time and makes them small; they are then there at once. It does this for the first 30 channels in your list, or for as many as **Small pictures ahead of time** says. The pictures of other channels and later days, and all of them right after you switch it on, take a moment the first time. To open the TV guide straight from the home screen, add an [icon for this screen](settings) there.

## Pausing live TV
**Pause** holds the programme. The player keeps what is broadcast meanwhile in its memory, and **Play** continues where you paused, now that far behind live. The TV says so, for example "3 min behind live".
- The player keeps several minutes. How many depends on the channel and on the player's memory: about 10 minutes of an HD channel on a Pi with 4 GB, more of a web stream. If you pause for longer, **Play** starts the channel live, and the TV shows "Live (paused too long)".
- Switching the TV off stops live TV. Switching it on again starts the last channel live (see [Settings](settings) → TV & video → **When the TV comes back on**).
- To go back to live at any time, choose the channel again: in the list, by its number, or with **OK** in the TV guide on the TV.

## The TV guide on the TV
While a channel plays, **OK** on the TV remote shows the channels on the TV with what runs on them, as a receiver does:
- **Up** and **down** choose a channel; **CH+** and **CH−** move a page further.
- **Right** shows what comes next, and then goes on along the chosen channel's programmes, one after the other. The other channels show what runs at that time: a bar for a programme that has been running by then, its length for one that begins. **Left** goes back, also to what is over.
- The **green** key shows this evening from 20:15, and each evening after when pressed again. **Fast forward** and **rewind** go a day further or back.
- The **blue** key lists the chosen channel's programmes one below the other. There, **up** and **down** choose a programme, **left** and **right** another channel. **Back** shows all channels again, at the time of the chosen programme. **Blue** once more shows the illustrated TV guide (see below).
- The **red** key [records](recordings) the chosen programme. Pressed again, it cancels the recording. A red dot marks the programmes that will be recorded.
- Below the list are the chosen programme's time, the start of its description, and what follows.
- **Info** or the **yellow** key shows everything the TV guide has about the chosen programme: the whole description, the genre, the year, the people in it, and whether it has subtitles or an audio description. **Up** and **down** scroll. Below are the buttons **Watch** (or **Go to channel**) and **Record**: **left** and **right** choose one and go on to the channel's programme before or after, **OK** presses it. **Back** leads to the list again. How much there is, and for how many days, depends on the TV guide's source. What is over stays for about a day.
- **OK** switches to the chosen channel, also from a later programme. **Back** (or **Exit**) leads from another time back to now, then closes the guide. Most other keys close it too. It also closes by itself: after half a minute, after a minute at another time or with one channel's programmes, and after 3 minutes with a description.
- The remote's guide key opens it too, where the TV passes that key on (on Samsung TVs, the channel list key), and closes both guides. While no channel plays, it opens the illustrated TV guide (see below). In [Settings](settings) → TV & video → **Remote control keys**, any key can be set to *TV guide on the TV* as well.

Its few words are in German if the preferred audio language in the player's configuration (**[mpv] audio_languages**) is German. Without a TV guide (see below) it shows only the channels.

## The illustrated TV guide on the TV
The TV can show the illustrated TV guide, too: six channels side by side, one part of the day at a time. The **blue** key in the TV guide on the TV leads to it. For a key that opens it directly, also when no channel plays, choose the function *Illustrated TV guide on the TV* in [Settings](settings) → TV & video → **Remote control keys**.
- **Left** and **right** show other channels, **up** and **down** an earlier or later part of the day. **Fast forward** and **rewind** go a day further or back, and the **green** key shows the evening from 20:15.
- **OK** lets you choose a programme. The arrow keys then go from one to the next, and at the edge on to the next page. The **red** key [records](recordings) the chosen programme. Pressed again, it cancels the recording.
- **OK** once more shows everything about the programme, with the buttons **Watch** (or **Go to channel**) and **Record** below. **Left** and **right** choose one and go on to the programme before or after, **OK** presses it.
- **Back** goes back one step at a time: from the details to the page, from choosing to turning pages, from another time to now. Then it closes the guide. Most other keys close it, too.
- The **blue** key leads to the list of channels while a channel plays.

What plays goes on behind the guide. After five minutes without a key, it closes by itself. The player fetches the pictures itself, so they show only if downloads are switched on there (**[downloads] enabled**).

## Setting up the TV guide
The player fetches the TV guide itself, from an address set in [Settings](settings) → TV & video → **TV guide**. An administrator device sets it; other devices see the setting and the last result. While there is no TV guide yet, the illustrated view has a button that leads there: **Set up the TV guide**.
- **Update the guide now** fetches it at once.
- With **Update automatically** switched on, the player fetches it again whenever it is older than the chosen **Interval** (every 12 hours unless you change it). Otherwise the player downloads nothing by itself.
- The suggested address covers Swiss channels. Any XMLTV address (.xml or .xml.gz) works. For German channels, for example, use one of epgshare01's (https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz).
- On the player, **prmpctl live-tv guide** shows the same and changes it.

The guide's channels are paired with yours at every update. The player matches them by the channel's TV guide ID (the playlist's tvg-id), or else by name, ignoring case, spaces and "HD" ("Das Erste HD" is "Das Erste"). A channel that matches none of them by its whole name gets the guide channel its name starts with: "WDR HD Köln" gets "WDR" (or "WDR Köln", where the guide lists it). So channels you add get their programmes at the next update. With **Update automatically** on, the player reads the guide again a few minutes after you add or rename channels.

If a name differs from the guide's (a FRITZ!Box calls BR Fernsehen Süd "BR Süd HD"), edit the channel and tap the search button next to **TV guide ID (optional)**. It lists the guide's channels (after the first update). The one you choose is paired with the channel from the next update on.

With a guide, there is the illustrated view (see above), and the channel list shows what runs now (with a progress bar) and next. The calendar button next to a channel, or a long press on the channel, opens its guide by day: tap a programme for its description, or **Watch** to switch to the channel. [Now playing](now-playing) shows the programme on air with its description and what follows, and the TV shows the channel and programme when you switch.

## Details from the ARD guide
For Das Erste, the regional ARD channels (with their regional programmes, such as the Lokalzeit of WDR Köln), ONE, ARD alpha, tagesschau24, phoenix, arte, 3sat, KiKA, ZDFinfo and ZDFneo, the player also fetches the ARD's own programme guide, about a week ahead. Its programmes take the other guide's place for those channels: long descriptions with cast and crew, a picture, episode numbers, and whether a programme has subtitles or audio description. ZDF itself is not in it and keeps the other guide.
- Tap a programme for all of it. A programme that has been on and is in the ARD Mediathek has **Watch in the Mediathek**: the player plays it like an online video.
- The player knows the ARD channels by their names in your list ("WDR HD Köln", "BR Süd HD", "NDR FS HH HD" and the like). A channel it does not recognise keeps the other guide.
- A channel you add gets its programmes from the ARD guide within a few seconds, if the guide is updated automatically.
- **Details from the ARD guide** in [Settings](settings) → TV & video → **TV guide** switches it off and on (on by default).

## Details from the cable signal
The broadcasters send a guide along with their channels in the cable signal, usually a week ahead and with long descriptions. For channels from a FRITZ!Box Cable, the player reads it after each guide update: for ZDF, for example, and for every other channel the ARD guide does not cover. Its programmes take the other guide's place for those channels; what only the other guide knows (an episode number, a picture) is kept.
- To read it, the player tunes each frequency of your channels for up to a minute and a quarter, one after the other. It does this only while the box is not needed: not while you watch a channel from it, and not while a recording runs or starts within ten minutes. If you switch on live TV meanwhile, the player stops reading at once. It reads the rest when live TV has been off for a minute or so. Until then, the settings say how many channels are to go.
- With many channels this takes several minutes. The rest of the guide is there before it begins.
- The box needs a free tuner for it. If none is free, the settings say so after the update.
- Whether a channel's signal carries a guide, and how full it is, is up to the broadcaster. On the player, **prmpctl live-tv guide dvb CHANNEL** shows what the signal of a channel carries.
- **Details from the cable signal** in [Settings](settings) → TV & video → **TV guide** switches it off and on (on by default).

## Recording
With recording set up on the player, the TV guide has a record button next to every programme, and Now playing has one for the programme on air. On the TV, the red key records the programme chosen in the guide, and the record key the programme on air. See [Recordings](recordings).

## No picture?
If a channel shows "no signal", the stream does not reach the player.
- Multicast channels need a router that forwards them to the player's network.
- Channels sent over HTTP, HTTPS or RTSP need their port in **[live_tv] tcp_ports** in the configuration: 443 for the broadcasters' streams, 554 for a FRITZ!Box.
- A FRITZ!Box plays only as many channels at once as it has free tuners.
- The broadcasters' streams mostly work only in Germany.

If a channel does not start, or stops while you watch, the player opens it again by itself, up to five times. It then continues live. For a channel that stopped, the player's log says why, in a line with "stands still".

See also [Troubleshooting](troubleshooting).
