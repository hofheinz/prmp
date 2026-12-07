# Series on disc

A DVD or Blu-ray of a TV series usually holds several episodes, each as its own title, often with a title that plays them all and a few extras. prmp finds the episodes and lets you choose them one by one.

## What the player needs
An .nfo file next to the image, with **show** instead of **movie** and the season and disc:

**<show> <title>…</title> <season>2</season> <disc>3</disc> <uniqueid type="imdb">tt0112178</uniqueid> </show>**

Without season and disc in the .nfo file, a name such as **Series-S2D3.iso** works too. All discs of a series appear as one entry in [Films and series](videos); open it to see the seasons and discs.

## Episodes
- The disc's page lists its episodes. Tap one to play it; it continues where you stopped it. Its menu plays it from the start or marks it as not watched.
- **Play** (or **Continue**) starts the first episode not yet watched; the following episodes of the disc play one after the other.
- **Other titles** holds the title with all episodes in one and the extras.

## Numbering
Episode numbers are counted over the discs of a season: disc 3 starts after the episodes of discs 1 and 2. If an earlier disc is not in the library, the numbers assume it holds as many episodes as this one. If they are wrong (for example because a disc holds a double episode as two titles), choose **Number the episodes…** and enter the number of the first episode on the disc.

## Episode titles and summaries
**Look up details and episodes** fetches the series from Wikidata and Wikipedia and the titles and summaries of the episodes from TVmaze, using the IMDb ID in the .nfo file. This device makes the requests; the player stores the results for all discs of the series. TVmaze texts are in English.

Blu-rays: the titles are known once the disc has been opened; the player does this when you open the disc's page, which can take a few seconds.
