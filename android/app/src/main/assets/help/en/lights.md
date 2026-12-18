# Lights

prmp controls Zigbee bulbs, remotes and plugs through a Zigbee USB stick on the player (ConBee II or III; alternatively an existing Zigbee2MQTT). Nothing is sent to the internet, and no gateway or manufacturer app is needed.

## The Lights tab
- Each **room** is a card: tap the switch to turn the whole room on or off, the slider to dim it, and the card to open it with its lights and [scenes](lights-rooms).
- Below, the room's scenes and the [atmospheres](lights-atmospheres) you chose for the overview: a tap recalls a scene or starts an atmosphere; a tap on the running atmosphere stops it.
- Lights not in any room are listed below the rooms.
- **Add device** guides you through [pairing bulbs and remotes](lights-add).
- The menu leads to [groups](lights-groups), to the palettes for [atmospheres](lights-atmospheres) and to [lights that follow the music](lights-music).

## Getting started
- [Add](lights-add) your bulbs, and give each a clear name (“Sofa”, “Shelf”).
- Create a [room](lights-rooms) for each real room and choose its lights.
- Add a [remote](lights-remotes) and put it in the room.
- Set the lights as you like and save the result as a scene.

Everything you set up (rooms, groups, scenes, remotes) is stored on the player, so all paired devices see it. Adding, renaming and removing devices and editing rooms needs the **administrator** [role](pairing); switching lights and recalling scenes works on every paired device.

If the message “The Zigbee network is not reachable” appears, the stick is not plugged in or was moved to another port (restart the player then), or, with Zigbee2MQTT, Mosquitto is not running; see the installation guide.

## Home-screen widget
Add the **prmp lights** widget to your home screen (long-press the home screen → Widgets → prmp) and choose its buttons, in the order you like (the arrows move them):
- **Lights, rooms and groups**: a tap switches them on or off; lit buttons are amber.
- **Scenes** of a room or group: a tap recalls the scene; the scene recalled last is amber. **Next scene** steps through the scenes, like a remote's arrows.
- **Atmospheres** of a room: a tap starts the [atmosphere](lights-atmospheres) (amber while it runs), another tap stops it.

To change the buttons, tap the widget's edge or, on most phones, long-press it and choose its settings; the cross removes a button. Buttons whose light, room or scene no longer exists on the player are dropped there, and renamed ones show their new names. The widget needs the player to be reachable, like the app. It shows the states as the player last reported them: at once for changes made in the app or with a remote, after a tap on the widget, when you unlock the phone, when the phone joins a network (coming home), and otherwise at least every half hour. Away from home it shows grey buttons, as it cannot reach the player.
