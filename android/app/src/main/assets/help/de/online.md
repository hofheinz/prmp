# Online-Videos

Der Reiter Online-Videos. Der Player kann Videos von YouTube und vielen anderen Seiten auf dem Fernseher abspielen, mit Hilfe der Programme mpv und yt-dlp. Sie laufen wie deine eigenen Filme: Die Seite [Wiedergabe](now-playing) steuert sie, mit denselben Bild- und Toneinstellungen.

**Hinweis:** Für Online-Videos verbindet sich der Player selbst mit dem Internet (Suchen, Videoseiten und die Videos selbst). Deshalb ist die Funktion aus, bis sie in der Konfiguration des Players eingeschaltet wird (**[online_video] enabled = true**, mit yt-dlp auf dem Player installiert).

## Suchen
Tippe in das Suchfeld und drück die Suchtaste der Tastatur. Die Ergebnisse zeigen Bild, Titel, Kanal und Länge. Tippe auf ein Video, um es abzuspielen; die Videos darunter folgen nacheinander. Das Menü neben einem Video (oder langes Drücken) fügt es zu den Favoriten oder zu einer Playlist hinzu.

## YouTube-Playlists
Wechsle unter dem Suchfeld von **Videos** zu **Playlists**, um die Playlists zu suchen, die Kanäle auf YouTube veröffentlichen (mit dem Namen des Kanals in der Suche findest du seine Playlists). Tippe auf eine Playlist, um alle ihre Videos abzuspielen. Ihr Menü bietet **Als Playlist speichern**: Der Player holt die Videos und behält sie als eine deiner Playlists (benannt wie das Original; höchstens 500 Videos). Eine so gespeicherte Playlist zeigt „von youtube.com“ und hat im Menü oben **Von der Online-Playlist aktualisieren**: Der Player holt sie erneut, und ihre Videos, wie sie jetzt sind, ersetzen die Einträge (deine Änderungen an der Reihenfolge gehen dabei verloren; der Name bleibt).

## Eine Adresse abspielen
Der Link-Knopf oben spielt eine Adresse (https://…) ab, zum Beispiel eine aus dem Browser kopierte. Der Player sieht sie zuerst nach und zeigt, ob es ein einzelnes Video oder eine Playlist ist: Eine Playlist kannst du ganz abspielen oder als eigene Playlist speichern (wie mit **Als Playlist speichern** oben).

Du kannst ein Video auch aus der YouTube-App oder einem Browser an diese App **teilen**: Der Reiter Online-Videos öffnet sich mit der Adresse.

## Favoriten, Playlists und Verlauf
- **Favoriten** behält Videos (und Online-Playlists), die du wiederfinden willst.
- **Playlists** sind deine eigenen Listen von Videos, auf dem Player gespeichert. Tippe auf eine, um sie zu öffnen: alle abspielen, ab einem Video abspielen, die Reihenfolge mit den Griffen ziehend ändern, oder sie über das Menü oben umbenennen und löschen.
- **Verlauf** zeigt, was zuletzt lief (das Neueste zuerst). Lange Videos laufen dort weiter, wo du aufgehört hast; das Menü bietet an, sie von vorn abzuspielen.
- In diesen drei Reitern filtert die Lupe oben die Liste (nach Titel und Kanal; Playlists nach Name). Ein Video, auf das du in einer gefilterten Liste tippst, läuft mit den gezeigten Videos danach weiter.

Während eine Liste läuft, springen die Sprungtasten auf [Wiedergabe](now-playing) zum nächsten oder vorherigen Video, und am Ende startet das nächste von selbst.

## Wenn Videos nicht mehr laufen
Seiten wie YouTube ändern sich oft, und yt-dlp muss mithalten: Wenn Suchen oder Abspielen plötzlich nicht mehr geht, **aktualisiere yt-dlp auf dem Player** (unter Alpine: **apk upgrade yt-dlp**, oder die neueste Version vom yt-dlp-Projekt). Videos, für die man sich anmelden muss, mit Altersbeschränkung oder Ländersperre laufen nicht. Siehe auch [Fehlerbehebung](troubleshooting).
