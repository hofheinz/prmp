# Teletext

Many channels still send teletext: news, sport results, the TV guide and more, on numbered pages from 100 to 899. The player reads it for the channel playing and shows it on the TV and in this app.

## Where the pages come from
- **Broadcasters with teletext on the web** – Das Erste, WDR, NDR, SWR (Baden-Württemberg and Rheinland-Pfalz), SR and ORF 1, 2, III and Sport + – come from their websites, whether the channel plays from your provider or from the internet. These pages are there at once and cost hardly any data. The player recognises these channels by their names, or by the TV guide channel they are paired with (see [Live TV](tv)), so a channel named otherwise gets its teletext once you pair it.
- **Other channels from your provider** (for example a cable router that passes on TV channels) carry teletext in their broadcast. The player opens a second connection to the channel for it, which needs **ffmpeg** on the player. Pages arrive as they are broadcast, so the first ones take a few seconds and all of them up to half a minute. Some routers allow only a limited number of connections at a time; if teletext stays empty, that may be the reason. From a FRITZ!Box, the second connection carries only the teletext, a few kilobytes a second.
- **Internet streams** carry no teletext. Channels without a teletext website, such as ZDF and 3sat, which no longer offer theirs, then have none; the app says so.

Once you have opened it, the player receives a channel's teletext for as long as the channel plays, and then stops a few minutes after you last looked at it. Its log says where each channel's teletext comes from, in lines starting with "teletext for", and whether a channel's broadcast carries any.

## In the app
While a channel plays, the page button in the [Live TV](tv) tab and the **Teletext** button in [Now playing](now-playing) open teletext:
- Type a page number, or use the arrows next to it for the previous and next page. Tap a page number on the page to go there.
- Pages with several subpages (such as 1/3) have arrows for them as well.
- The four coloured buttons go where the page's coloured links point.
- The eye button reveals hidden text (for example quiz answers).
- The TV button shows the same page on the TV, and follows you as you turn pages here. Tap it again to take teletext off the TV.

## On the TV
While a channel plays, the **Text** key of the TV remote or one of the **colour keys** shows teletext on the TV (where the TV passes these keys on to the player). Then:
- The **number keys** choose a page. Its digits show at the top while you type.
- **Up** and **down**, or **CH+** and **CH−**, show the next and previous page. **Left** and **right** show the other subpages.
- The **colour keys** follow the coloured links at the bottom of the page.
- **OK** shows the page over the picture and back again. **Text** does the same, and closes teletext the second time.
- **Back** (or **Exit**) removes the last digit typed, or closes teletext. The key that opened it closes it too, unless it does something in teletext.
- Play and pause, record and volume work as usual and leave teletext open. Most other keys close it.

In [Settings](settings) → TV & video → **Remote control keys**, a key can also be set to *Teletext on the TV*, with a certain page if you like, for TVs that keep the Text key for themselves.

## Setting it up
Teletext is on as long as live TV is. In the player's configuration, **teletext = false** in the **[live_tv]** section switches it off.
