# Information pages

Pages for the TV with the weather, football results, fuel prices and motorway closures. You put them together in the app; a button on the remote or in [Now playing](now-playing) shows one on the TV and takes it off again. What is playing goes on: the page lies over a film or channel, and without one (music, radio, nothing at all) it fills the screen. Over a [web page](web) it cannot be shown.

## Setting pages up
[Settings](settings) → TV & video → **Set up pages** opens the setup; so does the pencil above the pages in the app. Only administrator devices have it; the pages are stored on the player.
- **+** at the top adds a page: there can be four, each with up to four parts. **+** beside a page's name puts the weather, football, fuel prices or motorways on it.
- Tap a part to change it. Drag it by its handle to put the parts in order, or use its menu (⋮), which also removes it.
- The menu (⋮) beside a page's name renames, moves or deletes the page. A key that shows it goes on doing so when the page moves.
- The eye at the top shows the pages in the app.
- A page with a single part shows it in full at once. With several, the first one gets the most room.
- **Key on the remote** chooses the key that shows this page, so each page can have its own, for example the app keys of a Bluetooth remote. The same is possible in Settings → TV & video → **Remote control keys**.
- **Close by itself** takes a page off the TV some minutes after the last key press. Choose *Never* to leave it there, for example for a match.

## On the TV
- The key that showed the page closes it. **Back** closes it as well.
- The **arrow keys** choose a part, **OK** shows it in full.
- In a full view, **left** and **right** go through its views, for example from the overview to the next days and the rain radar. **Up** and **down** turn a long list, or make the radar's map larger and smaller. **Back** returns to the page.
- **CH+** and **CH−** turn to the next page, if there are several.
- The volume keys, play and pause work as always. Any other key closes the page and does what it usually does.

Starting a film, a channel or a web page closes the page too.

## In the app
A long press on the button in Now playing shows the pages in the app. On devices that cannot set them up, so does Settings → TV & video → **View in the app**. Tap a part to see it in full, and use two fingers to enlarge the picture. The TV button puts the page on the TV. As long as it is there, both show the same.

## Weather
- The **overview** has the weather now, a graph for the next hours and the next days. The line is the temperature, coloured from cold to warm. The bars are rain, or snow in white. Darker stripes are the nights. The small blue percentages are the chance of rain.
- The **line about rain** under the weather now says when it will rain in the next two hours and for how long, for example “Rain from 16:10 to 16:45” or “Rain until 16:45, then dry”. The rain counts as over once it stays dry for at least 30 minutes; shorter breaks are included. If it goes on beyond the two hours of the radar, the end comes from the hourly forecast: “Rain until about 19:00”. This line needs the radar, so places without it do not have the line.
- **The next days** shows the whole forecast as one graph, with the highest and lowest temperature, rain, hours of sunshine and the strongest gusts of each day.
- The **rain radar** moves from the last hour to two hours ahead. It covers Germany and its surroundings; elsewhere this view is missing.
- **Warnings** of the German Weather Service appear at the top while there are any. They exist for places in Germany.

## Football
Choose up to eight leagues, from the Bundesliga to the Regionalliga divisions. The page shows the current matchday; matches under way have a red result. In full, a league has its scorers and the table.

With **Favourite teams** you choose up to 20 teams from these leagues. Their matches come first, so they are there even if the page has no room for the whole matchday, and they are marked. **Highlight favourite teams in the table** marks them there too; it can be switched off.

The results come from OpenLigaDB, a database that volunteers keep. In the Bundesliga, goals usually appear within a few minutes. In smaller leagues they may come only after the match, or a league may be missing for a season. So this is no replacement for a live ticker.

The Regionalliga divisions West and Südwest are not in that database at the moment. The player reads them from [teletext](teletext): WDR Text and SWR Text. Names are partly abbreviated there, and what appears during a match depends on the broadcaster.

## Fuel prices
The filling stations around a place, cheapest first, as they report their prices to the German market transparency unit. The lowest prices are green. A station that is closed now is grey on the map.

The prices come through Tankerkönig, which needs a free key: **Set up pages** → **Key for fuel prices** → **Request a key** opens its website. Enter the key there in the app. It is stored on the player and never shown again.

## Motorways
Closures, roadworks and traffic reports of the Autobahn GmbH around a place, on a map and as a list. Closures come first, then what is nearest. It covers motorways in Germany, not other roads.

## Where the data comes from
The player fetches the data, and only while a page is on the TV or open in the app. The providers see the player's internet address and what a page asks for: places to about 100 m, leagues and motorways.
- Weather forecast: [Open-Meteo](https://open-meteo.com/) (CC BY 4.0); in Germany the Deutscher Wetterdienst if Open-Meteo gives no answer
- Radar and warnings: Deutscher Wetterdienst, through [Bright Sky](https://brightsky.dev/)
- Football: [OpenLigaDB](https://www.openligadb.de/) (ODbL), for two Regionalliga divisions WDR Text and SWR Text
- Fuel prices: [Tankerkönig](https://creativecommons.tankerkoenig.de/) (CC BY 4.0), from the MTS-K
- Motorways: [Autobahn GmbH des Bundes](https://www.autobahn.de/)
- Maps: Natural Earth, GeoNames (CC BY 4.0) and © OpenStreetMap contributors (ODbL)
