# Aufnahmen

Der Player kann Fernsehsendungen auf seinen Datenträger aufnehmen und später abspielen. Aufnahmen werden so gespeichert, wie der Sender sie schickt (eine MPEG-TS-Datei, ohne Umwandlung), deshalb braucht das Aufnehmen kaum Rechenleistung: etwa 1–2,5 MB pro Sekunde, rund 4–9 GB pro Stunde in HD.

## Einrichten
Aufnahmen werden in der Konfiguration des Players eingeschaltet: **[recordings] path** nennt den Ordner für die Aufnahmen (zum Beispiel auf einer USB-SSD). **max_gb** begrenzt den Platz aller Aufnahmen, **keep_free_gb** den Platz, der auf dem Datenträger frei bleibt; eine Aufnahme, die darüber hinausginge, endet. **max_parallel** begrenzt, wie viele Sendungen gleichzeitig aufgenommen werden, **start_early_minutes** und **end_late_minutes** geben vor und nach jeder Sendung ein paar Minuten dazu.

## Aufnehmen
Öffne das Programm eines Senders (die Kalendertaste unter [Fernsehen](tv)) und tippe auf den roten Ring neben einer Sendung; bei einer laufenden Sendung wird der Rest aufgenommen. Während ein Sender läuft, hat [Läuft gerade](now-playing) eine Taste **Den Rest aufnehmen** für die laufende Sendung (ohne Programm: **Jetzt aufnehmen**, für eine Stunde). Der Player nimmt zur geplanten Zeit selbst auf, auch wenn dieses Gerät aus ist und während du etwas anderes schaust, sogar denselben Sender.

Die Taste zeigt, was geplant ist: Ein roter Ring heißt nicht aufgenommen; ein gefüllter roter Punkt heißt, die Aufnahme ist geplant, und während der Aufnahme pulsiert der Punkt (im Programm steht unter der Sendung außerdem „Aufnahme geplant“ oder „Wird gerade aufgenommen“). Tippe auf eine geplante Aufnahme, um sie abzusagen, und auf eine laufende, um sie zu beenden (nach einer Rückfrage; das Aufgenommene bleibt).

## Aufnahmen verwalten
Die Taste **Aufnahmen** oben unter Fernsehen zeigt die geplanten, laufenden und fertigen Aufnahmen und den Platz, den sie belegen:
- Tippe auf eine Aufnahme, um sie auf dem Fernseher abzuspielen; sie geht dort weiter, wo du aufgehört hast. Der Pfeil spielt sie von Anfang an. Eine laufende Aufnahme kannst du schauen, so weit sie schon ist.
- Die Stopptaste beendet eine laufende Aufnahme (das Aufgenommene bleibt) oder sagt eine geplante ab.
- Der Papierkorb löscht eine Aufnahme mit ihrer Datei.
- Die Lupe oben filtert die Liste nach Titel oder Sender.

Neben jeder Datei legt der Player eine kleine Notiz ab (*Datei*.json) mit Sender, Titel und Zeiten, damit Aufnahmen nach einer Neuinstallation des Players wiedergefunden werden.

## Wenn eine Aufnahme scheitert
Bricht der Stream eines Senders ab, öffnet der Player ihn wieder, solange die Sendung läuft; die Aufnahme zeigt dann an, dass sie Lücken hat. Eine Aufnahme, bei der nichts Brauchbares ankam, steht mit dem Grund als fehlgeschlagen in der Liste, und auf der Platte bleibt nichts zurück. (Bis Version 0.6.12 wurden Internet-Sender, HLS, als winzige, nicht abspielbare Datei gespeichert; solche Dateien werden nach dem Update von selbst aufgeräumt.) Internet-Sender kopiert ffmpeg, wenn es auf dem Player installiert ist, mit allen Tonspuren; sonst mpv, mit der Tonspur, die es abspielen würde.
