# Serien auf Disc

Eine DVD oder Blu-ray einer Fernsehserie enthält meist mehrere Folgen, jede als eigenen Titel. Oft gibt es dazu einen Titel, der alle Folgen am Stück abspielt, und einige Extras. prmp erkennt die Folgen, und du kannst sie einzeln wählen.

## Was der Player braucht
Neben dem Abbild liegt eine .nfo-Datei mit **show** statt **movie** sowie mit Staffel und Disc:

**<show> <title>…</title> <season>2</season> <disc>3</disc> <uniqueid type="imdb">tt0112178</uniqueid> </show>**

Fehlen Staffel und Disc in der .nfo-Datei, genügt auch ein Dateiname wie **Serie-S2D3.iso**. Die Serie heißt dann nach dem, was vor S2D3 steht, oder nach dem Ordner. Statt einer .nfo-Datei kann auch eine Metadaten-Datei von prmp neben dem Abbild liegen (siehe Metadaten-Dateien unten). Alle Discs einer Serie erscheinen unter [Filme und Serien](videos) als ein Eintrag. Öffne ihn, um Staffeln und Discs zu sehen.

## Folgen
- Die Seite einer Disc listet ihre Folgen auf. Tippe auf eine Folge, um sie abzuspielen. Sie läuft dort weiter, wo du aufgehört hast. Ihr Menü spielt sie von Anfang an ab oder markiert sie als nicht gesehen.
- **Abspielen** oder **Weiter: Folge …** startet die erste noch nicht gesehene Folge. Die weiteren Folgen der Disc laufen danach nacheinander.
- **Weitere Titel** enthält den Titel mit allen Folgen am Stück und die Extras. Ist einer davon doch eine Folge, wähle daneben **Folge…**.

So unterscheidet der Player Folgen von Extras:
- Ein Titel, der abspielt, was mehrere andere Titel abspielen, ist der Titel mit allen Folgen am Stück. Das liest der Player aus dem Aufbau der Disc.
- Folgen sind etwa so lang wie die übrigen Folgen der Staffel. Diese Länge entnimmt der Player allen Discs der Staffel in der Bibliothek. Sind die Folgen nachgeschlagen, nutzt er auch die Laufzeit im Episodenführer. Kürzere Titel sind Extras. Doppelfolgen zählen als Folgen.
- So bringt ihn eine einzelne Disc mit ungewöhnlichen Extras nicht durcheinander.

Enthalten die Discs einer Staffel mehr Folgen, als der Episodenführer kennt, weist die Seite der Disc darauf hin. Eine Online-Datenbank, die die Folgen je Disc so auflistet, dass der Player sie nutzen könnte, gibt es nicht.

## Nummerierung
Die Folgen werden über die Discs einer Staffel gezählt: Disc 3 beginnt nach den Folgen von Disc 1 und 2, so wie der Player sie auf diesen Discs findet. Unter **Folgen** steht, was er gezählt hat, etwa „Disc 1: 1–4, Disc 2: 5–8“.
- Hast du eine frühere Disc selbst nummeriert, zählt der Player ab deren letzter Folge weiter.
- Fehlt eine frühere Disc in der Bibliothek oder lässt sie sich nicht lesen, nimmt der Player an, dass sie so viele Folgen enthält wie die anderen Discs im Durchschnitt. Die Nummern gelten dann als geschätzt und tragen ein Fragezeichen. Tippe auf den Hinweis, um sie zu korrigieren.
- Von dir festgelegte Nummern gehen immer vor.

Stimmen die Nummern nicht, etwa weil eine Disc eine Doppelfolge als zwei Titel enthält, wähle **Folgen nummerieren…** und gib die Nummer der ersten Folge auf der Disc ein. Die späteren Discs der Staffel zählen von dieser Folge aus weiter.

Auch einen einzelnen Titel kannst du nummerieren: Wähle in seinem Menü **Folgennummer…**. Wähle dann seine Folge aus der Liste der Folgen der Staffel oder tippe die Nummer ein. Sobald die Folgen nachgeschlagen sind, zeigt die Liste ihre Titel aus dem Episodenführer. Sie zeigt auch, welcher Titel der Disc eine Folge gerade hat. Mit einem aktuellen Player kannst du auch eine andere Staffel wählen, etwa für ein Special auf der Disc. Eine solche Folge erscheint mit ihrer Staffel und zählt nicht für die Nummerierung dieser Staffel.
- Die anderen Folgen auf der Disc werden von der gewählten Folge aus nummeriert: Die Titel davor zählen bis zu ihr hin, die Titel danach von ihr aus weiter.
- **Keine Folge** verschiebt einen Titel, der keine Folge ist, zu den weiteren Titeln.
- **Automatisch zählen** vergisst die Einstellung.
- Ein Titel kann zwei Folgen enthalten, etwa ein Pilotfilm doppelter Länge, den der Episodenführer als Teil 1 und Teil 2 aufführt. Wähle dann die erste davon und stelle **Folgen in diesem Titel** auf 2. Der Titel erscheint dann als Folgen 1–2 mit dem gemeinsamen Namen („Pilot“), und der nächste Titel ist Folge 3.
- **Umbenennen…** im Menü eines Titels gibt ihm einen eigenen Namen statt des Namens aus dem Episodenführer. Das hilft in allen Fällen, die sonst nicht passen. Ein leerer Name bringt den Namen aus dem Episodenführer zurück.

