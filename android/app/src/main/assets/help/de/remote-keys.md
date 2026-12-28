# Tasten der Fernbedienung

[Einstellungen](settings) → TV & Video → **Tasten der Fernbedienung** legt fest, was die Tasten einer Fernbedienung bewirken: die der TV-Fernbedienung, die den Player über HDMI-CEC erreichen, und die einer Bluetooth- oder USB-Fernbedienung, die mit dem Player selbst verbunden ist. Die Auswahl ist auf dem Player gespeichert und gilt für alle Geräte.

## Einer Taste eine Funktion geben
- **Taste drücken** wartet eine halbe Minute auf eine Taste der Fernbedienung und zeigt dann, was sie bewirken kann. Das geht mit jeder Taste, die den Player erreicht, auch mit einer, die in der Liste keinen Namen hat.
- **Taste auswählen** zeigt die Tasten, die der Player mit Namen kennt.
- Wähle dann eine Funktion. **Wie üblich** gibt der Taste ihre eigene Funktion zurück, *Nichts* schaltet sie ab.
- Funktionen mit „…“ am Ende haben noch eine Auswahl: *Zu einem Sender…* fragt nach dem Sender, *Zurückspringen…* nach der Zahl der Sekunden, *Eine Playlist abspielen…* nach der Playlist. Lange Listen haben eine Suche.

Die Liste unter den beiden Schaltflächen zeigt die Tasten, denen eine Funktion gegeben wurde. Tippe auf eine, um sie zu ändern.

## Was eine Taste bewirken kann
- **Wiedergabe**: Abspielen und Pause, das nächste Kapitel oder der nächste Titel, um beliebig viele Sekunden springen, Zufall und Wiederholen.
- **Ton**: lauter und leiser, eine feste Lautstärke, die nächste Tonspur, 5.1-Surround an oder aus.
- **Fernsehen und Radio**: ein bestimmter Sender, das TV-Programm (als Liste oder bebildert), eine Seite des [Videotexts](teletext), zurück zum letzten Sender, eine Aufnahme starten oder beenden. Die **Programmtaste** zeigt das TV-Programm als Liste über dem laufenden Sender, und bebildert, wenn kein Sender läuft.
- **Musik, Web, Infoseiten und Fotos**: die Warteschlange, eine Playlist, die letzte [Webseite](web) oder eine gespeicherte, jede deiner [Infoseiten](info-pages), die zuletzt gezeigten [Fotos](photos) oder ein bestimmtes Album.
- **Bild und Anzeige**: was läuft, das Bild aus, während der Ton weiterläuft, die nächsten Untertitel, der Zoom.
- **Licht**: einen Raum oder eine Gruppe an- und ausschalten, heller und dunkler stellen, eine Szene, eine Atmosphäre, eine Routine.
- **Fernseher und Tasten**: den Fernseher ein- oder ausschalten oder *Wie eine andere Taste wirken*: zum Beispiel eine App-Taste, die wie *Lauter* wirkt, für eine Fernbedienung ohne diese Taste.

Angeboten wird nur, was der Player hat: ohne Lampen keine Funktionen fürs Licht. Lässt sich eine Funktion gerade nicht ausführen, etwa die nächsten Untertitel ohne Film, sagt der Fernseher das.

## Kurz oder lang gedrückt
Eine Taste kann unter **Lang gedrückt** eine zweite Funktion haben. Kurz gedrückt wirkt sie dann erst beim Loslassen; Tasten ohne zweite Funktion wirken deshalb etwas schneller. **Langer Tastendruck** unter **Wartezeiten** legt fest, wie lange die Taste gedrückt werden muss (ohne Änderung 0,6 Sekunden). Um mit **Taste drücken** einen langen Druck festzulegen, halte die Taste gedrückt.

Nicht jeder Fernseher teilt dem Player mit, wann eine Taste losgelassen wird. Bewirkt langes Drücken auf deiner TV-Fernbedienung nichts, liegt es daran. Eine Fernbedienung, die mit dem Player verbunden ist, teilt es immer mit.

## Sendernummern eingeben
Die **Zifferntasten** wählen einen Sender des [Fernsehens](tv), auch wenn gerade nichts läuft und auch mit mehreren Ziffern: Für Sender 155 drückst du 1, 5 und 5. Der Fernseher zeigt die bisherige Nummer und den Namen ihres Senders. Während das [Radio](radio) läuft, sind es die Nummern der Favoriten.
- Der Player schaltet um, wenn einen Moment lang keine weitere Ziffer kommt: 2 Sekunden oder so lange, wie **Sendernummern** unter **Wartezeiten** angibt. Er wartet nicht, wenn kein Sender eine längere Nummer hat, die so beginnt.
- **OK** schaltet sofort um. **Zurück** löscht die letzte Ziffer.

Auch eine Zifferntaste kann eine eigene Funktion haben, etwa *Zu einem Sender* mit einem Lieblingssender. Eine Ziffer gibt sie dann nicht mehr ein.

## Was die Tasten sonst bewirken
Tasten ohne eigene Funktion bewirken, was sie immer bewirken:
- Die Pfeiltasten **Links** und **Rechts** springen in Filmen um 10 Sekunden, **Nach oben** und **Nach unten** schalten beim [Fernsehen](tv) und beim [Radio](radio) den Sender um. **OK** schaltet zwischen Abspielen und Pause um oder öffnet das TV-Programm auf dem Fernseher, während ein Sender läuft. **Zurück** führt zum letzten Sender.
- Die **Farbtasten** zeigen den [Videotext](teletext), während ein Sender läuft.
- Die **Infotaste** zeigt, was läuft: Sendung, Film, Sender oder Titel.
- Die **Aufnahmetaste** nimmt die laufende Sendung auf. Um eine laufende Aufnahme zu beenden, drücke sie zweimal.
- Eine Fernbedienung, die mit dem Player verbunden ist, schaltet außerdem mit ihrer Ein/Aus-Taste den Fernseher ein und aus und ändert die Lautstärke.

Sind auf dem Fernseher das TV-Programm, der Videotext, eine Infoseite oder eine Webseite geöffnet, bewirken die Tasten, die dort gebraucht werden, nur das, was sie dort sollen, auch lang gedrückt. Wiedergabe und Pause, Aufnahme, Lautstärke und Ein/Aus wirken daneben und lassen die Ansicht offen. Die Taste, die sie geöffnet hat, schließt sie auch wieder.

Viele Fernseher behalten manche Tasten für sich, etwa die Lautstärketasten oder ihre eigene Programmtaste. Der Player erfährt von ihnen nichts, und **Taste drücken** findet sie dann nicht.

## Auf dem Player
**prmpctl keys** kann dasselbe auf der Kommandozeile, und auch der Abschnitt **[input]** der Konfigurationsdatei kann Funktionen enthalten. Was hier gewählt ist, geht dem vor, was in der Datei steht. Beides beschreiben die Installationshinweise des Players (INSTALL.md), ebenso, wie du eine Bluetooth-Fernbedienung verbindest.
