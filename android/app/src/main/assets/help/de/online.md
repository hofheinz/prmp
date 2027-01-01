# Online-Videos

Im Reiter Online-Videos spielt der Player Videos von YouTube und vielen anderen Seiten auf dem Fernseher ab. Die Videos laufen wie deine eigenen Filme: Die Ansicht [Läuft gerade](now-playing) steuert sie, mit denselben Einstellungen für Bild und Ton.

**Hinweis:** Für Online-Videos verbindet sich der Player selbst mit dem Internet: für die Suche, für die Videoseiten und für die Videos selbst. Deshalb ist die Funktion ausgeschaltet, bis sie in der Konfiguration des Players eingeschaltet wird (**[online_video] enabled = true**). Was sie sonst noch braucht, steht in der Installationsanleitung.

## Suchen
Tippe im Reiter **Suche** in das Suchfeld und drücke die Suchtaste der Tastatur. Die Ergebnisse zeigen Vorschaubild, Titel, Kanal und Länge. Tippe auf ein Video, um es abzuspielen. Über das Menü (⋮) neben einem Video oder durch langes Drücken fügst du es zu einer Playlist oder zu den Favoriten hinzu.

## Mediatheken
Unter dem Suchfeld durchsucht **Mediatheken** die Sendungen der öffentlich-rechtlichen Sender: ARD mit den dritten Programmen, ZDF, arte, 3sat, KiKA, phoenix, ORF, das Schweizer Fernsehen (Play SRF, RTS, RSI, RTR) und weitere. Der Player fragt dazu den Index von MediathekViewWeb (mediathekviewweb.de), der auflistet, was die Sender anbieten, und das Schweizer Fernsehen selbst. Die neuesten Sendungen stehen oben. Die Sendungen laufen dann direkt von den Sendern, oft in 1080p. Die Ergebnisse zeigen den Sender, die Sendereihe (etwa Tatort), den Tag der Ausstrahlung und die Länge. **Über diese Sendung** im Menü einer Sendung zeigt ihre Beschreibung.

Wörter werden in Titeln und Themen gesucht. Einige Zeichen grenzen die Suche ein:
- **!ard**, **!zdf**, **!arte**, **!srf**: nur ein Sender.
- **#tatort**: das Thema (die Sendereihe).
- **+wort**: der Titel; ***wort**: die Beschreibung.
- **>60**: länger als 60 Minuten; **<30**: kürzer als 30.

So zeigt **#tatort !ard >80** die neuesten Tatort-Folgen der ARD. Fassungen mit Audiodeskription oder Gebärdensprache bleiben weg, außer du suchst nach ihnen (**audiodeskription**, **gebärdensprache**). Die Suche lässt sich auf dem Player ausschalten (**[online_video] mediathek = false**).

Viele Sendungen gibt es nur im Land des Senders. Dabei zählt, wo der Player steht, nicht dieses Gerät. Der Player findet das für jedes Ergebnis heraus. Was er dort nicht abspielen kann, wird ausgeblendet; die Zahl dieser Sendungen steht über den Ergebnissen. Schalte **Nur Verfügbares** aus, um auch sie zu sehen; dann steht bei ihnen **Am Standort des Players nicht verfügbar**. Die App merkt sich deine Wahl.

## YouTube-Playlists
Wechsle unter dem Suchfeld von **Videos** zu **Playlists**, um nach Playlists zu suchen, die Kanäle auf YouTube veröffentlichen. Die Playlists eines Kanals findest du, wenn du seinen Namen in die Suche eingibst. Tippe auf eine Playlist, um alle ihre Videos abzuspielen.

**Als Playlist speichern** im Menü einer Playlist behält sie als eine deiner Playlists. Der Player holt dazu die Videos und speichert sie unter dem Namen des Originals (höchstens 500 Videos). Eine so gespeicherte Playlist zeigt „von youtube.com“. Das Menü der Playlist bietet **Von der Online-Playlist aktualisieren**: Der Player holt die Playlist erneut, und ihre aktuellen Videos ersetzen die Einträge. Deine Änderungen an der Reihenfolge gehen dabei verloren. Der Name bleibt erhalten.

