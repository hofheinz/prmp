# Recordings

The player can record live TV programmes onto its disk and play them back later. Recordings are stored as the channel sends them (an MPEG-TS file, no conversion), so recording needs very little computing power: about 1–2.5 MB per second of disk writes, roughly 4–9 GB per hour in HD.

## Setting it up
Recording is switched on in the player's configuration: **[recordings] path** names the folder for the recordings (for example on a USB SSD). **max_gb** limits the space all recordings may take, **keep_free_gb** the space left free on the disk; a recording that would go beyond either stops. **max_parallel** limits how many programmes are recorded at the same time, **start_early_minutes** and **end_late_minutes** add a few minutes before and after each programme.

## Recording
Open a channel's guide (the calendar button in [Live TV](tv)), tap a programme and choose **Record**; for a programme on air now, **Record the rest**. The player records at the planned time by itself, also while this device is off and while you watch something else, even the same channel.

## Managing recordings
The **Recordings** button at the top of Live TV lists the planned, running and finished recordings with the space they take:
- Tap a recording to play it on the TV; it continues where you stopped. The arrow plays it from the start. A running recording can be watched as far as it got.
- The stop button ends a running recording (what was recorded is kept) or cancels a planned one.
- The bin deletes a recording and its file.

Next to each file the player keeps a small note (*file*.json) with the channel, title and times, so recordings are found again after reinstalling the player.
