# Music lights

Music lights let chosen lights follow the music: while music plays, they take on the colours of the album cover. When the music stops, or a [video](videos) starts, the lights return to how they were.

Open Music lights from the menu of the [Lights](lights) tab, or in [Settings](settings) → Music & sound. **Follow the music** switches it on.

## Effects
Choose an **Effect**:
- *Cover colours*: calm. The colours of the cover, changing gently with each track.
- *Mood*: slow. Every few seconds the lights drift to the cover colours, tinted warmer when the music has more bass and cooler with more treble, and brighter in loud passages. A big change in the music (a loud chorus) comes through within a couple of seconds. It needs only a few commands a minute, so it suits any Zigbee network. It is the best choice if the other effects stutter.
- *Breathing*: the cover colours, brighter when the music is louder.
- *Beat*: a pulse on every other beat (up on one, fading down over the next) and new colours every few bars. At most 2.5 flashes a second; avoid it if flashing light bothers anyone present.

**Intensity** sets how strong the effect is.

## Which lights
Choose a [room](lights-rooms): all its lights then follow the music. Or choose **Lights chosen one by one** and tick them; the lamp button next to a light makes it blink.

Changes that follow the music go to each light on its own, never to a group. With a **Zigbee group**, only the rare changes that are the same for all its lights go out as one message. A group command is a broadcast through the whole Zigbee network, and the network can only take about one broadcast a second. More broadcasts fill it up within seconds and then delay everything. Each light also gets its changes no faster than it takes them: if it is still busy with one, the next ones are spaced out more.

## Timing
Lights react 100–200 ms after a command, and the soundbar delays the sound too. If the pulses come late, increase **Send early**; if they come early, decrease it.

To tune it with clicks, use [Test and diagnostics](lights-diagnostics).
