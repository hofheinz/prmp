# Internetradio

Der Reiter Radio. Der Player spielt Internetradio-Sender über seinen eigenen Tonausgang ab, wie Musik: Lautstärke, [Raumklang](surround) und [Licht zur Musik](lights-music) funktionieren wie bei deinen Titeln. Ein Sender ersetzt, was gerade läuft: Die Musik pausiert (und läuft dort weiter, wo sie war, wenn du sie wieder abspielst), ein Film oder Fernsehsender endet.

**Hinweis:** Für das Radio verbindet sich der Player selbst mit dem Internet: mit dem Sender, solange er läuft, und mit dem Verzeichnis radio-browser.info, wenn du suchst. Die Suche (und die Logos der Lieblingssender) braucht eingeschaltete Downloads in der Konfiguration des Players (**[downloads] enabled = true**); das Radio selbst ist eingeschaltet, solange nicht **[radio] enabled = false** dort steht, und braucht mpv auf dem Player.

## Favoriten
Deine Sender, gespeichert auf dem Player, so sieht jedes gekoppelte Gerät dieselbe Liste in derselben Reihenfolge. Tippe auf einen Sender, um ihn zu hören. Ziehe am Griff, um die Reihenfolge zu ändern; das Menü benennt einen Sender um, schiebt ihn an den Anfang oder entfernt ihn. Die Taste **+** oben fügt einen Sender mit seiner Stream-Adresse hinzu (http oder https; auch Playlists wie .m3u oder .pls) oder spielt ihn einmal ab, ohne ihn zu behalten.

Wird ein Sender zum Favoriten, holt der Player einmal sein Logo und behält es.

Die Lupe oben filtert die Favoriten (und die zuletzt gehörten Sender) nach Name, Land, Sprache oder Genre; solange gefiltert ist, lässt sich die Reihenfolge nicht durch Ziehen ändern.

## Suche
Gib einen Teil des Sendernamens ein und drücke die Suchtaste. Die Chips grenzen die Suche auf dein Land oder ein Genre ein (ein Chip allein sucht auch, ohne Namen). Die Ergebnisse zeigen Name, Land, Format und Bitrate und die Genres des Senders; die meistgehörten kommen zuerst. Tippe auf einen Sender, um ihn zu hören, auf den Stern, um ihn als Favoriten zu behalten.

## Zuletzt
Die letzten 20 gehörten Sender, die neuesten zuerst. Das Menü entfernt einen; **Liste leeren** entfernt alle.

## Während ein Sender läuft
[Läuft gerade](now-playing) zeigt den Sender, sein Logo und was er gerade spielt (wenn der Sender es mitteilt), mit:
- **Wiedergabe/Pause**: Pause hält den Stream an (Radio lässt sich nicht anhalten); Wiedergabe verbindet neu.
- **Weiter** und **Zurück**: der nächste oder vorherige Favorit.
- **Der Stern**: den Sender als Favoriten behalten, oder nicht.
- **Stopp** beendet das Radio.

Auch die Fernbedienung des Fernsehers funktioniert (HDMI-CEC): **CH+** und **CH−** oder die Pfeile **nach oben** und **nach unten** schalten zum nächsten oder vorherigen Favoriten, die **Zifferntasten** wählen einen Favoriten nach seinem Platz in der Liste (1 ist der erste).

Bricht die Verbindung ab, verbindet der Player von selbst ein paar Mal neu, mit wachsenden Pausen; bleibt der Sender stumm, steht das auf dem Bildschirm. Radio lässt sich nicht vor- oder zurückspulen.

Auf dem Player sucht, spielt und verwaltet **prmpctl radio** die Favoriten (siehe **prmpctl radio --help**).

Siehe auch: [Fehlerbehebung](troubleshooting).
