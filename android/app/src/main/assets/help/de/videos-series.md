# Serien auf Disc

Eine DVD oder Blu-ray einer Fernsehserie enthält meist mehrere Folgen, jede als eigenen Titel, oft dazu einen Titel, der alle am Stück abspielt, und einige Extras. prmp erkennt die Folgen und lässt sie dich einzeln wählen.

## Was der Player braucht
Eine .nfo-Datei neben dem Abbild, mit **show** statt **movie** sowie Staffel und Disc:

**<show> <title>…</title> <season>2</season> <disc>3</disc> <uniqueid type="imdb">tt0112178</uniqueid> </show>**

Ohne Staffel und Disc in der .nfo-Datei genügt auch ein Name wie **Serie-S2D3.iso** (die Serie heißt dann nach dem, was vor S2D3 steht, oder nach dem Ordner). Statt einer .nfo-Datei kann auch eine Metadaten-Datei von prmp neben dem Abbild liegen (siehe Metadaten-Dateien unten). Alle Discs einer Serie erscheinen unter [Filme und Serien](videos) als ein Eintrag; öffne ihn, um Staffeln und Discs zu sehen.

## Folgen
- Die Seite einer Disc listet ihre Folgen auf. Tippe auf eine, um sie abzuspielen; sie setzt dort fort, wo du sie angehalten hast. Ihr Menü spielt sie von Anfang an ab oder markiert sie als nicht gesehen.
- **Abspielen** (oder **Weiter**) startet die erste noch nicht gesehene Folge; die weiteren Folgen der Disc laufen nacheinander.
- **Weitere Titel** enthält den Titel mit allen Folgen am Stück und die Extras. Ist einer davon doch eine Folge, wähle daneben **Folge…**.

Wie der Player Folgen von Extras unterscheidet: Ein Titel, der abspielt, was mehrere andere Titel abspielen, ist der mit allen Folgen am Stück (das liest der Player aus dem Aufbau der Disc). Folgen sind etwa so lang wie die Folgen der Staffel sonst, was der Player aus allen Discs der Staffel in der Bibliothek entnimmt und, sobald die Folgen nachgeschlagen sind, aus der Laufzeit im Episodenführer; kürzere Titel sind Extras, Doppelfolgen zählen mit. So bringt ihn eine Disc mit ungewöhnlichen Extras nicht durcheinander. Enthalten die Discs einer Staffel mehr Folgen, als der Episodenführer kennt, sagt die Seite der Disc das. Eine Online-Datenbank, die die Folgen je Disc so auflistet, dass der Player sie nutzen könnte, gibt es nicht.

## Nummerierung
Die Folgen werden über die Discs einer Staffel gezählt: Disc 3 beginnt nach den Folgen von Disc 1 und 2, so wie der Player sie auf diesen Discs findet. Unter **Folgen** steht, was er gezählt hat, etwa „Disc 1: 1–4, Disc 2: 5–8“. Hast du eine frühere Disc selbst nummeriert, wird ab deren letzter Folge weitergezählt. Fehlt eine frühere Disc in der Bibliothek (oder lässt sie sich nicht lesen), wird angenommen, dass sie so viele Folgen enthält wie die anderen Discs im Schnitt; die Nummern gelten dann als geschätzt (mit Fragezeichen), und ein Tippen auf den Hinweis lässt dich sie korrigieren. Von dir festgelegte Nummern gehen immer vor.

Stimmen sie nicht (etwa weil eine Disc eine Doppelfolge als zwei Titel enthält), wähle **Folgen nummerieren…** und gib die Nummer der ersten Folge auf der Disc ein. Die späteren Discs der Staffel zählen von ihr aus weiter.

