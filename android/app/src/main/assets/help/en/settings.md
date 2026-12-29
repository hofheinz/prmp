# Settings
The settings have four tabs: **App** for this device, **Music & sound**, **TV & video**, and **Player** for the player itself. **TV & video** is there only if the player has something to set for it.

## App
How the app looks and works. These settings apply to this device only.

**Appearance**
- **Light or dark**: *Light*, *Dark* or *As Android is set*.
- **Colours**: *From the wallpaper* (Android 12 and later) or one of several fixed palettes.
- **Black background**: black instead of dark grey in dark mode, which saves power on OLED screens.
- **Animations**: *Normal* follows Android's animation speed. If animations are removed in Android's accessibility or developer settings, nothing moves here either. *Reduced* changes screens with a short fade, also when going back, and list entries no longer slide into place. *Off* changes screens at once.
- **Interface size**: *Automatic* chooses a size for this screen, or choose a fixed size in percent.

**Screens**
- **“Now playing” screen**: the buttons of the [Now playing](now-playing) screen, their rows and order, and the details. **Reset** brings back the first layout, after asking.
- **Show albums as** and **Show films & series as**: *Tiles* with large pictures, or a *List* with one per row, so that more fit on the screen.
- **Queue beside other screens**: on wide screens, such as a tablet in landscape, the [queue](queue) stays next to the other screens.

**Behaviour**
- **Tapping a track**, **Long-pressing a track or album**, and the long-press and swipe gestures in the queue and playlists: what each of them does, for example play the album from this track or show the menu.
- **Volume keys**: where the volume keys of this device go. *Output device* (the default) works like the volume buttons in Now playing. *The player’s own volume* changes the player's volume instead. *This device* leaves the keys to this device. **Also outside the app** lets them work with the screen locked or another app in front, while something plays.

**Photos**
- **Upload from this device**: sends new photos of this device to the player by itself (see [Photos](photos)). It is here only if the player takes photos from devices.
- **Send to a computer**: sends photos of this device straight into your library, for example on a trip (see [How photos get here](photo-libraries)). It works without the player.

**About**: the app's version and licence, and a link to the **Source code**.

## Opening a screen from the home screen
An icon on the home screen can open a particular screen of the app: the [TV guide](tv), the channel list, the playlists, the photos, the lights or another one.
- Long-press the home screen and choose Widgets → prmp → **prmp screen**.
- Put the icon in its place and choose the screen. For each screen you want to open this way, add an icon of its own.

With several paired players, the icon opens the screen of the player the app operates at the moment.

## Music & sound
**Sound**: stored on the player, for all devices.
- **Surround sound**: the player upmixes stereo to 5.1 for the soundbar. The row shows whether it does; tap it to switch **5.1 surround** on or off, choose a preset and fine-tune it (see [Surround sound](surround)).
- **Music lights**: Zigbee lights that follow the music (see [Music lights](lights-music)).
- **Loudness normalisation** (ReplayGain): *Automatic* uses album gain, and track gain while shuffling. The other choices are *Album gain*, *Track gain* and *Off*.

**Smart shuffle**: for this device only.
- **Preferences and listening history** opens [Smart shuffle](smart-shuffle). It shows how many plays this device has recorded.

**Lyrics and MusicBrainz**: for this device only. This device fetches them, not the player.
- **Lyrics from LRCLIB**: looks up missing [lyrics](lyrics) on lrclib.net when you open them. This device asks, not the player.
- **Delete fetched lyrics**: deletes the lyrics looked up online from the player, for all devices. The app asks first.
- **MusicBrainz in the app**: shows [MusicBrainz](musicbrainz) pages inside the app. This device fetches them.

## TV & video
These settings are stored on the player and apply to all devices.

**Video**
- **Subtitles at the start**: whether films start with subtitles. *Off*, *Only forced* (the default) or *On*. *Only forced* shows only the parts in another language, if the film has such a track. The player's list of preferred languages chooses the track. The subtitle menu of a playing film changes it at any time.
- **Display mode**: the HDMI mode the TV is switched to for videos. *Auto* (the default) switches the TV to each film's frame rate before the film starts: a Blu-ray at 23.98 or 24 Hz (no judder), a PAL DVD or European TV at 50 Hz, an NTSC DVD at 59.94 Hz. The resolution is 1080p, or 4K for a 4K film. The player scales smaller pictures (DVDs, 720p) itself, which usually looks better than the TV's scaling. Online videos tell their frame rate before they start: a video at 25 frames per second plays at 50 Hz, one at 30 at 60 Hz. Live TV channels use the mode the player saw the last time they played. A fixed mode (one of those the TV offers) is used for every video. Changing the mode makes the TV's picture go dark for a moment, so the player changes it while the screen is still black.
- **Black bars**: films on DVD often have black bars inside the picture, above and below or at the sides. On a wide TV the picture then looks small. The player finds the bars after about ten seconds and cuts them away: *Remove on DVDs* (the default), *Remove whenever possible* or *Keep them*. This works only for pictures the player decodes in software: all DVDs and most TV channels, but not HEVC. In [Now playing](now-playing), **Zoom** does the same on request.
- **Autoplay online playlists**: a playlist of [online videos](online) goes on to its next video by itself. Search results, favourites and history stop after each video.

