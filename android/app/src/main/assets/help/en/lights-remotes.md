# Remotes

A remote in a [room](lights-rooms) controls the room's lights through the player. prmp hears its buttons and switches, dims and changes scenes for the room. Nothing has to be paired with each light.

- Choose the room on the remote's page. The player then connects the remote to itself (a Zigbee binding to the player's stick).
- Battery remotes sleep most of the time. If connecting fails, press any button on the remote to wake it and tap **Bind again** right away. A button press also retries by itself.
- **Test**: press a button; the page shows which button arrived.

## IKEA remotes
- **On/Off** (or the round button, which toggles) switches the room's lights.
- **Dim up/down**: a press steps the brightness; holding it dims until you let go.
- The **arrow buttons** step through the room's scenes, forwards and backwards.
- During a [wake-up light](lights-routines), **On** brings the lights to where the routine ends at once. Any other button stops the routine and does what it always does.

Everything goes through the player, so the player must be running. IKEA remotes keep only one binding. Before version 0.6.10 the player bound them to the room's group, which often failed. Remotes set up that way are moved to the player at their next button press.

Remotes from other makers work the same way if they send the standard on/off and dimming commands.
