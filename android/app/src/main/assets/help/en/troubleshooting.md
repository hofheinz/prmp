# Troubleshooting

## The app cannot reach the player
Until the player has answered once, the app shows only Now playing (which says that it is not connected) and Settings. The other tabs appear as soon as the player answers. A short loss of connection later keeps them, and a note at the top offers to retry.

- Is this device on the same network as the player?
- Is the player switched on, and is prmpd running?
- prmp needs permission to use the local network (“Nearby devices”). Check this in the Android settings for the app.
- If the player was set up again, pair again (see [Pairing devices and roles](pairing)).

## No sound
- Is the TV switched on, and is it on the right HDMI input? The player sends the sound over HDMI.
- Check the volume on the soundbar and the TV, not only in the app.
- After switching [5.1 surround](surround) on or off, the soundbar sometimes needs a few seconds.

## The TV does not switch on, or the volume buttons do nothing
The player uses HDMI-CEC to switch the TV on and to its input, and to send the volume to the TV or the soundbar. HDMI-CEC must be on in the TV's settings. Its name depends on the maker: Anynet+ (Samsung), SimpLink (LG), BRAVIA Sync (Sony), EasyLink (Philips), VIERA Link (Panasonic).

Without HDMI-CEC the player still plays. Switch the TV on and to the player's input yourself, and use the TV remote for the volume. You can also let the volume keys of this device change the player's own volume ([Settings](settings) → Behaviour → **Volume keys**). Volume commands go to the TV first; if it does not take them, they go to the soundbar.

## A track or album is missing
Check that the files are in the music folder and in a supported format (see [Music](music)). Then tap **Rescan** in [Settings](settings) → Music library.

## Lights do not react
See [Lights](lights): the message at the top says whether the player is connected to the Zigbee network. Lights far from the Zigbee stick may need a mains-powered device (another light, a plug) in between.

## A radio station does not play
Searching needs **[downloads] enabled = true** in the player's configuration, and the player must reach radio-browser.info. A station that does not play may have moved: search for it again, or look up its current stream address on its web page. Streams on unusual ports need the port in **[radio] tcp_ports**, because the player's sandbox lets it connect only to the ports listed there. The player's log names the station and the reason. See [Internet radio](radio).

## A TV channel shows no picture
See [Live TV](tv). Multicast channels need a router that forwards them to the player's network. Channels over HTTP need their port in the player's configuration. The player's log names the channel it could not receive.
