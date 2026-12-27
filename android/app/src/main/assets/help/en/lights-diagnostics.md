# Test and diagnostics

Open it from [Music lights](lights-music) → **Test and diagnostics**. The tests use the lights chosen for the music, and playback pauses while they run.

## Timing (sync test)
For a minute, the speakers click once a second and the lights flash with each click. Move the **Send early** slider while it runs until flash and click come together. If the flash comes after the click, increase the value; if it comes before, decrease it. The new value applies from the next flash and is kept for the music.

## Keeping up (rate test)
Steps of 1, 2, 4 and 8 changes per second, each marked by a click. Every change is sent the way music changes are (see below), and the radio must confirm it. After each step the light is asked for its brightness, which must be the last one sent. If a light misses changes or stops acknowledging them at some rate, effects that change more often than that cannot work well on it. The test flickers quickly: do not run it if flashing light bothers anyone present.

## Music analysis
While music plays with the lights on, this part shows what the *Beat* effect finds in the music: onsets (notes and drum hits), the tempo and how certain it is, and how many pulses resulted.
- Beats are predicted from the tempo only when it is at least 30 % certain. Otherwise strong onsets pulse.
- Commands dropped as late or as too many point to a **Send early** value that is too large, or to too many lights.
- **Pacing** shows changes dropped because a light was still busy with the previous one, how often its gap was widened for that, and the widest gap now. A gap that stays near 2 s means that the network cannot keep up with this effect. Then choose *Mood*.

## Zigbee
With prmp's own Zigbee stick, this part shows how many frames were sent and acknowledged, how long acknowledgements took, failures by cause, each device's link quality, and the recent problems. **Report Zigbee problems** shows each problem as a message as it happens, for 30 minutes at most.

Frequent “not acknowledged” or “no radio answer” failures mean that the light is hard to reach. Move the stick away from the player on a USB extension cable, or add a mains-powered Zigbee device in between. “Radio channel busy” means interference (Wi-Fi on the same frequencies).

Changes that follow the music are sent at once and only once, confirmed only by the radio. A change that does not get through is not repeated a second later, when it would be out of time. Changes for a light that is still busy with the previous one wait and are merged into one (“merged with the next one”). Switching and dimming from the app are acknowledged by the light itself and repeated if need be.

What to expect: many lights (IKEA Trådfri among them) handle a few changes per second, with an occasional one missed. That suits colour and brightness that change with the music, less so a flash on every beat of a fast song. If things go well for a while and then lag and drop, the network is overloaded, often by group broadcasts (which prmp no longer uses for the music). The *Mood* effect sends only a few changes a minute. More mains-powered lights make the network more robust, because each passes on frames, but they do not make a single light faster.

On the player, **prmpctl lights diagnostics** and **prmpctl lights test sync|rate|stop** show the same.
