# Filme und Serien

Der Reiter Filme zeigt Filme und Serien. Der Player spielt DVD- und Blu-ray-Abbilder (ISO) und Videodateien aus seinem Videoordner auf dem Fernseher ab. Filme mit einer .nfo-Datei (etwa aus einer Medienverwaltung) zeigen Titel, Jahr und Handlung (Kodis movie.nfo oder tvshow.nfo funktionieren auch für einen Ordner mit nur einem Video). Eine Metadaten-Datei von prmp (NAME.prmp.toml, siehe [Serien auf Disc](videos-series)) tritt an die Stelle einer .nfo-Datei.

- Filme und Serien erscheinen als Kacheln mit großen Plakaten oder als Liste mit einem Eintrag je Zeile, sodass mehr auf den Bildschirm passen: die Taste Kacheln/Liste oben schaltet um (die Wahl bleibt erhalten; auch in den [Einstellungen](settings) → Darstellung).
- Die Lupe oben öffnet ein Suchfeld: Die Liste zeigt dann nur die Filme und Serien, in deren Titel, Originaltitel, Jahr oder Dateiname jedes Wort steht, das du eingibst (in beliebiger Reihenfolge; Groß- und Kleinschreibung und Akzente spielen keine Rolle). Die Lupe noch einmal, oder das Kreuz in einem leeren Feld, zeigt wieder alle.
- Tippe auf einen Film, um seine Details zu sehen; **Abspielen** startet ihn auf dem Fernseher. Hast du ihn vorher angehalten, kannst du an der gleichen Stelle fortsetzen.
- Während der Film läuft, zeigen seine Details statt „Fortsetzen bei“ **Pause** und **Weiter** mit der aktuellen Stelle, und **Läuft gerade** öffnet die Wiedergabetasten (wenn du einen Film, eine Folge oder einen Titel startest, bleibst du auf diesem Bildschirm); bei den Titeln der Disc und den Folgen steht, welche gerade läuft. So springt die Taste nie an die Stelle zurück, an der du gestartet hast.
- Während ein Film läuft, ist dieses Gerät die Fernbedienung: Pause, 10 Sekunden springen, Kapitel, Tonspur und Untertitel (mit welchen Untertiteln ein Film beginnt, legst du in den [Einstellungen](settings) fest), und das Bild lässt sich abschalten, während der Ton weiterläuft (siehe [Läuft gerade](now-playing)). Mehrere Kapitelsprünge kurz nacheinander ergeben einen Sprung.
- Nach einem Film zeigt der Fernseher Schwarz. Nach 10 Minuten ohne Wiedergabe beendet der Player das Bild und schaltet den Fernseher aus, wenn er den Player zeigt (einstellbar: `idle_off_minutes` in `[display]`).
- **Details nachschlagen** holt Besetzung, Genres und ein Plakat von Wikidata und Wikipedia anhand der IMDb-ID in der .nfo-Datei. Ohne IMDb-ID sucht **Details suchen** nach dem Titel, und du wählst den richtigen Film (war es der falsche, bietet das Menü **Anderen Film wählen**). Die Anfragen stellt der Player, nur wenn du darum bittest, und speichert das Ergebnis für alle Geräte (sind seine Downloads ausgeschaltet, geht das nicht).
- **Titel der Disc** zeigt alle Titel einer Disc mit ihrer Länge. Jeder Titel lässt sich abspielen, und **Haupttitel** macht einen zu dem Titel, den Abspielen startet: nützlich, wenn der Player den falschen wählt, etwa bei Blu-rays mit vielen gleich langen Täuschtiteln.
- Ein bis zum Ende gespielter Film wird als **gesehen** markiert; du kannst das zurücksetzen.
- Discs einer Fernsehserie werden zusammengefasst, und ihre Folgen lassen sich einzeln wählen: siehe [Serien auf Disc](videos-series).

Abbilder ohne Kopierschutz laufen immer; verschlüsselte Discs brauchen zusätzliche Bibliotheken auf dem Player (siehe Installationsanleitung). Während ein Film läuft, pausiert das [Licht zur Musik](lights-music).

Das Fernsehen hat einen eigenen Reiter: siehe [Fernsehen](tv).
