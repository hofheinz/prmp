# Troubleshooting

## The app cannot reach the player
Until the player has answered once, the app shows only Now playing (which says it is not connected) and Settings; the other tabs appear as soon as it answers. A short loss of connection later keeps them (a note at the top offers to retry).

- Is this device on the same network as the player?
- Is the player switched on, and is prmpd running?
- prmp needs permission to use the local network (“Nearby devices”); check this in the Android settings for the app.
- If the player was set up again, pair again ([Pairing](pairing)).

## No sound
- Is the TV on the right HDMI input, or is it switched on at all? The player sends the sound over HDMI.
- Check the volume on the soundbar and the TV, not only in the app.
- After switching [5.1 surround](surround), the soundbar sometimes needs a few seconds.

## A track or album is missing
Check that the files are in the music folder and in a supported format ([Music](music)), then **Rescan** in [Settings](settings).

## Lights do not react
See [Lights](lights): the message at the top says whether the player is connected to the Zigbee network. Bulbs far from the Zigbee stick may need a mains-powered device (another bulb, a plug) in between.

## A radio station does not play
Searching needs **[downloads] enabled = true** in the player's configuration, and the player must reach radio-browser.info. A station that does not play may have moved: search for it again, or look up its current stream address on its web page. Streams on unusual ports need the port in **[radio] tcp_ports** (the player's sandbox only lets it connect to the ports listed there). The player's log names the station and the reason. See [Internet radio](radio).

## A TV channel shows no picture
See [TV](tv): multicast channels need a router that forwards them to the player's network; channels over HTTP need their port in the player's configuration. The player's log names the channel it could not receive.