Der Player speichert die Nummern je Disc. Nummerierst du die ganze Disc neu, ersetzt das diese Nummern.

## Discs mit mehreren Staffeln
Eine Disc mit den letzten Folgen einer Staffel und den ersten der nächsten trägt beide Staffeln im Namen. **Serie-S5+6D1.iso** ist die erste Disc mit Folgen der Staffeln 5 und 6, **Serie-S5+6D2.iso** die zweite, wenn sich die Folgen der beiden Staffeln über mehrere Discs verteilen. Solche Discs haben eine eigene Zählung, die bei 1 beginnt. In der Serie steht eine solche Disc zwischen den Staffeln: **S5D3**, dann **S5+6D1**, **S5+6D2**, dann **S6D1**.

Eine .nfo-Datei sagt dasselbe mit einem Tag je Staffel: **<season>5</season> <season>6</season>**. Ein einzelnes **<season>5</season>** passt zum +6 im Namen. Eine Metadaten-Datei sagt es mit **season = 5** und **last_season = 6**.

Eine solche Disc zählt nach der letzten Disc weiter, die nur Staffel 5 enthält, und nach den früheren Discs der Staffeln 5 und 6. Die Discs mit nur Staffel 6 zählen nach der letzten Disc der Staffeln 5 und 6 weiter: Endet diese mit Folge 2 von Staffel 6, beginnt **S6D1** mit Folge 3.
- Sind die Folgen nachgeschlagen, geht die Zählung über das Ende von Staffel 5 hinaus in Staffel 6, und jede Folge erscheint mit ihrer Staffel. Ohne Episodenführer bleiben die Nummern in Staffel 5, bis du eine Nummer festlegst.
- Wie bei einer Disc ohne Staffel beginnt mit der Folge, die du für einen Titel festlegst, eine neue Zählung: Die Titel danach zählen von dort weiter, die Titel davor zurück.
- Eine Nummer ohne Staffel gehört zur ersten Staffel der Disc, im Beispiel also zu Staffel 5.

## Discs ohne Staffel
Manche Discs haben eine Discnummer, aber keine Staffel. Die Staffel ist dann nicht bekannt, oder die Disc enthält Pilotfilme. Eine Disc mit Folgen zweier Staffeln beschreibt der vorige Abschnitt. Eine Disc ohne Staffel wird über ihre Titel nummeriert. Lege im Menü eines Titels mit **Folgennummer…** seine Staffel und Folge fest. Dann zählen die Folgentitel danach von dort weiter und die davor zurück, bis zum nächsten Titel, den du festgelegt hast.
- Sind die Folgen nachgeschlagen, geht die Zählung über das Ende einer Staffel in die nächste über: Nach der letzten Folge von Staffel 1 kommt Staffel 2, Folge 1. Ohne Episodenführer zählen die Nummern innerhalb der Staffel weiter.
- Legst du für einen Titel nur eine Nummer ohne Staffel fest, zählen er und die Titel danach ohne Staffel.

Manche Serien haben gar keine Discs mit Staffel, etwa eine Box mit den Discs 1, 2, 3 und so weiter. Dann zählt der Player die Discs ohne Staffel wie die Discs einer Staffel von der ersten Folge der Serie an durch. Disc 2 beginnt also nach den Folgen von Disc 1 und so weiter, mit Staffeln, sobald die Folgen nachgeschlagen sind. Hat die Serie auch Discs mit Staffel, zählt der Player eine Disc ohne Staffel nicht. Ihre Titel bleiben ohne Nummer, bis du eine Nummer festlegst. Die Seite der Disc weist darauf hin.

## Titel und Inhalt der Folgen
**Details und Folgen nachschlagen** holt die Serie von Wikidata und Wikipedia sowie Titel und Inhalt der Folgen von TVmaze, anhand der IMDb-ID in der .nfo-Datei. Der Player stellt die Anfragen nur, wenn du darum bittest. Er speichert die Ergebnisse für alle Discs der Serie. Die Texte von TVmaze sind auf Englisch.

