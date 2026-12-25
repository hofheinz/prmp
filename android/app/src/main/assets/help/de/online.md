# Online-Videos

Im Reiter Online-Videos spielt der Player Videos von YouTube und vielen anderen Seiten auf dem Fernseher ab. Dazu nutzt er die Programme mpv und yt-dlp. Die Videos laufen wie deine eigenen Filme: Die Ansicht [Läuft gerade](now-playing) steuert sie, mit denselben Einstellungen für Bild und Ton.

**Hinweis:** Für Online-Videos verbindet sich der Player selbst mit dem Internet: für die Suche, für die Videoseiten und für die Videos selbst. Deshalb ist die Funktion ausgeschaltet, bis sie in der Konfiguration des Players eingeschaltet wird (**[online_video] enabled = true**). Außerdem muss yt-dlp auf dem Player installiert sein.

## Suchen
Tippe in das Suchfeld und drücke die Suchtaste der Tastatur. Die Ergebnisse zeigen Vorschaubild, Titel, Kanal und Länge. Tippe auf ein Video, um es abzuspielen. Über das Menü neben einem Video oder durch langes Drücken fügst du es zu den Favoriten oder zu einer Playlist hinzu.

## Mediatheken
Unter dem Suchfeld durchsucht **Mediatheken** die Sendungen der öffentlich-rechtlichen Sender: ARD mit den dritten Programmen, ZDF, arte, 3sat, KiKA, phoenix, ORF, SRF und weitere. Der Player fragt dazu den Index von MediathekViewWeb (mediathekviewweb.de), der auflistet, was die Sender anbieten, die neuesten Sendungen zuerst. Die Sendungen laufen dann direkt von den Sendern, ohne yt-dlp, oft in 1080p. Die Ergebnisse zeigen den Sender, die Sendereihe (etwa Tatort), den Tag der Ausstrahlung und die Länge. **Über diese Sendung** im Menü einer Sendung zeigt ihre Beschreibung.

Wörter werden in Titeln und Themen gesucht. Einige Zeichen grenzen die Suche ein:
- **!ard**, **!zdf**, **!arte**: nur ein Sender.
- **#tatort**: das Thema (die Sendereihe).
- **+wort**: der Titel; ***wort**: die Beschreibung.
- **>60**: länger als 60 Minuten; **<30**: kürzer als 30.

So zeigt **#tatort !ard >80** die neuesten Tatort-Folgen der ARD. Fassungen mit Audiodeskription oder Gebärdensprache bleiben weg, außer du suchst nach ihnen (**audiodeskription**, **gebärdensprache**). Manche Sendungen sind nur in Deutschland (oder Österreich, der Schweiz) abrufbar. Die Suche lässt sich auf dem Player ausschalten (**[online_video] mediathek = false**).

## YouTube-Playlists
Wechsle unter dem Suchfeld von **Videos** zu **Playlists**, um nach Playlists zu suchen, die Kanäle auf YouTube veröffentlichen. Die Playlists eines Kanals findest du, wenn du seinen Namen in die Suche eingibst. Tippe auf eine Playlist, um alle ihre Videos abzuspielen.

**Als Playlist speichern** im Menü einer Playlist behält sie als eine deiner Playlists. Der Player holt dazu die Videos und speichert sie unter dem Namen des Originals (höchstens 500 Videos). Eine so gespeicherte Playlist zeigt „von youtube.com“. Ihr Menü oben bietet **Von der Online-Playlist aktualisieren**: Der Player holt die Playlist erneut, und ihre aktuellen Videos ersetzen die Einträge. Deine Änderungen an der Reihenfolge gehen dabei verloren. Der Name bleibt erhalten.

## Eine Adresse abspielen
Die Link-Schaltfläche oben (**Adresse abspielen**) spielt eine Adresse (https://…) ab, z. B. eine aus dem Browser kopierte. Der Player sieht zuerst nach, ob es ein einzelnes Video oder eine Playlist ist, und zeigt das an. Eine Playlist kannst du ganz abspielen oder als eigene Playlist speichern, wie mit **Als Playlist speichern** oben.

Du kannst ein Video auch aus der YouTube-App oder einem Browser an diese App teilen. Dann öffnet sich der Reiter Online-Videos mit der Adresse.

## Livestreams
Bei einem laufenden Livestream steht **Live** anstelle der Länge. Er beginnt beim aktuellen Moment. Mit den Tasten für 10 Sekunden zurück und vor springst du in dem, was der Player seit dem Einschalten behalten hat.

Nach einer Pause läuft der Stream dort weiter, wo du ihn angehalten hast, also etwas zeitversetzt. Nach einer langen Pause, wenn der Player nicht alles behalten konnte, beginnt er wieder live. Nach dem Ende einer Übertragung braucht YouTube einige Stunden für die Aufzeichnung. Bis dahin zeigt der Player sie so, wie YouTube sie noch anbietet.

## Favoriten, Playlists und Verlauf
- **Favoriten** behält Videos und Online-Playlists, die du wiederfinden willst.
- **Playlists** sind deine eigenen Listen von Videos, auf dem Player gespeichert. Tippe auf eine Playlist, um sie zu öffnen. Dort kannst du **Alle abspielen** oder ab einem Video abspielen. Die Reihenfolge änderst du, indem du die Griffe ziehst. Über das Menü oben benennst du die Playlist um oder löschst sie.
- **Verlauf** zeigt, was zuletzt lief, das Neueste zuerst. Lange Videos laufen dort weiter, wo du aufgehört hast. Das Menü bietet an, sie von vorn abzuspielen.
- In diesen drei Reitern filtert die Lupe oben die Liste: Videos nach Titel und Kanal, Playlists nach Name. Tippst du in einer gefilterten Liste auf ein Video, laufen danach die gezeigten Videos weiter.

Während eine Liste läuft, springen **Nächstes Video** und **Vorheriges Video** in [Läuft gerade](now-playing) zum nächsten oder vorherigen Video. Nur eine **Playlist** (deine eigene oder eine von YouTube oder einer anderen Seite) geht am Ende eines Videos von selbst zum nächsten weiter; Suchergebnisse, Favoriten und der Verlauf halten nach jedem Video an. Soll auch eine Playlist anhalten, schalte **Automatisch weiter** in Läuft gerade oder unter Einstellungen → TV & Video aus.

## Wenn Videos nicht mehr laufen
Seiten wie YouTube ändern sich oft, und yt-dlp muss mithalten. Funktioniert das Suchen oder Abspielen plötzlich nicht mehr, **aktualisiere yt-dlp auf dem Player**: unter Alpine mit **apk upgrade yt-dlp** oder mit der neuesten Version vom yt-dlp-Projekt. Videos, für die man sich anmelden muss, Videos mit Altersbeschränkung und Videos mit Ländersperre laufen nicht.

Manchmal verlangt YouTube vom Player, sich anzumelden, um zu bestätigen, dass er **kein Bot** ist („Sign in to confirm you're not a bot“), meist wegen vieler Anfragen von einem Internetanschluss. Dann läuft kein YouTube-Video, und die App sagt das; der Player springt nicht durch die Liste. Das legt sich meist nach einigen Stunden. Wer den Player einrichtet, kann yt-dlp auch eine Cookie-Datei aus einem bei YouTube angemeldeten Browser geben (**cookies** im Abschnitt **[online_video]** der Konfiguration des Players; am besten von einem eigenen Google-Konto, da YouTube Konten sperren kann, die es für Downloader hält). Siehe auch [Fehlerbehebung](troubleshooting).