## Eine Adresse abspielen
Die Link-Schaltfläche oben (**Adresse abspielen**) spielt eine Adresse (https://…) ab, z. B. eine aus dem Browser kopierte. Nach **Nachschlagen** zeigt die App, ob es ein einzelnes Video oder eine Playlist ist. Eine Playlist kannst du ganz abspielen oder als eigene Playlist speichern, wie mit **Als Playlist speichern** oben.

Du kannst ein Video auch aus der YouTube-App oder einem Browser an diese App teilen. Dann öffnet sich der Reiter Online-Videos mit der Adresse.

## Bis ein Video startet
Es kann einige Sekunden dauern, bis ein Video startet. Der Player fragt es zuerst bei der Website an, und manche Websites senden es erst nach der Zeit, die eine Werbung dauern würde. Währenddessen zeigen der Eintrag in der Liste, die Leiste mit der Wiedergabe und der Fernseher, dass es gestartet wird. Lässt die Website den Player warten, zählen sie auch die Sekunden herunter.

Tippst du noch einmal auf dasselbe Video, ändert das nichts. Tippst du auf ein anderes, fragt die App, ob sie stattdessen das andere abspielen soll. Die Stopptaste in der Leiste bricht den Start ab.

## Livestreams
Bei einem laufenden Livestream steht **Live** anstelle der Länge. Er beginnt beim aktuellen Moment. Mit den Tasten für 10 Sekunden zurück und vor springst du in dem, was der Player seit dem Einschalten behalten hat.

Nach einer Pause läuft der Stream dort weiter, wo du ihn angehalten hast, also etwas zeitversetzt. Nach einer langen Pause, wenn der Player nicht alles behalten konnte, beginnt er wieder live. Nach dem Ende einer Übertragung braucht YouTube einige Stunden für die Aufzeichnung. Bis dahin zeigt der Player sie so, wie YouTube sie noch anbietet.

## Favoriten, Playlists und Verlauf
- **Favoriten** behält Videos und Online-Playlists, die du wiederfinden willst. Dazu dient **Zu den Favoriten hinzufügen** im Menü.
- **Playlists** sind deine eigenen Listen von Videos, auf dem Player gespeichert. Mit **+** oben legst du eine an, und mit **Zur Playlist hinzufügen…** im Menü eines Videos füllst du sie. Tippe auf eine Playlist, um sie zu öffnen. Über ihr Menü, in der Liste oder oben in der geöffneten Playlist, benennst du sie um oder löschst sie.
- In einer geöffneten Playlist spielt **Alle abspielen** oben alles ab. Tippst du auf ein Video, läuft die Playlist ab diesem Video. Die Reihenfolge änderst du, indem du die Griffe ziehst, oder mit **An den Anfang verschieben** und **Ans Ende verschieben** im Menü eines Videos. **Aus der Playlist entfernen** nimmt ein Video heraus, und **Rückgängig** setzt es wieder an seinen Platz.
- **Verlauf** zeigt, was zuletzt lief, das Neueste zuerst. Lange Videos laufen dort weiter, wo du aufgehört hast. **Von vorn** in ihrem Menü beginnt am Anfang. **Aus dem Verlauf entfernen** nimmt ein Video heraus, und **Verlauf löschen** leert die Liste.
- In diesen drei Reitern filtert die Lupe oben die Liste: Videos nach Titel und Kanal, Playlists nach Name. Tippst du in einer gefilterten Liste auf ein Video, laufen danach die gezeigten Videos weiter.

Während eine Liste läuft, springen **Nächstes Video** und **Vorheriges Video** in [Läuft gerade](now-playing) zum nächsten oder vorherigen Video. Nur eine **Playlist** (deine eigene oder eine von YouTube oder einer anderen Seite) geht am Ende eines Videos von selbst zum nächsten weiter; Suchergebnisse, Favoriten und der Verlauf halten nach jedem Video an. Soll auch eine Playlist anhalten, schalte **Automatisch weiter** in Läuft gerade oder unter Einstellungen → TV & Video aus.

## Wenn Videos nicht mehr laufen
Seiten wie YouTube ändern sich oft, und der Player muss mithalten. Funktioniert das Suchen oder Abspielen plötzlich nicht mehr, sieh in der [Fehlerbehebung](troubleshooting) unter „Online-Videos laufen nicht mehr“ nach. Videos, für die man sich anmelden muss, und Videos mit Altersbeschränkung laufen nur mit den Cookies eines angemeldeten Browsers (**[online_video] cookies** in der Konfiguration des Players). Videos mit Ländersperre laufen nicht.
