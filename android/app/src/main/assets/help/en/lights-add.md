# Adding bulbs and remotes

New devices can join the Zigbee network only while the player is searching. **+** → **Device** on the [Lights](lights) tab guides you through three steps:

- **What do you want to add?** A bulb, a remote or dimmer, or something else (a plug or sensor).
- **Prepare it and search**: tap **Search**. For three minutes new devices may join, or until you leave the screen. Then put the device into pairing mode.
- **Name it and choose a room**: as soon as the device has joined, give it a name and put it into a [room](lights-rooms). The name is saved when you leave the screen.

## Pairing mode
- **IKEA bulbs**: switch the bulb off and on six times in a row (on for about a second each time). It blinks and joins.
- **Philips Hue bulbs**: bulbs that were never paired join right away. Bulbs paired with a Hue bridge must be reset first, for example with a Hue dimmer (hold On and Off together near the bulb) or by removing them in the Hue app.
- **IKEA remotes** (round remote, STYRBAR, RODRET): hold them close to the stick and press the pairing button four times, or hold it for ten seconds, depending on the model.
- **Other devices**: see the device's manual. Often you hold a button for five seconds.

## If it does not work
- Bring the device closer to the player. The first pairing works best within a metre (remotes: about 10 cm).
- Joining can take up to a minute. If nothing happens, reset the device again and tap **Search again**.
- “Joining failed” means that the device started to join but did not finish. Reset it and try again close to the player.
- A bulb that keeps pulsing never found the network. Keep the Zigbee stick away from USB 3 ports and USB 3 disks, whose noise drowns 2.4 GHz radio. Use a USB 2 port, ideally with an extension cable. The player's log shows “devices may join” while searching.
- prmp knows bulbs, plugs and remotes that follow the Zigbee standard (lighting, on/off, level and colour). Other devices may only partly work.

Searching needs the **Administrator** [role](pairing).