**TV and remote control**
- **Remote control keys**: what each key of the TV remote does, and of a Bluetooth or USB remote connected to the player: when pressed and, if you like, something else when held down. A key can go to a certain channel, jump by any number of seconds, show an [information page](info-pages), switch lights and much more. How long the player waits for the next digit of a channel number is set there too. See [Remote control keys](remote-keys).
- **Show the volume on the TV**: when the volume changes, the TV shows it for two seconds, over films, live TV, online videos and web pages. Music and radio have no picture to show it on. Switch this off if your TV shows the volume by itself. With HDMI-CEC the player asks the TV or soundbar for its level. Many do not answer; then the TV shows only *Louder*, *Quieter* or *Mute on or off*.
- **When the TV switches off during a film or music**: this also applies when the TV switches to another input or app. *Pause* (the default) or *Stop*. With *Wake it again after automatic standby*, the player switches the TV back on if it went to standby by itself after hours without a key press, and playback goes on; if you switched it off, playback pauses. Live TV, radio and web pages always stop.
- **When the TV comes back on**: *Live TV on the last channel* (the default) starts live TV; a film keeps its position. *What was on* starts live TV, the radio or a [web page](web) afresh, and a film or music waits, paused, where it was. *A blank screen* starts nothing, and a paused film or music stops (it keeps its place).
- **When the TV comes on and nothing was on before**: *Nothing* (the default) leaves the screen black. *Live TV on the last channel* starts live TV on the channel watched last, or on the first channel if none was watched yet. *Radio with the last station* starts the [radio](radio). If the TV showed another device before, it starts only once the TV shows the player. After a restart of the player with the TV already on, nothing starts by itself. Both settings also apply to **TV on** on [Now playing](now-playing).

**Information pages**: weather, football, fuel prices and motorways for the TV (see [Information pages](info-pages)). On administrator devices, **Set up pages** opens their setup; other devices see the pages.

**Photos**: **Slideshow settings** has the time per photo, the fade, captions and the order (see [Photos](photos)).

**Live TV**: **Edit channels** opens the list of the player's channels, to add, sort, rename or hide them (see [Live TV](tv)). Only administrator devices have it.

**TV guide**: the address the player fetches the TV guide from, how often, which details it adds, and whether it makes the pictures small ahead of time (see [Live TV](tv)). It fetches the guide only when asked or on this schedule. **Delete the TV guide** deletes what it has, after asking. Only administrator devices can change these settings.

## Player
**Players**
- Every player this device is paired with, by name (its host name, or the name you gave it) and address. The app operates one at a time; the dot marks it, with its version (prmpd …) and whether this device is connected to it.
- Tap another player to switch to it. The app then shows that player's Now playing, library, lights and settings (see [Several players](pairing)).
- A player's menu (⋮): **Rename** gives it a name on this device only. **Unpair this device**: that player forgets this device. To use it again, pair it again with **doas prmpctl pair**. If other players are paired, the app then operates the first of them.
- **Pair with another player** opens the pairing screen. Pairing a player again (for example after it was set up again) replaces its pairing.
- **Certificate fingerprint**: the fingerprint of the operated player's certificate, which this device checked when it was paired.
- **Role of this device**: on the operated player, **Administrator** or **Control** (see [Pairing devices and roles](pairing)).

**Library**
- The number of artists, albums and tracks. **Rescan** looks through the music folder again. For films, use the **Rescan** button (the circular arrow) at the top of the Films tab.
- **Fetch all missing details now**: fetches what is missing, once for the whole library. The player downloads the details and posters of [films](videos) and series with an IMDb ID, and pictures of artists that have none. With **Lyrics from LRCLIB** switched on, this device also fetches the lyrics of all tracks. Everything is kept on the player for all devices.
- **Export metadata files**: writes one file per video with its details and episodes into the player's metadata folder (see [Series on disc](videos-series)).

**Paired devices**: shown on administrator devices. It lists all devices that may use the player, with their [roles](pairing) and when they were last seen. Tap a device to change its role. Its menu (⋮) has **Role** for that too, and **Remove** ends its pairing, after asking. This device itself is removed with **Unpair this device**, above.

See also: [Troubleshooting](troubleshooting).