Auch ein einzelner Titel lässt sich nummerieren: sein Menü → **Folgennummer…**. Wähle seine Folge aus der Liste der Folgen der Staffel (mit den Titeln aus dem Episodenführer, sobald nachgeschlagen; die Liste zeigt, welcher Titel der Disc eine Folge gerade hat) oder tippe die Nummer ein. Mit einem aktuellen Player kannst du auch eine andere Staffel wählen, etwa für ein Special auf der Disc: Eine solche Folge erscheint mit ihrer Staffel und zählt nicht für die Nummerierung dieser Staffel. Die anderen Folgen auf der Disc werden von der gewählten aus nummeriert (die davor bis zu ihr hin, die danach von ihr an weiter); **Keine Folge** verschiebt einen Titel, der keine ist, zu den weiteren Titeln; **Automatisch zählen** vergisst die Einstellung. Enthält ein Titel zwei Folgen (ein Pilotfilm doppelter Länge, den der Episodenführer als Teil 1 und Teil 2 listet), wähle die erste davon und stelle **Folgen in diesem Titel** auf 2: Der Titel erscheint als Folgen 1–2 mit dem gemeinsamen Namen („Pilot“), und der nächste Titel ist Folge 3. **Umbenennen…** im Menü eines Titels gibt ihm einen eigenen Namen statt dem aus dem Episodenführer, für alle Fälle, die nicht passen; ein leerer Name bringt den aus dem Episodenführer zurück. Der Player speichert die Nummern je Disc; die ganze Disc neu zu nummerieren ersetzt sie.

## Discs mit mehreren Staffeln
Eine Disc mit den letzten Folgen einer Staffel und den ersten der nächsten bekommt beide Staffeln in den Namen: **Serie-S5+6D1.iso** ist die erste Disc mit Folgen der Staffeln 5 und 6, **Serie-S5+6D2.iso** die zweite (wenn sich die Folgen der beiden Staffeln über mehrere Discs verteilen). Diese Discs werden für sich ab 1 gezählt. In der Serie steht eine solche Disc zwischen den Staffeln: **S5D3**, dann **S5+6D1**, **S5+6D2**, dann **S6D1**. Eine .nfo-Datei sagt dasselbe mit einem Tag je Staffel, **<season>5</season> <season>6</season>** (ein einzelnes **<season>5</season>** passt zum +6 im Namen); eine Metadaten-Datei mit `season = 5` und `last_season = 6`.

Eine solche Disc zählt nach der letzten Disc nur mit Staffel 5 weiter (und nach den früheren Discs der Staffeln 5 und 6), und die Discs nur mit Staffel 6 zählen nach der letzten Disc der Staffeln 5 und 6 weiter: Endet sie mit Folge 2 von Staffel 6, beginnt **S6D1** mit Folge 3. Sind die Folgen nachgeschlagen, geht die Zählung über das Ende von Staffel 5 in Staffel 6, jede Folge mit ihrer Staffel; ohne Episodenführer bleiben die Nummern in Staffel 5, bis du eine festlegst. Wie bei einer Disc ohne Staffel beginnt mit der Folge, die du für einen Titel festlegst, eine neue Zählung: Die Titel danach zählen von dort weiter, die davor zurück. Eine Nummer ohne Staffel gehört zur ersten Staffel (5).

## Discs ohne Staffel
Manche Discs haben eine Discnummer, aber keine Staffel: Die Staffel ist nicht bekannt, oder die Disc enthält Pilotfilme (zu einer Disc mit Folgen zweier Staffeln siehe oben). Eine solche Disc wird über ihre Titel nummeriert: Lege Staffel und Folge eines Titels fest (sein Menü → **Folgennummer…**), dann zählen die Folgentitel danach von dort weiter und die davor zurück, bis zum nächsten Titel, den du festgelegt hast. Sind die Folgen nachgeschlagen, geht die Zählung über das Ende einer Staffel in die nächste (nach der letzten Folge von Staffel 1 kommt Staffel 2, Folge 1); ohne Episodenführer zählen die Nummern innerhalb der Staffel weiter. Legst du für einen Titel nur eine Nummer ohne Staffel fest, zählen er und die Titel danach ohne Staffel.

