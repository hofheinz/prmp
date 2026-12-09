# Lights that follow the music

While music plays, chosen bulbs take on the colours of the album cover. When the music stops, or a [video](videos) starts, the lights return to how they were.

## Effects
- **Cover colours**: calm, the colours of the cover, changing gently with each track.
- **Mood**: slow; every few seconds the lights drift to the cover colours, tinted warmer when the music has more bass and cooler with more treble, and brighter in loud passages. A big change in the music (a loud chorus) comes through within a couple of seconds. It needs only a few commands a minute, so it suits any Zigbee network: the best choice if the other effects stutter.
- **Breathing**: the cover colours, brighter when the music is louder.
- **Beat**: a pulse on every other beat (up on one, fading down over the next) and new colours every few bars. At most 2.5 flashes a second; avoid it if flashing light bothers anyone present.

**Intensity** sets how strong the effect is.

## Which lights
Choose a [room](lights-rooms): all its lights then follow the music. Or choose single bulbs.

Changes that follow the music go to each bulb on its own, never to a group: a group command is a broadcast through the whole Zigbee network, and the network can only take about one broadcast a second; more fill it up within seconds and then delay everything. Each bulb also gets its changes no faster than it takes them: if it is still busy with one, the next ones are spaced out more.

## Timing
Bulbs react 100–200 ms after a command, and the soundbar delays the sound too. If the pulses come late, increase **Send early**; if they come early, decrease it.

To tune it with clicks, use [test and diagnostics](lights-diagnostics).