TVmaze nummeriert die Staffeln mancher Serien nach Jahr statt mit 1, 2, 3, bei Columbo etwa mit 1968, 1971, … 2003. Dann passen seine Staffeln nicht zu denen der Discs. Kommt keine Staffel der Discs im Episodenführer vor, verteilt der Player die Folgen des Episodenführers in der Reihenfolge der Ausstrahlung auf die Staffeln der Discs. Die Folgen einer Staffel folgen dabei auf die der Staffeln davor, so wie die Discs sie nummerieren. Liegen zum Beispiel die beiden Pilotfilme auf einer Disc der Staffel 0, ist die erste Folge von Staffel 1 die dritte der Serie.
- Die Seite der Disc weist darauf hin und nennt die Zahl der Folgen auf den Discs und im Episodenführer. Weichen diese Zahlen ab oder sind Nummern geschätzt, stimmen die Namen vielleicht nicht. Die richtige Folgennummer an einem Titel bringt dann den Rest in Ordnung.
- Auf Discs mit mehreren Staffeln wie S6+7D1 zählen die Folgen in der ersten Staffel weiter, also St. 6 F. 14, F. 15 und so weiter. Das gilt, bis du festlegst, wo die nächste Staffel beginnt (Menü eines Titels → **Folgennummer…**). Die Namen stimmen in jedem Fall.
- Das funktioniert bis zur ersten Staffel, von der keine Disc in der Bibliothek ist.
- Fehlen dem Episodenführer nur einzelne Staffeln der Discs, nennt die Seite die Staffel, die ihm fehlt.

Schlage die Details nach einem Update des Players noch einmal nach. Ältere Versionen haben nur die Folgen des Episodenführers aus den Staffeln der Discs behalten.

## Metadaten-Dateien
Stimmen die Folgen, kann der Player alles, was er über ein Video weiß, in eine eigene Datei schreiben. Dazu tippst du auf [Einstellungen](settings) → Player → **Metadaten-Dateien exportieren**, oder du führst auf dem Player **prmpctl videos export-metadata** aus. Eine Datei enthält:
- Titel, Jahr, IMDb-ID, Serie, Staffel und Disc,
- die Folge jedes Titels auf der Disc und welche Titel keine Folgen sind,
- den als Haupttitel gewählten Titel einer Film-Disc,
- die online nachgeschlagenen Details sowie Namen und Inhalt der Folgen.

Über das Anschauen enthält sie nichts, also keine Wiedergabepositionen und keine Markierungen als gesehen.

Die Dateien landen im Metadaten-Ordner des Players unter **export**, in denselben Ordnern wie die Videos: Aus **Serie-S2D3.iso** wird **export/…/Serie-S2D3.prmp.toml**. In die Videobibliothek selbst schreibt der Player nie. Kopiere die Dateien neben die Videos, z. B. auf dem Player:

**cp -r /var/lib/prmp/metadata/export/. /pfad/zu/den/videos/**

Der Export nennt die tatsächlichen Ordner, und **prmpctl videos export-metadata --to-library** übernimmt das Kopieren. Neben einem Video tritt die Datei an die Stelle der .nfo-Datei: Der Player liest sie zuerst, sodass du die .nfo-Dateien danach löschen kannst. Bei einer Neuinstallation übernimmt der Player Folgennummern, Haupttitel und Details aus diesen Dateien. Dann muss nichts neu nachgeschlagen oder nummeriert werden. Was du später in der App festlegst, geht der Datei vor. Exportiere erneut, um die Dateien auf den neuen Stand zu bringen.

Die Dateien sind Textdateien (TOML) und lassen sich von Hand bearbeiten. Sie enthalten:
- **format = 1**, dann **kind** („film“ oder „series“), **title**, **year**, **imdb**, **season**, **last_season** (bei einer Disc mit mehreren Staffeln), **disc** und **plot**,
- einen Abschnitt **[details]**,
- je Titel einen Abschnitt **[[titles]]** mit **id** (die Nummer des DVD-Titels ab 0 gezählt oder die Nummer der Blu-ray-Playlist), **length_ms**, **role** („episode“, „extra“, „play_all“, „main“), **episode**, **season** (nur bei einer anderen Staffel), **episode_count** (bei einem Titel mit mehreren Folgen), **name** und **title_name** (ein Name, den du dem Titel gegeben hast).

Eine Datei ohne IMDb-ID ist ebenfalls gültig.

Bei Blu-rays liest der Player die Titel aus den Playlists der Disc. Diese sind nach Nummern benannt, etwa **Playlist 00800**. Jede Folge spielt er einzeln ab. Nur wenn er sie nicht lesen kann, öffnet er die Disc einmal, was einige Sekunden dauern kann. Auf dem Player zeigt **prmpd --disc-titles ABBILD**, was der Player aus einem Abbild liest.
