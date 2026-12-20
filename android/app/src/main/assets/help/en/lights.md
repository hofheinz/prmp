# Lights

prmp controls Zigbee lights, remotes and plugs through a Zigbee USB stick on the player (ConBee II or III, or an existing Zigbee2MQTT). Nothing is sent to the internet, and no gateway or manufacturer app is needed.

## The Lights tab
- Each **room** is a card. Tap the switch to turn the whole room on or off, the slider to dim it, and the card to open it with its lights and [scenes](lights-rooms).
- Below are the room's scenes and the [atmospheres](lights-atmospheres) you chose for this tab. A tap recalls a scene or starts an atmosphere; a tap on the running atmosphere stops it.
- Lights not in any room are listed below the rooms.
- **Add device** guides you through [adding bulbs and remotes](lights-add).
- The menu leads to [Groups](lights-groups), to **Atmospheres** (the palettes for [atmospheres](lights-atmospheres)), to [Routines](lights-routines) (such as a wake-up light) and to [Music lights](lights-music).

## Getting started
- [Add](lights-add) your bulbs, and give each a clear name (“Sofa”, “Shelf”).
- Create a [room](lights-rooms) for each real room and choose its lights.
- Add a [remote](lights-remotes) and put it in the room.
- Set the lights as you like and save the result as a scene.

Everything you set up (rooms, groups, scenes, remotes) is stored on the player, so all paired devices see it. Adding, renaming and removing devices and editing rooms needs the **Administrator** [role](pairing). Switching lights and recalling scenes works on every paired device.

If the message “The Zigbee network is not reachable” appears, the stick is not plugged in, or it was moved to another port (then restart the player). With Zigbee2MQTT, Mosquitto may not be running. See the installation guide.

## Home-screen widget
Add the **prmp lights** widget to your home screen (long-press the home screen → Widgets → prmp). Then choose its buttons, in the order you like (the arrows move them):
- **Lights, rooms and groups**: a tap switches them on or off. Lit buttons are amber.
- **Scenes** of a room or group: a tap recalls the scene. The scene recalled last is amber. **Next scene** steps through the scenes, like a remote's arrows.
- **Atmospheres** of a room: a tap starts the [atmosphere](lights-atmospheres) (amber while it runs), and another tap stops it.
- **Routines**: a tap starts the [routine](lights-routines) now (amber while it runs), and another tap stops it.

To change the buttons, tap the widget's edge or, on most phones, long-press it and choose its settings. The cross removes a button. Buttons whose light, room or scene no longer exists on the player are dropped, and renamed ones show their new names.

With several paired players, the widget keeps to the player that was operated when it was set up, also when the app later operates another one. The widget needs the player to be reachable, like the app. It shows the states as the player last reported them. It updates at once for changes made in the app or with a remote, after a tap on the widget, when you unlock the phone, when the phone joins a network (coming home), and otherwise at least every half hour. Away from home it shows grey buttons, because it cannot reach the player.
