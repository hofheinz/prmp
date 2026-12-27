# Aufnahmen

Der Player kann Fernsehsendungen auf seinen Datenträger aufnehmen und später abspielen. Er speichert Aufnahmen so, wie der Sender sie schickt: als MPEG-TS-Datei, ohne Umwandlung. Deshalb braucht das Aufnehmen kaum Rechenleistung. Es schreibt etwa 1–2,5 MB pro Sekunde auf den Datenträger, in HD rund 4–9 GB pro Stunde.

## Einrichten
Aufnahmen werden im Abschnitt **[recordings]** der Konfiguration des Players eingeschaltet:
- **enabled** schaltet Aufnahmen ein (*true*).
- **path** nennt den Ordner für die Aufnahmen, z. B. auf einer USB-SSD.
- **max_gb** begrenzt den Platz, den alle Aufnahmen zusammen belegen dürfen. **keep_free_gb** legt fest, wie viel Platz auf dem Datenträger frei bleibt. Eine Aufnahme, die eine dieser Grenzen überschreiten würde, endet.
- **max_parallel** begrenzt, wie viele Sendungen gleichzeitig aufgenommen werden.
- **start_early_minutes** und **end_late_minutes** geben vor und nach jeder Sendung ein paar Minuten dazu.

## Aufnehmen
Öffne das TV-Programm eines Senders (die Kalender-Schaltfläche in der Senderliste des Reiters [Fernsehen](tv)) und tippe auf den roten Ring neben einer Sendung. Im bebilderten TV-Programm tippst du zuerst auf die Sendung. Bei einer laufenden Sendung wird der Rest aufgenommen. Während ein Sender läuft, hat [Läuft gerade](now-playing) die Schaltfläche **Den Rest aufnehmen** für die laufende Sendung. Ohne TV-Programm heißt sie **Jetzt aufnehmen** und nimmt eine Stunde auf. Der Player nimmt zur geplanten Zeit selbst auf, auch wenn dieses Gerät aus ist und während du etwas anderes schaust, sogar denselben Sender.

Die Schaltfläche zeigt, was geplant ist:
- Ein roter Ring bedeutet: nicht aufgenommen.
- Ein gefüllter roter Punkt bedeutet: Die Aufnahme ist geplant. Während der Aufnahme pulsiert der Punkt. Im TV-Programm steht unter der Sendung außerdem **Aufnahme geplant** oder **Wird gerade aufgenommen**.
- Tippe auf eine geplante Aufnahme, um sie abzusagen. **Rückgängig** holt sie zurück. Tippe auf eine laufende Aufnahme, um sie zu beenden. Vorher fragt die App nach. Das bisher Aufgenommene bleibt erhalten.

Auch auf dem Fernseher kannst du mit der Fernbedienung Aufnahmen planen. In beiden TV-Programmen dort (siehe [Fernsehen](tv)) nimmt die **rote** Taste die gewählte Sendung auf, und die Details einer Sendung haben eine Schaltfläche dafür. Dieselbe Taste oder Schaltfläche sagt eine geplante Aufnahme wieder ab. Um eine laufende zu beenden, drücke zweimal. Kann eine Aufnahme nicht beginnen, zeigt der Fernseher den Grund. Abspielen kannst du Aufnahmen in der App.

## Aufnahmen verwalten
Die Schaltfläche **Aufnahmen** oben im Reiter Fernsehen zeigt die Aufnahmen und den Platz, den sie belegen: zuerst die laufenden und geplanten in ihrer zeitlichen Reihenfolge, dann die fertigen, die neuesten zuerst.
- Tippe auf eine Aufnahme, um sie auf dem Fernseher abzuspielen. Sie läuft dort weiter, wo du aufgehört hast. Eine laufende Aufnahme kannst du ansehen, so weit sie schon aufgenommen ist.
- Das Menü **⋮** daneben oder langes Drücken auf die Aufnahme bietet alles Weitere: **Von vorn** spielt sie von Anfang an ab, und **Info** zeigt, was das TV-Programm über die Sendung sagt.
- **Aufnahme absagen** sagt eine geplante ab. **Rückgängig** holt sie zurück. **Aufnahme beenden** beendet nach einer Rückfrage eine laufende. Das bisher Aufgenommene bleibt erhalten.
- **Löschen** löscht nach einer Rückfrage eine Aufnahme mit ihrer Datei.
- Die Lupe oben findet Aufnahmen nach Titel oder Sender.

Neben jeder Datei legt der Player eine kleine Notiz mit Sender, Titel und Zeiten ab (DATEI.json). So findet er die Aufnahmen auch nach einer Neuinstallation wieder.

## Wenn eine Aufnahme scheitert
Bricht der Stream eines Senders ab, öffnet der Player ihn wieder, solange die Sendung läuft. Die Aufnahme zeigt dann an, dass sie Lücken hat. Eine Aufnahme, bei der nichts Brauchbares ankam, steht mit dem Grund als fehlgeschlagen in der Liste. Auf dem Datenträger bleibt dann nichts zurück.

Internet-Sender (HLS) kopiert ffmpeg, wenn es auf dem Player installiert ist, mit allen Tonspuren. Sonst kopiert sie mpv, mit der Tonspur, die es abspielen würde.
