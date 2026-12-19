# Atmospheres

An atmosphere lets the lights of a room drift slowly through the colours of a palette, without music. Each light fades to another colour of the palette and breathes between brighter and dimmer, every light at its own pace. So the room never looks the same twice.

## Starting and stopping
- Open a [room](lights-rooms) and choose a palette under **Atmosphere**: Jungle (greens), Desert (sand and amber), Ocean (blues), Sunset, Fire or Aurora, or one of your own.
- While it runs, you can change the **Speed**: from very slow (each light changes about once a minute) to very fast (every 2 seconds); the slider shows how often. You can also change the **Brightness** and the **Breathing**, that is, how far the lights dim between their brightest moments.
- **Stop atmosphere** ends it. The lights stay as they are.
- Switching the room off (in the app, with the widget or with a [remote](lights-remotes)), giving it a colour or recalling a scene also stops the atmosphere. Dimming the room, or the remote's brightness buttons, set the atmosphere's brightness.
- A light you switch off on its own stays off; the others go on.
- The [home-screen widget](lights) can have a button per atmosphere and room, which starts or stops it.

## Shortcuts on the Lights tab
Atmospheres you use often can sit next to the scenes on the room's card in the Lights tab. On the room's page, tap **On the Lights tab** under **Atmosphere** and tick the palettes. On the card, a tap starts one. The running one is outlined, and a tap on it stops it. A running atmosphere also shows there when it is not one of the ticked ones, so you can stop it. The choice is stored on the player, for every paired device.

An atmosphere keeps running when the app is closed, and after the player restarts.

## Music
If the room's lights follow the music ([Music lights](lights-music)), the music takes over while it plays. When it stops, the lights go back to the atmosphere, which goes on.

## Palettes
The Lights tab's menu leads to **Atmospheres**, the list of palettes.
- **New palette**: give it a name, choose 2 to 8 colours, and set its speed, brightness and breathing. Tap a colour to change it with the colour picker; × removes it. These values are used when an atmosphere is started with the palette.
- Tap a palette, or **Edit** in its menu, to change its name, colours and defaults. This works for the palettes prmp comes with too. **Copy** makes a new palette from any palette.
- **Delete** in a palette's menu removes it. Atmospheres running with it stop, and it disappears from the shortcuts on the Lights tab. A widget button for it stays grey.
- The palettes prmp comes with can always be brought back. **Restore default** in the menu of a changed one resets it. **Restore default palettes** in the screen's menu brings back the deleted ones and resets the changed ones. Your own palettes stay as they are.

Palettes are stored on the player, so every paired device sees them.

## Gentle on the Zigbee network
Each change goes to one light at a time, never to a whole group at once, and a light gets its next change only once the last one has reached it. At the fastest speeds the lights and the network set the pace: a light that cannot keep up changes less often. Even with many lights, the Zigbee network stays responsive.
