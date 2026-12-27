# Recordings

The player can record live TV programmes onto its disk and play them back later. Recordings are stored as the channel sends them, as an MPEG-TS file without conversion. So recording needs very little computing power: about 1–2.5 MB per second of disk writes, roughly 4–9 GB per hour in HD.

## Setting it up
Recording is switched on in the **[recordings]** section of the player's configuration:
- **enabled** switches recording on (*true*).
- **path** names the folder for the recordings (for example on a USB SSD).
- **max_gb** limits the space all recordings may take, and **keep_free_gb** the space left free on the disk. A recording that would go beyond either limit stops.
- **max_parallel** limits how many programmes are recorded at the same time.
- **start_early_minutes** and **end_late_minutes** add a few minutes before and after each programme.

## Recording
Open a channel's guide (the calendar button in the [Live TV](tv) tab's channel list) and tap the red ring next to a programme. In the illustrated TV guide, tap the programme first. For a programme on air now, this records the rest. While a channel plays, [Now playing](now-playing) has a **Record the rest** button for the programme on air (without a guide: **Record now**, for an hour). The player records at the planned time by itself, also while this device is off and while you watch something else, even the same channel.

The button shows what is planned:
- A red ring: not recorded.
- A filled red dot: the recording is planned. The dot pulses while it records. The guide also says **Recording planned** or **Recording now** under the programme.
- Tap a planned recording to cancel it; **Undo** brings it back. Tap a running one to end it (after asking); what was recorded is kept.

With the remote control, recordings can be planned on the TV as well. In both TV guides there (see [Live TV](tv)), the **red** key records the chosen programme, and the details of a programme have a button for it. The same key or button cancels a planned recording. To end a running one, press it twice. If a recording cannot start, the TV says why. Recordings are played from the app.

## Managing recordings
The **Recordings** button at the top of the Live TV tab lists the recordings and the space they take: first the running and planned ones in the order they come, then the finished ones, the latest first.
- Tap a recording to play it on the TV. It continues where you stopped. A running recording can be watched as far as it got.
- The **⋮** menu next to it, or a long press on it, offers the rest: **From the start** plays it from its beginning, and **Info** shows what the TV guide says about the programme.
- **Cancel the recording** cancels a planned one; **Undo** brings it back. **End the recording** ends a running one, after asking; what was recorded is kept.
- **Delete** deletes a recording and its file, after asking.
- The magnifying glass at the top finds recordings by title or channel.

Next to each file the player keeps a small note (FILE.json) with the channel, title and times. So recordings are found again after reinstalling the player.

## When a recording fails
If a channel's stream breaks off, the player opens it again while the programme lasts. The recording then says that it had gaps. A recording that got nothing usable is listed as failed, with the reason, and nothing is kept on the disk.

Internet channels (HLS) are copied by ffmpeg if it is installed on the player, with all audio tracks; otherwise by mpv, with the audio track it would play.
