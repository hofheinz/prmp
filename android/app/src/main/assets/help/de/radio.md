# Internetradio

Im Reiter Radio spielt der Player Internetradio über seinen eigenen Tonausgang ab, wie Musik. Lautstärke, [Raumklang](surround) und [Licht zur Musik](lights-music) funktionieren wie bei deinen Titeln. Ein Sender ersetzt, was gerade läuft: Musik pausiert und läuft dort weiter, wo sie war, wenn du sie wieder abspielst. Ein Film oder Fernsehsender endet.

**Hinweis:** Für das Radio verbindet sich der Player selbst mit dem Internet: mit dem Sender, solange er läuft, und mit dem Verzeichnis radio-browser.info, wenn du suchst. Die Suche und die Logos der Lieblingssender brauchen eingeschaltete Downloads in der Konfiguration des Players (**[downloads] enabled = true**). Das Radio selbst ist eingeschaltet, solange dort nicht **[radio] enabled = false** steht. Es braucht mpv auf dem Player.

## Favoriten
Deine Sender werden auf dem Player gespeichert. So sieht jedes gekoppelte Gerät dieselbe Liste in derselben Reihenfolge.
- Tippe auf einen Sender, um ihn zu hören.
- Ziehe am Griff, um die Reihenfolge zu ändern. Über das Menü benennst du einen Sender um, verschiebst ihn an den Anfang oder ans Ende oder entfernst ihn. **Rückgängig** setzt einen entfernten Sender wieder an seinen Platz.
- Die Schaltfläche **+** oben fügt einen Sender über seine Stream-Adresse hinzu (http oder https, auch Playlists wie .m3u oder .pls). Du kannst ihn auch einmal abspielen, ohne ihn zu behalten.
- Wird ein Sender zum Favoriten, holt der Player einmal sein Logo und behält es.
- Die Lupe oben filtert die Favoriten und den Verlauf nach Name, Land, Sprache oder Genre. Solange die Liste gefiltert ist, lässt sich die Reihenfolge nicht durch Ziehen ändern.

## Suche
Gib einen Teil des Sendernamens ein und drücke die Suchtaste der Tastatur. Die Filter unter dem Suchfeld grenzen die Suche auf dein Land oder ein Genre ein. Ein Filter allein sucht auch ohne Namen. Die Ergebnisse zeigen Name, Land, Format, Bitrate und die Genres des Senders. Die meistgehörten Sender stehen oben. Tippe auf einen Sender, um ihn zu hören. Tippe auf das Herz, um ihn als Favoriten zu behalten.

## Verlauf
Die letzten 20 gehörten Sender, die neuesten zuerst. Das Herz behält einen Sender als Favoriten, über das Menü entfernst du ihn aus dem Verlauf. **Verlauf löschen** entfernt alle.

## Während ein Sender läuft
[Läuft gerade](now-playing) zeigt den Sender, sein Logo und, wenn der Sender es mitteilt, was er gerade spielt. Dazu gibt es diese Schaltflächen:
- **Abspielen/Pause**: Pause beendet den Stream, denn Radio lässt sich nicht anhalten. Abspielen verbindet neu.
- **Vorheriger Favorit** und **Nächster Favorit** schalten zum vorherigen oder nächsten Favoriten.
- Das Herz behält den Sender als Favoriten oder entfernt ihn wieder.
- **Stopp** beendet das Radio.
- **Fernseher aus** schaltet den Fernseher aus und beendet damit auch das Radio.

Auch die TV-Fernbedienung funktioniert (HDMI-CEC):
- **CH+** und **CH−** oder die Pfeiltasten **Nach oben** und **Nach unten** schalten zum nächsten oder vorherigen Favoriten.
- Die **Zifferntasten** wählen einen Favoriten nach seinem Platz in der Liste, auch mit zwei Ziffern. 1 ist der erste. Mehr dazu steht unter [Tasten der Fernbedienung](remote-keys).

Bricht die Verbindung ab, verbindet sich der Player von selbst einige Male neu, mit wachsenden Pausen. Bleibt der Sender stumm, zeigt [Läuft gerade](now-playing) das an. Radio lässt sich nicht vor- oder zurückspulen.

Auf dem Player kann **prmpctl radio** Sender suchen und abspielen und die Favoriten verwalten (siehe **prmpctl radio --help**).

Siehe auch: [Fehlerbehebung](troubleshooting).
