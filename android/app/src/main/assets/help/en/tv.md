# TV

The TV tab. The player can show live TV channels on the TV: those your provider sends over your home network (IPTV), for example as multicast. The channels play like films, with the same picture and sound settings.

## Setting it up
TV is switched on in the player's configuration (**[live_tv] enabled = true**). Then an administrator device imports the channel list: tap **Channels** (the pencil at the top), and either enter the address of your provider's channel list (an M3U playlist) and tap **Download**, or choose a playlist file. This device downloads the list and passes it on, so the player itself does not need internet access. On the player, **prmpctl live-tv import** *file* does the same.

Importing again later updates the list: channels that are still there keep their settings.

## Choosing the channels
Under **Channels** a switch next to each channel shows or hides it. Hidden channels are left out of the list and of channel up/down, and the others are numbered without them.

## Watching
Tap a channel to show it on the TV. The [Now playing](now-playing) screen then shows the channel; the skip buttons switch to the next or previous channel. Search and the group buttons at the top help with long lists.

With the TV remote (HDMI-CEC, see [Settings](settings)):
- **CH+** and **CH−**, or the **up** and **down** arrows while TV is on, switch channels; **CH+/CH−** also start TV with the channel watched last (while the [radio](radio) plays, they change the station instead).
- The **number keys** choose a channel by its number (wait a moment after the last digit).
- **Play**, **pause** and **stop** work as for videos.

Not every TV passes the channel and number keys on to the player; the arrows usually work.

## Programme guide
The player fetches the programme guide itself, from an address set under [Settings](settings) → Online → **TV guide** (by an administrator device; other devices see the setting and the last result). **Update the guide now** fetches it at once; with **Update automatically** switched on, the player fetches it again whenever it is older than the chosen interval (every 12 hours unless you change it). Otherwise the player downloads nothing by itself. The suggested address covers Swiss channels; any XMLTV address (.xml or .xml.gz) works. Channels are matched by the playlist's tvg-id or by name. On the player, **prmpctl live-tv guide** shows the same and changes it.

With a guide, the channel list shows what runs now (with a progress bar) and next; the calendar button next to a channel opens its guide by day: tap a programme for its description, or **Watch** to switch to the channel. [Now playing](now-playing) shows the programme on air with its description and what follows, and the TV shows the channel and programme when you switch.

## Recording
With recording set up on the player, the guide has a record button next to every programme, and Now playing one for the programme on air; see [Recordings](recordings).

## No picture?
If a channel shows "no signal", the stream does not reach the player. Multicast channels need a router that forwards them to the player's network. Channels sent over HTTP need their port in **[live_tv] tcp_ports** in the configuration. See also [Troubleshooting](troubleshooting).
