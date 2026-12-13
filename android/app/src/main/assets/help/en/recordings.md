# Recordings

The player can record live TV programmes onto its disk and play them back later. Recordings are stored as the channel sends them (an MPEG-TS file, no conversion), so recording needs very little computing power: about 1–2.5 MB per second of disk writes, roughly 4–9 GB per hour in HD.

## Setting it up
Recording is switched on in the player's configuration: **[recordings] path** names the folder for the recordings (for example on a USB SSD). **max_gb** limits the space all recordings may take, **keep_free_gb** the space left free on the disk; a recording that would go beyond either stops. **max_parallel** limits how many programmes are recorded at the same time, **start_early_minutes** and **end_late_minutes** add a few minutes before and after each programme.

## Recording
Open a channel's guide (the calendar button in [TV](tv)) and tap the red ring next to a programme; for a programme on air now, this records the rest. While a channel plays, [Now playing](now-playing) has a **Record the rest** button for the programme on air (without a guide: **Record now**, for an hour). The player records at the planned time by itself, also while this device is off and while you watch something else, even the same channel.

The button shows what is planned: a red ring means not recorded; a filled red dot means the recording is planned, and the dot pulses while it records (the guide also says “Recording planned” or “Recording now” under the programme). Tap a planned recording to cancel it; tap a running one to end it (after asking; what was recorded is kept).

## Managing recordings
The **Recordings** button at the top of the TV tab lists the planned, running and finished recordings with the space they take:
- Tap a recording to play it on the TV; it continues where you stopped. The arrow plays it from the start. A running recording can be watched as far as it got.
- The stop button ends a running recording (what was recorded is kept) or cancels a planned one.
- The bin deletes a recording and its file.
- The magnifier at the top filters the list by title or channel.

Next to each file the player keeps a small note (*file*.json) with the channel, title and times, so recordings are found again after reinstalling the player.

## When a recording fails
If a channel's stream breaks off, the player opens it again while the programme lasts; the recording then says that it had gaps. A recording that got nothing usable is listed as failed with the reason, and nothing is kept on the disk. (Up to version 0.6.12 internet channels, HLS, were stored as a tiny file that could not be played; these are cleaned up by themselves after the update.) Internet channels are copied by ffmpeg if it is installed on the player, with all audio tracks; otherwise by mpv, with the audio track it would play.
