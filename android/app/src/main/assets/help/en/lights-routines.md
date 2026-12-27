# Routines

A routine changes the lights of one or more rooms at a set time, on the days you choose, or only when you start it. Routines run on the player, so they work while your phone is off or away.

## Kinds
- **Wake-up light**: the lights come on very dimly and warm and grow slowly brighter, like a sunrise. At the set time they reach the brightness and white you chose. With a fade of 20 minutes and 07:00, they start at 06:40.
- **Go to sleep**: from the set time, the lights that are on dim slowly and then go off. Lights that are off stay off.
- **Scene**: recalls a scene of one room.
- **Atmosphere**: starts an [atmosphere](lights-atmospheres) in the rooms.
- **Switch off**: switches the rooms off.

## Making one
The Lights tab's menu leads to **Routines**. **+** asks for the kind and fills in sensible values, which you can change. **Save** at the top keeps the routine. If you leave with changes that are not saved, the app asks.
- **Name** and **rooms** (a scene belongs to one room).
- For a wake-up light: how long the fade takes (up to 2 hours), the brightness and white at the end, and the brightness at the start. Most lights are very dim at 1. If yours are still dark at the start, or jump when they come on, raise the start brightness a little.
- **When**: on weekdays (tick the days), **once** on a date, or **only by hand**.
- **Only if the lights are off**: if a light in the rooms is on at that time, the routine does not run that day. This is on for a wake-up light, so it does not take over when you are already up.
- **Switch off afterwards**: the rooms go off a while after the routine ends (5 minutes to 4 hours), unless you change the lights before. Handy for a wake-up light on a day you are away.

## Starting by hand
Every routine can be started at any time: **Start now** in the editor or in the routine's menu, or a button on the [widget](lights) (a tap starts it, another ends it). A routine **only by hand** runs only this way. Started by hand, a fade begins now and takes its full length, and the routine runs even if the lights are on.

**Try it** shows the routine in a short form: a fade takes 30 seconds, a scene, atmosphere or switching off lasts 10 seconds. Afterwards the lights go back to how they were.

In the editor, both save your changes first; the buttons then say **Save and try** and **Save and start now**.

## While a routine runs
The room's page and the list of routines show it, with how far it has come and **End**. Ending it leaves the lights as they are (a try puts them back).

You are always in charge: changing the lights of its rooms ends a routine. This covers the app, the widget, a scene, an atmosphere and a [remote](lights-remotes). During a wake-up light, the remote's **On** button brings the lights to the end at once; **Off** switches them off and ends the routine. Starting a wake-up light or going to sleep ends an atmosphere in its rooms. While a room's lights follow the music, the routine waits for them.

## Skipping and switching off
- **Skip next run** in a routine's menu leaves out the next run only (for a holiday). The list shows the skipped run and the one after it. **Run next time after all** undoes it.
- The switch next to a routine turns it off and on. A routine **once** turns itself off after it has run.

## Good to know
- Times are the player's local time, with summer and winter time. The fade of a wake-up light on the night the clocks change still ends at the set time.
- If the player was off or restarting at the time, the routine is not made up later. A fade that was under way when the player restarted goes on.
- The player needs the right time. If its clock is not set from the network, the app shows a warning.
- On the player, **prmpctl lights routines** lists the routines with their next run, and **prmpctl lights routines start|try|stop|skip NAME** does the same as the app.
- Lights that are only dimmable fade in brightness; lights with white or colour also change from warm to the white you chose. Before a wake-up light switches a light on, it sets the colour first, so most lights do not flash in their last colour.
