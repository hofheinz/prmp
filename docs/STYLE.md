# Style of prmp's texts

For everything a user reads: the app's help pages
(`android/app/src/main/assets/help/{en,de}`), its strings
(`res/values{,-de}/strings.xml`), the player's messages and the docs.

Audience: people at home using a remote-control app for their media player; some
technical knowledge for setup (config file, shell), none needed for daily use.

## Both languages
- Calm, plain, precise. Say what happens and what to do; no marketing, no jokes,
  no exclamation marks, no filler ("simply", "just", "easily", "of course").
- Short sentences. One idea per sentence. Break long chains joined by ";", ":" and
  parentheses into separate sentences or a list. Parentheses only for short asides.
- Present tense, active voice. Address the reader directly (en "you", de "du").
- UI labels are written exactly as they appear in the app (same language), in
  **bold**. Settings values (the choices in a setting) in *italics*. Config keys
  as they are written in the file, `[section] key = value`: in **bold** in the
  help (it has no code style), in code style in the docs.
- Name things consistently (see the glossary): one term per concept per language.
- Numbers with units: "10 s", "1 min", "5 minutes" in running text is fine; be
  consistent within a page. Percent with a space: "125 %" (de) / "125 %" (en, as
  the app shows it).
- Counts in the app: a number with a word that follows it ("3 tracks", "1
  entry skipped") is a `<plurals>` resource, so every language picks its own
  form. A text with several counts is put together from one plural per count
  (`plural()` in `ui/Format.kt`). Labels and units ("Season 3", "40 ms",
  "128 kbit/s") stay plain texts.
- Links: [Page title](page) using the target page's title (or a natural phrase).

## English
- British spelling: favourite, colour, licence (noun), programme (TV), behaviour,
  centre, recognise, analyse.
- Sentence case for headings and labels ("Now playing", "Smart shuffle").
- "the player" = the Raspberry Pi running prmp (not "prmpd", except in setup/shell
  contexts); "this device" = the phone or tablet the app runs on; "the TV";
  "the soundbar".

## German
- "du" (lowercase), neutral register: friendly but not chatty. No colloquialisms
  ("geht so oder so nicht", "klappt", "mal", "einfach", "halt", "eh").
- Avoid needless anglicisms where an established German word exists (but keep
  established terms: Playlist, Stream, Touchpad, Zoom, HDMI, App, Online-Videos).
- Nominal style only where it reads naturally; prefer verbs ("Tippe auf …" rather
  than "Das Antippen von …").
- Typography: „…“ quotes, "z. B.", "d. h." with thin/normal space, "–" for ranges
  only in numbers; no space before "." or ",".
- Consistent forms: "Fernseher" (device), "Fernsehen" (live TV), "Sender",
  "Sendung", "TV-Programm" / "Programm" (guide) — as in the glossary.

## Glossary (decided; one term per concept)
| Concept | English | German |
|---|---|---|
| The screen with the current playback | Now playing | Läuft gerade (never "Wiedergabe" as the screen's name) |
| Live TV feature and its tab | Live TV (tab label "Live TV"; "the Live TV tab") | Fernsehen (tab label "Fernsehen") |
| The TV set | the TV | der Fernseher |
| Programme listings | TV guide (never "programme guide") | TV-Programm (short "Programm" only where the context is unambiguous, e.g. inside the TV guide itself) |
| A broadcast | programme | Sendung |
| Films tab / a film / generic | Films / film / video | Filme / Film / Video |
| Disc image file | disc image | Abbild (Disc-Abbild); not "Disc-Image" |
| Pages with weather, football and the like on the TV | Information page(s); what is on one: a part | Infoseite(n); was darauf steht: ein Teil |
| Web feature | page, web page (never "bookmark" in UI/help) | Seite, Webseite (not "Lesezeichen") |
| Individual Zigbee lamp | light (use "bulb" only in the pairing steps of adding one) | Lampe |
| Lights tab | Lights tab | Reiter Licht |
| Lights following music (screen and setting) | Music lights | Licht zur Musik |
| The phone/tablet running the app | this device | dieses Gerät; when it must be a phone: Smartphone (not "Handy", not "Telefon") |
| UI parts (German only) | – | Reiter (tab), Schaltfläche (on-screen button), Taste (physical key on a remote/keyboard), Ansicht (a screen of the app) |
| Paused state | Paused | Pausiert (not "Angehalten") |
| Setting for HDMI output modes of videos | Display mode (values *Auto* or a fixed mode) | Anzeigemodus |
| The Raspberry Pi with prmp | the player (say "the Pi" only where the Pi hardware matters, e.g. hardware decoding) | der Player |
| Play/pause | Play/pause | Abspielen/Pause |
| Add to favourites | Add to favourites | Zu den Favoriten hinzufügen |
| TV remote (HDMI-CEC) vs Zigbee remote | TV remote / remote | TV-Fernbedienung / Fernbedienung |

## The Settings screen
Four tabs; each setting is on the tab for what it is about, and every setting
stands under a heading:
- **App** / **App** (this device only): **Appearance**, **Screens** /
  **Ansichten** (the Now playing layout, tiles or lists, the queue beside other
  screens), **Behaviour** / **Bedienung** (taps, long presses, swipes, volume
  keys), **About**.
- **Music & sound** / **Musik & Klang**: **Sound** (5.1 surround, **Music
  lights**, loudness normalisation; stored on the player), **Smart shuffle**,
  **Lyrics and MusicBrainz** (both for this device).
- **TV & video** / **TV & Video** (stored on the player; left out if the player
  has none of it): **Video** (subtitles, **Display mode**, black bars, autoplay
  of online playlists), **TV and remote control** (**Remote control keys** /
  **Tasten der Fernbedienung** with a screen of their own, the volume on the
  TV, **When the TV switches off …**, **When the TV comes back on**),
  **Information pages**, **TV guide**.
- **Player** / **Player**: **Players**, **Library** (counts and **Rescan**, fetch
  all missing details, export metadata files), **Paired devices**.
Help and docs name settings by their tab, without the heading ("Settings → TV &
video → **TV guide**"). Where the settings live is said once: at the top of a tab
if it is the same for all of it, else in a note under the heading ("Stored on the
player, for all devices", "For this device only"). Item texts do not repeat this.
