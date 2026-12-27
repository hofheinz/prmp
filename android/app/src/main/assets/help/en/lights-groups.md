# Groups

A group switches several lights with a single Zigbee command, so they change exactly together. [Rooms](lights-rooms) are groups too. Other groups can cross rooms, for example “All lamps” or “Ceiling lights”.

- **+** creates a group; then choose its lights in its menu. A light can be in several groups, but only in one room.
- Open a group to switch and dim it and to save scenes, as in a room.
- In the menu, **Make it a room** or **Make it a plain group** changes what the group is.
- Deleting a group deletes its scenes. The lights stay paired.

A group command is a broadcast through the whole Zigbee network, which takes only about one a second. That is plenty for switching and scenes. [Music lights](lights-music) therefore address each light on its own.
