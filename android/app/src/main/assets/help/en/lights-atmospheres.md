# Atmospheres

An atmosphere lets the lights of a room drift slowly through the colours of a palette, without music: each light fades to another colour of the palette and breathes between brighter and dimmer, every light at its own pace, so the room never looks the same twice.

## Starting and stopping
- Open a [room](lights-rooms) and choose a palette under **Atmosphere**: Jungle (greens), Desert (sand and amber), Ocean (blues), Sunset, Fire or Aurora, or one of your own.
- While it runs you can change the **speed** with its slider, from very slow (each light changes about once a minute) to very fast (every 2 seconds; the slider shows how often), the **brightness** and the **breathing** (how far the lights dim between their brightest moments).
- **Stop atmosphere** ends it; the lights stay as they are.
- Switching the room off (in the app, with the widget or with a [remote](lights-remotes)), giving it a colour or recalling a scene also stops the atmosphere. Dimming the room, or the remote's brightness buttons, set the atmosphere's brightness.
- A light you switch off on its own stays off; the others go on.
- The [home-screen widget](lights) can have a button per atmosphere and room, which starts or stops it.

## Shortcuts on the Lights overview
Atmospheres you use often can sit next to the scenes on the room's card in the Lights tab: on the room's page, tap **On the overview** under **Atmosphere** and tick the palettes. On the card, a tap starts one; the running one is outlined, and a tap on it stops it. A running atmosphere also shows there when it is not one of the ticked ones, so you can stop it. The choice is stored on the player, for every paired device.

An atmosphere keeps running when the app is closed, and after the player restarts.

## Music
If the room's lights [follow the music](lights-music), the music takes over while it plays. When it stops, the lights go back to the atmosphere, which goes on.

## Palettes
The Lights tab's menu leads to **Atmospheres**, the list of palettes.
- **New palette**: give it a name, choose 2 to 8 colours (tap a colour to change it with the colour picker, × removes it), and its speed, brightness and breathing. These are used when an atmosphere is started with it.
- Tap a palette, or **Edit** in its menu, to change it: name, colours and defaults. This works for the palettes prmp comes with too; **Copy** makes a new one from any palette.
- **Delete** in a palette's menu removes it: atmospheres running with it stop, and it disappears from the overview's shortcuts. A widget button for it stays grey.
- The palettes prmp comes with can always be brought back: **Restore default** in the menu of a changed one resets it, and **Restore default palettes** in the screen's menu brings back the deleted ones and resets the changed ones. Your own palettes stay as they are.

Palettes are stored on the player, so every paired device sees them.

## Gentle on the Zigbee network
Each change goes to one light at a time, never to a whole group at once, and a light gets its next change only once the last one has reached it. At the fastest speeds the lights and the network set the pace: a light that cannot keep up simply changes less often. Even with many lights the Zigbee network stays responsive.
