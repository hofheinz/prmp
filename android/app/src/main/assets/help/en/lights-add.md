# Adding bulbs and remotes

New devices may only join the Zigbee network while the player is searching. The guide has three steps:

- **What**: a bulb, a remote, or something else.
- **Prepare and search**: tap **Search**; for three minutes new devices may join. Then put the device into pairing mode.
- **Name and room**: as soon as the device has joined, give it a name and put it into a [room](lights-rooms).

## Pairing mode
- **IKEA bulbs**: switch the bulb off and on six times in a row (on for about a second each time). It blinks and joins.
- **Philips Hue bulbs**: bulbs that were never paired join right away. Bulbs paired with a Hue bridge must be reset first, for example with a Hue dimmer (hold On and Off together near the bulb) or by removing them in the Hue app.
- **IKEA remotes** (round remote, STYRBAR, RODRET): hold them close to the stick and press the pairing button four times (or hold it for ten seconds, depending on the model).
- **Others**: see the device's manual; often holding a button for five seconds.

## If it does not work
- Bring the device closer to the player; the first pairing works best within a metre (remotes: about 10 cm).
- Joining can take up to a minute. If nothing happens, reset the device again and tap **Search again**.
- “Joining failed” means the device started but did not finish: reset it and try again close to the player.
- A bulb that keeps pulsing never found the network. Keep the Zigbee stick away from USB 3 ports and USB 3 disks (their noise drowns 2.4 GHz radio): on a USB 2 port, ideally on an extension cable. The player's log shows “devices may join” while searching.
- prmp knows bulbs, plugs and remotes that follow the Zigbee standard (lighting, on/off, level and colour); other devices may only partly work.

Searching needs the **administrator** [role](pairing).