Hat die Serie gar keine Discs mit Staffel (eine Box mit den Discs 1, 2, 3 …), werden die Discs ohne Staffel wie die Discs einer Staffel von der ersten Folge der Serie an durchgezählt: Disc 2 beginnt nach den Folgen von Disc 1 und so weiter, mit Staffeln, sobald die Folgen nachgeschlagen sind. Hat die Serie auch Discs mit Staffel, wird eine Disc ohne Staffel nicht gezählt: Ihre Titel bleiben ohne Nummer, bis du einen festlegst (die Seite sagt das).

## Titel und Inhalt der Folgen
**Details und Folgen nachschlagen** holt die Serie von Wikidata und Wikipedia sowie Titel und Inhalt der Folgen von TVmaze, anhand der IMDb-ID in der .nfo-Datei. Die Anfragen stellt der Player, nur wenn du darum bittest, und speichert die Ergebnisse für alle Discs der Serie. Die Texte von TVmaze sind auf Englisch.

## Metadaten-Dateien
Stimmen die Folgen, kann der Player alles, was er über jedes Video weiß, aufschreiben, in einer Datei pro Video: **Einstellungen → Online → Metadaten-Dateien exportieren** (oder `prmpctl video export-metadata` auf dem Player). Eine Datei enthält Titel, Jahr, IMDb-ID, Serie, Staffel und Disc, die Folge jedes Titels auf der Disc (und welche Titel keine Folgen sind), den als Haupttitel gewählten Titel einer Film-Disc, die online nachgeschlagenen Details sowie Titel und Inhalt der Folgen. Nichts übers Anschauen (Positionen, Gesehen-Markierungen).

Die Dateien landen im Metadaten-Ordner des Players unter **export**, in denselben Ordnern wie die Videos: **Serie-S2D3.iso** ergibt **export/…/Serie-S2D3.prmp.toml**. In die Videobibliothek selbst schreibt der Player nie. Kopiere sie neben die Videos, zum Beispiel auf dem Player:

`cp -r /var/lib/prmp/metadata/export/. /pfad/zu/den/videos/`

(der Export nennt die tatsächlichen Ordner; `prmpctl video export-metadata --to-library` übernimmt das Kopieren). Neben einem Video tritt die Datei an die Stelle der .nfo-Datei: Der Player liest sie zuerst, die .nfo-Dateien kannst du danach löschen. Bei einer Neuinstallation übernimmt der Player Folgennummern, Haupttitel und Details aus diesen Dateien, sodass nichts neu nachgeschlagen oder nummeriert werden muss. Was du später in der App festlegst, geht der Datei vor; exportiere erneut, um die Dateien auf den neuen Stand zu bringen.

Die Dateien sind einfacher Text (TOML) und lassen sich von Hand bearbeiten: `format = 1`, dann `kind` („film“ oder „series“), `title`, `year`, `imdb`, `season`, `last_season` (bei einer Disc mehrerer Staffeln), `disc`, `plot`, ein Abschnitt `[details]` und je Titel ein Abschnitt `[[titles]]` mit `id` (DVD-Titel ab 0 gezählt, Blu-ray-Playlist-Nummer), `length_ms`, `role` („episode“, „extra“, „play_all“, „main“), `episode`, `season` (nur bei einer anderen Staffel), `episode_count` (bei einem Titel mit mehreren Folgen), `name` und `title_name` (ein Name, den du ihm gegeben hast). Eine Datei ohne IMDb-ID geht auch.

Blu-rays: Der Player liest die Titel aus den Playlists der Disc (nach Nummer benannt, etwa **Playlist 00800**) und spielt jede Folge einzeln ab. Nur wenn er sie nicht lesen kann, öffnet er die Disc einmal, was einige Sekunden dauern kann. Auf dem Player listet `prmpd --disc-titles ABBILD` auf, was er aus einem Abbild liest.
