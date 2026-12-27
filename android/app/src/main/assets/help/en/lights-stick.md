# When the Zigbee network cannot be reached

“The Zigbee network cannot be reached” means that the player cannot talk to its Zigbee stick. Until it can, the [lights](lights) cannot be switched from the app, the widget or a remote.

- **The stick is not plugged in**, or it was moved to another USB port: plug it in where it was. The player finds it again after a few seconds. If not, restart the player.
- **With Zigbee2MQTT**: Zigbee2MQTT or its MQTT broker (Mosquitto) is not running, or the player cannot reach it.

Rooms, scenes and paired devices are kept. Nothing needs to be added again once the stick is back.

The player's log says what went wrong. The installation guide describes how to set up the stick.
