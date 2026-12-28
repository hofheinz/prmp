# Remote control keys

[Settings](settings) → TV & video → **Remote control keys** decides what the keys of a remote control do: those of the TV remote, which reach the player over HDMI-CEC, and those of a Bluetooth or USB remote connected to the player itself. The choice is stored on the player and applies to all devices.

## Giving a key a function
- **Press a key** waits half a minute for a key on the remote and then shows what it can do. This works for every key that reaches the player, also for one that has no name in the list.
- **Choose a key** lists the keys the player knows by name.
- Then choose a function. **As usual** gives the key its own function back, and *Nothing* switches it off.
- Functions with “…” at the end have one more choice: *Go to a channel…* asks for the channel, *Jump back…* for the number of seconds, *Play a playlist…* for the playlist. Long lists have a search.

The list below the two buttons shows the keys that were given a function. Tap one to change it.

## What a key can do
- **Playback**: play and pause, the next chapter or track, jump by any number of seconds, shuffle and repeat.
- **Sound**: louder and quieter, a fixed volume, the next audio track, 5.1 surround on or off.
- **Live TV and radio**: a certain channel or station, the TV guide (as a list or illustrated), a page of [teletext](teletext), back to the last channel, start or stop a recording. The **guide** key shows the TV guide as a list over the channel you are watching, and illustrated when no channel is on.
- **Music, web, information pages and photos**: the queue, a playlist, the last [web page](web) or a saved one, each of your [information pages](info-pages), the [photos](photos) shown last or a certain album.
- **Picture and display**: what is on, the picture off while the sound plays on, the next subtitles, the zoom.
- **Lights**: a room or group on and off, brighter and dimmer, a scene, an atmosphere, a routine.
- **TV and keys**: the TV on or off, or *Act as another key*: for example, an app key that works as *Volume up*, for a remote without that key.

Only what the player has is offered: without lights, no functions for them. If a function cannot be carried out at the moment, such as the next subtitles without a film, the TV says so.

## Pressed or held down
A key can have a second function for **Held down**. Pressing it then takes effect when you let go, so keys without a second function react a little faster. **Long press** under **Waiting times** sets how long a key has to be held (0.6 seconds unless you change it). To set a long press with **Press a key**, hold the key down.

Not every TV tells the player when a key is let go. If holding a key does nothing on your TV remote, it does not. A remote connected to the player always does.

## Typing channel numbers
The **number keys** choose a [live TV](tv) channel, also when nothing plays, and also one with several digits: for channel 155, press 1, 5 and 5. The TV shows the number so far and the name of its channel. While the [radio](radio) plays, the numbers are those of the favourites.
- The player goes to the channel once no further digit has come for a moment: 2 seconds, or what **Channel numbers** under **Waiting times** says. It does not wait if no channel has a longer number that begins like this.
- **OK** goes there at once. **Back** removes the last digit.

A number key can also have a function of its own, such as *Go to a channel* with a favourite channel. It then no longer types a digit.

## What the keys do otherwise
Keys without a function of their own do what they always do:
- The **left** and **right** arrows jump 10 seconds in films, **up** and **down** switch channels in [live TV](tv) and stations on the [radio](radio). **OK** plays and pauses, or opens the TV guide on the TV while a channel plays. **Back** returns to the last channel.
- The **colour keys** show [teletext](teletext) while a channel plays.
- **Info** shows what is on: the programme, film, station or track.
- **Record** records the programme on air. To end a recording that is running, press it twice.
- A remote connected to the player also switches the TV on and off with its power key and changes the volume.

While the TV guide, teletext, an information page or a web page is open on the TV, the keys it uses belong to it, also when held down. Play and pause, record, volume and power work beside it and leave it open; the key that opened it closes it again.

Many TVs keep some keys for themselves, such as the volume keys or their own guide key. The player never sees those, and **Press a key** then finds nothing.

## On the player
**prmpctl keys** offers the same on the command line, and the **[input]** section of the configuration file can hold functions, too. What is chosen here goes before what the file says. The player's installation notes (INSTALL.md) describe both, and how to connect a Bluetooth remote.
