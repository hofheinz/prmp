# Pairing devices and roles

Only paired devices can use the player. To pair a new phone or tablet, run this command on the player:

**prmpctl pair**

Then, on the new device, tap **Scan QR code** in prmp and scan the QR code that prmpctl shows. The QR code also carries the player's fingerprint, which makes sure that you are talking to your own player. If the code was opened with another app, such as the camera, prmp asks before it pairs.

You can also enter the address, port and code by hand (**Enter the code manually**). The app then shows the player's fingerprint: pair only if it matches the one prmpctl prints.

## Roles
- **Administrator**: everything, including removing devices, changing the library and setting up [lights](lights) (adding devices, rooms, groups) and [information pages](info-pages).
- **Control**: play music, radio, films and live TV, change the queue and playlists, switch lights and recall scenes.

The first device paired becomes an administrator, later ones get the control role. To choose the role when pairing, run **prmpctl pair --role admin** (or **--role control**).

Roles and devices are listed in [Settings](settings) → Player. An administrator can tap a device there to change its role. The last administrator cannot give up its role this way. On the player, **prmpctl devices role ID admin** (or **control**) changes any device's role, and **prmpctl devices** lists the IDs.

A lost device can be removed in Settings by an administrator, or on the player with **prmpctl devices remove ID**.

## Several players
A device can be paired with several players, for example one in the living room and one in the bedroom. Run **prmpctl pair** on the other player, then tap **Pair with another player** in [Settings](settings) → Player and scan its QR code.

The app operates one player at a time. To switch, tap another player in Settings → Player. Each player keeps its own role for this device, its library, playlists, lights and settings. Settings marked "For this device only" apply to every player. The listening history for [smart shuffle](smart-shuffle) is one for all players. A [lights widget](lights) keeps to the player it was set up for.
