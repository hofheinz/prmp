# Devices

The device page shows a bulb, plug or sensor: its model, maker, signal strength, battery and what it supports.

- **Rename** changes the name everywhere (rooms, scenes and the music lights keep working).
- **Room** puts the device into a [room](lights-rooms) or takes it out.
- **Remove** takes the device out of the Zigbee network; it also leaves its rooms and scenes. If it does not answer (switched off, out of range), you can remove it anyway; reset it before you pair it again.

## Signal
The signal value goes from 0 to 255. Below about 30 the connection becomes unreliable. Mains-powered devices (bulbs, plugs) pass on messages for others, so another bulb in between often helps.

“Zigbee2MQTT does not know this model” means the device may only partly work.

Renaming, assigning and removing need the **administrator** [role](pairing).
