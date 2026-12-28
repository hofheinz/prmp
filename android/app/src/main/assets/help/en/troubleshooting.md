# Troubleshooting

## The app cannot reach the player
Until the player has answered once, the app shows only [Now playing](now-playing) (which says that it is not connected) and [Settings](settings). The other tabs appear as soon as the player answers. A short loss of connection later keeps them, and a note at the top offers to retry.

- Is this device on the same network as the player?
- Is the player switched on, and is prmpd running?
- prmp needs permission to use the local network (“Nearby devices”). Check this in the Android settings for the app.
- If the player was set up again, pair this device again (see [Pairing devices and roles](pairing)).

## No sound
- Is the TV switched on, and is it on the right HDMI input? The player sends the sound over HDMI.
- Check the volume on the soundbar and the TV, not only in the app.
- If the mute button in the app is highlighted, the player itself is muted. Press it, or louder.
- After switching [5.1 surround](surround) on or off, the soundbar sometimes needs a few seconds.
- A soundbar can switch itself off when nothing is heard for some minutes, for example during a slideshow. With HDMI-CEC the player switches it on again when sound starts, which takes a few seconds. If it stays silent, switch the soundbar on, or the TV off and on.

## The TV does not switch on, or the volume buttons do nothing
The player uses HDMI-CEC to switch the TV on and to its input, and to send the volume to the TV or the soundbar. HDMI-CEC must be on in the TV's settings. Its name depends on the maker: Anynet+ (Samsung), SimpLink (LG), BRAVIA Sync (Sony), EasyLink (Philips), VIERA Link (Panasonic).

Without HDMI-CEC the player still plays. Switch the TV on and to the player's input yourself. Volume commands go to the TV first; if it does not take them, they go to the soundbar. With a Panasonic TV they go to the soundbar first: such TVs take volume commands from a player without acting on them. If neither takes them (HDMI-CEC off, or a computer monitor), the volume buttons change the player's own volume instead, until the TV or the soundbar answers again. You can also let the volume keys of this device change the player's own volume ([Settings](settings) → App → **Volume keys**).

## The TV shows "no signal" instead of switching off
After 10 minutes without playback, the player switches the TV off by HDMI-CEC if the TV shows the player, and then stops the picture. If the TV seems to show another device (a console, the TV's own tuner or apps), the player leaves it on and only stops the picture; the TV then shows "no signal" or goes to sleep by itself. The player's log says what it decided, in a line starting with "idle: CEC". HDMI-CEC must be on in the TV's settings (see above).

## No picture, or a poor one, on another TV or monitor
- If the picture stays dark or the TV scales it badly, choose a fixed mode in [Settings](settings) → TV & video → **Display mode**.
- 4K at 50 or 60 Hz and HDR need the TV's enhanced mode for the player's HDMI input: Input Signal Plus (Samsung), HDMI Ultra HD Deep Colour (LG), HDMI signal format: Enhanced (Sony). Other makers have a similar setting.
- With two displays connected, the player's configuration names the TV's connection (**[display] connector**). If the name is wrong, the player's log lists the right ones.
- The installation guide on the player (INSTALL.md, “Other TVs, monitors and sound systems”) has more.

## Playback stopped by itself
The player's log says who stopped it: a paired device by its name, a key of the remote control, or the TV when it was switched off. If nobody did, it says how playback ended.

## A film is silent, or there is no 5.1
- A soundbar connected through the TV (ARC) often takes fewer formats than the TV announces. If a film stays silent, let the player decode its sound: **[mpv] audio_passthrough = "ac3,eac3"** in the player's configuration.
- [5.1 surround](surround) for music needs eARC, or a receiver between the player and the TV. Over ARC the player plays stereo.

## A track or album is missing
Check that the files are in the music folder and in a supported format (see [Music](music)). Then tap **Rescan** in [Settings](settings) → Player.

## Lights do not react
See [Lights](lights): the message at the top says whether the player is connected to the Zigbee network. Lights far from the Zigbee stick may need a mains-powered device (another light, a plug) in between.

## A radio station does not play
Searching needs **[downloads] enabled = true** in the player's configuration, and the player must reach radio-browser.info. A station that does not play may have moved: search for it again, or look up its current stream address on its web page. Streams on unusual ports need the port in **[radio] tcp_ports**, because the player's sandbox lets it connect only to the ports listed there. The player's log names the station and the reason. See [Internet radio](radio).

## Online videos no longer play
Sites like YouTube change often. The program that reads them on the player, yt-dlp, has to keep up. If searching or playing suddenly fails, update it on the player: on Alpine with **apk upgrade yt-dlp**, or with the latest release from the yt-dlp project. The search in the Mediatheken and its programmes do not need it.

Sometimes YouTube asks the player to **"sign in to confirm you're not a bot"**, usually because of many requests from one internet connection. Then no YouTube video plays, and the app says so; the player does not skip through the list. This usually passes after some hours.

Whoever sets up the player can also give yt-dlp a cookie file from a browser signed in to YouTube (**cookies** in the **[online_video]** section of the player's configuration). An extra Google account is best, as YouTube may block accounts it takes for downloaders. The player uses the file only where YouTube wants a sign-in. See [Online videos](online).

If the app says that YouTube no longer accepts the cookie file, export it again. It lasts longest from a session that is not used again:
- Open a private window in a browser on your computer, and sign in to YouTube.
- In the same tab, open youtube.com/robots.txt. No other private tab should be open.
- Export the cookies for youtube.com with a "cookies.txt" browser extension. It must be allowed in private windows.
- Close the window without signing out.
- Copy the file over the old one on the player. The player does not have to be restarted.

## A web page does not open, or its video does not play
The page opens in a browser on the player, for which Chromium and cage must be installed. Streams with copy protection (DRM) do not play. If the video stays small or the wrong one plays full screen, choose another way under **Full screen** when you edit the page. See [Web pages](web).

## A TV channel shows no picture
See [Live TV](tv). Multicast channels need a router that forwards them to the player's network. Channels over HTTP need their port in the player's configuration. The player's log names the channel it could not receive.
