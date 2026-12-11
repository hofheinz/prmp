# Pairing devices and roles

Only paired devices can use the player. To pair a new phone or tablet, run on the player:

**prmpctl pair**

and scan the QR code it shows with the new device (or enter address, port and code by hand). The fingerprint shown in the app must match the one prmpctl prints: this ensures you are talking to your own player.

## Roles
- **Administrator**: everything, including removing devices, changing the library and setting up [lights](lights) (adding devices, rooms, groups).
- **Control**: play music, radio, films and TV, change the queue and playlists, switch lights and recall scenes.

The first device paired becomes administrator, later ones control. To choose the role when pairing, run **prmpctl pair --role admin** (or **--role control**).

Roles and devices are listed in [Settings](settings). An administrator can tap a device there to change its role; the last administrator cannot give up its role this way. On the player, **prmpctl role** *id* **admin** (or **control**) changes any device's role; **prmpctl devices** lists the ids. A device that is lost can be removed in Settings by an administrator, or on the player with **prmpctl revoke** *id*.
