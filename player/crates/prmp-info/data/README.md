# Data of the information pages

| File | What | From | Licence |
|---|---|---|---|
| `Inter-*.ttf` | The font, reduced to Latin letters, figures and a few signs | [Inter](https://github.com/rsms/inter) 4.1 | SIL Open Font License 1.1 (`Inter-LICENSE.txt`) |
| `RobotoCondensed-*.ttf` | The narrow font of the illustrated TV guide on the TV, reduced in the same way; made from the variable font in the app | [Roboto Condensed](https://github.com/googlefonts/roboto-classic) | SIL Open Font License 1.1 (`RobotoCondensed-LICENSE.txt`) |
| `map.bin`: land, lakes, rivers, borders | Outlines at 1:10 million, simplified | [Natural Earth](https://www.naturalearthdata.com/) | Public domain |
| `map.bin`: towns | Names, places and size of towns | [GeoNames](https://www.geonames.org/), by way of the geonamescache package | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `map.bin`: motorways | One line per motorway, simplified to 50 m | [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, by way of [Overture Maps](https://overturemaps.org/) 2026-12-16.0 | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) |

`map.bin` covers Germany and its neighbours as far as the weather radar
reaches. `make_map.py` makes it; its first lines describe the input, and
`src/map.rs` reads the format. Some stretches come without their
motorway's number; `make_map.py` has a list of them (`STRETCHES`), to be
looked through when the map is made anew. The motorways in it are a database derived
from OpenStreetMap: whoever passes on a changed version of them has to
offer it under the ODbL as well. The pages that show a map name the
sources.

The font files were made with fontTools:

```sh
pyftsubset Inter-Regular.ttf --unicodes="U+0020-007E,U+00A0-017F,U+0218-021B,U+1E9E,U+2010-2015,U+2018-201E,U+2020,U+2022,U+2026,U+2030,U+2032,U+2033,U+2039,U+203A,U+2044,U+20AC,U+2070-2079,U+2080-2089,U+2190-2199,U+2212,U+2215,U+2248,U+2264,U+2265,U+25B2,U+25BC,U+25B6,U+25C0,U+25CF,U+2713" --layout-features='kern,tnum,mark,mkmk,ccmp' --no-hinting --desubroutinize
```

```sh
fonttools varLib.instancer roboto_condensed.ttf wght=400 -o RobotoCondensed-Regular.ttf   # 500, 700, 800
pyftsubset RobotoCondensed-Regular.ttf --unicodes="U+0020-007E,U+00A0-017F,U+0218-021B,U+1E9E,U+2010-2015,U+2018-201E,U+2022,U+2026,U+2030,U+2032,U+2033,U+2039,U+203A,U+20AC,U+2212" --layout-features='kern,ccmp' --no-hinting --desubroutinize
```
