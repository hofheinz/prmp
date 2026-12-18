# TV

The TV tab. The player can show live TV channels on the TV: those your provider sends over your home network (IPTV), the cable channels of a FRITZ!Box Cable, or the broadcasters' own internet streams, all in one channel list. The channels play like films, with the same picture and sound settings.

## Setting it up
TV is switched on in the player's configuration (**[live_tv] enabled = true**). Then an administrator device fills the channel list: tap **Channels** (the pencil at the top), and either enter the address of a channel list (an M3U playlist) and tap **Download**, or choose a playlist file. This device downloads the list and passes it on, so the player itself does not need internet access. Choose first what happens with it:
- **Add to the list**: the playlist's channels that are not in the list yet are added at its end; the others stay as they are. This way one list holds channels from several sources.
- **Replace the list**: the playlist becomes the list. Channels that were in it before keep their settings.

Some playlists:
- A **FRITZ!Box Cable** sends the cable channels it receives (those not encrypted): **http://192.168.178.1/dvb/m3u/tvhd.m3u** (HD channels), **tvsd.m3u** (SD) and **radio.m3u**. The player needs port 554 in **[live_tv] tcp_ports**.
- The **German public broadcasters' own streams** (Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo, tagesschau24, ARD alpha and the regional programmes; mostly only in Germany): **https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u**. They need port 443.

On the player, **prmpctl live-tv import** *file* (with **--add** to add) does the same.

## The channel list
Under **Channels**:
- The switch next to a channel shows or hides it. Hidden channels are left out of the list and of channel up/down, and the others are numbered without them.
- Drag a channel by its handle to move it; the menu also moves it to the top.
- **Add a channel** adds one by its stream address (rtsp://, https://, udp://…). Tap a channel, or **Edit** in its menu, to change its name, address, group, logo or guide ID; **Remove** takes it out of the list.

The channels are numbered in the order of the list. On the player, **prmpctl live-tv** has the same: **add**, **edit**, **move**, **hide**, **show** and **remove**.

## Watching
Tap a channel to show it on the TV. The [Now playing](now-playing) screen then shows the channel; the skip buttons switch to the next or previous channel. Search and the group buttons at the top help with long lists.

With the TV remote (HDMI-CEC, see [Settings](settings)):
- **CH+** and **CH−**, or the **up** and **down** arrows while TV is on, switch channels; **CH+/CH−** also start TV with the channel watched last (while the [radio](radio) plays, they change the station instead).
- The **number keys** choose a channel by its number (wait a moment after the last digit).
- **Play**, **pause** and **stop** work as for videos (pausing live TV: see below).
- **OK** shows the programme guide on the TV (see below); **Info** shows the channel and its programme again.

Not every TV passes the channel and number keys on to the player; the arrows usually work.

## Pausing live TV
**Pause** holds the programme: the player keeps what is broadcast meanwhile in its memory, and **Play** continues where you paused, now that far behind live (the TV says so, e.g. "3 min behind live").
- The player keeps several minutes: how many depends on the channel and on the player's memory (about 10 minutes of an HD channel on a Pi with 4 GB, more of a web stream). Paused longer, **Play** starts the channel live, and the TV shows "Live (paused too long)". Switching the TV off stops live TV; switching it on again starts the last channel live (see Settings, Behaviour).
- To go back to live at any time, choose the channel again: in the list, by its number, or with **OK** in the guide on the TV.

## The guide on the TV
While a channel plays, **OK** on the TV remote shows the channels on the TV with what runs on them, as a receiver does:
- **Up** and **down** choose a channel, **CH+** and **CH−** a page further; **left** and **right** show what runs now or next.
- Below the list are the chosen programme's time and description, and what follows.
- **OK** switches to the chosen channel; **Back** (or **Exit**) closes the guide, as does any other key, and it closes by itself after half a minute.
- The remote's guide key opens it too, where the TV passes it on (on Samsung TVs the channel list key), and also starts TV if nothing plays. In [Settings](settings) → Films & TV → **TV remote keys** a key can be given to *TV guide on the TV* as well.

Its few words are German if the preferred audio language in the player's configuration (**[mpv] audio_languages**) is German. Without a programme guide (below) it shows the channels only.

## Programme guide
The player fetches the programme guide itself, from an address set under [Settings](settings) → Online → **TV guide** (by an administrator device; other devices see the setting and the last result). **Update the guide now** fetches it at once; with **Update automatically** switched on, the player fetches it again whenever it is older than the chosen interval (every 12 hours unless you change it). Otherwise the player downloads nothing by itself. The suggested address covers Swiss channels; any XMLTV address (.xml or .xml.gz) works, for German channels for example one of epgshare01's (https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz). On the player, **prmpctl live-tv guide** shows the same and changes it.

The guide's channels are paired with yours at every update: by the channel's guide ID (the playlist's tvg-id), else by name, ignoring case, spaces and "HD" ("Das Erste HD" is "Das Erste"). So channels you add get their programmes at the next update; with **Update automatically** on, the player reads the guide again a few minutes after you added or renamed channels. If a name differs from the guide's (a FRITZ!Box calls BR Fernsehen Süd "BR Süd HD"), edit the channel and tap the search button next to **Programme guide ID**: it lists the guide's channels (after the first update), and the one you choose is paired with the channel from the next update on.

With a guide, the channel list shows what runs now (with a progress bar) and next; the calendar button next to a channel opens its guide by day: tap a programme for its description, or **Watch** to switch to the channel. [Now playing](now-playing) shows the programme on air with its description and what follows, and the TV shows the channel and programme when you switch.

## Recording
With recording set up on the player, the guide has a record button next to every programme, and Now playing one for the programme on air; see [Recordings](recordings).

## No picture?
If a channel shows "no signal", the stream does not reach the player. Multicast channels need a router that forwards them to the player's network. Channels sent over HTTP, HTTPS or RTSP need their port in **[live_tv] tcp_ports** in the configuration (443 for the broadcasters' streams, 554 for a FRITZ!Box). A FRITZ!Box plays only as many channels at once as it has free tuners, and the broadcasters' streams mostly work only in Germany. See also [Troubleshooting](troubleshooting).
