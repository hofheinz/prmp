# Serien auf Disc

Eine DVD oder Blu-ray einer Fernsehserie enthält meist mehrere Folgen, jede als eigenen Titel, oft dazu einen Titel, der alle am Stück abspielt, und einige Extras. prmp erkennt die Folgen und lässt sie dich einzeln wählen.

## Was der Player braucht
Eine .nfo-Datei neben dem Abbild, mit **show** statt **movie** sowie Staffel und Disc:

**<show> <title>…</title> <season>2</season> <disc>3</disc> <uniqueid type="imdb">tt0112178</uniqueid> </show>**

Ohne Staffel und Disc in der .nfo-Datei genügt auch ein Name wie **Serie-S2D3.iso**. Alle Discs einer Serie erscheinen unter [Filme und Serien](videos) als ein Eintrag; öffne ihn, um Staffeln und Discs zu sehen.

## Folgen
- Die Seite einer Disc listet ihre Folgen auf. Tippe auf eine, um sie abzuspielen; sie setzt dort fort, wo du sie angehalten hast. Ihr Menü spielt sie von Anfang an ab oder markiert sie als nicht gesehen.
- **Abspielen** (oder **Weiter**) startet die erste noch nicht gesehene Folge; die weiteren Folgen der Disc laufen nacheinander.
- **Weitere Titel** enthält den Titel mit allen Folgen am Stück und die Extras. Ist einer davon doch eine Folge, wähle daneben **Folge…**.

## Nummerierung
Die Folgen werden über die Discs einer Staffel gezählt: Disc 3 beginnt nach den Folgen von Disc 1 und 2. Fehlt eine frühere Disc in der Bibliothek, nehmen die Nummern an, dass sie gleich viele Folgen enthält wie diese. Stimmen sie nicht (etwa weil eine Disc eine Doppelfolge als zwei Titel enthält), wähle **Folgen nummerieren…** und gib die Nummer der ersten Folge auf der Disc ein.

Auch ein einzelner Titel lässt sich nummerieren: sein Menü → **Folgennummer…**. Die anderen Folgen auf der Disc werden von ihm aus nummeriert (die davor bis zu ihm hin, die danach von ihm an weiter); **Keine Folge** verschiebt einen Titel, der keine ist, zu den weiteren Titeln. Der Player speichert die Nummern je Disc; die ganze Disc neu zu nummerieren ersetzt sie.

## Titel und Inhalt der Folgen
**Details und Folgen nachschlagen** holt die Serie von Wikidata und Wikipedia sowie Titel und Inhalt der Folgen von TVmaze, anhand der IMDb-ID in der .nfo-Datei. Die Anfragen stellt dieses Gerät; der Player speichert die Ergebnisse für alle Discs der Serie. Die Texte von TVmaze sind auf Englisch.

Blu-rays: Der Player liest die Titel aus den Playlists der Disc (nach Nummer benannt, etwa **Playlist 00800**) und spielt jede Folge einzeln ab. Nur wenn er sie nicht lesen kann, öffnet er die Disc einmal, was einige Sekunden dauern kann. Auf dem Player listet `prmpd --disc-titles ABBILD` auf, was er aus einem Abbild liest.
